//! `config.json`: the preferences and the connections of one scope.
//!
//! A file holds only the values that its scope declares. A load applies the
//! precedence of the plan: defaults, then the global file, then the project file.
//! A write reads the file again, takes a lock, and replaces the file in one step.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::error::Category;

use super::choices::{ExportChoices, ImportChoices};
use super::connection::{
    DEFAULT_BUSY_SECONDS, DEFAULT_IDLE_SECONDS, DEFAULT_POOL_LIMIT, DEFAULT_SQL_SECONDS,
    Definition, Source,
};
use super::file::{self, Expect};
use super::{Root, Scope, Store};
use crate::connector::duckdb::DuckdbTarget;
use crate::connector::sqlite::{SqliteTarget, file_source};
use crate::connector::target::{
    Address, ClientCertificate, DatabricksOptions, ElasticOptions, Engine, HttpAuth, HttpOptions,
    KafkaOptions, MongoOptions, NetworkTarget, Registry, Sasl, Tls, TlsFiles, cloud_id_address,
    consumer_group, http_header, mongodb_params, topic_filter, warehouse_id,
};
use crate::connector::tunnel;
use crate::input::{KeyboardMode, Keymap, SuggestionKeys};
use crate::text;

pub const VERSION: u32 = 1;
/// The default limit of the undo history of one console, in the conventional mode.
pub const DEFAULT_UNDO_LIMIT: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfigFile {
    pub version: u32,
    #[serde(default)]
    pub preferences: Preferences,
    #[serde(default)]
    pub connections: Vec<ConnectionEntry>,
}

impl ConfigFile {
    pub fn empty() -> Self {
        Self {
            version: VERSION,
            preferences: Preferences::default(),
            connections: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyboardName {
    Conventional,
    Vim,
}

/// The start opens the tabs of the last session unless a file says otherwise.
pub const DEFAULT_REOPEN_TABS: bool = true;
pub const DEFAULT_QUERY_HISTORY: bool = true;
pub const DEFAULT_FORMAT_JSON: bool = true;
/// A range result of PromQL or LogQL opens as a chart.
pub const DEFAULT_CHART_AUTO_OPEN: bool = true;
/// A plain read without its own limit receives `LIMIT` with the row cap.
pub const DEFAULT_CAP_IN_SQL: bool = true;
pub const DEFAULT_SHOW_SYSTEM_COMMANDS: bool = false;
/// A run of this time or more rings the bell at its end. The value 0 stops the bell.
pub const DEFAULT_BELL_AFTER_SECONDS: u64 = 10;
/// The instance opens its MCP endpoint unless a file says otherwise.
pub const DEFAULT_MCP: bool = true;
pub const DEFAULT_MCP_REMEMBER_CLIENTS: bool = true;

/// An access level of an MCP session. The names are the `access` values of `request_access`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentAccess {
    /// Reads, read-only queries, and edit proposals.
    Propose,
    /// Also direct edits in all consoles.
    Direct,
    /// Also database writes, with the existing run confirmations.
    #[default]
    Full,
}

impl AgentAccess {
    pub const ALL: [Self; 3] = [Self::Propose, Self::Direct, Self::Full];
}

/// What a new MCP session gets without a question. `Ask` shows the access request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentDefault {
    #[default]
    Ask,
    Propose,
    Direct,
    Full,
}

impl AgentDefault {
    pub const ALL: [Self; 4] = [Self::Ask, Self::Propose, Self::Direct, Self::Full];

    /// Returns the level that a new session gets without a question.
    pub fn access(self) -> Option<AgentAccess> {
        match self {
            Self::Ask => None,
            Self::Propose => Some(AgentAccess::Propose),
            Self::Direct => Some(AgentAccess::Direct),
            Self::Full => Some(AgentAccess::Full),
        }
    }
}

/// The MCP preferences, after the precedence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AgentSettings {
    /// False when the instance has no MCP endpoint.
    pub enabled: bool,
    pub default_access: AgentDefault,
    /// The highest level that a session can get.
    pub max_access: AgentAccess,
    /// False when each new session asks again, also for a known client.
    pub remember_clients: bool,
}

impl Default for AgentSettings {
    fn default() -> Self {
        Self {
            enabled: DEFAULT_MCP,
            default_access: AgentDefault::default(),
            max_access: AgentAccess::default(),
            remember_clients: DEFAULT_MCP_REMEMBER_CLIENTS,
        }
    }
}

/// The side of the screen that shows the explorer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExplorerSide {
    #[default]
    Left,
    Right,
}

/// The theme of the interface. `Auto` follows the terminal, and `Ansi` uses the colors
/// of the terminal profile. The other themes need a truecolor terminal. `Custom` names
/// a theme file of the `themes` folder; a missing file falls back to `Auto`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeName {
    #[default]
    Auto,
    Astrodark,
    Ansi,
    TokyoNight,
    CatppuccinMocha,
    CatppuccinLatte,
    Gruvbox,
    Nord,
    Dracula,
    OneDark,
    Monokai,
    SolarizedDark,
    SolarizedLight,
    GithubDark,
    RosePine,
    HighContrast,
    HighContrastLight,
    Everforest,
    Kanagawa,
    NightOwl,
    RosePineDawn,
    EverforestLight,
    Ember,
    /// The id of a theme file, without `.json`.
    Custom(String),
}

impl ThemeName {
    /// The built-in themes, in the order of the settings.
    pub const ALL: [Self; 23] = [
        Self::Auto,
        Self::Astrodark,
        Self::Ansi,
        Self::TokyoNight,
        Self::CatppuccinMocha,
        Self::CatppuccinLatte,
        Self::Gruvbox,
        Self::Nord,
        Self::Dracula,
        Self::OneDark,
        Self::Monokai,
        Self::SolarizedDark,
        Self::SolarizedLight,
        Self::GithubDark,
        Self::RosePine,
        Self::HighContrast,
        Self::HighContrastLight,
        Self::Everforest,
        Self::Kanagawa,
        Self::NightOwl,
        Self::RosePineDawn,
        Self::EverforestLight,
        Self::Ember,
    ];

    /// The id of a custom theme.
    pub fn custom_id(&self) -> Option<&str> {
        match self {
            Self::Custom(id) => Some(id),
            _ => None,
        }
    }
}

/// An icon that a connection shows in place of the icon of its database.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConnectionIcon {
    Warning,
    Skull,
    Radiation,
    Flag,
    Crown,
    Flask,
    Star,
    Diamond,
    Tools,
    Gear,
    Home,
    Heart,
    Snowflake,
    Check,
}

impl ConnectionIcon {
    /// The icons, in the order of the form.
    pub const ALL: [Self; 14] = [
        Self::Warning,
        Self::Skull,
        Self::Radiation,
        Self::Flag,
        Self::Crown,
        Self::Flask,
        Self::Star,
        Self::Diamond,
        Self::Tools,
        Self::Gear,
        Self::Home,
        Self::Heart,
        Self::Snowflake,
        Self::Check,
    ];
}

/// The symbol set of the interface. `Nerd` needs a Nerd Font in the terminal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IconName {
    #[default]
    Unicode,
    Nerd,
}

/// The `keymap` of a file: the keys of each action, for each keyboard mode.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keymaps {
    #[serde(default)]
    pub conventional: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub vim: BTreeMap<String, Vec<String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Preferences {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_completion: Option<super::ai::Preferences>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyboard_mode: Option<KeyboardName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_size: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_cap: Option<usize>,
    /// The `SCAN` that a Kafka read without its own `SCAN` gets. Missing means 100000.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_scan: Option<u64>,
    /// The messages of one batch of a Kafka read. Missing means 256.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch_messages: Option<u64>,
    /// The bytes of one batch of a Kafka read at most. Missing means 1 MiB.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cap_in_sql: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_budget_bytes: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo_limit_bytes: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keymap: Option<Keymaps>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<ThemeName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icons: Option<IconName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explorer_side: Option<ExplorerSide>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reopen_tabs: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query_history: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format_json: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart_auto_open: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_system_commands: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bell_after_seconds: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggestion_keys: Option<SuggestionKeys>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_default_access: Option<AgentDefault>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_max_access: Option<AgentAccess>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_remember_clients: Option<bool>,
    /// The choices of the export dialog. Only the global file holds them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub export: Option<ExportChoices>,
    /// The choices of the import dialog. Only the global file holds them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import: Option<ImportChoices>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KindName {
    Postgres,
    Mysql,
    Sqlite,
    Duckdb,
    Redis,
    Kafka,
    Databricks,
    Clickhouse,
    Libsql,
    Mongodb,
    Elasticsearch,
    Cassandra,
    Prometheus,
    Loki,
}

/// How an Elasticsearch connection sends its secret.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ElasticAuth {
    /// The user and the password, in HTTP Basic.
    #[default]
    Basic,
    /// The password field holds an API key.
    ApiKey,
}

impl KindName {
    /// Returns the engine of a network connection. SQLite and DuckDB have no engine.
    fn engine(self) -> Option<Engine> {
        match self {
            KindName::Postgres => Some(Engine::Postgres),
            KindName::Mysql => Some(Engine::MySql),
            KindName::Redis => Some(Engine::Redis),
            KindName::Kafka => Some(Engine::Kafka),
            KindName::Databricks => Some(Engine::Databricks),
            KindName::Clickhouse => Some(Engine::ClickHouse),
            KindName::Libsql => Some(Engine::Libsql),
            KindName::Mongodb => Some(Engine::Mongodb),
            KindName::Elasticsearch => Some(Engine::Elasticsearch),
            KindName::Cassandra => Some(Engine::Cassandra),
            KindName::Prometheus => Some(Engine::Prometheus),
            KindName::Loki => Some(Engine::Loki),
            KindName::Sqlite | KindName::Duckdb => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CredentialName {
    Vault,
    Session,
    GlobalPlainText,
    #[default]
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TlsMode {
    Verify,
    Disabled,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TlsEntry {
    pub mode: TlsMode,
    #[serde(default)]
    pub ca_file: Option<String>,
    #[serde(default)]
    pub client_cert: Option<String>,
    #[serde(default)]
    pub client_key: Option<String>,
}

/// The Schema Registry of a Kafka connection. The password stays in the system vault.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RegistryEntry {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
}

/// The keys of the bucket that a DuckDB connection reads. The secret key stays in the
/// system vault.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct StorageEntry {
    pub access_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PoolEntry {
    pub max_connections: usize,
}

impl Default for PoolEntry {
    fn default() -> Self {
        Self {
            max_connections: DEFAULT_POOL_LIMIT,
        }
    }
}

fn default_sql_timeout() -> Option<u64> {
    Some(DEFAULT_SQL_SECONDS)
}

fn default_idle_timeout() -> Option<u64> {
    Some(DEFAULT_IDLE_SECONDS)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ConnectionEntry {
    pub id: String,
    pub name: String,
    pub kind: KindName,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub database: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default)]
    pub credential: CredentialName,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// The keys of the bucket of a DuckDB connection that reads a file at a URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage: Option<StorageEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreign_keys: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub busy_timeout_millis: Option<u64>,
    #[serde(default)]
    pub read_only: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub production: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls: Option<TlsEntry>,
    #[serde(default)]
    pub pool: PoolEntry,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connect_timeout_seconds: Option<u64>,
    /// A missing value means the default. A `null` value means no time limit.
    #[serde(default = "default_sql_timeout")]
    pub sql_timeout_seconds: Option<u64>,
    /// A missing value means the default. A `null` value keeps the idle sessions open.
    #[serde(default = "default_idle_timeout")]
    pub idle_timeout_seconds: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<ThemeName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<ConnectionIcon>,
    /// The folder of the connection in the explorer. Missing puts it at the top level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// The schemas, or the Redis databases, that the explorer shows. Empty shows all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub schemas: Vec<String>,
    /// The SASL mechanism of a Kafka connection with a user. Missing means SCRAM-SHA-512.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sasl: Option<Sasl>,
    /// The Schema Registry of a Kafka connection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema_registry: Option<RegistryEntry>,
    /// The consumer group id of the Kafka reads. Missing means `sqln-read`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consumer_group: Option<String>,
    /// The patterns of the topics that a Kafka catalog shows. Empty shows all topics.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub topics: Vec<String>,
    /// The most messages that a Kafka read without its own `SCAN` examines. Missing keeps
    /// `maxScan` of the preferences.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_scan: Option<u64>,
    /// The messages of one batch of a Kafka read, which one blocking task examines.
    /// Missing means 256.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch_messages: Option<u64>,
    /// The bytes of one batch of a Kafka read at most. Missing means 1 MiB.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch_bytes: Option<u64>,
    /// The SQL warehouse id of a Databricks connection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warehouse: Option<String>,
    /// The SRV form of a MongoDB connection: the host has SRV records, without a port.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub srv: bool,
    /// The driver parameters of a MongoDB connection, such as `authSource`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub mongodb_options: BTreeMap<String, String>,
    /// How an Elasticsearch connection sends its secret. Missing means `basic`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elastic_auth: Option<ElasticAuth>,
    /// The Elastic Cloud ID of an Elasticsearch connection. It gives the host and the
    /// port, so it wins over `host` and `port`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud_id: Option<String>,
    /// How a Prometheus connection sends its secret. Missing means `basic`.
    #[serde(default, rename = "promAuth", skip_serializing_if = "Option::is_none")]
    pub http_auth: Option<HttpAuth>,
    /// A free header of a Prometheus connection, as `Name: value`.
    #[serde(
        default,
        rename = "promHeader",
        skip_serializing_if = "Option::is_none"
    )]
    pub http_header: Option<String>,
    /// How a Loki connection sends its secret. Missing means `basic`.
    #[serde(default, rename = "lokiAuth", skip_serializing_if = "Option::is_none")]
    pub loki_auth: Option<HttpAuth>,
    /// A free header of a Loki connection, as `Name: value`.
    #[serde(
        default,
        rename = "lokiHeader",
        skip_serializing_if = "Option::is_none"
    )]
    pub loki_header: Option<String>,
    /// The command that runs before a network connection. It forwards the port of
    /// `SQLN_LOCAL_PORT` to the database.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_connect: Option<String>,
}

/// The configuration of a scope that cannot load. The text names the file, and the
/// position of the error when the file has one. It never holds a secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigError {
    pub file: PathBuf,
    pub message: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.file.display(), self.message)
    }
}

/// A connection of a file, with its place.
#[derive(Clone, Debug)]
pub struct Stored {
    pub scope: Scope,
    pub id: String,
    pub definition: Definition,
    pub credential: CredentialName,
}

/// The configuration of both scopes, after the precedence.
#[derive(Debug)]
pub struct Config {
    pub ai_completion: super::ai::Preferences,
    pub keyboard: KeyboardMode,
    pub page_size: Option<usize>,
    pub row_cap: Option<usize>,
    /// The `SCAN` that a Kafka read without its own `SCAN` gets.
    pub max_scan: Option<u64>,
    /// The messages and the bytes of one batch of a Kafka read, for a connection that
    /// sets neither.
    pub batch_messages: Option<u64>,
    pub batch_bytes: Option<u64>,
    /// True when a plain read without its own limit receives `LIMIT` with the row cap.
    pub cap_in_sql: bool,
    pub budget_bytes: Option<usize>,
    /// The limit of the undo history of one console, in the conventional mode.
    pub undo_limit_bytes: usize,
    pub keymap: Keymap,
    pub theme: Option<ThemeName>,
    pub icons: Option<IconName>,
    pub explorer_side: ExplorerSide,
    /// True when the start opens the tabs of the last session.
    pub reopen_tabs: bool,
    /// True when each statement of a console goes to the history file.
    pub query_history: bool,
    /// True when the value window opens a JSON value in its formatted form.
    pub format_json: bool,
    /// True when a range result of PromQL or LogQL opens as a chart.
    pub chart_auto_open: bool,
    /// True when Messages shows internal and shared commands.
    pub show_system_commands: bool,
    /// A run of this time or more rings the bell at its end. The value 0 stops the bell.
    pub bell_after_seconds: u64,
    /// The keys that accept a suggestion.
    pub suggestion_keys: SuggestionKeys,
    pub agent: AgentSettings,
    /// The last choices of the export dialog.
    pub export: ExportChoices,
    /// The last choices of the import dialog.
    pub import: ImportChoices,
    /// The global connections first, then the project connections.
    pub connections: Vec<Stored>,
}

/// The result of a load. The hashes let the application find a later change of the
/// files, even when the load failed.
#[derive(Debug)]
pub struct Loaded {
    pub hashes: Vec<(Scope, Option<u64>)>,
    pub config: Result<Config, ConfigError>,
}

/// Writes the error of the JSON reader without the values that it saw.
fn describe(error: &serde_json::Error) -> String {
    let place = format!("line {}, column {}", error.line(), error.column());
    let text = error.to_string();
    let text = text
        .rsplit_once(" at line ")
        .map_or(text.as_str(), |(start, _)| start);
    let wrong_value = text.starts_with("invalid type") || text.starts_with("invalid value");
    let what = match error.classify() {
        Category::Io => "The file cannot be read.",
        Category::Eof => "The file ends too soon.",
        Category::Data if wrong_value => "A value has the wrong type or an invalid value.",
        Category::Data | Category::Syntax => text,
    };
    format!("{what} ({place})")
}

fn validate(file: &ConfigFile, scope: Scope) -> Result<(), String> {
    if file.version != VERSION {
        return Err(format!("The version must be {VERSION}."));
    }
    let preferences = &file.preferences;
    for (name, value) in [
        ("pageSize", preferences.page_size),
        ("rowCap", preferences.row_cap),
        ("gridBudgetBytes", preferences.grid_budget_bytes),
        ("undoLimitBytes", preferences.undo_limit_bytes),
    ] {
        if value == Some(0) {
            return Err(format!("{name} needs 1 or more."));
        }
    }
    if preferences.max_scan == Some(0) {
        return Err("maxScan needs 1 or more.".to_owned());
    }
    if preferences.batch_messages == Some(0) || preferences.batch_bytes == Some(0) {
        return Err("batchMessages and batchBytes need 1 or more.".to_owned());
    }
    if let Some(export) = &preferences.export {
        if scope == Scope::Project {
            return Err("export is valid only in the global file.".to_owned());
        }
        if export.batch == 0 {
            return Err("export.batch needs 1 or more.".to_owned());
        }
    }
    if let Some(import) = &preferences.import {
        if scope == Scope::Project {
            return Err("import is valid only in the global file.".to_owned());
        }
        if import.batch == 0 {
            return Err("import.batch needs 1 or more.".to_owned());
        }
        if import.record_mib == 0 {
            return Err("import.recordMib needs 1 or more.".to_owned());
        }
    }
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    for entry in &file.connections {
        let name = entry.name.trim().to_lowercase();
        if entry.id.trim().is_empty() || name.is_empty() {
            return Err("A connection needs an id and a name.".to_owned());
        }
        if !ids.insert(entry.id.clone()) {
            return Err(format!("Two connections use the id {}.", entry.id));
        }
        if !names.insert(name) {
            return Err(format!("Two connections use the name {}.", entry.name));
        }
        validate_entry(entry, scope)
            .map_err(|reason| format!("Connection {}: {reason}", entry.name))?;
    }
    Ok(())
}

/// A folder of the explorer. Each folder belongs to the file of one scope.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FolderRef {
    pub scope: Scope,
    pub name: String,
}

/// Returns the reason that a folder name is not valid.
pub fn folder_error(name: &str) -> Option<&'static str> {
    if name.trim().is_empty() {
        Some("A folder needs a name.")
    } else if name.trim() != name {
        Some("A folder name cannot start or end with a space.")
    } else if name.chars().any(char::is_control) {
        Some("A folder name cannot hold control characters.")
    } else {
        None
    }
}

fn non_empty(value: Option<&String>) -> bool {
    value.is_some_and(|text| !text.trim().is_empty())
}

fn validate_entry(entry: &ConnectionEntry, scope: Scope) -> Result<(), String> {
    if entry.credential == CredentialName::GlobalPlainText && scope == Scope::Project {
        return Err("globalPlainText is valid only in the global file.".to_owned());
    }
    if entry.pool.max_connections == 0 {
        return Err("pool.maxConnections needs 1 or more.".to_owned());
    }
    if [
        entry.sql_timeout_seconds,
        entry.connect_timeout_seconds,
        entry.idle_timeout_seconds,
    ]
    .contains(&Some(0))
    {
        return Err("A timeout needs 1 or more seconds.".to_owned());
    }
    if let Some(error) = entry.folder.as_deref().and_then(folder_error) {
        return Err(format!("folder: {error}"));
    }
    if let Some(command) = &entry.pre_connect {
        let Some(engine) = entry.kind.engine() else {
            return Err("preConnect is valid only for network connections.".to_owned());
        };
        let host = entry
            .cloud_id
            .as_deref()
            .and_then(|cloud_id| cloud_id_address(cloud_id).ok())
            .map(|(host, _)| host)
            .or_else(|| entry.host.clone())
            .unwrap_or_default();
        tunnel::check(command, engine, &host).map_err(|error| format!("preConnect: {error}"))?;
    }
    match entry.kind.engine() {
        None => {
            if !non_empty(entry.file.as_ref()) {
                return Err(match entry.kind {
                    KindName::Duckdb => "A DuckDB connection needs a file.".to_owned(),
                    _ => "A SQLite connection needs a file.".to_owned(),
                });
            }
            if entry.kind == KindName::Duckdb
                && let Err(reason) =
                    crate::connector::duckdb::file_source(entry.file.as_deref().unwrap_or_default())
            {
                return Err(format!("file: {reason}"));
            }
            if let Some(storage) = &entry.storage {
                let bucket = matches!(
                    crate::connector::duckdb::file_source(entry.file.as_deref().unwrap_or_default()),
                    Ok(crate::connector::duckdb::DuckdbSource::DataUrl(ref url)) if url.scheme.is_bucket()
                );
                if !bucket {
                    return Err(
                        "storage: Only a DuckDB connection with an s3, gs, or azure URL takes storage keys."
                            .to_owned(),
                    );
                }
                if storage.access_key.trim().is_empty() {
                    return Err("storage: The access key is empty.".to_owned());
                }
            }
        }
        Some(engine) => {
            // A Cloud ID gives the host of an Elasticsearch connection.
            let has_host = non_empty(entry.host.as_ref()) || non_empty(entry.cloud_id.as_ref());
            if !has_host || (engine.needs_user() && !non_empty(entry.username.as_ref())) {
                return Err("A network connection needs host and username.".to_owned());
            }
            if entry
                .database
                .as_deref()
                .is_some_and(|name| !name.is_empty() && !engine.accepts_database(name))
            {
                return Err(engine.database_error().to_owned());
            }
            if matches!(engine, Engine::Kafka | Engine::Libsql) && !entry.schemas.is_empty() {
                return Err(format!("A {} connection has no schemas.", engine.label()));
            }
            if engine != Engine::Kafka
                && (entry.sasl.is_some()
                    || entry.schema_registry.is_some()
                    || entry.consumer_group.is_some()
                    || !entry.topics.is_empty()
                    || entry.max_scan.is_some()
                    || entry.batch_messages.is_some()
                    || entry.batch_bytes.is_some())
            {
                return Err(
                    "sasl, schemaRegistry, consumerGroup, topics, maxScan, batchMessages, and batchBytes are valid only for kafka."
                        .to_owned(),
                );
            }
            if entry.max_scan == Some(0) {
                return Err(format!("maxScan: {}", crate::text::KAFKA_BAD_MAX_SCAN));
            }
            if entry.batch_messages == Some(0) || entry.batch_bytes == Some(0) {
                return Err("batchMessages and batchBytes need 1 or more.".to_owned());
            }
            if engine != Engine::Mongodb && (entry.srv || !entry.mongodb_options.is_empty()) {
                return Err("srv and mongodbOptions are valid only for mongodb.".to_owned());
            }
            let mongodb: Vec<(String, String)> = entry
                .mongodb_options
                .iter()
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect();
            mongodb_params(&mongodb).map_err(|message| format!("mongodbOptions: {message}"))?;
            if engine != Engine::Elasticsearch
                && (entry.elastic_auth.is_some() || entry.cloud_id.is_some())
            {
                return Err("elasticAuth and cloudId are valid only for elasticsearch.".to_owned());
            }
            if engine != Engine::Prometheus
                && (entry.http_auth.is_some() || entry.http_header.is_some())
            {
                return Err("promAuth and promHeader are valid only for prometheus.".to_owned());
            }
            if engine != Engine::Loki && (entry.loki_auth.is_some() || entry.loki_header.is_some())
            {
                return Err("lokiAuth and lokiHeader are valid only for loki.".to_owned());
            }
            for (key, header) in [
                ("promHeader", entry.http_header.as_ref()),
                ("lokiHeader", entry.loki_header.as_ref()),
            ] {
                if let Some(header) = header {
                    http_header(header).map_err(|message| format!("{key}: {message}"))?;
                }
            }
            if let Some(cloud_id) = &entry.cloud_id {
                cloud_id_address(cloud_id).map_err(|message| format!("cloudId: {message}"))?;
                if entry
                    .tls
                    .as_ref()
                    .is_some_and(|tls| tls.mode == TlsMode::Disabled)
                {
                    return Err(
                        "cloudId always uses TLS, so tls.mode cannot be disabled.".to_owned()
                    );
                }
            }
            match (engine, entry.warehouse.as_deref()) {
                (Engine::Databricks, warehouse) => {
                    warehouse_id(warehouse.unwrap_or_default())
                        .map_err(|message| format!("warehouse: {message}"))?;
                }
                (_, Some(_)) => return Err("warehouse is valid only for databricks.".to_owned()),
                (_, None) => {}
            }
            consumer_group(entry.consumer_group.as_deref().unwrap_or_default())
                .map_err(|message| format!("consumerGroup: {message}"))?;
            // Each item is one pattern, so an item with a comma, a space, a control
            // character, or `!` alone is refused.
            for pattern in &entry.topics {
                if topic_filter(pattern).ok().as_deref() != Some(std::slice::from_ref(pattern)) {
                    return Err(format!("topics: {}", crate::text::KAFKA_BAD_TOPICS));
                }
            }
            if !engine.accepts_socket()
                && entry
                    .host
                    .as_deref()
                    .is_some_and(|host| host.starts_with('/'))
            {
                return Err(crate::text::socket_refused(engine.label()));
            }
            if let Some(registry) = &entry.schema_registry
                && !registry.url.starts_with("http://")
                && !registry.url.starts_with("https://")
            {
                return Err("schemaRegistry.url must start with http:// or https://.".to_owned());
            }
            if entry
                .schemas
                .iter()
                .any(|name| !engine.accepts_database(name))
            {
                return Err(match engine {
                    Engine::Redis => "Each Redis database in schemas must be a number.".to_owned(),
                    _ => format!("schemas: {}", engine.database_error()),
                });
            }
            if let Some(tls) = &entry.tls
                && tls.mode == TlsMode::Disabled
                && (tls.ca_file.is_some() || tls.client_cert.is_some() || tls.client_key.is_some())
            {
                return Err("TLS files need a connection with TLS.".to_owned());
            }
            let client = entry
                .tls
                .as_ref()
                .map(|tls| (&tls.client_cert, &tls.client_key));
            if client.is_some_and(|(cert, key)| cert.is_some() != key.is_some()) {
                return Err("A client certificate needs clientCert and clientKey.".to_owned());
            }
        }
    }
    Ok(())
}

fn seconds(value: Option<u64>) -> Option<Duration> {
    value.map(Duration::from_secs)
}

/// Builds the definition of a validated entry. `base` is the folder of the scope.
pub fn to_definition(entry: &ConnectionEntry, base: PathBuf) -> Definition {
    let source = match entry.kind.engine() {
        None if entry.kind == KindName::Duckdb => {
            let file = entry.file.clone().unwrap_or_default();
            // The validation refused a bad URL, so this path is only a guard.
            let source = crate::connector::duckdb::file_source(&file).unwrap_or_else(|_| {
                crate::connector::duckdb::DuckdbSource::File(PathBuf::from(file))
            });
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
            Source::Duckdb(target)
        }
        None => {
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
            Source::Sqlite(target)
        }
        Some(engine) => {
            let cloud = entry
                .cloud_id
                .as_deref()
                .and_then(|cloud_id| cloud_id_address(cloud_id).ok());
            let host = entry.host.clone().unwrap_or_default();
            let address = if let Some((host, port)) = cloud {
                Address::Tcp { host, port }
            } else if host.starts_with('/') {
                Address::Socket(PathBuf::from(host))
            } else {
                Address::Tcp {
                    host,
                    port: entry.port.unwrap_or(engine.default_port()),
                }
            };
            let tls = match &entry.tls {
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
            };
            Source::Network(NetworkTarget {
                engine,
                address,
                user: entry.username.clone().unwrap_or_default(),
                password: None,
                database: entry.database.clone().filter(|name| !name.is_empty()),
                tls,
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
                    params: entry
                        .mongodb_options
                        .iter()
                        .map(|(name, value)| (name.clone(), value.clone()))
                        .collect(),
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
            })
        }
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
}

fn path_text(path: &std::path::Path) -> String {
    path.display().to_string()
}

/// Builds the entry of a definition. The password never goes to the entry.
pub fn to_entry(id: &str, definition: &Definition) -> ConnectionEntry {
    let mut entry = ConnectionEntry {
        id: id.to_owned(),
        name: definition.name.clone(),
        kind: KindName::Sqlite,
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
    };
    match &definition.source {
        Source::Sqlite(target) => {
            entry.kind = KindName::Sqlite;
            entry.file = Some(match &target.source {
                crate::connector::sqlite::SqliteSource::File(path) => path_text(path),
                crate::connector::sqlite::SqliteSource::Memory => ":memory:".to_owned(),
            });
            entry.foreign_keys = target.foreign_keys;
            entry.busy_timeout_millis =
                Some(u64::try_from(target.busy_timeout.as_millis()).unwrap_or(u64::MAX));
        }
        Source::Duckdb(target) => {
            entry.kind = KindName::Duckdb;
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
        }
        Source::Network(target) => {
            entry.kind = match target.engine {
                Engine::Postgres => KindName::Postgres,
                Engine::MySql => KindName::Mysql,
                Engine::Redis => KindName::Redis,
                Engine::Kafka => KindName::Kafka,
                Engine::Databricks => KindName::Databricks,
                Engine::ClickHouse => KindName::Clickhouse,
                Engine::Libsql => KindName::Libsql,
                Engine::Mongodb => KindName::Mongodb,
                Engine::Elasticsearch => KindName::Elasticsearch,
                Engine::Cassandra => KindName::Cassandra,
                Engine::Prometheus => KindName::Prometheus,
                Engine::Loki => KindName::Loki,
            };
            if target.engine == Engine::Elasticsearch {
                entry.elastic_auth = target.elastic.api_key.then_some(ElasticAuth::ApiKey);
                entry.cloud_id.clone_from(&target.elastic.cloud_id);
            }
            if target.engine == Engine::Prometheus || target.engine == Engine::Loki {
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
            if target.engine == Engine::Mongodb {
                entry.srv = target.mongodb.srv;
                entry.mongodb_options = target.mongodb.params.iter().cloned().collect();
            }
            if target.engine == Engine::Databricks {
                entry.warehouse = Some(target.databricks.warehouse.clone());
            }
            if target.engine == Engine::Kafka {
                entry.sasl = Some(target.kafka.sasl);
                entry.schema_registry =
                    target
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
            // Without a `tls` object, the connection uses the automatic mode.
            entry.tls = match &target.tls {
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
            };
            if target.password.is_some() {
                entry.credential = CredentialName::Session;
            }
        }
    }
    entry
}

/// Reads one file. A missing file is an empty configuration.
fn read_scope(root: &Root, scope: Scope) -> (Option<u64>, Result<ConfigFile, ConfigError>) {
    let path = root.config_file();
    let error = |message: String| ConfigError {
        file: path.clone(),
        message,
    };
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(read) if read.kind() == std::io::ErrorKind::NotFound => {
            return (None, Ok(ConfigFile::empty()));
        }
        Err(_) => return (None, Err(error("The file cannot be read.".to_owned()))),
    };
    let hash = Some(file::hash(&bytes));
    let parsed = serde_json::from_slice::<ConfigFile>(&bytes)
        .map_err(|failure| describe(&failure))
        .and_then(|config| validate(&config, scope).map(|()| config))
        .map_err(error);
    (hash, parsed)
}

fn keymap_overrides(preferences: &Preferences, mode: KeyboardMode) -> HashMap<String, Vec<String>> {
    let keymaps = preferences.keymap.clone().unwrap_or_default();
    let section = if mode == KeyboardMode::Vim {
        keymaps.vim
    } else {
        keymaps.conventional
    };
    section.into_iter().collect()
}

fn combined_overrides(
    global: &Preferences,
    project: Option<&Preferences>,
    mode: KeyboardMode,
) -> HashMap<String, Vec<String>> {
    let mut overrides = keymap_overrides(global, mode);
    if let Some(project) = project {
        overrides.extend(keymap_overrides(project, mode));
    }
    overrides
}

/// Checks both modes before the settings dialog writes a file.
pub fn validate_keymaps(global: &Preferences, project: Option<&Preferences>) -> Result<(), String> {
    for (mode, name) in [
        (KeyboardMode::Conventional, "Conventional"),
        (KeyboardMode::Vim, "Vim"),
    ] {
        for (scope, preferences) in [("Global", Some(global)), ("Project", project)] {
            if let Some(preferences) = preferences {
                Keymap::with_overrides(mode, &keymap_overrides(preferences, mode))
                    .map_err(|message| format!("{name} {scope}: {message}"))?;
            }
        }
        Keymap::with_overrides(mode, &combined_overrides(global, project, mode))
            .map_err(|message| format!("{name} Global + Project: {message}"))?;
    }
    Ok(())
}

fn keyboard_of(preferences: &Preferences) -> Option<KeyboardMode> {
    preferences.keyboard_mode.map(|name| match name {
        KeyboardName::Conventional => KeyboardMode::Conventional,
        KeyboardName::Vim => KeyboardMode::Vim,
    })
}

/// Finds the saved connection with a name. The case of the name has no effect, and a
/// scope limits the search. The error is the reason that the user reads.
pub fn find_connection<'a>(
    config: &'a Config,
    name: &str,
    scope: Option<Scope>,
) -> Result<&'a Stored, &'static str> {
    let name = name.to_lowercase();
    let mut matches = config.connections.iter().filter(|stored| {
        stored.definition.name.to_lowercase() == name
            && scope.is_none_or(|scope| scope == stored.scope)
    });
    let stored = matches.next().ok_or(text::CONNECTION_NOT_FOUND)?;
    if matches.next().is_some() {
        return Err(text::CONNECTION_AMBIGUOUS);
    }
    Ok(stored)
}

/// Loads both scopes. The project declares only the values that it changes.
pub fn load(store: &Store) -> Loaded {
    let mut hashes = Vec::new();
    let mut files = Vec::new();
    for (scope, root) in store.scopes() {
        let (hash, result) = read_scope(root, scope);
        hashes.push((scope, hash));
        files.push((scope, root, result));
    }
    let config = combine(files);
    Loaded { hashes, config }
}

fn combine(
    files: Vec<(Scope, &Root, Result<ConfigFile, ConfigError>)>,
) -> Result<Config, ConfigError> {
    let mut parsed = Vec::new();
    for (scope, root, result) in files {
        parsed.push((scope, root, result?));
    }
    let global = &parsed[0].2.preferences;
    let project = parsed.get(1).map(|(_, _, file)| &file.preferences);
    let pick = |value: fn(&Preferences) -> Option<usize>| {
        project.and_then(value).or_else(|| value(global))
    };
    let keyboard = project
        .and_then(keyboard_of)
        .or_else(|| keyboard_of(global))
        .unwrap_or(KeyboardMode::Conventional);
    // Each file must hold a valid map alone, so that the error names its file.
    for (_, root, file) in &parsed {
        Keymap::with_overrides(keyboard, &keymap_overrides(&file.preferences, keyboard)).map_err(
            |message| ConfigError {
                file: root.config_file(),
                message,
            },
        )?;
    }
    let overrides = combined_overrides(global, project, keyboard);
    let last_file = parsed
        .last()
        .map(|(_, root, _)| root.config_file())
        .unwrap_or_default();
    let keymap = Keymap::with_overrides(keyboard, &overrides).map_err(|message| ConfigError {
        file: last_file,
        message,
    })?;
    // The batch of a Kafka connection that sets none of it comes from the preferences.
    let batch_messages = project
        .and_then(|preferences| preferences.batch_messages)
        .or(global.batch_messages);
    let batch_bytes = project
        .and_then(|preferences| preferences.batch_bytes)
        .or(global.batch_bytes);
    let connections = parsed
        .iter()
        .flat_map(|(scope, root, file)| {
            file.connections.iter().map(|entry| {
                let mut definition = to_definition(entry, root.base.clone());
                if let Source::Network(target) = &mut definition.source {
                    target.kafka.batch_messages = target.kafka.batch_messages.or(batch_messages);
                    target.kafka.batch_bytes = target.kafka.batch_bytes.or(batch_bytes);
                }
                Stored {
                    scope: *scope,
                    id: entry.id.clone(),
                    definition,
                    credential: entry.credential,
                }
            })
        })
        .collect();
    Ok(Config {
        ai_completion: super::ai::Preferences::resolve(
            global.ai_completion.as_ref(),
            project.and_then(|p| p.ai_completion.as_ref()),
        ),
        keyboard,
        page_size: pick(|preferences| preferences.page_size),
        row_cap: pick(|preferences| preferences.row_cap),
        max_scan: project
            .and_then(|preferences| preferences.max_scan)
            .or(global.max_scan),
        batch_messages,
        batch_bytes,
        cap_in_sql: project
            .and_then(|preferences| preferences.cap_in_sql)
            .or(global.cap_in_sql)
            .unwrap_or(DEFAULT_CAP_IN_SQL),
        budget_bytes: pick(|preferences| preferences.grid_budget_bytes),
        undo_limit_bytes: pick(|preferences| preferences.undo_limit_bytes)
            .unwrap_or(DEFAULT_UNDO_LIMIT),
        keymap,
        theme: project
            .and_then(|preferences| preferences.theme.clone())
            .or_else(|| global.theme.clone()),
        icons: project
            .and_then(|preferences| preferences.icons)
            .or(global.icons),
        explorer_side: project
            .and_then(|preferences| preferences.explorer_side)
            .or(global.explorer_side)
            .unwrap_or_default(),
        reopen_tabs: project
            .and_then(|preferences| preferences.reopen_tabs)
            .or(global.reopen_tabs)
            .unwrap_or(DEFAULT_REOPEN_TABS),
        query_history: project
            .and_then(|preferences| preferences.query_history)
            .or(global.query_history)
            .unwrap_or(DEFAULT_QUERY_HISTORY),
        format_json: project
            .and_then(|preferences| preferences.format_json)
            .or(global.format_json)
            .unwrap_or(DEFAULT_FORMAT_JSON),
        chart_auto_open: project
            .and_then(|preferences| preferences.chart_auto_open)
            .or(global.chart_auto_open)
            .unwrap_or(DEFAULT_CHART_AUTO_OPEN),
        show_system_commands: project
            .and_then(|preferences| preferences.show_system_commands)
            .or(global.show_system_commands)
            .unwrap_or(DEFAULT_SHOW_SYSTEM_COMMANDS),
        bell_after_seconds: project
            .and_then(|preferences| preferences.bell_after_seconds)
            .or(global.bell_after_seconds)
            .unwrap_or(DEFAULT_BELL_AFTER_SECONDS),
        suggestion_keys: project
            .and_then(|preferences| preferences.suggestion_keys)
            .or(global.suggestion_keys)
            .unwrap_or_default(),
        agent: AgentSettings {
            enabled: project
                .and_then(|preferences| preferences.mcp)
                .or(global.mcp)
                .unwrap_or(DEFAULT_MCP),
            default_access: project
                .and_then(|preferences| preferences.mcp_default_access)
                .or(global.mcp_default_access)
                .unwrap_or_default(),
            max_access: project
                .and_then(|preferences| preferences.mcp_max_access)
                .or(global.mcp_max_access)
                .unwrap_or_default(),
            remember_clients: project
                .and_then(|preferences| preferences.mcp_remember_clients)
                .or(global.mcp_remember_clients)
                .unwrap_or(DEFAULT_MCP_REMEMBER_CLIENTS),
        },
        export: global.export.clone().unwrap_or_default(),
        import: global.import.clone().unwrap_or_default(),
        connections,
    })
}

/// A change of the connections of one file.
pub enum Change {
    Upsert(Box<ConnectionEntry>),
    Remove(String),
    /// The new order of the connections, each with its folder. The connections that the
    /// list does not name stay after them, in the order of the file. `base` holds the
    /// folders before the change: only a folder that differs from `base` changes, so a
    /// folder that another program changed stays.
    Arrange {
        order: Vec<(String, Option<String>)>,
        base: Vec<(String, Option<String>)>,
    },
}

/// Applies a change to the file of a scope. It reads the file again under a lock,
/// so that a change of another instance stays. It returns the hash of the new file.
pub fn change_connections(root: &Root, scope: Scope, change: Change) -> Result<u64, String> {
    change_file(root, scope, None, |config| {
        match change {
            Change::Upsert(entry) => {
                match config
                    .connections
                    .iter_mut()
                    .find(|item| item.id == entry.id)
                {
                    Some(item) => *item = *entry,
                    None => config.connections.push(*entry),
                }
            }
            Change::Remove(id) => config.connections.retain(|item| item.id != id),
            Change::Arrange { order, base } => arrange(&mut config.connections, &order, &base),
        }
        Ok(())
    })
}

/// Writes a change of a connection that started from `base`. Only the values that differ
/// from `base` change, so a value that another program changed stays. A value that both
/// changed, or an entry that another program removed, refuses the save. It returns the
/// hash of the new file and the entry that the file holds now.
pub fn merge_connection(
    root: &Root,
    scope: Scope,
    base: &ConnectionEntry,
    entry: &ConnectionEntry,
) -> Result<(u64, ConnectionEntry), String> {
    let refused = || text::CONNECTION_CHANGED_OUTSIDE.to_owned();
    let json = |entry: &ConnectionEntry| match serde_json::to_value(entry) {
        Ok(serde_json::Value::Object(map)) => Ok(map),
        _ => Err(refused()),
    };
    let mut written = None;
    let hash = change_file(root, scope, None, |config| {
        let item = config
            .connections
            .iter_mut()
            .find(|item| item.id == entry.id)
            .ok_or_else(refused)?;
        let mut merged = json(item)?;
        merge_values(&mut merged, &json(base)?, &json(entry)?).map_err(|()| refused())?;
        *item = serde_json::from_value(serde_json::Value::Object(merged))
            .map_err(|error| error.to_string())?;
        written = Some(item.clone());
        Ok(())
    })?;
    written.map(|entry| (hash, entry)).ok_or_else(refused)
}

type JsonMap = serde_json::Map<String, serde_json::Value>;

/// Puts into `file` each value of `new` that differs from `base`. A missing key is a
/// missing value. An object merges key by key. A value of `file` that differs from both
/// gives an error.
fn merge_values(file: &mut JsonMap, base: &JsonMap, new: &JsonMap) -> Result<(), ()> {
    let keys: std::collections::BTreeSet<&String> = base.keys().chain(new.keys()).collect();
    for key in keys {
        let (old, wanted) = (base.get(key), new.get(key));
        if old == wanted {
            continue;
        }
        if let (
            Some(serde_json::Value::Object(old)),
            Some(serde_json::Value::Object(wanted)),
            Some(serde_json::Value::Object(found)),
        ) = (old, wanted, file.get_mut(key))
        {
            merge_values(found, old, wanted)?;
            continue;
        }
        let found = file.get(key);
        if found != old && found != wanted {
            return Err(());
        }
        match wanted {
            Some(value) => file.insert(key.clone(), value.clone()),
            None => file.remove(key),
        };
    }
    Ok(())
}

/// Puts the named entries first, in the order of the list. An entry takes the folder of
/// the list only when that folder differs from `base`.
fn arrange(
    entries: &mut Vec<ConnectionEntry>,
    order: &[(String, Option<String>)],
    base: &[(String, Option<String>)],
) {
    let mut rest = std::mem::take(entries);
    for (id, folder) in order {
        if let Some(index) = rest.iter().position(|entry| entry.id == *id) {
            let mut entry = rest.remove(index);
            let moved = base
                .iter()
                .find(|(item, _)| item == id)
                .is_none_or(|(_, old)| old != folder);
            if moved {
                entry.folder.clone_from(folder);
            }
            entries.push(entry);
        }
    }
    entries.append(&mut rest);
}

/// Reads the preferences that the file of a scope declares.
pub fn preferences(root: &Root, scope: Scope) -> Result<Preferences, String> {
    preferences_and_hash(root, scope).map(|(preferences, _)| preferences)
}

/// Reads the preferences of a scope and the hash of its file. A missing file has no hash.
pub fn preferences_and_hash(
    root: &Root,
    scope: Scope,
) -> Result<(Preferences, Option<u64>), String> {
    let (hash, result) = read_scope(root, scope);
    result
        .map(|config| (config.preferences, hash))
        .map_err(|error| error.to_string())
}

/// Replaces the preferences of a scope. `known` is the hash of the file that the values
/// came from, so a change by another program is refused, not lost. It returns the hash
/// of the new file.
pub fn change_preferences(
    root: &Root,
    scope: Scope,
    preferences: Preferences,
    known: Option<u64>,
) -> Result<u64, String> {
    change_file(root, scope, Some(known), |config| {
        config.preferences = preferences;
        Ok(())
    })
}

/// Writes the choices of the import dialog. The other values of the file stay.
pub fn change_import(root: &Root, import: ImportChoices) -> Result<u64, String> {
    change_file(root, Scope::Global, None, |config| {
        config.preferences.import = Some(import);
        Ok(())
    })
}

/// Writes the choices of the export dialog. The other values of the file stay.
pub fn change_export(root: &Root, export: ExportChoices) -> Result<u64, String> {
    change_file(root, Scope::Global, None, |config| {
        config.preferences.export = Some(export);
        Ok(())
    })
}

/// Returns the path without links: the real path of the nearest folder that exists, with
/// the rest of the path after it.
fn real_path(path: &std::path::Path) -> PathBuf {
    path.ancestors()
        .find_map(|ancestor| {
            let real = std::fs::canonicalize(ancestor).ok()?;
            let rest = path.strip_prefix(ancestor).ok()?;
            Some(if rest.as_os_str().is_empty() {
                real
            } else {
                real.join(rest)
            })
        })
        .unwrap_or_else(|| path.to_owned())
}

/// Changes the file of a scope under its lock. With `known`, the file must still have
/// that hash.
fn change_file(
    root: &Root,
    scope: Scope,
    known: Option<Option<u64>>,
    change: impl FnOnce(&mut ConfigFile) -> Result<(), String>,
) -> Result<u64, String> {
    let _lock =
        file::lock(&root.locks_dir().join("config.lock")).map_err(|error| error.to_string())?;
    // The write replaces the target of a link, so the link stays, such as a link into a
    // folder of dotfiles.
    let path = real_path(&root.config_file());
    // A cloned project can hold a link to another file, so its save stays in the project.
    if scope == Scope::Project && !path.starts_with(real_path(&root.base)) {
        return Err(crate::text::PROJECT_CONFIG_OUTSIDE.to_owned());
    }
    let (hash, result) = read_scope(root, scope);
    if known.is_some_and(|known| known != hash) {
        return Err(crate::text::SETTINGS_CHANGED_OUTSIDE.to_owned());
    }
    let mut config = result.map_err(|error| error.to_string())?;
    change(&mut config)?;
    validate(&config, scope)?;
    let mut text = serde_json::to_string_pretty(&config).map_err(|error| error.to_string())?;
    text.push('\n');
    let expect = hash.map_or(Expect::Missing, Expect::Hash);
    file::write_private_atomic(&path, text.as_bytes(), expect).map_err(|error| error.to_string())
}
