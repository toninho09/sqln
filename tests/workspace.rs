// The complete interface: several consoles, the navigator, the form, and the panels.
// Keys enter the application, and SQL runs in real SQLite files.

mod close_marks;
mod connections;
mod consoles;
mod definitions;
mod form;
mod messages;
mod navigator;
mod panels;
mod schemas;
mod sessions;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::common::sample_catalog;
use crate::common::{ctrl, key, temp_db};
use async_trait::async_trait;
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use sqln::app::{App, Options};
use sqln::catalog::Catalog;
use sqln::clipboard::{Clipboard, CopyOutcome, MemoryClipboard};
use sqln::connection::{CatalogState, Definition, Source};
use sqln::connector::sqlite::SqliteTarget;
use sqln::connector::target::{
    Address, ClientCertificate, NetworkTarget, Tls, TlsFiles, parse_uri,
};
use sqln::connector::{
    Canceller, Capabilities, CatalogRead, ConnectError, Connector, ExecError, Namespace,
    ResetOutcome, Session, SessionContext, StatementEnd, TransactionCommand, TransactionState,
};
use sqln::console::Focus;
use sqln::editor::KeyboardMode;
use sqln::exec::{ResultSink, Settings};
use sqln::form::{ConnectionForm, Field, Kind};
use sqln::sql::Dialect;
use sqln::store::config::ExplorerSide;
use sqln::ui::theme::Theme;
use tokio::sync::Notify;

const LONG: &str = "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 1000000000) SELECT count(*) FROM c;";
const WIDTH: u16 = 100;
const HEIGHT: u16 = 30;

struct Fixture {
    app: App,
    paths: Vec<PathBuf>,
}

fn database(name: &str, setup: &str) -> PathBuf {
    let path = temp_db!(name);
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch(setup)
        .unwrap();
    path
}

impl Fixture {
    fn open(paths: Vec<PathBuf>, keyboard: KeyboardMode) -> Self {
        let definitions = paths[1..]
            .iter()
            .map(|path| Definition::sqlite(SqliteTarget::new(path)))
            .collect();
        let options = Options {
            keyboard,
            database: Some(paths[0].clone()),
            connections: definitions,
            ..Options::default()
        };
        Self::with_options(paths, options)
    }

    fn with_options(paths: Vec<PathBuf>, options: Options) -> Self {
        let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
        Self {
            app: App::new(options, clipboard, Theme::plain()),
            paths,
        }
    }

    fn new(name: &str, setup: &str) -> Self {
        Self::open(vec![database(name, setup)], KeyboardMode::Conventional)
    }

    fn press(&mut self, event: KeyEvent) {
        self.app.on_event(Event::Key(event));
    }

    fn code(&mut self, code: KeyCode) {
        self.press(key(code));
    }

    fn prefix(&mut self, c: char) {
        self.press(ctrl('w'));
        self.code(KeyCode::Char(c));
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.code(KeyCode::Char(c));
        }
    }

    fn write(&mut self, text: &str) {
        self.app.on_event(Event::Paste(text.to_owned()));
    }

    fn navigator(&mut self) {
        self.prefix('h');
        assert!(self.app.navigator_focused());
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

    fn tree_screen(&mut self) -> String {
        self.screen()
            .lines()
            .skip(2)
            .take(usize::from(HEIGHT - 4))
            .map(|line| line.split('│').next().unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn pump_tree(&mut self, text: &str) {
        self.pump_until(|f| f.tree_screen().contains(text));
    }

    #[track_caller]
    fn assert_not_tree(&mut self, text: &str) {
        assert!(
            !self.tree_screen().contains(text),
            "{text:?} remains in the explorer:\n{}",
            self.screen()
        );
    }

    fn pump_sees(&mut self, text: &str) {
        let text = text.to_owned();
        self.pump_until(move |f| f.sees(&text));
    }

    /// Waits for the active console.
    fn idle(&mut self) {
        self.pump_until(|f| !f.app.console().is_busy());
        self.app.drain_events();
    }

    /// Runs the whole text of the active console.
    fn run(&mut self, sql: &str) {
        self.app.console_mut().focus = Focus::Editor;
        self.press(ctrl('a'));
        self.code(KeyCode::Delete);
        self.write(sql);
        self.press(KeyEvent::new(KeyCode::F(5), KeyModifiers::SHIFT));
        self.idle();
    }

    fn buffer_at(&mut self, width: u16, height: u16) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| self.app.draw(frame)).unwrap();
        terminal.backend().buffer().clone()
    }

    fn buffer(&mut self) -> Buffer {
        self.buffer_at(WIDTH, HEIGHT)
    }

    fn screen(&mut self) -> String {
        let buffer = self.buffer();
        rows(&buffer).join("\n")
    }

    fn sees(&mut self, text: &str) -> bool {
        self.screen().contains(text)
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

    fn query(&self, index: usize, sql: &str) -> i64 {
        let conn = rusqlite::Connection::open(&self.paths[index]).unwrap();
        conn.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    fn click(&mut self, column: u16, row: u16) {
        self.buffer();
        let event = mouse(MouseEventKind::Down(MouseButton::Left), column, row);
        self.app.on_event(event);
    }

    /// Returns the column and the row of a text on the screen.
    fn locate(&mut self, text: &str) -> (u16, u16) {
        let buffer = self.buffer();
        for (y, row) in rows(&buffer).iter().enumerate() {
            if let Some(byte) = row.find(text) {
                return (row[..byte].chars().count() as u16, y as u16);
            }
        }
        panic!("{text:?} is not on the screen:\n{}", self.screen());
    }

    fn click_text(&mut self, text: &str) {
        let (column, row) = self.locate(text);
        self.click(column, row);
    }

    /// Opens the form and writes a SQLite connection.
    fn fill_sqlite(&mut self, name: &str, path: &Path) {
        self.navigator();
        self.code(KeyCode::Char('a'));
        crate::common::select_form_kind(&mut self.app, Kind::Sqlite);
        self.focus_form(Field::Name);
        self.type_text(name);
        self.focus_form(Field::File);
        self.write(path.to_str().unwrap());
    }

    fn focus_form(&mut self, field: Field) {
        crate::common::focus_form_field(&mut self.app, field);
    }

    fn save(&mut self) {
        self.focus_form(Field::Save);
        self.code(KeyCode::Enter);
    }
}

fn rows(buffer: &Buffer) -> Vec<String> {
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect()
        })
        .collect()
}

fn mouse(kind: MouseEventKind, column: u16, row: u16) -> Event {
    Event::Mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

const NEW_TABLE: &str = "new_table";

/// A connection that keeps its sessions, as a network database does.
#[derive(Default)]
struct Sessions {
    opened: AtomicUsize,
    closed: Arc<AtomicUsize>,
    contexts: Mutex<Vec<SessionContext>>,
    statements: Mutex<Vec<String>>,
    transaction: Mutex<TransactionState>,
    /// True keeps a catalog read open until `catalog_release`.
    hold_catalog: AtomicBool,
    catalog_release: Notify,
    /// True adds `NEW_TABLE` to a read that starts after this change.
    newer_catalog: AtomicBool,
    catalog_reads: AtomicUsize,
}

struct KeepConnector(Arc<Sessions>);

struct KeepSession(Arc<Sessions>);

struct NoCancel;

impl Drop for KeepSession {
    fn drop(&mut self) {
        self.0.closed.fetch_add(1, Ordering::SeqCst);
    }
}

#[async_trait]
impl Canceller for NoCancel {
    async fn cancel(&self) -> Result<(), String> {
        Ok(())
    }
}

#[async_trait]
impl Connector for KeepConnector {
    fn dialect(&self) -> Dialect {
        Dialect::Postgres
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            namespace: Namespace::Schema,
            transactions: true,
            ..Capabilities::default()
        }
    }

    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError> {
        self.0.opened.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(KeepSession(self.0.clone())))
    }
}

#[async_trait]
impl Session for KeepSession {
    fn canceller(&self) -> Arc<dyn Canceller> {
        Arc::new(NoCancel)
    }

    async fn apply_context(&mut self, context: &SessionContext) -> Result<(), ExecError> {
        self.0.contexts.lock().unwrap().push(context.clone());
        Ok(())
    }

    async fn run(&mut self, sql: &str, sink: ResultSink) -> Result<StatementEnd, ExecError> {
        self.0.statements.lock().unwrap().push(sql.to_owned());
        if sql.starts_with("BEGIN") {
            *self.0.transaction.lock().unwrap() = TransactionState::Open;
        }
        sink.finish().await;
        Ok(StatementEnd::default())
    }

    async fn transaction_state(&mut self) -> TransactionState {
        *self.0.transaction.lock().unwrap()
    }

    async fn control(&mut self, _: TransactionCommand) -> Result<(), ExecError> {
        *self.0.transaction.lock().unwrap() = TransactionState::None;
        Ok(())
    }

    async fn reset(&mut self) -> ResetOutcome {
        ResetOutcome::Clean
    }
}

#[async_trait]
impl CatalogRead for KeepSession {
    async fn read_catalog(&mut self) -> Result<Catalog, ExecError> {
        let newer = self.0.newer_catalog.load(Ordering::SeqCst);
        self.0.catalog_reads.fetch_add(1, Ordering::SeqCst);
        if self.0.hold_catalog.load(Ordering::SeqCst) {
            self.0.catalog_release.notified().await;
        }
        let mut catalog = sample_catalog();
        if newer {
            let mut relation = catalog.schemas[0].relations[0].clone();
            relation.name = NEW_TABLE.to_owned();
            catalog.schemas[0].relations.push(relation);
        }
        Ok(catalog)
    }

    async fn read_columns(&mut self, _: &str, _: &str) -> Result<Vec<String>, ExecError> {
        Ok(vec!["first".to_owned()])
    }
}

fn kept_sessions(keyboard: KeyboardMode) -> (Fixture, Arc<Sessions>) {
    kept_sessions_with(keyboard, Settings::default())
}

fn kept_sessions_with(keyboard: KeyboardMode, settings: Settings) -> (Fixture, Arc<Sessions>) {
    let sessions = Arc::new(Sessions::default());
    let options = Options {
        keyboard,
        connector: Some(Arc::new(KeepConnector(sessions.clone()))),
        label: Some("server".to_owned()),
        settings,
        ..Options::default()
    };
    let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
    let app = App::new(options, clipboard, Theme::plain());
    (
        Fixture {
            app,
            paths: Vec::new(),
        },
        sessions,
    )
}

/// Runs a statement, and then a catalog read holds the session of the pool.
fn hold_a_session_in_a_catalog_read(f: &mut Fixture, sessions: &Sessions) {
    f.prefix('l');
    sessions.hold_catalog.store(true, Ordering::SeqCst);
    f.run("SELECT 1;");
    f.pump_sees("● server");
    f.navigator();
    f.code(KeyCode::Right);
    f.pump_sees("Pool 1/5");
}

fn has_new_table(f: &Fixture) -> bool {
    let catalog = f.app.connections()[0].catalog.as_ref();
    catalog.is_some_and(|item| {
        item.schemas[0]
            .relations
            .iter()
            .any(|table| table.name == NEW_TABLE)
    })
}

fn local_target() -> NetworkTarget {
    parse_uri("postgres://reader:hunter2-secret@localhost/app").unwrap()
}

const REFUSAL: &str = "The cursor is outside a statement.";
const NO_CLIPBOARD: &str = "Clipboard unavailable.";
const MESSAGE_TIME: Duration = Duration::from_secs(8);

/// A clipboard that always fails, to get a message from the editor.
struct BrokenClipboard;

impl Clipboard for BrokenClipboard {
    fn copy(&mut self, _text: &str) -> CopyOutcome {
        CopyOutcome::Failed
    }

    fn paste(&mut self) -> Option<String> {
        None
    }
}

fn fixture_without_clipboard(name: &str) -> Fixture {
    let path = database(name, "");
    let options = Options {
        database: Some(path.clone()),
        ..Options::default()
    };
    let clipboard = Rc::new(RefCell::new(BrokenClipboard));
    Fixture {
        app: App::new(options, clipboard, Theme::plain()),
        paths: vec![path],
    }
}

impl Fixture {
    /// Opens consoles until the row has `count` tabs. The last one stays on screen.
    fn open_consoles(&mut self, count: usize) {
        while self.app.consoles().len() < count {
            self.navigator();
            self.code(KeyCode::Char('n'));
        }
        self.prefix('l');
    }

    /// Clicks the close mark of a tab.
    fn close_tab(&mut self, name: &str) {
        let (start, row) = self.locate(name);
        let column = start + name.chars().count() as u16 + 1;
        let tabs = self.screen();
        let mark = tabs
            .lines()
            .next()
            .unwrap()
            .chars()
            .nth(usize::from(column));
        assert_eq!(mark, Some('X'), "{tabs}");
        self.click(column, row);
    }

    fn console_names(&self) -> Vec<&str> {
        self.app
            .consoles()
            .iter()
            .map(|console| console.name.as_str())
            .collect()
    }
}
