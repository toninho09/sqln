//! `config.json`: the preferences and the connections of one scope.
//!
//! A file holds only the values that its scope declares. A load applies the
//! precedence of the plan: defaults, then the global file, then the project file.
//! A write reads the file again, takes a lock, and replaces the file in one step.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::error::Category;

use super::Scope;
use super::choices::{ExportChoices, ImportChoices};
use super::connection::{
    DEFAULT_IDLE_SECONDS, DEFAULT_POOL_LIMIT, DEFAULT_SQL_SECONDS, Definition,
};
use crate::connector::target::{HttpAuth, Sasl, SourceKind};
use crate::input::{KeyboardMode, Keymap, SuggestionKeys};
pub use sqln_core::chart::NumberFormat;

mod change;
mod entry;
mod load;
mod validate;

pub use change::*;
pub use entry::*;
pub use load::*;
pub use validate::*;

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
/// The audit log of the production connections is off until the user turns it on.
pub const DEFAULT_AUDIT_PRODUCTION: bool = false;
pub const DEFAULT_FORMAT_JSON: bool = true;
/// A range result of PromQL or LogQL opens as a chart.
pub const DEFAULT_CHART_AUTO_OPEN: bool = true;
/// A plain read without its own limit receives `LIMIT` with the row cap.
pub const DEFAULT_CAP_IN_SQL: bool = true;
pub const DEFAULT_SHOW_SYSTEM_COMMANDS: bool = false;
/// A new console pins its session when the pool keeps one place free.
pub const DEFAULT_PIN_SESSIONS: bool = false;
/// A run of this time or more rings the bell at its end. The value 0 stops the bell.
pub const DEFAULT_BELL_AFTER_SECONDS: u64 = 10;
/// A write on a production connection that changes more rows than this waits for Commit
/// or Rollback. The value 0 turns the limit off.
pub const DEFAULT_PRODUCTION_ROW_LIMIT: u64 = 1000;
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

/// What a click on a column header of a grid does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HeaderSort {
    /// The grid orders the rows that it holds. The database does not run again.
    #[default]
    Memory,
    /// The statement runs again with `ORDER BY`.
    Database,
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
    pub audit_production: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format_json: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart_auto_open: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_system_commands: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin_sessions: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header_sort: Option<HeaderSort>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart_numbers: Option<NumberFormat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bell_after_seconds: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub production_row_limit: Option<u64>,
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
    pub kind: SourceKind,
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
    /// The command that gives the password at each new session. Its output is the
    /// password, and SQLN keeps no other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password_command: Option<String>,
    /// The patterns of the names of the columns that the results hide.
    #[serde(default, rename = "maskColumns", skip_serializing_if = "Vec::is_empty")]
    pub mask_columns: Vec<String>,
    /// The statements that each session runs after it connects, separated by `;`.
    #[serde(
        default,
        rename = "startupSql",
        skip_serializing_if = "Option::is_none"
    )]
    pub startup_sql: Option<String>,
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
    /// True when each statement on a production connection goes to the audit log.
    pub audit_production: bool,
    /// True when the value window opens a JSON value in its formatted form.
    pub format_json: bool,
    /// True when a range result of PromQL or LogQL opens as a chart.
    pub chart_auto_open: bool,
    /// True when Messages shows internal and shared commands.
    pub show_system_commands: bool,
    /// True when a console pins its session when it receives a connection.
    pub pin_sessions: bool,
    /// What a click on a column header of a grid does.
    pub header_sort: HeaderSort,
    /// The separator of the digit groups of the full numbers of a chart.
    pub chart_numbers: NumberFormat,
    /// A run of this time or more rings the bell at its end. The value 0 stops the bell.
    pub bell_after_seconds: u64,
    /// A write on a production connection that changes more rows waits for Commit or
    /// Rollback. The value 0 turns the limit off.
    pub production_row_limit: u64,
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The `kind` of `config.json` and the engine of the vault account use the same name.
    #[test]
    fn each_network_kind_is_named_as_its_engine() {
        let mut engines = 0;
        for kind in SourceKind::FORM_ORDER {
            let Some(engine) = kind.engine() else {
                continue;
            };
            engines += 1;
            assert_eq!(SourceKind::of(engine), kind);
            let name = serde_json::to_string(&kind).unwrap();
            assert_eq!(name, format!("\"{}\"", engine.id()));
        }
        assert_eq!(engines, 13);
    }
}
