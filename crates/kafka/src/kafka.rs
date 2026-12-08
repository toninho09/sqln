//! Kafka connector, with the Schema Registry. Each statement is one command of SQLN, and
//! each command only reads. A read assigns the partitions by hand: SQLN never joins a
//! consumer group and never commits an offset, so the cluster never creates a group.

pub mod client;
pub mod decode;
pub mod fields;
pub mod registry;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use rdkafka::consumer::Consumer as _;
use rdkafka::message::Message as _;
use rdkafka::{Offset, TopicPartitionList};
use serde_json::Value as Json;

use self::client::{CALL_LIMIT, Consumer};
use self::decode::{Decoded, Lookups, decode};
use self::registry::{RegistryClient, VaultRead};
use super::target::{NetworkTarget, topic_visible};
use super::{
    Canceller, Capabilities, CatalogRead, ConnectError, Connector, ErrorKind, ExecError, Namespace,
    ResetOutcome, Session, SessionContext, StatementEnd, TransactionCommand, TransactionState,
    check_stop,
};
use crate::catalog::{Catalog, ColumnNote, Columns, Relation, RelationKind, Schema};
use crate::grid::{Row, RowWriter, Value};
use crate::progress::{ReadEnd, ReadProgress, percent};
use crate::sink::{Flow, ResultSink};
use crate::sql::Dialect;
use crate::text;
use sqln_kafka_lang::command::{Command, Read, Start, time_text};
use sqln_kafka_lang::filter::{Filter, Message, Meta, Needs};
use sqln_kafka_lang::{GROUPS, MESSAGE_COLUMNS, TOPICS, command, filter};
use sqln_session::trace::{self, TraceContext};

pub use sqln_kafka_lang::registry_account;

mod cells;
mod metadata;
mod scan;

use cells::*;
use metadata::*;
use scan::*;

mod explorer;
mod read;

/// The first window of offsets of a topic tab, for each partition. Each later window of
/// the same partition is two times larger, up to the largest window.
const FIRST_WINDOW: i64 = 500;
const LARGEST_WINDOW: i64 = 50_000;
/// A read without messages for this time sends its rows to the grid.
const IDLE: Duration = Duration::from_millis(200);
/// The time between two reads of the high offsets during `TAIL`, for its lag.
const LAG_EVERY: Duration = Duration::from_secs(2);

/// Reads a registry password from the system vault.
fn system_vault() -> VaultRead {
    Arc::new(|account: &str| {
        sqln_vault::SystemVault::new()
            .read_api_key(account)
            .map_err(|error| text::kafka_registry_vault_error(&error.to_string()))
    })
}

pub struct KafkaConnector {
    target: NetworkTarget,
    registry: Option<Arc<RegistryClient>>,
    /// The reason that the registry client did not start.
    registry_error: Option<String>,
}

impl KafkaConnector {
    pub fn new(target: NetworkTarget) -> Self {
        Self::with_vault(target, system_vault())
    }

    /// Uses another vault for the password of the registry, for the tests.
    pub fn with_vault(target: NetworkTarget, vault: VaultRead) -> Self {
        let (registry, registry_error) = match &target.kafka.registry {
            None => (None, None),
            Some(registry) => match RegistryClient::new(registry, vault) {
                Ok(client) => (Some(Arc::new(client)), None),
                Err(message) => (None, Some(message)),
            },
        };
        Self {
            target,
            registry,
            registry_error,
        }
    }
}

#[async_trait]
impl Connector for KafkaConnector {
    fn dialect(&self) -> Dialect {
        Dialect::Kafka
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            namespace: Namespace::None,
            transactions: false,
            table_filters: false,
            data_edit: false,
            parameters: false,
            single_session: false,
        }
    }

    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError> {
        let config = client::config(&self.target, self.target.kafka.read_group())?;
        let consumer = Arc::new(client::consumer(&config)?);
        // One metadata call checks the address, TLS, and the password.
        let check = consumer.clone();
        tokio::task::spawn_blocking(move || {
            check
                .fetch_metadata(None, CALL_LIMIT)
                .map(drop)
                .map_err(|error| client::call_error(&check, &error))
        })
        .await
        .map_err(|_| ConnectError::new(text::KAFKA_CALL_FAILED))?
        .map_err(|(refused, message, fix)| {
            if refused {
                ConnectError::refused_password(message)
            } else {
                ConnectError::new(message)
                    .kind(ErrorKind::Connection)
                    .fix(fix)
            }
        })?;
        Ok(Box::new(KafkaSession {
            trace: None,
            target: self.target.clone(),
            consumer,
            registry: self.registry.clone(),
            registry_error: self.registry_error.clone(),
        }))
    }
}

/// A read watches the stop token of its sink, so the request has nothing to do.
struct KafkaCanceller;

#[async_trait]
impl Canceller for KafkaCanceller {
    async fn cancel(&self) -> Result<(), String> {
        Ok(())
    }
}

struct KafkaSession {
    trace: Option<TraceContext>,
    target: NetworkTarget,
    consumer: Arc<Consumer>,
    registry: Option<Arc<RegistryClient>>,
    registry_error: Option<String>,
}

impl KafkaSession {
    async fn metadata(&self, topic: Option<String>) -> Result<Vec<TopicInfo>, ExecError> {
        client::blocking(&self.consumer, move |consumer| {
            consumer
                .fetch_metadata(topic.as_deref(), CALL_LIMIT)
                .map(|metadata| topics_of(&metadata))
        })
        .await
    }

    async fn run_command(&self, line: &str, sink: &mut ResultSink) -> Result<bool, ExecError> {
        let command = command::parse(line)?;
        check_stop(sink)?;
        match command {
            Command::Topics => self.topics(sink).await,
            Command::Partitions(topic) => self.partitions(&topic, sink).await,
            Command::Groups => self.groups(sink).await,
            Command::Group(id) => self.group(&id, sink).await,
            Command::Consume(read) => self.read(read, false, sink).await,
            Command::Tail(read) => self.read(read, true, sink).await,
            Command::TopicPage {
                topic,
                count,
                filter,
            } => self.topic_page(&topic, count, filter, sink).await,
        }
    }
}

#[async_trait]
impl Session for KafkaSession {
    fn set_trace_context(&mut self, trace: Option<TraceContext>) {
        self.trace = trace;
    }

    fn canceller(&self) -> Arc<dyn Canceller> {
        Arc::new(KafkaCanceller)
    }

    /// Each command only reads, and Kafka has no schemas to choose.
    async fn apply_context(&mut self, _context: &SessionContext) -> Result<(), ExecError> {
        Ok(())
    }

    async fn run(&mut self, sql: &str, mut sink: ResultSink) -> Result<StatementEnd, ExecError> {
        let read = trace::observe(self.trace.clone(), sql, self.run_command(sql, &mut sink)).await;
        let (rows, limit) = sink.finish().await;
        read.map(|has_columns| StatementEnd {
            rows,
            has_columns,
            changed: None,
            limit,
        })
    }

    async fn transaction_state(&mut self) -> TransactionState {
        TransactionState::None
    }

    async fn control(&mut self, _command: TransactionCommand) -> Result<(), ExecError> {
        Err(ExecError::with_kind(
            ErrorKind::Unsupported,
            text::KAFKA_NO_TRANSACTIONS,
        ))
    }

    /// A read owns its consumer, so the session keeps no state between statements.
    async fn reset(&mut self) -> ResetOutcome {
        ResetOutcome::Clean
    }
}

#[async_trait]
impl CatalogRead for KafkaSession {
    async fn read_catalog(&mut self) -> Result<Catalog, ExecError> {
        let relation = |name: String| Relation {
            name,
            kind: RelationKind::Table,
            columns: Columns::NotLoaded,
            foreign_keys: Vec::new(),
            referencing: Vec::new(),
            notes: Vec::new(),
        };
        let mut topics: Vec<String> = self
            .metadata(None)
            .await?
            .into_iter()
            .map(|topic| topic.name)
            .filter(|name| !is_internal(name))
            // The topic filter of the connection changes only the catalog: TOPICS and
            // the reads still reach the other topics.
            .filter(|name| topic_visible(&self.target.kafka.topics, name))
            .collect();
        topics.sort();
        let mut groups: Vec<String> = self
            .group_list(None)
            .await?
            .into_iter()
            .map(|group| group.name)
            .collect();
        groups.sort();
        Ok(Catalog {
            schemas: vec![
                Schema {
                    name: TOPICS.to_owned(),
                    relations: topics.into_iter().map(relation).collect(),
                    ..Schema::default()
                },
                Schema {
                    name: GROUPS.to_owned(),
                    relations: groups.into_iter().map(relation).collect(),
                    ..Schema::default()
                },
            ],
            current_schema: Some(TOPICS.to_owned()),
        })
    }

    async fn read_schema_names(&mut self) -> Result<Vec<String>, ExecError> {
        Ok(vec![TOPICS.to_owned(), GROUPS.to_owned()])
    }

    async fn read_columns(
        &mut self,
        schema: &str,
        relation: &str,
    ) -> Result<Vec<String>, ExecError> {
        Ok(self.read_noted_columns(schema, relation).await?.0)
    }

    /// The columns of a topic are the field paths of the latest schemas of its value and
    /// its key, such as `value.customer.id`. Each note holds the type words and the enum
    /// values of its path. A group and a topic without a schema have no columns.
    async fn read_noted_columns(
        &mut self,
        schema: &str,
        relation: &str,
    ) -> Result<(Vec<String>, Vec<ColumnNote>), ExecError> {
        if schema != TOPICS {
            return Ok((Vec::new(), Vec::new()));
        }
        if let Some(message) = &self.registry_error {
            return Err(ExecError::new(text::kafka_registry_unavailable(message)));
        }
        let Some(registry) = &self.registry else {
            return Ok((Vec::new(), Vec::new()));
        };
        let (mut paths, mut notes) = (Vec::new(), Vec::new());
        for root in ["value", "key"] {
            let subject = format!("{relation}-{root}");
            let latest = registry.latest(&subject).await.map_err(ExecError::new)?;
            if let Some(parsed) = latest {
                let (found, found_notes) = fields::paths(root, &parsed);
                paths.extend(found);
                notes.extend(found_notes);
            }
        }
        Ok((paths, notes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::RelationRef;
    use sqln_kafka_lang::page_text;

    /// A session without a broker.
    fn session() -> KafkaSession {
        let target = crate::connector::target::parse_uri("kafka://127.0.0.1:1").unwrap();
        let config = client::config(&target, target.kafka.read_group()).unwrap();
        KafkaSession {
            trace: None,
            target,
            consumer: Arc::new(client::consumer(&config).unwrap()),
            registry: None,
            registry_error: None,
        }
    }

    #[tokio::test]
    async fn a_stop_before_the_start_refuses_the_command() {
        let mut session = session();
        sqln_testkit::stop::refuse_stopped(&mut session, "TOPICS", &[]).await;
    }

    #[tokio::test]
    async fn a_failed_user_command_emits_its_command_and_error_without_a_broker() {
        use crate::sink::{SinkEvent, StatementKey};
        use sqln_session::trace::{LogEvent, TraceEvent};

        let mut session = session();
        let key = StatementKey {
            console: 1,
            execution: 2,
            index: 0,
        };
        let (events, mut traces) = tokio::sync::mpsc::channel::<TraceEvent>(8);
        let mut trace = TraceContext::new(1, 1, "Kafka".into(), false, events);
        trace.key = Some(key);
        trace.user = true;
        trace.dialect = Dialect::Kafka;
        session.set_trace_context(Some(trace));
        let (events, _rows) = tokio::sync::mpsc::channel::<SinkEvent>(8);
        let sink = ResultSink::new(key, events, Arc::new(crate::grid::Budget::new(4096)), 10);
        let command = "INVALID command";
        let error = session.run(command, sink).await.unwrap_err();
        let TraceEvent {
            event:
                LogEvent::Started {
                    id,
                    key: recorded_key,
                    user,
                    dialect,
                    text,
                    header_len,
                    ..
                },
            ..
        } = traces.try_recv().unwrap()
        else {
            panic!("the command starts a trace");
        };
        assert_eq!(recorded_key, Some(key));
        assert!(user);
        assert_eq!(dialect, Dialect::Kafka);
        assert_eq!(&text[header_len..], command);
        let TraceEvent {
            event:
                LogEvent::Finished {
                    id: finished,
                    level,
                    text,
                    ..
                },
            ..
        } = traces.try_recv().unwrap()
        else {
            panic!("the failed command ends its trace");
        };
        assert_eq!(finished, id);
        assert_eq!(level, sqln_core::message::MessageLevel::Error);
        assert!(text.contains(&error.to_string()), "{text}");
        assert!(traces.try_recv().is_err());
    }

    #[test]
    fn an_assignment_lists_each_partition_of_each_topic() {
        let mut bytes = vec![0, 0, 0, 0, 0, 2];
        for (name, partitions) in [("a", vec![0_i32, 2]), ("bc", vec![1])] {
            bytes.extend_from_slice(&(name.len() as i16).to_be_bytes());
            bytes.extend_from_slice(name.as_bytes());
            bytes.extend_from_slice(&(partitions.len() as i32).to_be_bytes());
            for partition in partitions {
                bytes.extend_from_slice(&partition.to_be_bytes());
            }
        }
        assert_eq!(
            assignment(&bytes),
            vec![("a".into(), 0), ("a".into(), 2), ("bc".into(), 1)]
        );
        assert!(
            assignment(&[0, 0, 0]).is_empty(),
            "a short answer gives nothing"
        );
    }

    #[test]
    fn headers_become_json_and_keep_repeats_and_bytes() {
        let headers = vec![
            ("trace".to_owned(), Some(b"t1".to_vec())),
            ("tag".to_owned(), Some(b"a".to_vec())),
            ("tag".to_owned(), Some(vec![0xff])),
            ("empty".to_owned(), None),
        ];
        assert_eq!(
            headers_json(&headers).unwrap(),
            serde_json::json!({"trace": "t1", "tag": ["a", "0xff"], "empty": null})
        );
        assert_eq!(headers_json(&[]), None);
    }

    #[test]
    fn a_tab_text_reads_a_group_or_the_last_messages_of_a_topic() {
        let topic = RelationRef {
            schema: TOPICS.into(),
            relation: "orders v1".into(),
        };
        assert_eq!(page_text(&topic, "", 500), "SQLN.TOPIC \"orders v1\" 500");
        assert_eq!(
            page_text(&topic, " key = 'a' ", 10),
            "SQLN.TOPIC \"orders v1\" 10 WHERE key = 'a'"
        );
        let group = RelationRef {
            schema: GROUPS.into(),
            relation: "billing".into(),
        };
        assert_eq!(page_text(&group, "ignored", 500), "GROUP billing");
        assert!(matches!(
            command::parse(&page_text(&topic, "value.a > 1", 7)).unwrap(),
            Command::TopicPage {
                count: 7,
                filter: Some(_),
                ..
            }
        ));
    }
}
