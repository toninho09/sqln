//! The address of a network database. A connection text enters here, so that the
//! form and the command line follow the same rules.

use std::fmt;
use std::net::IpAddr;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::sql::Dialect;
use crate::text;

mod engine_options;
mod kind;
mod options;
mod uri;

pub use engine_options::*;
pub use kind::SourceKind;
pub use options::*;
pub use uri::*;

/// A password. Debug hides its value, and drop clears its memory.
#[derive(Clone, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret(***)")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Engine {
    Postgres,
    MySql,
    Redis,
    Kafka,
    Databricks,
    ClickHouse,
    /// Trino, over its REST protocol.
    Trino,
    /// libSQL and Turso: SQLite over the Hrana protocol.
    Libsql,
    Mongodb,
    /// Elasticsearch and OpenSearch, over their REST API.
    Elasticsearch,
    /// Cassandra and ScyllaDB, over the CQL native protocol.
    Cassandra,
    /// Prometheus, over its HTTP API.
    Prometheus,
    /// Grafana Loki, over its HTTP API.
    Loki,
}

impl Engine {
    /// Returns the dialect of the statements of this source.
    pub fn dialect(self) -> Dialect {
        match self {
            Engine::Postgres => Dialect::Postgres,
            Engine::MySql => Dialect::MySql,
            Engine::Redis => Dialect::Redis,
            Engine::Kafka => Dialect::Kafka,
            Engine::Databricks => Dialect::Databricks,
            Engine::ClickHouse => Dialect::ClickHouse,
            Engine::Trino => Dialect::Trino,
            Engine::Libsql => Dialect::Sqlite,
            Engine::Mongodb => Dialect::Mongodb,
            Engine::Elasticsearch => Dialect::Elasticsearch,
            Engine::Cassandra => Dialect::Cassandra,
            Engine::Prometheus => Dialect::Prometheus,
            Engine::Loki => Dialect::Loki,
        }
    }

    /// Returns the name of the source for the user.
    pub fn label(self) -> &'static str {
        match self {
            Engine::Postgres => text::VALUE_POSTGRES,
            Engine::MySql => text::VALUE_MYSQL,
            Engine::Redis => text::VALUE_REDIS,
            Engine::Kafka => text::VALUE_KAFKA,
            Engine::Databricks => text::VALUE_DATABRICKS,
            Engine::ClickHouse => text::VALUE_CLICKHOUSE,
            Engine::Trino => text::VALUE_TRINO,
            Engine::Libsql => text::VALUE_LIBSQL,
            Engine::Mongodb => text::VALUE_MONGODB,
            Engine::Elasticsearch => text::VALUE_ELASTICSEARCH,
            Engine::Cassandra => text::VALUE_CASSANDRA,
            Engine::Prometheus => text::VALUE_PROMETHEUS,
            Engine::Loki => text::VALUE_LOKI,
        }
    }

    /// Returns the stable name of the source: the `kind` of `config.json`, the engine of
    /// the vault account, and the Cargo feature of its driver. A saved vault account holds
    /// it, so a value must not change.
    pub fn id(self) -> &'static str {
        match self {
            Engine::Postgres => "postgres",
            Engine::MySql => "mysql",
            Engine::Redis => "redis",
            Engine::Kafka => "kafka",
            Engine::Databricks => "databricks",
            Engine::ClickHouse => "clickhouse",
            Engine::Trino => "trino",
            Engine::Libsql => "libsql",
            Engine::Mongodb => "mongodb",
            Engine::Elasticsearch => "elasticsearch",
            Engine::Cassandra => "cassandra",
            Engine::Prometheus => "prometheus",
            Engine::Loki => "loki",
        }
    }

    pub fn default_port(self) -> u16 {
        match self {
            Engine::Postgres => 5432,
            Engine::MySql => 3306,
            Engine::Redis => 6379,
            Engine::Kafka => 9092,
            Engine::Databricks | Engine::Libsql => 443,
            Engine::ClickHouse => 8123,
            Engine::Trino => 8080,
            Engine::Mongodb => 27017,
            Engine::Elasticsearch => 9200,
            Engine::Cassandra => 9042,
            Engine::Prometheus => 9090,
            Engine::Loki => 3100,
        }
    }

    /// Returns false for a source that works without a user name. Databricks and libSQL
    /// read only the token, in the password. A MongoDB server can run without accounts.
    /// An Elasticsearch server can run without security, or take an API key. A Cassandra
    /// server can run without authentication.
    pub fn needs_user(self) -> bool {
        !matches!(
            self,
            Engine::Redis
                | Engine::Kafka
                | Engine::Databricks
                | Engine::Libsql
                | Engine::Mongodb
                | Engine::Elasticsearch
                | Engine::Cassandra
                | Engine::Prometheus
                | Engine::Loki
        )
    }

    /// Returns true for a source whose password field holds a token and that has no user.
    pub fn uses_token(self) -> bool {
        matches!(self, Engine::Databricks | Engine::Libsql)
    }

    /// Returns true for a source that can connect through a Unix socket. The others need
    /// a host name.
    pub fn accepts_socket(self) -> bool {
        matches!(self, Engine::Postgres | Engine::MySql | Engine::Redis)
    }

    /// Returns true for a source that can use a command before its connection. Kafka,
    /// MongoDB, and Cassandra cannot: their brokers, members, and nodes give their own
    /// addresses to the client.
    pub fn accepts_pre_connect(self) -> bool {
        !matches!(self, Engine::Kafka | Engine::Mongodb | Engine::Cassandra)
    }

    /// Returns true for a source whose password a command can give: the SQL servers
    /// that take a short token as the password, such as Amazon RDS IAM and Azure AD.
    pub fn accepts_password_command(self) -> bool {
        matches!(self, Engine::Postgres | Engine::MySql | Engine::Trino)
    }

    /// Returns true for a source that speaks HTTP.
    pub fn uses_http(self) -> bool {
        matches!(
            self,
            Engine::Databricks
                | Engine::ClickHouse
                | Engine::Trino
                | Engine::Libsql
                | Engine::Elasticsearch
                | Engine::Prometheus
                | Engine::Loki
        )
    }

    /// Returns true when the command line asks for a password that the connection text
    /// does not hold. Databricks has no user, but it always needs its token.
    pub fn needs_password(self) -> bool {
        self.needs_user() || self == Engine::Databricks
    }

    /// Returns true when the database name has a valid form for this source. Kafka and
    /// libSQL have no databases. The database of Databricks is its start catalog.
    pub fn accepts_database(self, name: &str) -> bool {
        match self {
            Engine::Redis => name.parse::<u32>().is_ok(),
            Engine::Kafka
            | Engine::Libsql
            | Engine::Elasticsearch
            | Engine::Prometheus
            | Engine::Loki => false,
            Engine::Mongodb => mongodb_database(name),
            Engine::Cassandra => cassandra_keyspace(name),
            Engine::Postgres
            | Engine::MySql
            | Engine::Databricks
            | Engine::ClickHouse
            | Engine::Trino => true,
        }
    }

    /// Returns the reason that `accepts_database` refuses a name.
    pub fn database_error(self) -> &'static str {
        match self {
            Engine::Kafka => "A Kafka connection has no database.",
            Engine::Libsql => text::LIBSQL_NO_DATABASE,
            Engine::Elasticsearch => text::ELASTIC_NO_DATABASE,
            Engine::Prometheus => text::PROMETHEUS_NO_DATABASE,
            Engine::Loki => text::LOKI_NO_DATABASE,
            Engine::Redis => "The Redis database must be a number.",
            Engine::Mongodb => text::MONGODB_BAD_DATABASE,
            Engine::Cassandra => text::CASSANDRA_BAD_KEYSPACE,
            Engine::Postgres
            | Engine::MySql
            | Engine::Databricks
            | Engine::ClickHouse
            | Engine::Trino => "The database name is not valid.",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Address {
    Tcp { host: String, port: u16 },
    Socket(PathBuf),
}

impl Address {
    /// Returns true for an address that can go without TLS.
    pub fn is_local(&self) -> bool {
        match self {
            Address::Socket(_) => true,
            Address::Tcp { host, .. } => {
                host.eq_ignore_ascii_case("localhost")
                    || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TlsFiles {
    /// Without a file, the system roots verify the server.
    pub ca: Option<PathBuf>,
    pub client: Option<ClientCertificate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClientCertificate {
    pub certificate: PathBuf,
    pub key: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Tls {
    Disabled,
    Verify(TlsFiles),
    /// The user made no choice. A local address tries without TLS and then with TLS
    /// when the server needs it. Another address, or a connection through a command
    /// before the connection, tries with TLS and then without TLS only when the server
    /// answers that it has no TLS.
    Auto,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkTarget {
    pub engine: Engine,
    pub address: Address,
    pub user: String,
    pub password: Option<Secret>,
    pub database: Option<String>,
    pub tls: Tls,
    pub kafka: KafkaOptions,
    pub databricks: DatabricksOptions,
    pub mongodb: MongoOptions,
    pub elastic: ElasticOptions,
    /// The options of the HTTP API of the connection, such as its sign-in mode.
    pub http: HttpOptions,
    /// The local port that the command before the connection forwards. Only a running
    /// command sets it, so no file holds it.
    pub local_port: Option<u16>,
}

impl NetworkTarget {
    /// Returns the TLS mode of the first attempt. Only `Auto` depends on the address. A
    /// command before the connection forwards a local port to another machine, so it
    /// counts as a remote address.
    pub fn first_tls(&self) -> Tls {
        match &self.tls {
            Tls::Auto if self.address.is_local() && self.local_port.is_none() => Tls::Disabled,
            Tls::Auto => Tls::Verify(TlsFiles::default()),
            explicit => explicit.clone(),
        }
    }
}

/// What the command line opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenTarget {
    File(PathBuf),
    /// A DuckDB file or one database in memory. The text is empty for memory.
    Duckdb(String),
    /// Boxed, because a network target is much larger than a path. The options are
    /// the parameters of the connection text that only the command line accepts.
    Network {
        target: Box<NetworkTarget>,
        options: ConnectionOptions,
    },
}
