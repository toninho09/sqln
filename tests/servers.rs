// Tests with real servers. Start them with the commands of `docs/RESULTS.md`, and
// load `scripts/test-env.sh`. Without the variables, these tests print "skipped".
//
// Each test uses its own tables, so the tests can run at the same time.

mod activity;
mod application;
mod catalog;
mod compare;
mod connections;
mod errors;
mod history;
mod import;
mod notices;
mod plan;
mod results;
mod structure;
mod tls;
mod transactions;
mod tunnel;
mod values;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::common::Run;
use crate::common::wait_event;
use crate::common::{ctrl, key};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use sqln::app::{App, Options};
use sqln::catalog::{Catalog, Columns, Object, RelationKind, RelationRef};
use sqln::clipboard::MemoryClipboard;
use sqln::compare::data::{DataCompare, Plan, RowChange, plan as data_plan};
use sqln::compare::ddl::script;
use sqln::compare::schema::{Change, SchemaModel, Table, build, diff};
use sqln::compare::sql::{compare_sql, rows_sql, table_columns_sql};
use sqln::connection::{Definition, Source};
use sqln::connector::target::parse_uri;
use sqln::connector::{
    ConnectError, Connector, ErrorKind, Fix, Session, TlsRefusal, TransactionCommand,
    TransactionState, network_connector,
};
use sqln::definition::{Target as DdlTarget, definition_sql, definition_text};
use sqln::diagram::mermaid::to_mermaid;
use sqln::diagram::sql::{diagram_sql, parse_column, parse_key};
use sqln::diagram::{Focus, Model};
use sqln::editor::KeyboardMode;
use sqln::exec::{
    ConnectionId, ConsoleId, ExecEvent, ExecutionEnd, Manager, ReadLimit, ResultSink, RunOptions,
    Settings, StatementKey, StatementStatus,
};
use sqln::export::{ExportOptions, ExportWriter};
use sqln::form::Field;
use sqln::grid::{Budget, ResultTable, Row, Value};
use sqln::import::statement::{Target, TargetColumn};
use sqln::import::{ImportFormat, ImportJob, ImportMode, ImportProgress, ReadOptions, log_path};
use sqln::plan::{Explain, PlanView, plan_view};
use sqln::sql::{Dialect, split};
use sqln::structure::{Scope, Section, SessionSignal, signal_sql, structure_sql};
use sqln::ui::text;
use sqln::ui::theme::Theme;
use tokio::sync::mpsc::Receiver;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Postgres,
    MySql,
}

struct Server {
    kind: Kind,
    uri: String,
}

fn servers() -> Vec<Server> {
    let mut found = Vec::new();
    for (name, kind) in [
        ("SQLN_TEST_POSTGRES", Kind::Postgres),
        ("SQLN_TEST_MYSQL", Kind::MySql),
    ] {
        match std::env::var(name) {
            Ok(uri) => found.push(Server { kind, uri }),
            Err(_) => println!("skipped: {name} is not set"),
        }
    }
    found
}

fn only(kind: Kind) -> Option<Server> {
    servers().into_iter().find(|server| server.kind == kind)
}

fn connector(server: &Server) -> Arc<dyn Connector> {
    network_connector(parse_uri(&server.uri).unwrap())
}

impl Server {
    /// Returns a statement that waits for `seconds` without rows.
    fn sleep(&self, seconds: u32) -> String {
        match self.kind {
            Kind::Postgres => format!("SELECT pg_sleep({seconds})"),
            Kind::MySql => format!("SELECT SLEEP({seconds})"),
        }
    }

    /// Returns a read with more rows than any test can receive.
    fn huge_read(&self) -> &'static str {
        match self.kind {
            Kind::Postgres => "SELECT generate_series(1, 2000000000)",
            Kind::MySql => "SELECT a.x FROM t_huge a, t_huge b, t_huge c",
        }
    }

    /// Creates the rows of `huge_read`. MySQL reads this join row by row.
    fn prepare_huge_read(&self, h: &mut Harness) {
        if self.kind == Kind::MySql {
            h.run_ok(&["CREATE TABLE IF NOT EXISTS t_huge (x INT) ENGINE=InnoDB"]);
            if h.count("t_huge") == "0" {
                let values = (0..1000)
                    .map(|x| format!("({x})"))
                    .collect::<Vec<_>>()
                    .join(",");
                h.run_ok(&[&format!("INSERT INTO t_huge VALUES {values}")]);
            }
        }
    }

    fn backend_id(&self) -> &'static str {
        match self.kind {
            Kind::Postgres => "SELECT pg_backend_pid()",
            Kind::MySql => "SELECT CONNECTION_ID()",
        }
    }

    fn kill(&self, id: &str) -> String {
        match self.kind {
            Kind::Postgres => format!("SELECT pg_terminate_backend({id})"),
            Kind::MySql => format!("KILL {id}"),
        }
    }
}

struct Harness {
    manager: Manager,
    events: Receiver<ExecEvent>,
    budget: Arc<Budget>,
    connection: ConnectionId,
    console: ConsoleId,
}

impl Harness {
    fn open(server: &Server, settings: Settings) -> Self {
        let budget = Arc::new(Budget::new(settings.budget_bytes));
        let (mut manager, events) = Manager::new(budget.clone()).unwrap();
        let connection = manager.add_connection(connector(server), settings);
        let console = manager.open_console(connection).unwrap();
        Self {
            manager,
            events,
            budget,
            connection,
            console,
        }
    }

    fn next(&mut self) -> ExecEvent {
        self.wait_event(Some)
    }

    /// Reads events until `wanted` returns a value.
    fn wait_event<R>(&mut self, wanted: impl FnMut(ExecEvent) -> Option<R>) -> R {
        let deadline = Instant::now() + Duration::from_secs(60);
        wait_event(&mut self.events, deadline, wanted)
    }

    fn collect(&mut self, execution: u64) -> Run {
        Run::collect(execution, || self.next())
    }

    fn start(&mut self, statements: &[&str], manual: bool) -> u64 {
        let statements = statements.iter().map(|sql| (*sql).to_owned()).collect();
        self.manager.run(
            self.console,
            statements,
            RunOptions {
                manual,
                ..RunOptions::default()
            },
        )
    }

    /// Waits for the first statement. The connection can take any time before it.
    fn wait_started(&mut self) {
        while !matches!(self.next(), ExecEvent::StatementStarted { .. }) {}
    }

    fn run(&mut self, statements: &[&str]) -> Run {
        let execution = self.start(statements, false);
        self.collect(execution)
    }

    fn run_ok(&mut self, statements: &[&str]) -> Run {
        let run = self.run(statements);
        assert_eq!(
            run.end,
            Some(ExecutionEnd::Completed),
            "{statements:?}: {run:?}"
        );
        run
    }

    fn count(&mut self, table: &str) -> String {
        self.run_ok(&[&format!("SELECT count(*) FROM {table}")])
            .text(0, 0)
    }

    fn control(&mut self, command: TransactionCommand) -> TransactionState {
        self.manager.transaction(self.console, command);
        self.wait_event(|event| match event {
            ExecEvent::TransactionChanged { state, .. } => Some(state),
            ExecEvent::TransactionFailed { message, .. } => panic!("{message}"),
            _ => None,
        })
    }
}

fn success(count: usize) -> Vec<StatementStatus> {
    vec![StatementStatus::Success; count]
}

fn session_list(h: &mut Harness, dialect: Dialect) -> Run {
    let nothing = RelationRef::default();
    let sql = structure_sql(dialect, Scope::Sessions, &nothing, Section::Columns).unwrap();
    h.run_ok(&[&sql])
}

fn session_ids(run: &Run) -> Vec<String> {
    run.rows
        .iter()
        .map(|row| row.get(0).unwrap().full_text())
        .collect()
}

/// Waits until the list shows the long statement of a session.
fn wait_for_session(server: &Server, reader: &mut Harness, id: &str) -> Run {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let run = session_list(reader, server.dialect());
        let row = session_ids(&run).iter().position(|item| item == id);
        let shows_query = row.is_some_and(|row| {
            let last = run.rows[row].columns() - 1;
            let query = run.rows[row].get(last).unwrap().full_text();
            query.to_lowercase().contains("sleep")
        });
        if shows_query {
            return run;
        }
        assert!(Instant::now() < deadline, "{run:?}");
        // This list takes a global lock on MySQL, so a slow pace leaves the other tests free.
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Waits until the list does not show a session. A signal ends a session after its
/// statement returns.
fn wait_for_end(server: &Server, reader: &mut Harness, id: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let run = session_list(reader, server.dialect());
        if !session_ids(&run).iter().any(|item| item == id) {
            return;
        }
        assert!(Instant::now() < deadline, "{:?} {run:?}", server.kind);
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn lock_list(h: &mut Harness, dialect: Dialect) -> Run {
    let nothing = RelationRef::default();
    let sql = structure_sql(dialect, Scope::Locks, &nothing, Section::Columns).unwrap();
    h.run_ok(&[&sql])
}

/// Waits until the list shows that `blocked` waits for `blocking`.
fn wait_for_lock(server: &Server, reader: &mut Harness, blocking: &str, blocked: &str) -> Run {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let run = lock_list(reader, server.dialect());
        let found = run.rows.iter().any(|row| {
            row.get(0).unwrap().full_text() == blocking
                && row.get(2).unwrap().full_text() == blocked
        });
        if found {
            return run;
        }
        assert!(Instant::now() < deadline, "{:?} {run:?}", server.kind);
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn sessions(limit: usize) -> Settings {
    Settings {
        max_connections: limit,
        ..Settings::default()
    }
}

struct Screen {
    app: App,
}

impl Screen {
    fn open(server: &Server) -> Self {
        let options = Options {
            keyboard: KeyboardMode::Conventional,
            connector: Some(connector(server)),
            label: Some("test server".to_owned()),
            ..Options::default()
        };
        let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
        Self {
            app: App::new(options, clipboard, Theme::plain()),
        }
    }

    /// Opens the server as a connection with a definition, as the form saves it.
    fn with_definition(server: &Server) -> Self {
        let target = parse_uri(&server.uri).unwrap();
        let definition = Definition::new("real", Source::Network(target));
        let options = Options {
            connections: vec![definition],
            ..Options::default()
        };
        let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
        Self {
            app: App::new(options, clipboard, Theme::plain()),
        }
    }

    fn press(&mut self, event: KeyEvent) {
        self.app.on_event(Event::Key(event));
    }

    fn code(&mut self, code: KeyCode) {
        self.press(key(code));
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.code(KeyCode::Char(c));
        }
    }

    fn focus_form(&mut self, field: Field) {
        crate::common::focus_form_field(&mut self.app, field);
    }

    fn choose_schema(&mut self, name: Option<&str>) {
        self.prefix('d');
        self.wait_for("default of the connection");
        self.wait_until(|s| {
            let catalog = s.app.connections()[0].catalog.as_ref();
            catalog.is_some() && !s.screen().contains("Reading the catalog")
        });
        let catalog = self.app.connections()[0].catalog.as_ref().unwrap();
        let index = catalog
            .schemas
            .iter()
            .position(|schema| Some(schema.name.as_str()) == name);
        for _ in 0..catalog.schemas.len() + 1 {
            self.code(KeyCode::Up);
        }
        for _ in 0..index.map_or(0, |index| index + 1) {
            self.code(KeyCode::Down);
        }
        self.code(KeyCode::Enter);
    }

    fn wait_until(&mut self, condition: impl Fn(&mut Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            self.app.drain_events();
            if condition(self) {
                return;
            }
            let screen = self.screen();
            assert!(
                Instant::now() < deadline,
                "the condition did not happen:\n{screen}"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn text(&self) -> String {
        self.app.console().editor.text()
    }

    fn replace_text(&mut self, sql: &str) {
        self.press(ctrl('a'));
        self.press(key(KeyCode::Delete));
        self.app.on_event(Event::Paste(sql.to_owned()));
        assert_eq!(self.text(), sql);
    }

    fn screen(&mut self) -> String {
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        terminal.draw(|frame| self.app.draw(frame)).unwrap();
        let buffer = terminal.backend().buffer();
        (0..buffer.area.height)
            .map(|y| {
                let row: String = (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect();
                row.trim_end().to_owned() + "\n"
            })
            .collect()
    }

    fn wait_for(&mut self, text: &str) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            self.app.drain_events();
            let screen = self.screen();
            if screen.contains(text) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "{text:?} is not on the screen:\n{screen}"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn run_script(&mut self, sql: &str) {
        self.app.console_mut().focus = sqln::console::Focus::Editor;
        self.replace_text(sql);
        self.press(KeyEvent::new(KeyCode::F(5), KeyModifiers::SHIFT));
        std::thread::sleep(Duration::from_millis(1));
        let deadline = Instant::now() + Duration::from_secs(20);
        while self.app.console_mut().is_busy() {
            self.app.drain_events();
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        self.app.drain_events();
    }

    fn prefix(&mut self, c: char) {
        self.press(ctrl('w'));
        self.press(key(KeyCode::Char(c)));
    }
}

impl Screen {
    /// Opens a table of the first connection and waits for its first page.
    fn open_table(&mut self, name: &str) {
        crate::common::open_table(&mut self.app, 0, name);
        self.wait_table();
    }

    fn wait_table(&mut self) {
        self.wait_until(|s| s.app.table().is_some_and(|tab| !tab.is_busy()));
    }

    /// Replaces the text of the WHERE field.
    fn set_filter(&mut self, text: &str) {
        self.prefix('k');
        let old = self.app.table().unwrap().filter.text().chars().count();
        self.code(KeyCode::End);
        for _ in 0..old {
            self.code(KeyCode::Backspace);
        }
        self.type_text(text);
    }

    fn table_ids(&self) -> Vec<String> {
        let table = &self.app.table().unwrap().result.table;
        table
            .rows
            .iter()
            .map(|row| row.get(0).unwrap().display())
            .collect()
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
}

/// Returns a sink for a test that reads only the result of `run`.
fn sink() -> ResultSink {
    sink_with_cap(1000)
}

async fn one_value(session: &mut Box<dyn Session>, sql: &str) -> Result<(), String> {
    session
        .run(sql, sink())
        .await
        .map(|_| ())
        .map_err(|error| error.message)
}

fn sink_with_cap(cap: usize) -> ResultSink {
    let (events, inbox) = tokio::sync::mpsc::channel::<ExecEvent>(1024);
    std::mem::forget(inbox);
    let key = StatementKey {
        console: 1,
        execution: 1,
        index: 0,
    };
    ResultSink::new(key, events, Arc::new(Budget::new(1 << 30)), cap)
}
