// Tests of Redis and Valkey. The tests of `text` need no server. The other
// tests need `scripts/test-env.sh`, and they print "skipped" without its variables.
//
// Each test uses its own keys, so the tests can run at the same time.

mod catalog;
mod interface;
mod live;
mod replies;
mod session;
mod text;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::common::Drive as _;
use crate::common::ctrl;
use crate::common::wait_event;
use crate::common::{Run, texts};
use crossterm::event::{Event, KeyCode};
use redis::Value as Reply;
use sqln::app::{App, Options};
use sqln::catalog::RelationRef;
use sqln::clipboard::MemoryClipboard;
use sqln::complete::suggest;
use sqln::connection::{Definition, Source};
use sqln::connector::redis::{MAX_KEYS, keyspace_databases, reply_grid, split_words, value_page};
use sqln::connector::target::SourceKind;
use sqln::connector::target::{Address, Engine, Tls, parse_uri};
use sqln::connector::{ConnectError, Namespace, Session, network_connector};
use sqln::editor::KeyboardMode;
use sqln::exec::{
    ConsoleId, ExecEvent, ExecutionEnd, Manager, RunOptions, Settings, SinkEvent, StatementStatus,
};
use sqln::form::{ConnectionForm, Field};
use sqln::grid::{Budget, Value};
use sqln::sql::{Dialect, split};
use sqln::store::config::{to_definition, to_entry};
use sqln::table::TableFocus;
use sqln::ui::theme::Theme;
use tokio::sync::mpsc::Receiver;

// The helpers below need a server.

fn uris() -> Vec<String> {
    let mut found = Vec::new();
    for name in ["SQLN_TEST_REDIS", "SQLN_TEST_VALKEY"] {
        match std::env::var(name) {
            Ok(uri) => found.push(uri),
            Err(_) => println!("skipped: {name} is not set"),
        }
    }
    found
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

fn try_connect(uri: &str) -> Result<Box<dyn Session>, ConnectError> {
    let connector = network_connector(parse_uri(uri).unwrap());
    runtime().block_on(connector.connect())
}

struct Harness {
    manager: Manager,
    events: Receiver<ExecEvent>,
    console: ConsoleId,
}

impl Harness {
    fn open(uri: &str, settings: Settings) -> Self {
        let budget = Arc::new(Budget::new(settings.budget_bytes));
        let (mut manager, events) = Manager::new(budget).unwrap();
        let connector = network_connector(parse_uri(uri).unwrap());
        let connection = manager.add_connection(connector, settings);
        let console = manager.open_console(connection).unwrap();
        Self {
            manager,
            events,
            console,
        }
    }

    fn next(&mut self) -> ExecEvent {
        self.wait_event(Some)
    }

    /// Reads events until `wanted` returns a value.
    fn wait_event<R>(&mut self, wanted: impl FnMut(ExecEvent) -> Option<R>) -> R {
        let deadline = Instant::now() + Duration::from_secs(30);
        wait_event(&mut self.events, deadline, wanted)
    }

    fn start(&mut self, statements: &[&str]) -> u64 {
        let statements = statements.iter().map(|text| (*text).to_owned()).collect();
        self.manager
            .run(self.console, statements, RunOptions::default())
    }

    fn collect(&mut self, execution: u64) -> Run {
        Run::collect(execution, || self.next())
    }

    fn run(&mut self, statements: &[&str]) -> Run {
        let execution = self.start(statements);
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

    /// Starts a run as a console does, so a continuous command is accepted.
    fn start_live(&mut self, statements: &[&str]) -> u64 {
        let statements = statements.iter().map(|text| (*text).to_owned()).collect();
        let options = RunOptions {
            live: true,
            ..RunOptions::default()
        };
        self.manager.run(self.console, statements, options)
    }

    /// Waits for the columns of a live result. They arrive after the server accepted the
    /// command.
    fn wait_columns(&mut self) -> (Vec<String>, Option<usize>) {
        self.wait_event(|event| match event {
            ExecEvent::Sink(SinkEvent::Columns { columns, live, .. }) => Some((columns, live)),
            ExecEvent::ExecutionFinished { end, message, .. } => {
                panic!("the run ended: {end:?} {message:?}")
            }
            _ => None,
        })
    }

    /// Waits for rows until one of them matches.
    fn wait_row(&mut self, found: impl Fn(&[String]) -> bool) -> Vec<String> {
        self.wait_event(|event| match event {
            ExecEvent::Sink(SinkEvent::Rows { rows, .. }) => {
                rows.iter().map(texts).find(|row| found(row))
            }
            ExecEvent::ExecutionFinished { end, message, .. } => {
                panic!("the run ended: {end:?} {message:?}")
            }
            _ => None,
        })
    }

    /// Stops the live run and returns its end.
    fn stop_live(&mut self, execution: u64) -> Run {
        self.manager.stop(self.console);
        self.collect(execution)
    }
}

struct Screen {
    app: App,
}

impl Screen {
    fn open(uri: &str) -> Self {
        let target = parse_uri(uri).unwrap();
        let definition = Definition::new("cache", Source::Network(target));
        let options = Options {
            keyboard: KeyboardMode::Conventional,
            connections: vec![definition],
            ..Options::default()
        };
        let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
        Self {
            app: App::new(options, clipboard, Theme::plain()),
        }
    }

    fn wait_for(&mut self, wanted: &str) {
        self.wait_for_at(100, 30, wanted);
    }

    fn wait_for_at(&mut self, width: u16, height: u16, wanted: &str) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            self.app.drain_events();
            let screen = self.screen_at(width, height);
            if screen.contains(wanted) {
                return;
            }
            assert!(Instant::now() < deadline, "{wanted} is not here:\n{screen}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

/// Runs a command in the console of the screen, and waits for its end.
fn run_on_screen(screen: &mut Screen, command: &str) {
    let app = &mut screen.app;
    app.on_event(Event::Key(ctrl('a')));
    app.on_event(Event::Paste(command.to_owned()));
    app.on_event(Event::Key(crate::common::key(KeyCode::F(5))));
    let deadline = Instant::now() + Duration::from_secs(20);
    app.drain_events();
    while app.console().is_busy() {
        app.drain_events();
        assert!(Instant::now() < deadline, "the run did not end");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn catalog_names(app: &App) -> Vec<String> {
    let connection = &app.connections()[0];
    let catalog = connection.catalog.as_ref().expect("a catalog");
    catalog
        .schemas
        .iter()
        .map(|schema| schema.name.clone())
        .collect()
}

fn wait_for_catalog(app: &mut App) {
    use sqln::connection::CatalogState;
    let deadline = Instant::now() + Duration::from_secs(20);
    while app.connections()[0].catalog_state != CatalogState::Loaded {
        app.drain_events();
        assert!(Instant::now() < deadline, "the catalog did not arrive");
        std::thread::sleep(Duration::from_millis(1));
    }
}

impl crate::common::Drive for Screen {
    fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }
}

fn open(uri: &str) -> Harness {
    Harness::open(uri, Settings::default())
}

/// Reads a page of a key, as a key tab does.
fn page(harness: &mut Harness, key: &str, offset: usize, count: usize) -> Run {
    let relation = RelationRef {
        schema: "0".to_owned(),
        relation: key.to_owned(),
    };
    harness.run_ok(&[&value_page(&relation, offset, count)])
}
