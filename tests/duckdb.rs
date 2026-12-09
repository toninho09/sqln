// Tests of the DuckDB connector. DuckDB is embedded, so these tests always run.

mod catalog;
mod data_files;
mod results;
mod sessions;
mod settings;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use std::cell::RefCell;
use std::rc::Rc;

use crossterm::event::{Event, KeyCode};
use sqln::app::{App, Options};
use sqln::catalog::RelationRef;
use sqln::clipboard::MemoryClipboard;
use sqln::connection::{Definition, Source};
use sqln::connector::duckdb::{DuckdbConnector, DuckdbSource, DuckdbTarget, Extension};
use sqln::connector::target::Secret;
use sqln::connector::target::SourceKind;
use sqln::form::{ConnectionForm, Field};
use sqln::store::config::CredentialName;
use sqln::ui::theme::Theme;
use sqln_testkit::http::HttpServer;

use crate::common::{ctrl, key, screen};
use sqln::connector::{Connector, SessionContext, TransactionCommand, TransactionState};
use sqln::exec::{
    ConnectionId, ConsoleId, ExecEvent, ExecutionEnd, Manager, ResultSink, RunOptions, Settings,
    StatementStatus,
};
use sqln::grid::{Budget, Row, Value};
use sqln_testkit::Run;
use sqln_testkit::wait_event;
use tokio::sync::mpsc::Receiver;

/// Returns the path of a DuckDB file of one test. The file does not exist.
fn temp_duckdb(name: &str) -> PathBuf {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(env!("CARGO_CRATE_NAME"))
        .join(name);
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("test.duckdb");
    for suffix in ["", ".wal", ".tmp"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
    path
}

struct Harness {
    manager: Manager,
    events: Receiver<ExecEvent>,
    #[allow(dead_code)]
    budget: Arc<Budget>,
    connection: ConnectionId,
    console: ConsoleId,
}

impl Harness {
    fn with_target(target: DuckdbTarget, settings: Settings) -> Self {
        let budget = Arc::new(Budget::new(settings.budget_bytes));
        let connector = Arc::new(DuckdbConnector::new(target));
        let (mut manager, events) = Manager::new(budget.clone()).unwrap();
        let connection = manager.add_connection(connector, settings);
        let console = manager.open_console(connection).unwrap();
        Self {
            manager,
            events,
            budget,
            connection,
            console,
        }
    }

    fn open(name: &str, settings: Settings) -> Self {
        let mut target = DuckdbTarget::new(temp_duckdb(name));
        target.allow_create = true;
        Self::with_target(target, settings)
    }

    fn memory() -> Self {
        Self::with_target(DuckdbTarget::in_memory(), Settings::default())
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

    fn run_on(&mut self, console: ConsoleId, statements: &[&str], manual: bool) -> Run {
        let statements = statements.iter().map(|sql| (*sql).to_owned()).collect();
        let execution = self.manager.run(
            console,
            statements,
            RunOptions {
                manual,
                ..RunOptions::default()
            },
        );
        self.collect(execution)
    }

    fn run(&mut self, statements: &[&str]) -> Run {
        self.run_on(self.console, statements, false)
    }

    fn cell(&mut self, sql: &str) -> Row {
        let run = self.run(&[sql]);
        run.rows.into_iter().next().expect("one row")
    }

    fn second_console(&mut self) -> ConsoleId {
        self.manager.open_console(self.connection).unwrap()
    }

    /// Reads the catalog of the connection through the manager.
    fn catalog(&mut self) -> sqln::catalog::Catalog {
        self.manager.load_catalog(self.connection, 1, Vec::new());
        self.wait_event(|event| match event {
            ExecEvent::CatalogLoaded { catalog, .. } => {
                Some(catalog.expect("the catalog of the connection"))
            }
            _ => None,
        })
    }
}

/// A sink that keeps the row cap of the tests away.
fn sink() -> ResultSink {
    let (sink, inbox) = sqln_testkit::sink::new_sink(1000);
    std::mem::forget(inbox);
    sink
}

fn success(count: usize) -> Vec<StatementStatus> {
    vec![StatementStatus::Success; count]
}

fn number(text: &str) -> Value<'_> {
    Value::Number(text)
}

fn data_folder(name: &str) -> PathBuf {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(env!("CARGO_CRATE_NAME"))
        .join(name);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// Opens a data file as the command line does, and reads its view.
fn read_view(path: &Path, view: &str) -> Vec<(String, String)> {
    let mut h = Harness::with_target(DuckdbTarget::new(path), Settings::default());
    let run = h.run(&[&format!("SELECT a, b FROM {view} ORDER BY a")]);
    assert_eq!(run.statuses, success(1), "{view}");
    run.rows
        .iter()
        .map(|row| (row.text(0).unwrap(), row.text(1).unwrap()))
        .collect()
}
