//! The address of a network database. A connection text enters here, so that the
//! form and the command line follow the same rules.

use std::fmt;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use super::duckdb::DataFormat;
use crate::sql::Dialect;
use crate::text;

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
            Engine::Libsql => text::VALUE_LIBSQL,
            Engine::Mongodb => text::VALUE_MONGODB,
            Engine::Elasticsearch => text::VALUE_ELASTICSEARCH,
            Engine::Cassandra => text::VALUE_CASSANDRA,
            Engine::Prometheus => text::VALUE_PROMETHEUS,
            Engine::Loki => text::VALUE_LOKI,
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

    /// Returns true for a source that speaks HTTP.
    pub fn uses_http(self) -> bool {
        matches!(
            self,
            Engine::Databricks
                | Engine::ClickHouse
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
            Engine::Postgres | Engine::MySql | Engine::Databricks | Engine::ClickHouse => true,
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
            Engine::Postgres | Engine::MySql | Engine::Databricks | Engine::ClickHouse => {
                "The database name is not valid."
            }
        }
    }
}

/// Returns true for a valid MongoDB database name: 1 to 63 bytes, without a space and
/// without `/\. "$*<>:|?`.
fn mongodb_database(name: &str) -> bool {
    !name.is_empty()
        && name.len() < 64
        && !name
            .chars()
            .any(|c| c.is_control() || "/\\. \"$*<>:|?".contains(c))
}

/// Returns true for a valid keyspace name: 1 to 48 ASCII letters, digits, and `_`.
fn cassandra_keyspace(name: &str) -> bool {
    (1..=48).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// The parameters of a MongoDB connection text that SQLN gives to the driver.
pub const MONGODB_PARAMS: &[&str] = &[
    "authSource",
    "authMechanism",
    "replicaSet",
    "readPreference",
    "retryWrites",
    "retryReads",
    "w",
    "appName",
    "directConnection",
];

/// The settings that only a MongoDB connection uses. Other engines keep the default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MongoOptions {
    /// `mongodb+srv`: the host is a DNS name with SRV records, and the text has no port.
    pub srv: bool,
    /// The parameters of `MONGODB_PARAMS` in the order of the text.
    pub params: Vec<(String, String)>,
}

impl MongoOptions {
    /// Returns the value of a parameter.
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// The settings that only an Elasticsearch connection uses. Other engines keep the
/// default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ElasticOptions {
    /// The password holds an API key, which goes in the `Authorization: ApiKey` header.
    pub api_key: bool,
    /// The Cloud ID of an Elastic Cloud deployment. It gives the host and the port, and
    /// the connection always uses TLS.
    pub cloud_id: Option<String>,
}

/// How a connection to an HTTP API, such as Prometheus or Loki, sends its secret.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HttpAuth {
    /// The password goes in the `Authorization: Basic` header, with the user.
    #[default]
    Basic,
    /// The password holds a bearer token, which goes in the `Authorization: Bearer` header.
    Bearer,
    /// The password holds the full value of the `Authorization` header.
    Header,
}

/// The options of the text of a connection to an HTTP API, such as Prometheus or Loki.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HttpOptions {
    /// How the connection sends its secret.
    pub auth: HttpAuth,
    /// A free header of the connection, as `Name: value`. The text is boxed, so a
    /// network target stays near the size of the other sources of a connection.
    pub header: Option<Box<str>>,
}

/// Reads the host and the port of an Elastic Cloud ID: `name:base64`, where the Base64
/// text holds `domain[:port]$elasticsearch-id$kibana-id`.
pub fn cloud_id_address(cloud_id: &str) -> Result<(String, u16), String> {
    use base64::Engine as _;
    let encoded = cloud_id
        .split_once(':')
        .map_or(cloud_id, |(_, encoded)| encoded)
        .trim();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|_| text::ELASTIC_BAD_CLOUD_ID.to_owned())?;
    let decoded = String::from_utf8(bytes).map_err(|_| text::ELASTIC_BAD_CLOUD_ID.to_owned())?;
    let mut parts = decoded.split('$');
    let (Some(domain), Some(id)) = (parts.next(), parts.next()) else {
        return Err(text::ELASTIC_BAD_CLOUD_ID.to_owned());
    };
    let (domain, port) = match domain.rsplit_once(':') {
        Some((domain, port)) => (
            domain,
            port.parse()
                .map_err(|_| text::ELASTIC_BAD_CLOUD_ID.to_owned())?,
        ),
        None => (domain, 443),
    };
    let valid = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
    };
    if !valid(domain) || !valid(id) {
        return Err(text::ELASTIC_BAD_CLOUD_ID.to_owned());
    }
    Ok((format!("{id}.{domain}"), port))
}

/// Checks the MongoDB parameters of a connection. A name must be in `MONGODB_PARAMS`,
/// and a value must not be empty or hold a control character, `&`, or `=`.
pub fn mongodb_params(params: &[(String, String)]) -> Result<(), String> {
    for (name, value) in params {
        if !MONGODB_PARAMS.contains(&name.as_str()) {
            return Err(format!(
                "{name} is not a supported MongoDB parameter. Use one of: {}.",
                MONGODB_PARAMS.join(", ")
            ));
        }
        if value.is_empty()
            || value
                .chars()
                .any(|c| c.is_control() || c == '&' || c == '=')
        {
            return Err(format!("The value of {name} is not valid."));
        }
    }
    Ok(())
}

/// The SASL mechanism of a Kafka connection with a user.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Sasl {
    #[serde(rename = "plain")]
    Plain,
    #[serde(rename = "scram-sha-256")]
    ScramSha256,
    #[default]
    #[serde(rename = "scram-sha-512")]
    ScramSha512,
}

impl Sasl {
    pub const ALL: [Sasl; 3] = [Sasl::Plain, Sasl::ScramSha256, Sasl::ScramSha512];

    /// Returns the name of the mechanism for librdkafka and for the connection text.
    pub fn name(self) -> &'static str {
        match self {
            Sasl::Plain => "PLAIN",
            Sasl::ScramSha256 => "SCRAM-SHA-256",
            Sasl::ScramSha512 => "SCRAM-SHA-512",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|sasl| sasl.name().eq_ignore_ascii_case(text))
    }
}

/// The Schema Registry of a Kafka connection. A saved password stays in the system vault,
/// and the connector reads it there when `password` is empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Registry {
    pub url: String,
    /// Empty for a registry without authentication.
    pub user: String,
    /// The password of this session, from the form.
    pub password: Option<Secret>,
}

/// The consumer group of the Kafka reads when the connection sets no group.
pub const KAFKA_READ_GROUP: &str = "sqln-read";

/// The settings that only a Kafka connection uses. Other engines keep the default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KafkaOptions {
    pub sasl: Sasl,
    pub registry: Option<Box<Registry>>,
    /// The consumer group id of the reads. `None` uses `KAFKA_READ_GROUP`.
    pub group: Option<String>,
    /// The patterns of the topics that the catalog shows. Empty shows all topics.
    pub topics: Vec<String>,
    /// The most messages that a read without its own `SCAN` examines. `None` keeps the
    /// value of the settings.
    pub max_scan: Option<u64>,
    /// The messages of one batch of a read, which one blocking task examines. `None`
    /// keeps `DEFAULT_BATCH_MESSAGES`.
    pub batch_messages: Option<u64>,
    /// The bytes of one batch of a read at most, key, value, and headers. `None` keeps
    /// `DEFAULT_BATCH_BYTES`.
    pub batch_bytes: Option<u64>,
}

/// The messages of one batch of a read when the connection sets no number.
pub const DEFAULT_BATCH_MESSAGES: u64 = 256;
/// The bytes of one batch of a read at most when the connection sets no number.
pub const DEFAULT_BATCH_BYTES: u64 = 1 << 20;

impl KafkaOptions {
    /// Returns the consumer group id of the reads.
    pub fn read_group(&self) -> &str {
        self.group.as_deref().unwrap_or(KAFKA_READ_GROUP)
    }

    /// Returns the most messages and the most bytes of one batch of a read. The
    /// configuration refuses zero, so one message or one byte is the least.
    pub fn batch(&self) -> (usize, u64) {
        let messages = self.batch_messages.unwrap_or(DEFAULT_BATCH_MESSAGES).max(1);
        (
            usize::try_from(messages).unwrap_or(usize::MAX),
            self.batch_bytes.unwrap_or(DEFAULT_BATCH_BYTES).max(1),
        )
    }
}

/// The settings that only a Databricks connection uses. Other engines keep the default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DatabricksOptions {
    /// The id of the SQL warehouse that runs the statements.
    pub warehouse: String,
}

/// Reads the warehouse id of a Databricks connection. The id goes into the path of a
/// request, so only ASCII letters and digits are valid.
pub fn warehouse_id(text: &str) -> Result<String, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Err(text::DATABRICKS_NO_WAREHOUSE);
    }
    if !text.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(text::DATABRICKS_BAD_WAREHOUSE);
    }
    Ok(text.to_owned())
}

/// Reads the consumer group id of a Kafka connection. The spaces at the ends go; an empty
/// text means the default group. A space or a control character inside is refused.
pub fn consumer_group(text: &str) -> Result<Option<String>, &'static str> {
    let text = text.trim();
    if text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(crate::text::KAFKA_BAD_GROUP);
    }
    Ok(Some(text.to_owned()).filter(|text| !text.is_empty()))
}

/// Reads the topic patterns of a Kafka connection: a list with commas, such as
/// `orders.*, !*.dlq`. The spaces at the ends of each item go, and an empty item goes.
/// A space or a control character inside a pattern is refused, and `!` needs a pattern.
pub fn topic_filter(text: &str) -> Result<Vec<String>, &'static str> {
    let mut patterns = Vec::new();
    for item in text
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
    {
        if item == "!" || item.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(crate::text::KAFKA_BAD_TOPICS);
        }
        patterns.push(item.to_owned());
    }
    Ok(patterns)
}

/// Returns true when the patterns show the topic. `*` matches any text, and the case of
/// the letters must match, as in Kafka. Without an include pattern, all topics match the
/// includes. A pattern that starts with `!` then removes its topics.
pub fn topic_visible(patterns: &[String], name: &str) -> bool {
    let (excludes, includes): (Vec<&str>, Vec<&str>) = patterns
        .iter()
        .map(String::as_str)
        .partition(|pattern| pattern.starts_with('!'));
    (includes.is_empty() || includes.iter().any(|pattern| glob(pattern, name)))
        && !excludes.iter().any(|pattern| glob(&pattern[1..], name))
}

/// Matches a name with a pattern where `*` is any text, also an empty text. A UTF-8
/// character of the pattern matches only the same character, so bytes are sufficient.
fn glob(pattern: &str, name: &str) -> bool {
    let (pattern, name) = (pattern.as_bytes(), name.as_bytes());
    let (mut p, mut n) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        if pattern.get(p) == Some(&b'*') {
            star = Some((p, n));
            p += 1;
        } else if pattern.get(p) == Some(&name[n]) {
            p += 1;
            n += 1;
        } else if let Some((at, from)) = star {
            star = Some((at, from + 1));
            p = at + 1;
            n = from + 1;
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|byte| *byte == b'*')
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

/// A connection option of the command line. A flag or a parameter of the connection
/// text sets it. The connection form has its own fields for these options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionName {
    ReadOnly,
    Production,
    Pool,
    ConnectTimeout,
    SqlTimeout,
    IdleTimeout,
    ForeignKeys,
    BusyTimeout,
    RegistryUser,
    MaxScan,
    BatchMessages,
    BatchBytes,
}

impl OptionName {
    pub const ALL: [OptionName; 12] = [
        OptionName::ReadOnly,
        OptionName::Production,
        OptionName::Pool,
        OptionName::ConnectTimeout,
        OptionName::SqlTimeout,
        OptionName::IdleTimeout,
        OptionName::ForeignKeys,
        OptionName::BusyTimeout,
        OptionName::RegistryUser,
        OptionName::MaxScan,
        OptionName::BatchMessages,
        OptionName::BatchBytes,
    ];

    pub fn flag(self) -> &'static str {
        match self {
            OptionName::ReadOnly => "--read-only",
            OptionName::Production => "--production",
            OptionName::Pool => "--pool",
            OptionName::ConnectTimeout => "--connect-timeout",
            OptionName::SqlTimeout => "--sql-timeout",
            OptionName::IdleTimeout => "--idle-timeout",
            OptionName::ForeignKeys => "--foreign-keys",
            OptionName::BusyTimeout => "--busy-timeout",
            OptionName::RegistryUser => "--registry-user",
            OptionName::MaxScan => "--max-scan",
            OptionName::BatchMessages => "--batch-messages",
            OptionName::BatchBytes => "--batch-bytes",
        }
    }

    /// Returns the parameter of the connection text. A SQLite option has no parameter,
    /// because a SQLite target is a path.
    pub fn param(self) -> Option<&'static str> {
        match self {
            OptionName::ReadOnly => Some("read_only"),
            OptionName::Production => Some("production"),
            OptionName::Pool => Some("pool"),
            OptionName::ConnectTimeout => Some("connect_timeout"),
            OptionName::SqlTimeout => Some("sql_timeout"),
            OptionName::IdleTimeout => Some("idle_timeout"),
            OptionName::ForeignKeys | OptionName::BusyTimeout => None,
            OptionName::RegistryUser => Some("registry_user"),
            OptionName::MaxScan => Some("max_scan"),
            OptionName::BatchMessages => Some("batch_messages"),
            OptionName::BatchBytes => Some("batch_bytes"),
        }
    }

    /// Returns the name of the field of the connection form.
    pub fn title(self) -> &'static str {
        match self {
            OptionName::ReadOnly => "Read only",
            OptionName::Production => "Production",
            OptionName::Pool => "Pool",
            OptionName::ConnectTimeout => "Connect timeout",
            OptionName::SqlTimeout => "SQL timeout",
            OptionName::IdleTimeout => "Idle timeout",
            OptionName::ForeignKeys => "Foreign keys",
            OptionName::BusyTimeout => "Busy timeout",
            OptionName::RegistryUser => "Registry user",
            OptionName::MaxScan => "Max scan",
            OptionName::BatchMessages => "Batch messages",
            OptionName::BatchBytes => "Batch bytes",
        }
    }

    /// Returns true for a flag without a value.
    pub fn is_switch(self) -> bool {
        matches!(self, OptionName::ReadOnly | OptionName::Production)
    }

    pub fn from_flag(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|name| name.flag() == text)
    }

    pub fn from_param(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|name| name.param() == Some(text))
    }
}

/// The connection options of the command line. `None` keeps the default of the
/// connection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConnectionOptions {
    pub read_only: Option<bool>,
    pub production: Option<bool>,
    pub pool: Option<usize>,
    pub connect_timeout: Option<Duration>,
    /// `Some(None)` runs the statements without a time limit.
    pub sql_timeout: Option<Option<Duration>>,
    /// `Some(None)` keeps the idle sessions open.
    pub idle_timeout: Option<Option<Duration>>,
    pub foreign_keys: Option<bool>,
    pub busy_timeout: Option<Duration>,
    pub registry_user: Option<String>,
    pub max_scan: Option<u64>,
    pub batch_messages: Option<u64>,
    pub batch_bytes: Option<u64>,
}

fn switch(value: &str, label: &str) -> Result<bool, String> {
    match value.to_ascii_lowercase().as_str() {
        "true" | "on" => Ok(true),
        "false" | "off" => Ok(false),
        _ => Err(format!("{label} needs true, false, on, or off.")),
    }
}

fn number(value: &str, label: &str) -> Result<u64, String> {
    value.parse().map_err(|_| text::form_needs_number(label))
}

fn positive(value: &str, label: &str) -> Result<u64, String> {
    match number(value, label)? {
        0 => Err(format!("{label} needs a number greater than 0.")),
        number => Ok(number),
    }
}

/// Reads a time limit in seconds. 0 means no limit.
fn limit(value: &str, label: &str) -> Result<Option<Duration>, String> {
    let seconds = number(value, label)?;
    Ok((seconds > 0).then(|| Duration::from_secs(seconds)))
}

impl ConnectionOptions {
    /// Returns true when the option has a value.
    pub fn has(&self, name: OptionName) -> bool {
        match name {
            OptionName::ReadOnly => self.read_only.is_some(),
            OptionName::Production => self.production.is_some(),
            OptionName::Pool => self.pool.is_some(),
            OptionName::ConnectTimeout => self.connect_timeout.is_some(),
            OptionName::SqlTimeout => self.sql_timeout.is_some(),
            OptionName::IdleTimeout => self.idle_timeout.is_some(),
            OptionName::ForeignKeys => self.foreign_keys.is_some(),
            OptionName::BusyTimeout => self.busy_timeout.is_some(),
            OptionName::RegistryUser => self.registry_user.is_some(),
            OptionName::MaxScan => self.max_scan.is_some(),
            OptionName::BatchMessages => self.batch_messages.is_some(),
            OptionName::BatchBytes => self.batch_bytes.is_some(),
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Returns true when `read_only` is the only option with a value. A saved
    /// connection takes this option for one start or one command.
    pub fn is_only_read_only(&self) -> bool {
        self.read_only.is_some()
            && *self
                == Self {
                    read_only: self.read_only,
                    ..Self::default()
                }
    }

    /// Sets one option from its text. `label` is the flag or the parameter that the user
    /// typed. The error never holds the value.
    pub fn set(&mut self, name: OptionName, value: &str, label: &str) -> Result<(), String> {
        if self.has(name) {
            return Err(format!("Use {label} only once."));
        }
        let value = value.trim();
        match name {
            OptionName::ReadOnly => self.read_only = Some(switch(value, label)?),
            OptionName::Production => self.production = Some(switch(value, label)?),
            OptionName::Pool => {
                self.pool = Some(usize::try_from(positive(value, label)?).unwrap_or(usize::MAX));
            }
            OptionName::ConnectTimeout => {
                self.connect_timeout = Some(Duration::from_secs(positive(value, label)?));
            }
            OptionName::SqlTimeout => self.sql_timeout = Some(limit(value, label)?),
            OptionName::IdleTimeout => self.idle_timeout = Some(limit(value, label)?),
            OptionName::ForeignKeys => self.foreign_keys = Some(switch(value, label)?),
            OptionName::BusyTimeout => {
                self.busy_timeout = Some(Duration::from_secs(number(value, label)?));
            }
            OptionName::RegistryUser => {
                if value.is_empty() || value.chars().any(char::is_control) {
                    return Err(format!("{label} needs a user name."));
                }
                self.registry_user = Some(value.to_owned());
            }
            OptionName::MaxScan => self.max_scan = Some(positive(value, label)?),
            OptionName::BatchMessages => self.batch_messages = Some(positive(value, label)?),
            OptionName::BatchBytes => self.batch_bytes = Some(positive(value, label)?),
        }
        Ok(())
    }

    /// Joins the flags with the parameters of the connection text. One option in both
    /// places is refused, so no value changes without a message.
    pub fn merge(self, uri: Self) -> Result<Self, String> {
        if let Some(name) = OptionName::ALL
            .into_iter()
            .find(|name| self.has(*name) && uri.has(*name))
        {
            return Err(format!(
                "Set {} in the URI or in {}, not both.",
                name.param().unwrap_or(name.flag()),
                name.flag()
            ));
        }
        Ok(Self {
            read_only: self.read_only.or(uri.read_only),
            production: self.production.or(uri.production),
            pool: self.pool.or(uri.pool),
            connect_timeout: self.connect_timeout.or(uri.connect_timeout),
            sql_timeout: self.sql_timeout.or(uri.sql_timeout),
            idle_timeout: self.idle_timeout.or(uri.idle_timeout),
            foreign_keys: self.foreign_keys.or(uri.foreign_keys),
            busy_timeout: self.busy_timeout.or(uri.busy_timeout),
            registry_user: self.registry_user.or(uri.registry_user),
            max_scan: self.max_scan.or(uri.max_scan),
            batch_messages: self.batch_messages.or(uri.batch_messages),
            batch_bytes: self.batch_bytes.or(uri.batch_bytes),
        })
    }
}

/// The scheme that marks a DuckDB target.
const DUCKDB_SCHEME: &str = "duckdb:";

/// Reads the target of the command line. A text with a scheme is a URI. A text with the
/// `duckdb:` scheme, or the path of a data file, is a DuckDB target. Any other text is
/// the path of a SQLite file.
pub fn open_target(text: &str) -> Result<OpenTarget, String> {
    if let Some(rest) = text.strip_prefix(DUCKDB_SCHEME) {
        // `duckdb:` names the empty text, and `duckdb::memory:` keeps `:memory:`. Both
        // open one database in memory.
        return Ok(OpenTarget::Duckdb(rest.to_owned()));
    }
    if text.contains("://") {
        parse_uri_options(text).map(|(target, options)| OpenTarget::Network {
            target: Box::new(target),
            options,
        })
    } else if DataFormat::of(Path::new(text)).is_some() {
        Ok(OpenTarget::Duckdb(text.to_owned()))
    } else {
        Ok(OpenTarget::File(PathBuf::from(text)))
    }
}

impl NetworkTarget {
    /// Returns true when the command line asks for a password or a token.
    pub fn needs_password(&self) -> bool {
        self.engine.needs_password()
            || match self.engine {
                Engine::Prometheus | Engine::Loki => match self.http.auth {
                    HttpAuth::Basic => !self.user.is_empty(),
                    HttpAuth::Bearer | HttpAuth::Header => true,
                },
                _ => false,
            }
    }

    /// Returns the prompt when the password field holds a token or a header value.
    pub fn secret_prompt(&self) -> Option<String> {
        let api = matches!(self.engine, Engine::Prometheus | Engine::Loki);
        if api && self.http.auth == HttpAuth::Header {
            Some(format!(
                "{} Authorization header value: ",
                self.engine.label()
            ))
        } else if self.engine.uses_token() || api && self.http.auth == HttpAuth::Bearer {
            Some(text::token_prompt(self.engine.label()))
        } else {
            None
        }
    }

    /// The host and the port of the TCP connection to `host` and `port`. With a command
    /// before the connection, the command forwards a local port. The host name stays for
    /// TLS and for the password.
    pub fn dial<'a>(&self, host: &'a str, port: u16) -> (&'a str, u16) {
        match self.local_port {
            Some(local) => ("127.0.0.1", local),
            None => (host, port),
        }
    }

    /// Returns a name for the interface. It never holds the password.
    pub fn label(&self) -> String {
        let place = match &self.address {
            Address::Tcp { host, port } => format!("{host}:{port}"),
            Address::Socket(path) => path.display().to_string(),
        };
        match &self.database {
            Some(database) => format!("{place}/{database}"),
            None => place,
        }
    }
}

pub(super) fn percent_decode(text: &str, name: &str) -> Result<String, String> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'%' {
            decoded.push(bytes[index]);
            index += 1;
            continue;
        }
        let code = bytes
            .get(index + 1..index + 3)
            .and_then(|code| std::str::from_utf8(code).ok())
            .and_then(|code| u8::from_str_radix(code, 16).ok())
            .ok_or_else(|| format!("The {name} has a bad percent code."))?;
        decoded.push(code);
        index += 3;
    }
    String::from_utf8(decoded).map_err(|_| format!("The {name} is not valid UTF-8."))
}

/// The values of the query part of a connection text.
#[derive(Default)]
struct Parameters {
    tls_mode: Option<String>,
    ca: Option<PathBuf>,
    certificate: Option<PathBuf>,
    key: Option<PathBuf>,
    socket: Option<PathBuf>,
    sasl: Option<Sasl>,
    registry: Option<String>,
    group: Option<String>,
    topics: Vec<String>,
    warehouse: Option<String>,
    mongodb: Vec<(String, String)>,
    /// The `tls` parameter of a MongoDB text.
    mongodb_tls: Option<bool>,
    /// The `auth=apikey` parameter of an Elasticsearch text.
    api_key: bool,
    cloud_id: Option<String>,
    /// The `auth=bearer` or `auth=header` parameter of a Prometheus or a Loki text.
    http_auth: Option<HttpAuth>,
    /// The `header=<Name>: <value>` parameter of a Prometheus or a Loki text.
    http_header: Option<String>,
    options: ConnectionOptions,
}

impl Parameters {
    fn parse(query: &str) -> Result<Self, String> {
        let mut parameters = Self::default();
        for pair in query.split('&').filter(|pair| !pair.is_empty()) {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            let value = percent_decode(value, name)?;
            match name {
                "sslmode" => parameters.tls_mode = Some(value.to_ascii_lowercase()),
                "sslrootcert" => parameters.ca = Some(value.into()),
                "sslcert" => parameters.certificate = Some(value.into()),
                "sslkey" => parameters.key = Some(value.into()),
                "host" | "socket" if value.starts_with('/') => {
                    parameters.socket = Some(value.into());
                }
                "sasl" => {
                    parameters.sasl = Some(
                        Sasl::parse(&value)
                            .ok_or("sasl must be plain, scram-sha-256, or scram-sha-512.")?,
                    );
                }
                "registry" if !value.is_empty() => parameters.registry = Some(value),
                "group" => parameters.group = consumer_group(&value)?,
                "topics" => parameters.topics = topic_filter(&value)?,
                "warehouse" => parameters.warehouse = Some(warehouse_id(&value)?),
                "auth" => {
                    let value = value.to_ascii_lowercase();
                    (parameters.api_key, parameters.http_auth) = match value.as_str() {
                        "apikey" => (true, None),
                        "basic" => (false, None),
                        "bearer" => (false, Some(HttpAuth::Bearer)),
                        "header" => (false, Some(HttpAuth::Header)),
                        _ => {
                            return Err("auth must be basic, apikey, bearer, or header.".to_owned());
                        }
                    };
                }
                "cloud_id" if !value.is_empty() => parameters.cloud_id = Some(value),
                "header" if !value.is_empty() => parameters.http_header = Some(value),
                "tls" | "ssl" => {
                    parameters.mongodb_tls = Some(match value.as_str() {
                        "true" => true,
                        "false" => false,
                        _ => return Err(format!("{name} must be true or false.")),
                    });
                }
                other if MONGODB_PARAMS.contains(&other) => {
                    parameters.mongodb.push((other.to_owned(), value));
                }
                other => match OptionName::from_param(other) {
                    Some(option) => parameters.options.set(option, &value, other)?,
                    None => return Err(format!("Unknown connection parameter: {other}")),
                },
            }
        }
        Ok(parameters)
    }

    /// Without `sslmode` and without TLS files, the mode is `Auto`. TLS files without
    /// `sslmode` ask for TLS.
    fn tls(self) -> Result<Tls, String> {
        let client = match (self.certificate, self.key) {
            (Some(certificate), Some(key)) => Some(ClientCertificate { certificate, key }),
            (None, None) => None,
            _ => return Err("A client certificate needs sslcert and sslkey.".to_owned()),
        };
        let wanted = match self.tls_mode.as_deref() {
            None if self.ca.is_none() && client.is_none() => return Ok(Tls::Auto),
            None => true,
            Some("disable") => false,
            Some("require" | "verify-ca" | "verify-full") => true,
            Some(mode) => {
                return Err(format!(
                    "sslmode={mode} can fall back to a connection without TLS after any \
                     TLS error. Use disable or verify-full, or omit sslmode."
                ));
            }
        };
        if wanted {
            return Ok(Tls::Verify(TlsFiles {
                ca: self.ca,
                client,
            }));
        }
        if self.ca.is_some() || client.is_some() {
            return Err("TLS files need a connection with TLS.".to_owned());
        }
        Ok(Tls::Disabled)
    }
}

fn split_port(place: &str) -> Result<(&str, Option<u16>), String> {
    let (host, port) = match place.strip_prefix('[') {
        Some(rest) => {
            let (host, after) = rest.split_once(']').ok_or("The IPv6 address has no end.")?;
            (host, after.strip_prefix(':'))
        }
        None => match place.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (place, None),
        },
    };
    let port = port
        .filter(|port| !port.is_empty())
        .map(|port| {
            port.parse()
                .map_err(|_| "The port is not valid.".to_owned())
        })
        .transpose()?;
    Ok((host, port))
}

/// Replaces each character of the password of a connection text, so that a screen can
/// show the text. The cursor of a field stays valid, because the length does not change.
pub fn hide_uri_password(uri: &str, mask: char) -> String {
    let Some((scheme, rest)) = uri.split_once("://") else {
        return uri.to_owned();
    };
    let authority_end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    let Some((credentials, place)) = authority.rsplit_once('@') else {
        return match authority.split_once(':') {
            // The user can be in the middle of the password, before the `@`.
            Some((user, typed)) if !typed.is_empty() && !tail.starts_with('/') => {
                let hidden: String = typed.chars().map(|_| mask).collect();
                format!("{scheme}://{user}:{hidden}{tail}")
            }
            _ => uri.to_owned(),
        };
    };
    let Some((user, password)) = credentials.split_once(':') else {
        return uri.to_owned();
    };
    let hidden: String = password.chars().map(|_| mask).collect();
    format!("{scheme}://{user}:{hidden}@{place}{tail}")
}

/// Reads `postgres://user:password@host:port/database?sslmode=verify-full`. The
/// connection form uses it, so the options of the command line are refused.
/// The error text never holds the text of the input, because it can hold a password.
pub fn parse_uri(uri: &str) -> Result<NetworkTarget, String> {
    let (target, options) = parse_uri_options(uri)?;
    match OptionName::ALL.into_iter().find(|name| options.has(*name)) {
        Some(name) => Err(format!(
            "{} is valid only on the command line. Use the form fields.",
            name.param().unwrap_or(name.flag())
        )),
        None => Ok(target),
    }
}

/// Reads a connection text of the command line, with its connection options.
pub fn parse_uri_options(uri: &str) -> Result<(NetworkTarget, ConnectionOptions), String> {
    let (scheme, rest) = uri
        .split_once("://")
        .ok_or("The connection text needs a scheme.")?;
    let scheme = scheme.to_ascii_lowercase();
    let engine = match scheme.as_str() {
        "postgres" | "postgresql" => Engine::Postgres,
        "mysql" | "mariadb" => Engine::MySql,
        "redis" | "rediss" | "valkey" | "valkeys" => Engine::Redis,
        "kafka" | "kafkas" => Engine::Kafka,
        "databricks" => Engine::Databricks,
        "clickhouse" => Engine::ClickHouse,
        "libsql" => Engine::Libsql,
        "mongodb" | "mongodb+srv" => Engine::Mongodb,
        "elasticsearch" | "opensearch" => Engine::Elasticsearch,
        "cassandra" | "scylladb" => Engine::Cassandra,
        "prometheus" => Engine::Prometheus,
        "loki" => Engine::Loki,
        _ => {
            return Err(
                "The scheme must be postgres, mysql, redis, kafka, databricks, \
                 clickhouse, libsql, mongodb, mongodb+srv, elasticsearch, opensearch, \
                 cassandra, scylladb, prometheus, or loki. Prefix a data file address with duckdb:."
                    .to_owned(),
            );
        }
    };
    let srv = scheme == "mongodb+srv";
    let (location, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (authority, path) = location.split_once('/').unwrap_or((location, ""));
    // A password can hold `@` only in percent form, so the last one ends the user part.
    let (credentials, place) = authority.rsplit_once('@').unwrap_or(("", authority));
    let (user, password) = match credentials.split_once(':') {
        Some((user, password)) => (user, Some(password)),
        None => (credentials, None),
    };
    let user = percent_decode(user, "user")?;
    if user.is_empty() && engine.needs_user() {
        return Err("The connection text needs a user.".to_owned());
    }
    let password = password
        .map(|password| percent_decode(password, "password"))
        .transpose()?
        .map(Secret::new);
    let database = (!path.is_empty())
        .then(|| percent_decode(path, "database"))
        .transpose()?;
    if database
        .as_deref()
        .is_some_and(|name| !engine.accepts_database(name))
    {
        return Err(engine.database_error().to_owned());
    }

    let mut parameters = Parameters::parse(query)?;
    if engine != Engine::Kafka
        && (parameters.sasl.is_some()
            || parameters.registry.is_some()
            || parameters.group.is_some()
            || !parameters.topics.is_empty())
    {
        return Err("sasl, registry, group, and topics are valid only for kafka.".to_owned());
    }
    if parameters.socket.is_some() && !engine.accepts_socket() {
        return Err(text::socket_refused(engine.label()));
    }
    let databricks = match (engine, parameters.warehouse.take()) {
        (Engine::Databricks, Some(warehouse)) => DatabricksOptions { warehouse },
        (Engine::Databricks, None) => return Err(text::DATABRICKS_NO_WAREHOUSE.to_owned()),
        (_, Some(_)) => return Err("warehouse is valid only for databricks.".to_owned()),
        (_, None) => DatabricksOptions::default(),
    };
    let mongodb = mongodb_options(engine, srv, place, &mut parameters)?;
    let (elastic, place) = elastic_options(engine, place, &mut parameters)?;
    let http = http_options(engine, &mut parameters)?;
    let place = place.as_str();
    let kafka = KafkaOptions {
        sasl: parameters.sasl.take().unwrap_or_default(),
        registry: parameters.registry.take().map(|url| {
            Box::new(Registry {
                url,
                user: String::new(),
                password: None,
            })
        }),
        group: parameters.group.take(),
        topics: std::mem::take(&mut parameters.topics),
        max_scan: None,
        batch_messages: None,
        batch_bytes: None,
    };
    if matches!(scheme.as_str(), "rediss" | "valkeys" | "kafkas") {
        if parameters.tls_mode.as_deref() == Some("disable") {
            return Err("This scheme always uses TLS, so sslmode=disable is not valid.".to_owned());
        }
        parameters.tls_mode = Some("verify-full".to_owned());
    }
    let (host, port) = split_port(place)?;
    let host = percent_decode(host, "host")?;
    let address = match parameters.socket.take() {
        Some(path) if host.is_empty() => Address::Socket(path),
        Some(_) => return Err("Use a host or a socket, not both.".to_owned()),
        None if host.is_empty() => return Err("The connection text needs a host.".to_owned()),
        None => Address::Tcp {
            host,
            port: port.unwrap_or(engine.default_port()),
        },
    };
    let options = std::mem::take(&mut parameters.options);
    let tls = parameters.tls()?;
    let target = NetworkTarget {
        engine,
        address,
        user,
        password,
        database,
        tls,
        kafka,
        databricks,
        mongodb,
        elastic,
        http,
        local_port: None,
    };
    Ok((target, options))
}

/// Reads the part of the text of a Prometheus or a Loki connection: `auth=bearer|header`
/// and `header=<Name>: <value>`.
fn http_options(engine: Engine, parameters: &mut Parameters) -> Result<HttpOptions, String> {
    let header = parameters.http_header.take();
    let auth = parameters.http_auth.take();
    if !matches!(engine, Engine::Prometheus | Engine::Loki) {
        if auth.is_some() || header.is_some() {
            return Err("bearer and header are valid only for prometheus and loki.".to_owned());
        }
        return Ok(HttpOptions::default());
    }
    if let Some(header) = &header {
        http_header(header)?;
    }
    Ok(HttpOptions {
        auth: auth.unwrap_or_default(),
        header: header.map(String::into_boxed_str),
    })
}

/// Checks the text of a free header: `Name: value`, where the name is an HTTP token.
pub fn http_header(header: &str) -> Result<(String, String), String> {
    let (name, value) = header
        .split_once(':')
        .ok_or_else(|| text::HTTP_BAD_HEADER.to_owned())?;
    let name = name.trim();
    let value = value.trim();
    if name.eq_ignore_ascii_case("Authorization") {
        return Err(
            "Set auth=header and supply the Authorization value as the password.".to_owned(),
        );
    }
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        || value.is_empty()
    {
        return Err(text::HTTP_BAD_HEADER.to_owned());
    }
    Ok((name.to_owned(), value.to_owned()))
}

/// Reads the Elasticsearch part of a connection text. A Cloud ID gives the host, so the
/// text has no host, and the connection always uses TLS. It returns the place of the
/// host.
fn elastic_options(
    engine: Engine,
    place: &str,
    parameters: &mut Parameters,
) -> Result<(ElasticOptions, String), String> {
    if engine != Engine::Elasticsearch {
        if parameters.api_key || parameters.cloud_id.is_some() {
            return Err("auth and cloud_id are valid only for elasticsearch.".to_owned());
        }
        return Ok((ElasticOptions::default(), place.to_owned()));
    }
    let Some(cloud_id) = parameters.cloud_id.take() else {
        return Ok((
            ElasticOptions {
                api_key: parameters.api_key,
                cloud_id: None,
            },
            place.to_owned(),
        ));
    };
    if !place.is_empty() {
        return Err(text::ELASTIC_CLOUD_ID_AND_HOST.to_owned());
    }
    if parameters.tls_mode.as_deref() == Some("disable") {
        return Err("A Cloud ID always uses TLS, so sslmode=disable is not valid.".to_owned());
    }
    let (host, port) = cloud_id_address(&cloud_id)?;
    parameters.tls_mode = Some("verify-full".to_owned());
    let place = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    Ok((
        ElasticOptions {
            api_key: parameters.api_key,
            cloud_id: Some(cloud_id),
        },
        place,
    ))
}

/// Reads the MongoDB part of a connection text. A text of another engine with MongoDB
/// parameters is refused.
fn mongodb_options(
    engine: Engine,
    srv: bool,
    place: &str,
    parameters: &mut Parameters,
) -> Result<MongoOptions, String> {
    if engine != Engine::Mongodb {
        if parameters.mongodb_tls.is_some() || !parameters.mongodb.is_empty() {
            return Err(format!(
                "tls and {} are valid only for mongodb.",
                MONGODB_PARAMS.join(", ")
            ));
        }
        return Ok(MongoOptions::default());
    }
    if place.contains(',') {
        return Err(text::MONGODB_ONE_HOST.to_owned());
    }
    if srv && split_port(place)?.1.is_some() {
        return Err("A mongodb+srv text has no port.".to_owned());
    }
    match parameters.mongodb_tls {
        Some(_) if parameters.tls_mode.is_some() => {
            return Err("Use tls or sslmode, not both.".to_owned());
        }
        Some(true) => parameters.tls_mode = Some("verify-full".to_owned()),
        Some(false) => parameters.tls_mode = Some("disable".to_owned()),
        // The SRV form uses TLS without a choice, as in the MongoDB drivers.
        None if srv && parameters.tls_mode.is_none() => {
            parameters.tls_mode = Some("verify-full".to_owned());
        }
        None => {}
    }
    let params = std::mem::take(&mut parameters.mongodb);
    mongodb_params(&params)?;
    Ok(MongoOptions { srv, params })
}
