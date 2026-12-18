// Tests of Kafka and Schema Registry. The tests of `text`, `form`, `fields`, `guide`, and
// `topics` need no server. The other tests need `scripts/test-env.sh`, and they print
// "skipped" without its variables.
//
// Each server test uses its own topics and groups, so the tests can run at the same time.

mod fields;
mod form;
mod guide;
mod progress;
mod reads;
mod select;
mod server;
mod text;
mod topics;

use crate::common::Drive as _;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crossterm::event::Event;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use rdkafka::admin::{AdminClient, AdminOptions, NewTopic, TopicReplication};
use rdkafka::client::DefaultClientContext;
use rdkafka::config::ClientConfig;
use rdkafka::consumer::{BaseConsumer, CommitMode, Consumer};
use rdkafka::message::{Header, OwnedHeaders};
use rdkafka::producer::{FutureProducer, FutureRecord};
use rdkafka::{Offset, TopicPartitionList};
use sqln::app::{App, Options};
use sqln::catalog::{Catalog, Columns, Relation, RelationKind, Schema};
use sqln::clipboard::MemoryClipboard;
use sqln::complete::suggest;
use sqln::connection::{Definition, Source};
use sqln::connector::kafka::{GROUPS, KafkaConnector, MESSAGE_COLUMNS, TOPICS};
use sqln::connector::target::SourceKind;
use sqln::connector::target::{Engine, Sasl, Secret, parse_uri};
use sqln::connector::{Connector, network_connector};
use sqln::editor::KeyboardMode;
use sqln::exec::{
    ConsoleId, ExecEvent, ExecutionEnd, Manager, RunOptions, Settings, SinkEvent, StatementStatus,
};
use sqln::form::{ConnectionForm, Field};
use sqln::grid::{Budget, Row, Value};
use sqln::sql::{Dialect, changes_state, is_continuous, split};
use sqln::store::config::{to_definition, to_entry};
use sqln::ui::theme::Theme;
use sqln_testkit::wait_event;
use sqln_testkit::{Run, texts};
use tokio::sync::mpsc::Receiver;

// The helpers below need a server.

fn kafka_uri() -> Option<String> {
    match std::env::var("SQLN_TEST_KAFKA") {
        Ok(uri) => Some(uri),
        Err(_) => {
            println!("skipped: SQLN_TEST_KAFKA is not set");
            None
        }
    }
}

fn registry_url() -> Option<String> {
    match std::env::var("SQLN_TEST_SCHEMA_REGISTRY") {
        Ok(url) => Some(url),
        Err(_) => {
            println!("skipped: SQLN_TEST_SCHEMA_REGISTRY is not set");
            None
        }
    }
}

fn bootstrap(uri: &str) -> String {
    uri.trim_start_matches("kafka://").to_owned()
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap()
}

fn unique(name: &str) -> String {
    format!("sqln-{name}-{}", &uuid::Uuid::new_v4().to_string()[..8])
}

fn create_topic(uri: &str, name: &str, partitions: i32) {
    let admin: AdminClient<DefaultClientContext> = ClientConfig::new()
        .set("bootstrap.servers", bootstrap(uri))
        .create()
        .unwrap();
    runtime().block_on(async {
        let topic = NewTopic::new(name, partitions, TopicReplication::Fixed(1));
        let results = admin
            .create_topics(&[topic], &AdminOptions::new())
            .await
            .unwrap();
        for result in results {
            result.unwrap();
        }
    });
}

/// One message to produce.
struct Out<'a> {
    partition: i32,
    key: Option<&'a [u8]>,
    value: Option<&'a [u8]>,
    time: Option<i64>,
    header: Option<(&'a str, &'a str)>,
}

impl<'a> Out<'a> {
    fn new(partition: i32, key: &'a str, value: &'a [u8]) -> Self {
        Self {
            partition,
            key: Some(key.as_bytes()),
            value: Some(value),
            time: None,
            header: None,
        }
    }
}

fn produce(uri: &str, topic: &str, messages: &[Out<'_>]) {
    let producer: FutureProducer = ClientConfig::new()
        .set("bootstrap.servers", bootstrap(uri))
        .set("message.timeout.ms", "30000")
        .create()
        .unwrap();
    runtime().block_on(async {
        let sends = messages.iter().map(|message| {
            let mut record = FutureRecord::<[u8], [u8]>::to(topic).partition(message.partition);
            if let Some(key) = message.key {
                record = record.key(key);
            }
            if let Some(value) = message.value {
                record = record.payload(value);
            }
            if let Some(time) = message.time {
                record = record.timestamp(time);
            }
            if let Some((name, value)) = message.header {
                record = record.headers(OwnedHeaders::new().insert(Header {
                    key: name,
                    value: Some(value),
                }));
            }
            producer.send(record, Duration::from_secs(30))
        });
        for result in futures_util::future::join_all(sends).await {
            result.map_err(|(error, _)| error).unwrap();
        }
    });
}

/// Lists the groups of the cluster. A group list creates no group.
/// Held by the tests that create a consumer group or compare the list of groups, so a
/// new group of one test does not change the list of another.
static GROUP_LIST: Mutex<()> = Mutex::new(());

fn group_names(uri: &str) -> Vec<String> {
    let consumer: BaseConsumer = ClientConfig::new()
        .set("bootstrap.servers", bootstrap(uri))
        .set("group.id", "sqln-test-admin")
        .create()
        .unwrap();
    let list = consumer
        .fetch_group_list(None, Duration::from_secs(10))
        .unwrap();
    let mut names: Vec<String> = list.groups().iter().map(|g| g.name().to_owned()).collect();
    names.sort();
    names
}

struct Harness {
    manager: Manager,
    events: Receiver<ExecEvent>,
    console: ConsoleId,
}

impl Harness {
    fn open(uri: &str) -> Self {
        Self::with(network_connector(parse_uri(uri).unwrap()))
    }

    fn with(connector: Arc<dyn Connector>) -> Self {
        Self::with_settings(connector, Settings::default())
    }

    fn with_settings(connector: Arc<dyn Connector>, settings: Settings) -> Self {
        let budget = Arc::new(Budget::new(settings.budget_bytes));
        let (mut manager, events) = Manager::new(budget).unwrap();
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
        let deadline = Instant::now() + Duration::from_secs(60);
        wait_event(&mut self.events, deadline, wanted)
    }

    fn collect(&mut self, execution: u64) -> Run {
        Run::collect(execution, || self.next())
    }

    fn run(&mut self, statement: &str) -> Run {
        let execution = self.manager.run(
            self.console,
            vec![statement.to_owned()],
            RunOptions::default(),
        );
        self.collect(execution)
    }

    fn run_ok(&mut self, statement: &str) -> Run {
        let run = self.run(statement);
        assert_eq!(
            run.end,
            Some(ExecutionEnd::Completed),
            "{statement}: {run:?}"
        );
        run
    }

    fn start_live(&mut self, statement: &str) -> u64 {
        let options = RunOptions {
            live: true,
            ..RunOptions::default()
        };
        self.manager
            .run(self.console, vec![statement.to_owned()], options)
    }

    fn wait_columns(&mut self) -> Vec<String> {
        self.wait_event(|event| match event {
            ExecEvent::Sink(SinkEvent::Columns { columns, .. }) => Some(columns),
            ExecEvent::ExecutionFinished { end, message, .. } => {
                panic!("the run ended: {end:?} {message:?}")
            }
            _ => None,
        })
    }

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
}

struct Screen {
    app: App,
}

impl Screen {
    fn open(uri: &str) -> Self {
        let target = parse_uri(uri).unwrap();
        let definition = Definition::new("events", Source::Network(target));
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

    fn wait_for(&mut self, wanted: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            self.app.drain_events();
            let screen = self.screen_at(80, 24);
            if screen.contains(wanted) {
                return screen;
            }
            assert!(Instant::now() < deadline, "{wanted} is not here:\n{screen}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

impl crate::common::Drive for Screen {
    fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }
}

fn kafka_form() -> ConnectionForm {
    let mut form = ConnectionForm::new();
    form.kind = SourceKind::Kafka;
    form.focus_on(Field::Name);
    form.on_paste("events");
    form.focus_on(Field::Host);
    form.on_paste("127.0.0.1");
    form
}

fn catalog() -> Catalog {
    let relation = |name: &str| Relation {
        name: name.to_owned(),
        kind: RelationKind::Table,
        columns: Columns::NotLoaded,
        foreign_keys: Vec::new(),
        referencing: Vec::new(),
        notes: Vec::new(),
        comment: None,
    };
    Catalog {
        schemas: vec![
            Schema {
                name: TOPICS.to_owned(),
                relations: vec![relation("orders"), relation("order events")],
                ..Schema::default()
            },
            Schema {
                name: GROUPS.to_owned(),
                relations: vec![relation("billing")],
                ..Schema::default()
            },
        ],
        current_schema: Some(TOPICS.to_owned()),
    }
}

fn labels(text: &str) -> Vec<(String, String)> {
    let catalog = catalog();
    suggest(text, text.len(), Dialect::Kafka, Some(&catalog))
        .items
        .into_iter()
        .map(|item| (item.label, item.insert))
        .collect()
}
