// The table view: tabs, pages, the filter bar, sorting, the budget, and the pool.
// The queries come from a recording connector. The data tests use real SQLite files.

mod context_menu;
mod copy_as;
mod count;
mod explorer_lists;
mod filter;
mod hints;
mod limits;
mod load;
mod menu;
mod page_buttons;
mod page_sql;
mod pages;
mod run_marks;
mod screen;
mod sessions;
mod sqlite;
mod structure;
mod tabs;
mod value_filter;

use crate::common::mouse;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::common::Drive as _;
use crate::common::sample_catalog;
use crate::common::{ctrl, shift, temp_db};
use async_trait::async_trait;
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use sqln::app::{App, Options};
use sqln::catalog::{Catalog, Columns, RelationRef};
use sqln::clipboard::MemoryClipboard;
use sqln::connection::Definition;
use sqln::connector::sqlite::SqliteTarget;
use sqln::connector::{
    Canceller, Capabilities, CatalogRead, ConnectError, Connector, ExecError, Namespace,
    ResetOutcome, Session, SessionContext, StatementEnd, TransactionCommand, TransactionState,
};
use sqln::console::Phase;
use sqln::editor::KeyboardMode;
use sqln::exec::{Flow, ReadLimit, ReadProgress, ResultSink, Settings};
use sqln::grid::{Row, Value};
use sqln::input::SuggestionKeys;
use sqln::navigator::RowKind;
use sqln::sql::Dialect;
use sqln::store::config::HeaderSort;
use sqln::structure::{Scope, Section};
use sqln::table::{TableFocus, clicked_order, page_sql};
use sqln::ui::theme::Theme;
use tokio::sync::Notify;

// ---------------------------------------------------------------------------
// The text of the queries.

fn relation() -> RelationRef {
    RelationRef {
        schema: "public".to_owned(),
        relation: "users".to_owned(),
    }
}

const COLUMNS: [&str; 2] = ["id", "name"];

#[derive(Default)]
struct Recorder {
    /// The rows of the table.
    rows: usize,
    /// The text of each value in the second column.
    value_size: usize,
    statements: Mutex<Vec<String>>,
    opened: AtomicUsize,
    /// True makes `run` wait for `release`.
    hold: AtomicBool,
    release: Notify,
    cancelled: AtomicBool,
    /// A statement with this text fails.
    fail_when: Mutex<Option<String>>,
    /// True makes `connect` fail.
    refuse_connect: AtomicBool,
    /// True makes `run` wait for `release` after `mid_rows` rows.
    mid_hold: AtomicBool,
    mid_rows: usize,
    /// True makes the source a Redis server.
    redis: bool,
    /// The answer of the database to a signal. `f` means that the session is gone.
    signal_answer: Option<&'static str>,
    /// The counts that a page sends with its columns, as a Kafka read does.
    progress: Option<Arc<ReadProgress>>,
    /// True gives a catalog without columns, and `read_columns` waits for
    /// `columns_release`.
    lazy_columns: bool,
    columns_release: Notify,
    /// True makes `read_columns` fail.
    fail_columns: bool,
}

impl Recorder {
    fn statements(&self) -> Vec<String> {
        self.statements.lock().unwrap().clone()
    }

    fn count(&self) -> usize {
        self.statements.lock().unwrap().len()
    }
}

struct RecordingConnector(Arc<Recorder>);

struct RecordingSession(Arc<Recorder>);

struct StopHold(Arc<Recorder>);

#[async_trait]
impl Canceller for StopHold {
    async fn cancel(&self) -> Result<(), String> {
        self.0.cancelled.store(true, Ordering::SeqCst);
        self.0.release.notify_one();
        Ok(())
    }
}

#[async_trait]
impl Connector for RecordingConnector {
    fn dialect(&self) -> Dialect {
        if self.0.redis {
            Dialect::Redis
        } else {
            Dialect::Postgres
        }
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            startup_sql: false,
            namespace: Namespace::Schema,
            transactions: true,
            table_filters: !self.0.redis,
            data_edit: !self.0.redis,
            parameters: false,
            single_session: false,
        }
    }

    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError> {
        if self.0.refuse_connect.load(Ordering::SeqCst) {
            return Err(ConnectError::new(
                "connection refused by the test".to_owned(),
            ));
        }
        self.0.opened.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(RecordingSession(self.0.clone())))
    }
}

/// Reads the numbers after `LIMIT` and `OFFSET`. A list that bounds itself has the `LIMIT`
/// of its query and no `OFFSET`, so the page starts at the first row.
fn page_of(sql: &str) -> (usize, usize) {
    let words: Vec<&str> = sql.split_whitespace().collect();
    let after = |name: &str| {
        words
            .iter()
            .position(|word| *word == name)
            .map(|at| words[at + 1].parse().unwrap())
    };
    (after("LIMIT").unwrap(), after("OFFSET").unwrap_or(0))
}

#[async_trait]
impl Session for RecordingSession {
    fn canceller(&self) -> Arc<dyn Canceller> {
        Arc::new(StopHold(self.0.clone()))
    }

    async fn apply_context(&mut self, _: &SessionContext) -> Result<(), ExecError> {
        Ok(())
    }

    async fn run(&mut self, sql: &str, mut sink: ResultSink) -> Result<StatementEnd, ExecError> {
        self.0.statements.lock().unwrap().push(sql.to_owned());
        if self.0.hold.load(Ordering::SeqCst) {
            self.0.release.notified().await;
        }
        if self.0.cancelled.swap(false, Ordering::SeqCst) {
            return Err(ExecError::new("canceled"));
        }
        let failing = self.0.fail_when.lock().unwrap().clone();
        if let Some(fragment) = failing.filter(|fragment| sql.contains(fragment)) {
            // The error of a server names the source that it cannot read.
            return Err(ExecError::new(format!(
                "syntax error near the filter: {fragment}"
            )));
        }
        // A page of a key is not SQL, and these tests read no value.
        if self.0.redis {
            return Ok(StatementEnd::default());
        }
        if sql.starts_with("SELECT COUNT(*)") {
            sink.set_columns(vec!["count".to_owned()]).await;
            let total = Value::Number(&self.0.rows.to_string());
            sink.push(vec![total].into_iter().collect()).await;
            let (rows, limit) = sink.finish().await;
            return Ok(StatementEnd {
                rows,
                has_columns: true,
                changed: None,
                limit,
            });
        }
        if sql.contains("_backend(") && !sql.contains("pg_stat_activity") {
            sink.set_columns(vec!["signal".to_owned()]).await;
            let answer = self.0.signal_answer.unwrap_or("t");
            sink.push(vec![Value::Text(answer)].into_iter().collect())
                .await;
            let (rows, limit) = sink.finish().await;
            return Ok(StatementEnd {
                rows,
                has_columns: true,
                changed: None,
                limit,
            });
        }
        let (limit, offset) = page_of(sql);
        if let Some(progress) = &self.0.progress {
            sink.track(progress.clone());
        }
        sink.set_columns(COLUMNS.iter().map(|name| (*name).to_owned()).collect())
            .await;
        let mut sent = 0;
        for index in offset..self.0.rows.min(offset + limit) {
            let text = if self.0.value_size > 0 {
                "x".repeat(self.0.value_size)
            } else {
                format!("name{index}")
            };
            let row: Row = vec![Value::Number(&index.to_string()), Value::Text(&text)]
                .into_iter()
                .collect();
            if sink.push(row).await != Flow::Continue {
                break;
            }
            sent += 1;
            if sent == self.0.mid_rows && self.0.mid_hold.load(Ordering::SeqCst) {
                self.0.release.notified().await;
                if self.0.cancelled.swap(false, Ordering::SeqCst) {
                    return Err(ExecError::new("canceled"));
                }
            }
        }
        let (rows, limit) = sink.finish().await;
        Ok(StatementEnd {
            rows,
            has_columns: true,
            changed: None,
            limit,
        })
    }

    async fn transaction_state(&mut self) -> TransactionState {
        TransactionState::None
    }

    async fn control(&mut self, _: TransactionCommand) -> Result<(), ExecError> {
        Ok(())
    }

    async fn reset(&mut self) -> ResetOutcome {
        ResetOutcome::Clean
    }
}

#[async_trait]
impl CatalogRead for RecordingSession {
    async fn read_catalog(&mut self) -> Result<Catalog, ExecError> {
        let mut catalog = sample_catalog();
        if self.0.lazy_columns {
            for schema in &mut catalog.schemas {
                for relation in &mut schema.relations {
                    relation.columns = Columns::NotLoaded;
                }
            }
        }
        Ok(catalog)
    }

    async fn read_columns(&mut self, _: &str, _: &str) -> Result<Vec<String>, ExecError> {
        if self.0.lazy_columns {
            self.0.columns_release.notified().await;
        }
        if self.0.fail_columns {
            return Err(ExecError::new("The columns are not available."));
        }
        Ok(COLUMNS.iter().map(|name| (*name).to_owned()).collect())
    }
}

// ---------------------------------------------------------------------------
// The application, with keys, the mouse, and the screen.

struct Fixture {
    app: App,
    clipboard: Rc<RefCell<MemoryClipboard>>,
}

impl Fixture {
    fn start(options: Options) -> Self {
        let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
        Self {
            app: App::new(options, clipboard.clone(), Theme::plain()),
            clipboard,
        }
    }

    fn recorded(recorder: Recorder) -> (Self, Arc<Recorder>) {
        Self::recorded_with(recorder, Settings::default())
    }

    /// A click on a header reads the table again with `ORDER BY`.
    fn recorded_database_sort(recorder: Recorder) -> (Self, Arc<Recorder>) {
        let recorder = Arc::new(recorder);
        let options = Options {
            connector: Some(Arc::new(RecordingConnector(recorder.clone()))),
            label: Some("server".to_owned()),
            header_sort: HeaderSort::Database,
            ..Options::default()
        };
        (Self::start(options), recorder)
    }

    fn recorded_with(recorder: Recorder, settings: Settings) -> (Self, Arc<Recorder>) {
        Self::recorded_in(recorder, settings, KeyboardMode::Conventional)
    }

    fn recorded_in(
        recorder: Recorder,
        settings: Settings,
        keyboard: KeyboardMode,
    ) -> (Self, Arc<Recorder>) {
        let recorder = Arc::new(recorder);
        let options = Options {
            keyboard,
            connector: Some(Arc::new(RecordingConnector(recorder.clone()))),
            label: Some("server".to_owned()),
            settings,
            ..Options::default()
        };
        (Self::start(options), recorder)
    }

    fn sqlite(name: &str, setup: &str, settings: Settings) -> Self {
        Self::sqlite_sorted(name, setup, settings, HeaderSort::Memory)
    }

    fn sqlite_sorted(name: &str, setup: &str, settings: Settings, sort: HeaderSort) -> Self {
        let path = database(name, setup);
        Self::start(Options {
            database: Some(path),
            settings,
            header_sort: sort,
            ..Options::default()
        })
    }

    /// Two databases, as two connections.
    fn two_files(first: &str, second: &str, setup: &str) -> Self {
        let (one, two) = (database(first, setup), database(second, setup));
        let options = Options {
            database: Some(one),
            connections: vec![Definition::sqlite(SqliteTarget::new(two))],
            ..Options::default()
        };
        Self::start(options)
    }

    fn pump_until(&mut self, condition: impl Fn(&mut Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            self.app.drain_events();
            if condition(self) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "the condition did not happen:\n{}",
                self.screen()
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Waits until the table on screen has no load in progress.
    fn loaded(&mut self) {
        self.pump_until(|f| f.app.table().is_some_and(|tab| !tab.is_busy()));
        self.app.drain_events();
    }

    #[track_caller]
    fn assert_sees(&mut self, text: &str) {
        let screen = self.screen();
        assert!(
            screen.contains(text),
            "{text:?} is not on the screen:\n{screen}"
        );
    }

    #[track_caller]
    fn assert_not_sees(&mut self, text: &str) {
        let screen = self.screen();
        assert!(
            !screen.contains(text),
            "{text:?} is on the screen:\n{screen}"
        );
    }

    /// Returns the modifiers of the first cell of a text on the screen.
    fn modifier_of(&mut self, text: &str) -> ratatui::style::Modifier {
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        terminal.draw(|frame| self.app.draw(frame)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        for y in 0..buffer.area.height {
            let row: String = (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect();
            if let Some(byte) = row.find(text) {
                return buffer[(row[..byte].chars().count() as u16, y)].modifier;
            }
        }
        panic!("{text:?} is not on the screen");
    }

    /// Returns the column and the row of the first text below the row of `anchor`.
    fn locate_below(&mut self, anchor: &str, text: &str) -> (u16, u16) {
        let screen = self.screen();
        let lines: Vec<&str> = screen.lines().collect();
        let start = lines
            .iter()
            .position(|line| line.contains(anchor))
            .unwrap_or_else(|| {
                panic!("{anchor:?} is not on the screen:\n{screen}");
            });
        for (offset, line) in lines.iter().enumerate().skip(start + 1) {
            if let Some(byte) = line.find(text) {
                return (line[..byte].chars().count() as u16, offset as u16);
            }
        }
        panic!("{text:?} is not below {anchor:?}:\n{screen}");
    }

    fn click(&mut self, column: u16, row: u16) {
        self.screen();
        self.app
            .on_event(mouse(MouseEventKind::Down(MouseButton::Left), column, row));
    }

    /// Clicks the same header again, on its next cell. Two presses on one cell in less than
    /// the time of a double click are one double click, which counts as one press.
    fn click_header_again(&mut self, column: u16, row: u16) {
        self.click(column + 1, row);
    }

    fn click_text(&mut self, text: &str) {
        let screen = self.screen();
        for (y, line) in screen.lines().enumerate() {
            if let Some(byte) = line.find(text) {
                self.click(line[..byte].chars().count() as u16, y as u16);
                return;
            }
        }
        panic!("{text:?} is not on the screen:\n{screen}");
    }

    /// Selects a row of the navigator and opens it, with `Enter`.
    fn open_table_of(&mut self, connection: usize, name: &str) {
        crate::common::open_table(&mut self.app, connection, name);
    }

    fn open_table(&mut self, name: &str) {
        self.open_table_of(0, name);
        self.loaded();
    }

    fn rows_loaded(&self) -> usize {
        self.app.table().unwrap().loaded()
    }

    fn focus_filter(&mut self) {
        self.prefix('k');
        assert_eq!(self.app.table().unwrap().focus, TableFocus::Filter);
    }

    fn type_filter(&mut self, text: &str) {
        self.focus_filter();
        self.type_text(text);
    }

    fn type_order(&mut self, text: &str) {
        self.focus_filter();
        self.code(KeyCode::Tab);
        assert_eq!(self.app.table().unwrap().focus, TableFocus::Order);
        self.type_text(text);
    }

    /// Applies the fields with `Enter` and waits for the first page.
    fn apply(&mut self) {
        self.code(KeyCode::Enter);
        self.loaded();
    }

    fn grid(&mut self) {
        self.prefix('j');
        assert_eq!(self.app.table().unwrap().focus, TableFocus::Grid);
    }

    fn load_more(&mut self) {
        self.grid();
        self.code(KeyCode::Char('m'));
        self.loaded();
    }
}

fn database(name: &str, setup: &str) -> PathBuf {
    let path = temp_db!(name);
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch(setup)
        .unwrap();
    path
}

/// Returns SQL that fills `t` with rows `1..=count`.
fn numbered(count: usize) -> String {
    format!(
        "CREATE TABLE t(id INTEGER, name TEXT); \
         WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM n WHERE x < {count}) \
         INSERT INTO t SELECT x, 'row' || x FROM n;"
    )
}

fn first_cell(f: &Fixture) -> String {
    let table = &f.app.table().unwrap().result.table;
    table.rows[0].get(0).unwrap().display()
}

// ---------------------------------------------------------------------------
// The structure tab.

impl Fixture {
    /// Presses `i` on a row of the navigator.
    fn structure_of(&mut self, kinds: &[RowKind], name: &str) {
        crate::common::select_row(&mut self.app, 0, kinds, name);
        self.code(KeyCode::Char('i'));
        self.loaded();
    }

    fn structure_of_table(&mut self, name: &str) {
        self.structure_of(&[RowKind::Table], name);
    }

    fn section(&self) -> Option<Section> {
        self.app.table().unwrap().section()
    }

    /// Returns the cells of the first column, for a tab of a real database.
    fn first_column(&self) -> Vec<String> {
        let table = &self.app.table().unwrap().result.table;
        table
            .rows
            .iter()
            .map(|row| row.get(0).unwrap().display())
            .collect()
    }
}

const STRUCTURE_SETUP: &str = "\
    CREATE TABLE owners(id INTEGER PRIMARY KEY);\
    CREATE TABLE items(\
      id INTEGER PRIMARY KEY,\
      owner INTEGER REFERENCES owners(id),\
      label TEXT NOT NULL DEFAULT 'none');\
    CREATE INDEX items_label ON items(label);";

fn structure_files(name: &str) -> Fixture {
    Fixture::sqlite(name, STRUCTURE_SETUP, Settings::default())
}

fn two_sessions() -> Recorder {
    Recorder {
        rows: 2,
        ..Recorder::default()
    }
}

fn session_reads(recorder: &Recorder) -> usize {
    let statements = recorder.statements();
    statements
        .iter()
        .filter(|sql| sql.contains("pg_stat_activity"))
        .count()
}

fn release(recorder: &Recorder) {
    recorder.hold.store(false, Ordering::SeqCst);
    recorder.release.notify_one();
}

/// The connector of these tests reads the page of a statement.
const PAGE: &str = "SELECT 1 LIMIT 5 OFFSET 0;";

fn ids(f: &Fixture) -> Vec<String> {
    f.app
        .table()
        .unwrap()
        .result
        .table
        .rows
        .iter()
        .map(|row| row.get(0).unwrap().display())
        .collect()
}

impl crate::common::Drive for Fixture {
    fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }
}
