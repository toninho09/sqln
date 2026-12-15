//! The conversion between a saved connection entry and a connection definition.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use super::*;
use crate::connector::duckdb::DuckdbTarget;
use crate::connector::sqlite::{SqliteTarget, file_source};
use crate::connector::target::{
    Address, ClientCertificate, DatabricksOptions, ElasticOptions, Engine, HttpAuth, HttpOptions,
    KafkaOptions, MongoOptions, NetworkTarget, Registry, Tls, TlsFiles, cloud_id_address,
    consumer_group,
};
use crate::store::connection::{DEFAULT_BUSY_SECONDS, Definition, Source};

pub(super) fn mongodb_pairs(entry: &ConnectionEntry) -> Vec<(String, String)> {
    entry
        .mongodb_options
        .iter()
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

pub(super) fn seconds(value: Option<u64>) -> Option<Duration> {
    value.map(Duration::from_secs)
}

/// Builds the definition of a validated entry. `base` is the folder of the scope.
pub fn to_definition(entry: &ConnectionEntry, base: PathBuf) -> Definition {
    let source = match entry.kind.engine() {
        None if entry.kind == SourceKind::Duckdb => Source::Duckdb(duckdb_target(entry)),
        None => Source::Sqlite(sqlite_target(entry)),
        Some(engine) => Source::Network(network_target(entry, engine)),
    };
    let mut definition = Definition::new(entry.name.trim(), source);
    definition.read_only = entry.read_only;
    definition.production = entry.production;
    definition.max_connections = entry.pool.max_connections;
    if let Some(connect) = seconds(entry.connect_timeout_seconds) {
        definition.connect_timeout = connect;
    }
    definition.sql_timeout = seconds(entry.sql_timeout_seconds);
    definition.idle_timeout = seconds(entry.idle_timeout_seconds);
    definition.base = Some(base);
    definition.theme = entry.theme.clone();
    definition.icon = entry.icon;
    definition.folder.clone_from(&entry.folder);
    definition.schemas.clone_from(&entry.schemas);
    definition.pre_connect.clone_from(&entry.pre_connect);
    definition
        .password_command
        .clone_from(&entry.password_command);
    definition.mask_columns.clone_from(&entry.mask_columns);
    definition.startup_sql.clone_from(&entry.startup_sql);
    definition
}

fn duckdb_target(entry: &ConnectionEntry) -> DuckdbTarget {
    let file = entry.file.clone().unwrap_or_default();
    // The validation refused a bad URL, so this path is only a guard.
    let source = crate::connector::duckdb::file_source(&file)
        .unwrap_or_else(|_| crate::connector::duckdb::DuckdbSource::File(PathBuf::from(file)));
    let mut target = DuckdbTarget {
        source,
        ..DuckdbTarget::new(PathBuf::new())
    };
    target.read_only = entry.read_only;
    if let Some(storage) = &entry.storage
        && let crate::connector::duckdb::DuckdbSource::DataUrl(url) = &target.source
        && url.scheme.is_bucket()
    {
        target.storage = Some(crate::connector::duckdb::Storage {
            access_key: storage.access_key.clone(),
            secret: None,
            region: storage.region.clone(),
            endpoint: storage.endpoint.clone(),
        });
    }
    target
}

fn sqlite_target(entry: &ConnectionEntry) -> SqliteTarget {
    let file = entry.file.clone().unwrap_or_default();
    let mut target = SqliteTarget {
        source: file_source(&file),
        ..SqliteTarget::new(PathBuf::new())
    };
    target.foreign_keys = entry.foreign_keys;
    target.busy_timeout = Duration::from_millis(
        entry
            .busy_timeout_millis
            .unwrap_or(DEFAULT_BUSY_SECONDS * 1_000),
    );
    target
}

fn network_target(entry: &ConnectionEntry, engine: Engine) -> NetworkTarget {
    NetworkTarget {
        engine,
        address: entry_address(entry, engine),
        user: entry.username.clone().unwrap_or_default(),
        password: None,
        database: entry.database.clone().filter(|name| !name.is_empty()),
        tls: entry_tls(entry),
        kafka: KafkaOptions {
            sasl: entry.sasl.unwrap_or_default(),
            registry: entry.schema_registry.as_ref().map(|registry| {
                Box::new(Registry {
                    url: registry.url.clone(),
                    user: registry.username.clone().unwrap_or_default(),
                    password: None,
                })
            }),
            group: consumer_group(entry.consumer_group.as_deref().unwrap_or_default())
                .unwrap_or_default(),
            topics: entry.topics.clone(),
            max_scan: entry.max_scan,
            batch_messages: entry.batch_messages,
            batch_bytes: entry.batch_bytes,
        },
        databricks: DatabricksOptions {
            warehouse: entry.warehouse.clone().unwrap_or_default(),
        },
        mongodb: MongoOptions {
            srv: entry.srv,
            params: mongodb_pairs(entry),
        },
        elastic: ElasticOptions {
            api_key: entry.elastic_auth == Some(ElasticAuth::ApiKey),
            cloud_id: entry.cloud_id.clone(),
        },
        http: if engine == Engine::Loki {
            HttpOptions {
                auth: entry.loki_auth.unwrap_or_default(),
                header: entry.loki_header.clone().map(String::into_boxed_str),
            }
        } else {
            HttpOptions {
                auth: entry.http_auth.unwrap_or_default(),
                header: entry.http_header.clone().map(String::into_boxed_str),
            }
        },
        local_port: None,
    }
}

/// A Cloud ID wins over `host` and `port`. A host that starts with `/` is a socket.
fn entry_address(entry: &ConnectionEntry, engine: Engine) -> Address {
    let cloud = entry
        .cloud_id
        .as_deref()
        .and_then(|cloud_id| cloud_id_address(cloud_id).ok());
    let host = entry.host.clone().unwrap_or_default();
    if let Some((host, port)) = cloud {
        Address::Tcp { host, port }
    } else if host.starts_with('/') {
        Address::Socket(PathBuf::from(host))
    } else {
        Address::Tcp {
            host,
            port: entry.port.unwrap_or(engine.default_port()),
        }
    }
}

fn entry_tls(entry: &ConnectionEntry) -> Tls {
    match &entry.tls {
        Some(tls) if tls.mode == TlsMode::Disabled => Tls::Disabled,
        Some(tls) => Tls::Verify(TlsFiles {
            ca: tls.ca_file.as_ref().map(PathBuf::from),
            client: tls.client_cert.as_ref().zip(tls.client_key.as_ref()).map(
                |(certificate, key)| ClientCertificate {
                    certificate: certificate.into(),
                    key: key.into(),
                },
            ),
        }),
        None if entry.cloud_id.is_some() => Tls::Verify(TlsFiles::default()),
        None => Tls::Auto,
    }
}

fn path_text(path: &std::path::Path) -> String {
    path.display().to_string()
}

impl ConnectionEntry {
    /// An entry of `kind` with only the common fields of `definition`. The fields of
    /// each kind stay empty.
    fn common(id: &str, kind: SourceKind, definition: &Definition) -> Self {
        Self {
            id: id.to_owned(),
            name: definition.name.clone(),
            kind,
            host: None,
            port: None,
            database: None,
            username: None,
            credential: CredentialName::None,
            file: None,
            storage: None,
            foreign_keys: None,
            busy_timeout_millis: None,
            read_only: definition.read_only,
            production: definition.production,
            tls: None,
            pool: PoolEntry {
                max_connections: definition.max_connections,
            },
            connect_timeout_seconds: None,
            sql_timeout_seconds: definition.sql_timeout.map(|time| time.as_secs()),
            idle_timeout_seconds: definition.idle_timeout.map(|time| time.as_secs()),
            theme: definition.theme.clone(),
            icon: definition.icon,
            folder: definition.folder.clone(),
            schemas: definition.schemas.clone(),
            sasl: None,
            schema_registry: None,
            consumer_group: None,
            topics: Vec::new(),
            max_scan: None,
            batch_messages: None,
            batch_bytes: None,
            warehouse: None,
            srv: false,
            mongodb_options: BTreeMap::new(),
            elastic_auth: None,
            cloud_id: None,
            http_auth: None,
            http_header: None,
            loki_auth: None,
            loki_header: None,
            pre_connect: definition.pre_connect.clone(),
            password_command: definition.password_command.clone(),
            mask_columns: definition.mask_columns.clone(),
            startup_sql: definition.startup_sql.clone(),
        }
    }
}

/// Builds the entry of a definition. The password never goes to the entry.
pub fn to_entry(id: &str, definition: &Definition) -> ConnectionEntry {
    match &definition.source {
        Source::Sqlite(target) => {
            let mut entry = ConnectionEntry::common(id, SourceKind::Sqlite, definition);
            entry.file = Some(match &target.source {
                crate::connector::sqlite::SqliteSource::File(path) => path_text(path),
                crate::connector::sqlite::SqliteSource::Memory => ":memory:".to_owned(),
            });
            entry.foreign_keys = target.foreign_keys;
            entry.busy_timeout_millis =
                Some(u64::try_from(target.busy_timeout.as_millis()).unwrap_or(u64::MAX));
            entry
        }
        Source::Duckdb(target) => {
            let mut entry = ConnectionEntry::common(id, SourceKind::Duckdb, definition);
            entry.file = Some(match &target.source {
                crate::connector::duckdb::DuckdbSource::File(path)
                | crate::connector::duckdb::DuckdbSource::Data(path) => path_text(path),
                crate::connector::duckdb::DuckdbSource::DataUrl(url) => url.text(),
                crate::connector::duckdb::DuckdbSource::Memory => ":memory:".to_owned(),
            });
            entry.storage = target.storage.as_ref().map(|storage| StorageEntry {
                access_key: storage.access_key.clone(),
                region: storage.region.clone(),
                endpoint: storage.endpoint.clone(),
            });
            entry
        }
        Source::Network(target) => network_entry(id, definition, target),
    }
}

fn network_entry(id: &str, definition: &Definition, target: &NetworkTarget) -> ConnectionEntry {
    let mut entry = ConnectionEntry::common(id, SourceKind::of(target.engine), definition);
    match target.engine {
        Engine::Elasticsearch => {
            entry.elastic_auth = target.elastic.api_key.then_some(ElasticAuth::ApiKey);
            entry.cloud_id.clone_from(&target.elastic.cloud_id);
        }
        Engine::Prometheus | Engine::Loki => {
            let auth = (target.http.auth != HttpAuth::Basic).then_some(target.http.auth);
            let header = target.http.header.as_deref().map(str::to_owned);
            if target.engine == Engine::Loki {
                entry.loki_auth = auth;
                entry.loki_header = header;
            } else {
                entry.http_auth = auth;
                entry.http_header = header;
            }
        }
        Engine::Mongodb => {
            entry.srv = target.mongodb.srv;
            entry.mongodb_options = target.mongodb.params.iter().cloned().collect();
        }
        Engine::Databricks => {
            entry.warehouse = Some(target.databricks.warehouse.clone());
        }
        Engine::Kafka => {
            entry.sasl = Some(target.kafka.sasl);
            entry.schema_registry = target
                .kafka
                .registry
                .as_ref()
                .map(|registry| RegistryEntry {
                    url: registry.url.clone(),
                    username: Some(registry.user.clone()).filter(|user| !user.is_empty()),
                });
            entry.consumer_group.clone_from(&target.kafka.group);
            entry.topics.clone_from(&target.kafka.topics);
            entry.max_scan = target.kafka.max_scan;
            entry.batch_messages = target.kafka.batch_messages;
            entry.batch_bytes = target.kafka.batch_bytes;
        }
        Engine::Postgres
        | Engine::MySql
        | Engine::Redis
        | Engine::ClickHouse
        | Engine::Trino
        | Engine::Libsql
        | Engine::Cassandra => {}
    }
    match &target.address {
        Address::Tcp { host, port } => {
            entry.host = Some(host.clone());
            entry.port = Some(*port);
        }
        Address::Socket(path) => entry.host = Some(path_text(path)),
    }
    entry.database.clone_from(&target.database);
    entry.username = Some(target.user.clone()).filter(|user| !user.is_empty());
    entry.connect_timeout_seconds = Some(definition.connect_timeout.as_secs());
    entry.tls = tls_entry(&target.tls);
    if target.password.is_some() {
        entry.credential = CredentialName::Session;
    }
    entry
}

/// Without a `tls` object, the connection uses the automatic mode.
fn tls_entry(tls: &Tls) -> Option<TlsEntry> {
    match tls {
        Tls::Auto => None,
        Tls::Disabled => Some(TlsEntry {
            mode: TlsMode::Disabled,
            ca_file: None,
            client_cert: None,
            client_key: None,
        }),
        Tls::Verify(files) => Some(TlsEntry {
            mode: TlsMode::Verify,
            ca_file: files.ca.as_deref().map(path_text),
            client_cert: files
                .client
                .as_ref()
                .map(|client| path_text(&client.certificate)),
            client_key: files.client.as_ref().map(|client| path_text(&client.key)),
        }),
    }
}
