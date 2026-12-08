//! The options that only one engine reads: MongoDB, Elasticsearch, HTTP, Kafka, and Databricks.

use serde::{Deserialize, Serialize};

use super::*;
use crate::text;

/// Returns true for a valid MongoDB database name: 1 to 63 bytes, without a space and
/// without `/\. "$*<>:|?`.
pub(super) fn mongodb_database(name: &str) -> bool {
    !name.is_empty()
        && name.len() < 64
        && !name
            .chars()
            .any(|c| c.is_control() || "/\\. \"$*<>:|?".contains(c))
}

/// Returns true for a valid keyspace name: 1 to 48 ASCII letters, digits, and `_`.
pub(super) fn cassandra_keyspace(name: &str) -> bool {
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
