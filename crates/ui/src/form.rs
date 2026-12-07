//! The connection form. It holds text only, and it builds a definition on request.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use zeroize::Zeroizing;

use crate::connection::{
    DEFAULT_BUSY_SECONDS, DEFAULT_CONNECT_SECONDS, DEFAULT_IDLE_SECONDS, DEFAULT_POOL_LIMIT,
    DEFAULT_SQL_SECONDS, Definition, Source,
};
use crate::connector::Failure;
use crate::connector::duckdb::{DataUrl, DuckdbSource, DuckdbTarget, Storage};
use crate::connector::sqlite::{SqliteTarget, validate_path};
use crate::connector::target::{
    Address, ClientCertificate, DatabricksOptions, ElasticOptions, Engine, HttpAuth, HttpOptions,
    KafkaOptions, MongoOptions, NetworkTarget, Registry, Sasl, Secret, Tls, TlsFiles,
    cloud_id_address, consumer_group, http_header, parse_uri, topic_filter, warehouse_id,
};
use crate::exec::ConnectionId;
use crate::mark_list::{MarkList, MarkRequest};
use crate::settings::{next_choice, next_optional};
use crate::store::Scope;
use crate::store::config::{ConnectionIcon, CredentialName, ThemeName};
use crate::ui::text;
use crate::ui::theme::ThemeCatalog;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    /// The sidebar. It is one place of the focus.
    Sections,
    Kind,
    Name,
    /// The folder of the connection in the explorer. Empty puts it at the top level.
    Folder,
    Scope,
    Entry,
    Uri,
    Host,
    /// The SRV form of a MongoDB host (`mongodb+srv`), which has no port.
    Srv,
    Port,
    Database,
    User,
    Password,
    /// The SASL mechanism of a Kafka connection.
    Sasl,
    Credential,
    Tls,
    CaFile,
    ClientCertificate,
    ClientKey,
    /// The Schema Registry of a Kafka connection.
    RegistryUrl,
    RegistryUser,
    RegistryPassword,
    /// The consumer group id of the Kafka reads.
    ConsumerGroup,
    /// The patterns of the topics that the Kafka catalog shows.
    Topics,
    /// The most messages that an agent read of Kafka examines without its own `SCAN`.
    MaxScan,
    /// The SQL warehouse id of a Databricks connection.
    Warehouse,
    /// The Elastic Cloud ID of an Elasticsearch connection. It replaces the host and the
    /// port.
    CloudId,
    /// How an Elasticsearch connection sends its secret: a user and a password, or an
    /// API key.
    ElasticAuth,
    /// How a Prometheus connection sends its secret: a user and a password, a bearer
    /// token, or the full value of the `Authorization` header.
    HttpAuth,
    /// A free header of a Prometheus connection, as `Name: value`.
    Header,
    File,
    /// The access key of a bucket that holds the data file.
    StorageKey,
    /// The secret key of a bucket.
    StorageSecret,
    /// The region of a bucket.
    StorageRegion,
    /// The endpoint of a bucket, for a service that is compatible with S3.
    StorageEndpoint,
    ForeignKeys,
    BusyTimeout,
    /// The schemas, or the Redis databases, that the explorer shows.
    Schemas,
    Pool,
    ReadOnly,
    Production,
    ConnectTimeout,
    SqlTimeout,
    IdleTimeout,
    /// The command that runs before the connection, such as `ssh -L`.
    PreConnect,
    Theme,
    Icon,
    Test,
    Save,
    Disconnect,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldStyle {
    Text,
    Secret,
    Choice,
    Flag,
    Button,
}

impl Field {
    pub fn style(self) -> FieldStyle {
        match self {
            Field::Sections
            | Field::Kind
            | Field::Scope
            | Field::Entry
            | Field::Credential
            | Field::Sasl
            | Field::ElasticAuth
            | Field::HttpAuth
            | Field::Tls
            | Field::ForeignKeys
            | Field::Theme
            | Field::Icon => FieldStyle::Choice,
            Field::ReadOnly | Field::Production | Field::Srv => FieldStyle::Flag,
            Field::Password | Field::RegistryPassword | Field::StorageSecret => FieldStyle::Secret,
            Field::Test | Field::Save | Field::Disconnect | Field::Cancel => FieldStyle::Button,
            _ => FieldStyle::Text,
        }
    }

    /// Returns the section of the sidebar that holds the field.
    pub fn group(self) -> Group {
        match self {
            Field::Kind | Field::Name | Field::Folder | Field::Scope | Field::Entry => {
                Group::General
            }
            Field::Uri
            | Field::Host
            | Field::Srv
            | Field::Port
            | Field::Database
            | Field::Warehouse
            | Field::CloudId
            | Field::File
            | Field::StorageRegion
            | Field::StorageEndpoint => Group::Address,
            Field::User
            | Field::Password
            | Field::Sasl
            | Field::ElasticAuth
            | Field::HttpAuth
            | Field::Header
            | Field::Credential
            | Field::StorageKey
            | Field::StorageSecret => Group::Credentials,
            Field::Tls | Field::CaFile | Field::ClientCertificate | Field::ClientKey => {
                Group::Security
            }
            Field::RegistryUrl | Field::RegistryUser | Field::RegistryPassword => Group::Registry,
            _ => Group::Options,
        }
    }

    /// Returns true for a field that holds the path of a file.
    pub fn is_path(self) -> bool {
        matches!(
            self,
            Field::File | Field::CaFile | Field::ClientCertificate | Field::ClientKey
        )
    }

    /// Returns true for a field with a button that opens a window: the file browser or
    /// the list of the schemas.
    pub fn opens_window(self) -> bool {
        self.is_path() || self == Field::Schemas
    }
}

/// The sections of the sidebar, in the order of the fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    General,
    Address,
    Credentials,
    Security,
    Registry,
    Options,
}

/// A value that stops the save. The form opens the section of the field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invalid {
    pub field: Field,
    pub message: String,
}

fn invalid(field: Field, message: impl Into<String>) -> Invalid {
    Invalid {
        field,
        message: message.into(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Postgres,
    MySql,
    Sqlite,
    Redis,
    Duckdb,
    Kafka,
    Databricks,
    ClickHouse,
    Libsql,
    Mongodb,
    Elasticsearch,
    Cassandra,
    Prometheus,
    Loki,
}

impl Kind {
    /// Returns the engine of a network connection. SQLite and DuckDB have no engine.
    fn engine(self) -> Option<Engine> {
        match self {
            Kind::Postgres => Some(Engine::Postgres),
            Kind::MySql => Some(Engine::MySql),
            Kind::Redis => Some(Engine::Redis),
            Kind::Kafka => Some(Engine::Kafka),
            Kind::Databricks => Some(Engine::Databricks),
            Kind::ClickHouse => Some(Engine::ClickHouse),
            Kind::Libsql => Some(Engine::Libsql),
            Kind::Mongodb => Some(Engine::Mongodb),
            Kind::Elasticsearch => Some(Engine::Elasticsearch),
            Kind::Cassandra => Some(Engine::Cassandra),
            Kind::Prometheus => Some(Engine::Prometheus),
            Kind::Loki => Some(Engine::Loki),
            Kind::Sqlite | Kind::Duckdb => None,
        }
    }

    /// Returns true for a source that holds one file.
    fn is_file(self) -> bool {
        matches!(self, Kind::Sqlite | Kind::Duckdb)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormRequest {
    None,
    Cancel,
    Test,
    Save,
    Disconnect,
    /// Opens the file browser for the focused field.
    Browse,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormNote {
    Info(String),
    /// The result of an action that worked.
    Success(String),
    /// A failure, with the hint of its fix on the next rows.
    Error(Failure),
}

/// The window that chooses the visible schemas. It covers the form.
pub struct SchemaList {
    /// True until the names arrive. The number of the read is `ConnectionForm::test`.
    pub loading: bool,
    pub list: MarkList,
}

pub struct ConnectionForm {
    /// The connection that this form edits.
    pub editing: Option<ConnectionId>,
    /// True while the connection is connected. Only its name, its theme, its icon, and
    /// its production mark can change, because these values need no new session.
    pub display_only: bool,
    pub kind: Kind,
    pub credential: CredentialName,
    /// The saved connection and its credential when the form opened. A save changes only
    /// the values that differ from it, so a change of another program stays.
    pub base: Option<(Definition, CredentialName)>,
    /// The stable identity of a new definition, including tests before its first save.
    pub connection_id: String,
    pub use_uri: bool,
    pub tls: TlsChoice,
    /// The SASL mechanism of a Kafka connection with a user.
    pub sasl: Sasl,
    /// `None` keeps the default of SQLite.
    pub foreign_keys: Option<bool>,
    pub read_only: bool,
    pub production: bool,
    /// The SRV form of a MongoDB host.
    pub srv: bool,
    /// The password field of an Elasticsearch connection holds an API key.
    pub api_key: bool,
    /// How a Prometheus connection sends its secret.
    pub http_auth: HttpAuth,
    /// The MongoDB parameters of the saved connection, such as `authSource`. The form
    /// has no field for them, so they stay as the connection text or the file set them.
    mongodb_params: Vec<(String, String)>,
    /// The messages and the bytes of one batch of a Kafka read. The form has no field
    /// for them, so they stay as the file set them.
    kafka_batch: (Option<u64>, Option<u64>),
    /// `None` uses the default theme.
    pub theme: Option<ThemeName>,
    /// The custom themes of the picker.
    pub themes: ThemeCatalog,
    /// `None` uses the icon of the database.
    pub icon: Option<ConnectionIcon>,
    /// The scope of a new connection. The scope of a saved connection does not change.
    pub scope: Scope,
    /// True when a project is open, so the form can offer its scope.
    pub project_available: bool,
    pub focus: Field,
    /// The section that the sidebar shows.
    pub section: Group,
    pub note: Option<FormNote>,
    /// The file of the saved definition, as its configuration writes it.
    stored_file: Option<String>,
    /// The identity of the test in progress.
    pub test: Option<u64>,
    /// The position of the cursor in the focused text, in characters.
    pub cursor: usize,
    texts: HashMap<Field, Zeroizing<String>>,
    pub schema_list: Option<SchemaList>,
}

/// Splits the text of the schemas field at each comma. Spaces at the ends, empty parts,
/// and repeats go away.
pub fn schema_names(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for name in text
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        if !names.iter().any(|item| item == name) {
            names.push(name.to_owned());
        }
    }
    names
}

/// The value of the TLS field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TlsChoice {
    /// The address and the answer of the server choose the mode.
    #[default]
    Auto,
    Verify,
    Off,
}

impl TlsChoice {
    pub const ALL: [TlsChoice; 3] = [TlsChoice::Auto, TlsChoice::Verify, TlsChoice::Off];
}

fn path_text(path: &std::path::Path) -> String {
    path.display().to_string()
}

impl Default for ConnectionForm {
    fn default() -> Self {
        Self::new()
    }
}

impl ConnectionForm {
    pub fn new() -> Self {
        let mut form = Self {
            editing: None,
            display_only: false,
            stored_file: None,
            kind: Kind::Postgres,
            credential: CredentialName::Session,
            base: None,
            connection_id: uuid::Uuid::new_v4().to_string(),
            use_uri: false,
            tls: TlsChoice::Auto,
            sasl: Sasl::default(),
            foreign_keys: None,
            read_only: false,
            production: false,
            srv: false,
            api_key: false,
            http_auth: HttpAuth::Basic,
            mongodb_params: Vec::new(),
            kafka_batch: (None, None),
            theme: None,
            themes: ThemeCatalog::default(),
            icon: None,
            scope: Scope::Global,
            project_available: false,
            focus: Field::Kind,
            section: Group::General,
            note: None,
            test: None,
            cursor: 0,
            texts: HashMap::new(),
            schema_list: None,
        };
        form.set(Field::Pool, DEFAULT_POOL_LIMIT.to_string());
        form.set(Field::ConnectTimeout, DEFAULT_CONNECT_SECONDS.to_string());
        form.set(Field::BusyTimeout, DEFAULT_BUSY_SECONDS.to_string());
        form.set(Field::SqlTimeout, DEFAULT_SQL_SECONDS.to_string());
        form.set(Field::IdleTimeout, DEFAULT_IDLE_SECONDS.to_string());
        form
    }

    /// A form for a new connection. With a project, the project scope is the default.
    pub fn new_in(project_available: bool) -> Self {
        let mut form = Self::new();
        form.project_available = project_available;
        if project_available {
            form.scope = Scope::Project;
        }
        form
    }

    /// Fills the form from a definition. The password stays in the form, in memory.
    pub fn editing(id: ConnectionId, definition: &Definition, display_only: bool) -> Self {
        let mut form = Self::new();
        form.editing = Some(id);
        form.display_only = display_only;
        form.focus = Field::Name;
        form.read_only = definition.read_only;
        form.production = definition.production;
        form.theme = definition.theme.clone();
        form.icon = definition.icon;
        form.set(Field::Name, definition.name.clone());
        form.set(Field::Folder, definition.folder.clone().unwrap_or_default());
        form.set(Field::Pool, definition.max_connections.to_string());
        form.set(
            Field::ConnectTimeout,
            definition.connect_timeout.as_secs().to_string(),
        );
        let sql_seconds = definition.sql_timeout.map_or(0, |time| time.as_secs());
        form.set(Field::SqlTimeout, sql_seconds.to_string());
        let idle_seconds = definition.idle_timeout.map_or(0, |time| time.as_secs());
        form.set(Field::IdleTimeout, idle_seconds.to_string());
        form.set(Field::Schemas, definition.schemas.join(", "));
        form.set(
            Field::PreConnect,
            definition.pre_connect.clone().unwrap_or_default(),
        );
        match &definition.source {
            Source::Sqlite(target) => {
                form.kind = Kind::Sqlite;
                form.foreign_keys = target.foreign_keys;
                let file = target.file_display();
                form.stored_file = Some(file.clone());
                form.set(Field::File, file);
                form.set(
                    Field::BusyTimeout,
                    target.busy_timeout.as_secs().to_string(),
                );
            }
            Source::Duckdb(target) => {
                form.kind = Kind::Duckdb;
                let file = target.file_display();
                form.stored_file = Some(file.clone());
                form.set(Field::File, file);
                if let Some(storage) = &target.storage {
                    form.set(Field::StorageKey, storage.access_key.clone());
                    form.set_optional(Field::StorageRegion, &storage.region);
                    form.set_optional(Field::StorageEndpoint, &storage.endpoint);
                    if let Some(secret) = &storage.secret {
                        form.set(Field::StorageSecret, secret.expose().to_owned());
                    }
                }
            }
            Source::Network(target) => form.fill_network(target),
        }
        form.cursor = form.focused_len();
        form
    }

    fn fill_network(&mut self, target: &NetworkTarget) {
        self.kind = match target.engine {
            Engine::Postgres => Kind::Postgres,
            Engine::MySql => Kind::MySql,
            Engine::Redis => Kind::Redis,
            Engine::Kafka => Kind::Kafka,
            Engine::Databricks => Kind::Databricks,
            Engine::ClickHouse => Kind::ClickHouse,
            Engine::Libsql => Kind::Libsql,
            Engine::Mongodb => Kind::Mongodb,
            Engine::Elasticsearch => Kind::Elasticsearch,
            Engine::Cassandra => Kind::Cassandra,
            Engine::Prometheus => Kind::Prometheus,
            Engine::Loki => Kind::Loki,
        };
        self.srv = target.mongodb.srv;
        self.api_key = target.elastic.api_key;
        self.http_auth = target.http.auth;
        self.set_optional(
            Field::Header,
            &target.http.header.as_deref().map(str::to_owned),
        );
        if let Some(cloud_id) = &target.elastic.cloud_id {
            self.set(Field::CloudId, cloud_id.clone());
        }
        self.mongodb_params.clone_from(&target.mongodb.params);
        self.kafka_batch = (target.kafka.batch_messages, target.kafka.batch_bytes);
        self.set(Field::Warehouse, target.databricks.warehouse.clone());
        self.sasl = target.kafka.sasl;
        if let Some(registry) = &target.kafka.registry {
            self.set(Field::RegistryUrl, registry.url.clone());
            self.set(Field::RegistryUser, registry.user.clone());
            if let Some(password) = &registry.password {
                self.set(Field::RegistryPassword, password.expose().to_owned());
            }
        }
        if let Some(group) = &target.kafka.group {
            self.set(Field::ConsumerGroup, group.clone());
        }
        self.set(Field::Topics, target.kafka.topics.join(", "));
        if let Some(scan) = target.kafka.max_scan {
            self.set(Field::MaxScan, scan.to_string());
        }
        match &target.address {
            // A Cloud ID gives the host, so the host field stays empty.
            Address::Tcp { .. } if target.elastic.cloud_id.is_some() => {}
            Address::Tcp { host, port } => {
                self.set(Field::Host, host.clone());
                self.set(Field::Port, port.to_string());
            }
            Address::Socket(path) => self.set(Field::Host, path_text(path)),
        }
        self.set(Field::Database, target.database.clone().unwrap_or_default());
        self.set(Field::User, target.user.clone());
        if let Some(password) = &target.password {
            self.set(Field::Password, password.expose().to_owned());
        }
        self.tls = match target.tls {
            Tls::Auto => TlsChoice::Auto,
            Tls::Verify(_) => TlsChoice::Verify,
            Tls::Disabled => TlsChoice::Off,
        };
        if let Tls::Verify(files) = &target.tls {
            if let Some(ca) = &files.ca {
                self.set(Field::CaFile, path_text(ca));
            }
            if let Some(client) = &files.client {
                self.set(Field::ClientCertificate, path_text(&client.certificate));
                self.set(Field::ClientKey, path_text(&client.key));
            }
        }
    }

    fn set(&mut self, field: Field, value: String) {
        self.texts.insert(field, Zeroizing::new(value));
    }

    fn set_optional(&mut self, field: Field, value: &Option<String>) {
        if let Some(value) = value {
            self.set(field, value.clone());
        }
    }

    pub fn text(&self, field: Field) -> &str {
        self.texts.get(&field).map_or("", |value| value.as_str())
    }

    fn trimmed(&self, field: Field) -> &str {
        self.text(field).trim()
    }

    fn focused_len(&self) -> usize {
        self.text(self.focus).chars().count()
    }

    /// Returns the value of a field with the style `Flag`.
    pub fn flag(&self, field: Field) -> bool {
        match field {
            Field::Production => self.production,
            Field::Srv => self.srv,
            _ => self.read_only,
        }
    }

    /// Lists the visible fields, in order.
    pub fn fields(&self) -> Vec<Field> {
        if self.display_only {
            let mut fields = vec![Field::Name, Field::Folder];
            if self.has_schemas() {
                fields.push(Field::Schemas);
            }
            fields.extend([
                Field::Theme,
                Field::Icon,
                Field::Production,
                Field::Disconnect,
                Field::Save,
                Field::Cancel,
            ]);
            return fields;
        }
        let mut fields = vec![Field::Kind, Field::Name, Field::Folder];
        if self.project_available && self.editing.is_none() {
            fields.push(Field::Scope);
        }
        match self.kind {
            Kind::Sqlite => fields.extend([Field::File, Field::ForeignKeys, Field::BusyTimeout]),
            Kind::Duckdb => {
                fields.push(Field::File);
                if self.storage_bucket() {
                    fields.extend([
                        Field::StorageRegion,
                        Field::StorageEndpoint,
                        Field::StorageKey,
                        Field::StorageSecret,
                        Field::Credential,
                    ]);
                }
                fields.push(Field::Schemas);
            }
            _ if self.use_uri => fields.extend([Field::Entry, Field::Uri, Field::Credential]),
            _ => {
                fields.push(Field::Entry);
                // A Cloud ID gives the host and the port.
                let cloud =
                    self.kind == Kind::Elasticsearch && !self.trimmed(Field::CloudId).is_empty();
                if self.kind == Kind::Elasticsearch {
                    fields.push(Field::CloudId);
                }
                if !cloud {
                    fields.push(Field::Host);
                }
                if self.kind == Kind::Mongodb {
                    fields.push(Field::Srv);
                }
                // A SRV host has no port.
                if !(self.kind == Kind::Mongodb && self.srv) && !cloud {
                    fields.push(Field::Port);
                }
                if !matches!(
                    self.kind,
                    Kind::Kafka
                        | Kind::Libsql
                        | Kind::Elasticsearch
                        | Kind::Prometheus
                        | Kind::Loki
                ) {
                    fields.push(Field::Database);
                }
                // Databricks and libSQL read only the token, in the password field. An
                // API key of Elasticsearch needs no user.
                match self.kind {
                    Kind::Databricks => fields.push(Field::Warehouse),
                    Kind::Libsql => {}
                    Kind::Elasticsearch => {
                        fields.push(Field::ElasticAuth);
                        if !self.api_key {
                            fields.push(Field::User);
                        }
                    }
                    Kind::Prometheus | Kind::Loki => {
                        fields.push(Field::HttpAuth);
                        if self.http_auth == HttpAuth::Basic {
                            fields.push(Field::User);
                        }
                    }
                    _ => fields.push(Field::User),
                }
                fields.push(Field::Password);
                if matches!(self.kind, Kind::Prometheus | Kind::Loki) {
                    fields.push(Field::Header);
                }
                if self.kind == Kind::Kafka {
                    fields.push(Field::Sasl);
                }
                fields.extend([
                    Field::Credential,
                    Field::Tls,
                    Field::CaFile,
                    Field::ClientCertificate,
                    Field::ClientKey,
                ]);
            }
        }
        if self.kind == Kind::Kafka {
            fields.extend([
                Field::RegistryUrl,
                Field::RegistryUser,
                Field::RegistryPassword,
            ]);
        }
        if self.has_schemas() {
            fields.push(Field::Schemas);
        }
        if self.kind == Kind::Kafka {
            fields.extend([Field::ConsumerGroup, Field::Topics, Field::MaxScan]);
        }
        fields.push(Field::Pool);
        // SQLN only reads from Kafka, so the flag has no effect there.
        if self.kind != Kind::Kafka {
            fields.push(Field::ReadOnly);
        }
        fields.push(Field::Production);
        if !self.kind.is_file() {
            fields.push(Field::ConnectTimeout);
        }
        if self.has_pre_connect() {
            fields.push(Field::PreConnect);
        }
        fields.extend([
            Field::SqlTimeout,
            Field::IdleTimeout,
            Field::Theme,
            Field::Icon,
            Field::Test,
            Field::Save,
            Field::Cancel,
        ]);
        fields
    }

    /// Returns true for a source that can run a command before its connection.
    fn has_pre_connect(&self) -> bool {
        self.kind.engine().is_some_and(Engine::accepts_pre_connect)
    }

    /// Returns true when the explorer of the source can hide schemas. SQLite, libSQL,
    /// and Elasticsearch have one schema, and the catalog of Kafka holds two fixed lists.
    fn has_schemas(&self) -> bool {
        !matches!(
            self.kind,
            Kind::Sqlite
                | Kind::Libsql
                | Kind::Kafka
                | Kind::Elasticsearch
                | Kind::Prometheus
                | Kind::Loki
        )
    }

    /// Lists the sections that hold a field, in order.
    pub fn sections(&self) -> Vec<Group> {
        let mut sections: Vec<Group> = Vec::new();
        for field in self.fields() {
            let group = field.group();
            if field.style() != FieldStyle::Button && sections.last() != Some(&group) {
                sections.push(group);
            }
        }
        sections
    }

    /// Returns the open section. A section without fields gives its place to the first one.
    pub fn shown_section(&self) -> Group {
        let sections = self.sections();
        if sections.contains(&self.section) {
            self.section
        } else {
            sections.first().copied().unwrap_or(Group::General)
        }
    }

    /// Lists the fields of one section, without the buttons.
    pub fn fields_of(&self, section: Group) -> Vec<Field> {
        self.fields()
            .into_iter()
            .filter(|field| field.style() != FieldStyle::Button && field.group() == section)
            .collect()
    }

    /// Lists the fields of the open section, without the buttons.
    pub fn section_fields(&self) -> Vec<Field> {
        self.fields_of(self.shown_section())
    }

    /// Lists the buttons. Each section shows them.
    pub fn buttons(&self) -> Vec<Field> {
        self.fields()
            .into_iter()
            .filter(|field| field.style() == FieldStyle::Button)
            .collect()
    }

    /// Returns the places of the focus, in the order of `Tab`.
    fn stops(&self) -> Vec<Field> {
        let mut stops = vec![Field::Sections];
        stops.extend(self.section_fields());
        stops.extend(self.buttons());
        stops
    }

    /// Puts the focus on a field and opens its section.
    pub fn focus_on(&mut self, field: Field) {
        self.focus = field;
        if field != Field::Sections && field.style() != FieldStyle::Button {
            self.section = field.group();
        }
        self.cursor = self.focused_len();
    }

    /// Opens one section and puts the focus on the sidebar. The mouse uses this.
    pub fn select_section(&mut self, section: Group) {
        self.section = section;
        self.focus = Field::Sections;
    }

    fn move_focus(&mut self, forward: bool) {
        let next = next_choice(&self.stops(), self.focus, forward);
        self.focus_on(next);
    }

    /// `Up` and `Down` open another section from the sidebar, and move the focus elsewhere.
    fn step(&mut self, forward: bool) {
        if self.focus == Field::Sections {
            self.section = next_choice(&self.sections(), self.shown_section(), forward);
        } else {
            self.move_focus(forward);
        }
    }

    /// Changes the value of a choice or a flag.
    fn change(&mut self, forward: bool) {
        match self.focus {
            Field::Kind => {
                let order = [
                    Kind::Postgres,
                    Kind::MySql,
                    Kind::Databricks,
                    Kind::ClickHouse,
                    Kind::Sqlite,
                    Kind::Libsql,
                    Kind::Redis,
                    Kind::Mongodb,
                    Kind::Elasticsearch,
                    Kind::Cassandra,
                    Kind::Prometheus,
                    Kind::Loki,
                    Kind::Duckdb,
                    Kind::Kafka,
                ];
                let index = order
                    .iter()
                    .position(|kind| *kind == self.kind)
                    .unwrap_or(0);
                let step = if forward { 1 } else { order.len() - 1 };
                self.kind = order[(index + step) % order.len()];
            }
            Field::Scope => {
                self.scope = if self.scope == Scope::Project {
                    Scope::Global
                } else {
                    Scope::Project
                };
            }
            Field::Entry => self.use_uri = !self.use_uri,
            Field::Credential => {
                self.credential = if self.credential == CredentialName::Vault {
                    CredentialName::Session
                } else {
                    CredentialName::Vault
                };
            }
            Field::Sasl => self.sasl = next_choice(&Sasl::ALL, self.sasl, forward),
            Field::Tls => self.tls = next_choice(&TlsChoice::ALL, self.tls, forward),
            Field::ForeignKeys => {
                let order = [None, Some(true), Some(false)];
                let index = order
                    .iter()
                    .position(|value| *value == self.foreign_keys)
                    .unwrap_or(0);
                let step = if forward { 1 } else { order.len() - 1 };
                self.foreign_keys = order[(index + step) % order.len()];
            }
            Field::ReadOnly => self.read_only = !self.read_only,
            Field::Production => self.production = !self.production,
            Field::Srv => self.srv = !self.srv,
            Field::ElasticAuth => self.api_key = !self.api_key,
            Field::HttpAuth => {
                self.http_auth = next_optional(
                    &[HttpAuth::Basic, HttpAuth::Bearer, HttpAuth::Header],
                    Some(self.http_auth),
                    forward,
                )
                .unwrap_or_default();
            }
            Field::Theme => {
                let mut choices: Vec<ThemeName> = ThemeName::ALL.to_vec();
                choices.extend(self.themes.ids().map(|id| ThemeName::Custom(id.to_owned())));
                self.theme = next_optional(&choices, self.theme.clone(), forward);
            }
            Field::Icon => self.icon = next_optional(&ConnectionIcon::ALL, self.icon, forward),
            _ => {}
        }
    }

    fn insert(&mut self, text: &str) {
        let was_bucket = self.focus == Field::File && self.storage_bucket();
        let value = self.texts.entry(self.focus).or_default();
        let byte = value
            .char_indices()
            .nth(self.cursor)
            .map_or(value.len(), |(byte, _)| byte);
        value.insert_str(byte, text);
        self.cursor += text.chars().count();
        self.default_storage_credential(was_bucket);
    }

    fn default_storage_credential(&mut self, was_bucket: bool) {
        if self.focus == Field::File
            && self.editing.is_none()
            && !was_bucket
            && self.storage_bucket()
        {
            self.credential = CredentialName::Vault;
        }
    }

    fn delete_before_cursor(&mut self) {
        if self.cursor == 0 {
            return;
        }
        self.cursor -= 1;
        let cursor = self.cursor;
        if let Some(value) = self.texts.get_mut(&self.focus)
            && let Some((byte, _)) = value.char_indices().nth(cursor)
        {
            value.remove(byte);
        }
    }

    /// Writes the choice of the file browser in the focused field.
    pub fn set_focused_path(&mut self, path: &str) {
        let was_bucket = self.focus == Field::File && self.storage_bucket();
        self.set(self.focus, path.to_owned());
        self.cursor = self.focused_len();
        self.default_storage_credential(was_bucket);
    }

    /// Opens the list of the schemas. The names of the field are marked. The names of
    /// the server arrive later.
    pub fn open_schema_list(&mut self) {
        let marked = schema_names(self.text(Field::Schemas));
        self.schema_list = Some(SchemaList {
            loading: true,
            list: MarkList::new(Vec::new(), marked),
        });
    }

    /// Shows the names of the server in the open list.
    pub fn fill_schema_list(&mut self, names: Vec<String>) {
        if let Some(open) = &mut self.schema_list {
            open.list = MarkList::new(names, open.list.marked().to_vec());
            open.loading = false;
        }
    }

    pub fn close_schema_list(&mut self) {
        self.schema_list = None;
    }

    /// Writes the marked names in the field, and it closes the list.
    fn end_schema_list(&mut self, names: &[String]) {
        self.set(Field::Schemas, names.join(", "));
        self.focus_on(Field::Schemas);
        self.cursor = self.focused_len();
        self.close_schema_list();
    }

    fn on_schema_list_key(&mut self, key: KeyEvent) {
        let Some(open) = &mut self.schema_list else {
            return;
        };
        if open.loading {
            if key.code == KeyCode::Esc {
                self.test = None;
                self.close_schema_list();
            }
            return;
        }
        match open.list.on_key(key) {
            MarkRequest::None => {}
            MarkRequest::Cancel => self.close_schema_list(),
            MarkRequest::Done(names) => self.end_schema_list(&names),
        }
    }

    /// Writes pasted text in a text field. A form field holds one line.
    pub fn on_paste(&mut self, text: &str) {
        if let Some(open) = &mut self.schema_list {
            if !open.loading {
                open.list.paste(text);
            }
            return;
        }
        if self.focus == Field::File && self.kind == Kind::Duckdb {
            // A pasted target, such as `duckdb:https://host/a.csv`, keeps its address only.
            if let Some(rest) = text.strip_prefix("duckdb:") {
                self.insert(rest);
                return;
            }
        }
        if matches!(self.focus.style(), FieldStyle::Text | FieldStyle::Secret) {
            let line = Zeroizing::new(
                text.lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .filter(|c| !c.is_control())
                    .collect::<String>(),
            );
            self.insert(&line);
        }
    }

    pub fn on_key(&mut self, key: KeyEvent, vim: bool) -> FormRequest {
        if self.schema_list.is_some() {
            self.on_schema_list_key(key);
            return FormRequest::None;
        }
        let style = self.focus.style();
        let in_text = matches!(style, FieldStyle::Text | FieldStyle::Secret);
        match key.code {
            KeyCode::Esc => return FormRequest::Cancel,
            KeyCode::Tab => self.move_focus(true),
            KeyCode::BackTab => self.move_focus(false),
            KeyCode::Down => self.step(true),
            KeyCode::Up => self.step(false),
            KeyCode::Enter => return self.on_enter(),
            KeyCode::Char('o')
                if key.modifiers == KeyModifiers::CONTROL && self.focus.opens_window() =>
            {
                return FormRequest::Browse;
            }
            KeyCode::Left if in_text => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right if in_text => self.cursor = (self.cursor + 1).min(self.focused_len()),
            KeyCode::Left if style == FieldStyle::Button => self.move_focus(false),
            KeyCode::Right if style == FieldStyle::Button => self.move_focus(true),
            KeyCode::Left => self.change(false),
            KeyCode::Right => self.change(true),
            KeyCode::Home if in_text => self.cursor = 0,
            KeyCode::End if in_text => self.cursor = self.focused_len(),
            KeyCode::Backspace if in_text => self.delete_before_cursor(),
            KeyCode::Char(c) if in_text && (key.modifiers - KeyModifiers::SHIFT).is_empty() => {
                self.insert(c.encode_utf8(&mut [0; 4]));
            }
            KeyCode::Char(' ') if style == FieldStyle::Flag => self.change(true),
            KeyCode::Char('j') if vim => self.step(true),
            KeyCode::Char('k') if vim => self.step(false),
            KeyCode::Char('h') if vim && style == FieldStyle::Button => self.move_focus(false),
            KeyCode::Char('l') if vim && style == FieldStyle::Button => self.move_focus(true),
            KeyCode::Char('h') if vim => self.change(false),
            KeyCode::Char('l') if vim => self.change(true),
            _ => {}
        }
        FormRequest::None
    }

    /// Activates a button, and it changes a choice or a flag. The mouse uses this.
    pub fn press(&mut self) -> FormRequest {
        match self.focus.style() {
            FieldStyle::Button => self.on_enter(),
            FieldStyle::Choice | FieldStyle::Flag => {
                self.change(true);
                FormRequest::None
            }
            _ => FormRequest::None,
        }
    }

    fn on_enter(&mut self) -> FormRequest {
        match self.focus {
            Field::Test => FormRequest::Test,
            Field::Save => FormRequest::Save,
            Field::Disconnect => FormRequest::Disconnect,
            Field::Cancel => FormRequest::Cancel,
            _ => {
                self.move_focus(true);
                FormRequest::None
            }
        }
    }

    /// Returns the visible schemas of the field. A Redis database must be a number.
    pub fn schemas(&self) -> Result<Vec<String>, Invalid> {
        if !self.has_schemas() {
            return Ok(Vec::new());
        }
        let names = schema_names(self.text(Field::Schemas));
        let engine = self.kind.engine();
        if let Some(engine) = engine
            && !names.iter().all(|name| engine.accepts_database(name))
        {
            let message = if engine == Engine::Redis {
                text::FORM_REDIS_SCHEMAS
            } else {
                engine.database_error()
            };
            return Err(invalid(Field::Schemas, message));
        }
        Ok(names)
    }

    fn number(&self, field: Field, label: &str) -> Result<u64, Invalid> {
        self.trimmed(field)
            .parse()
            .map_err(|_| invalid(field, text::form_needs_number(label)))
    }

    fn optional_path(&self, field: Field) -> Option<PathBuf> {
        Some(self.trimmed(field))
            .filter(|text| !text.is_empty())
            .map(PathBuf::from)
    }

    fn password(&self) -> Option<Secret> {
        Some(self.text(Field::Password))
            .filter(|text| !text.is_empty())
            .map(Secret::new)
    }

    /// A remote address without TLS is the explicit choice of the TLS field. TLS files
    /// need the explicit verification.
    fn tls(&self) -> Result<Tls, Invalid> {
        let ca = self.optional_path(Field::CaFile);
        let client = match (
            self.optional_path(Field::ClientCertificate),
            self.optional_path(Field::ClientKey),
        ) {
            (Some(certificate), Some(key)) => Some(ClientCertificate { certificate, key }),
            (None, None) => None,
            (None, Some(_)) => {
                return Err(invalid(Field::ClientCertificate, text::FORM_CLIENT_PAIR));
            }
            (Some(_), None) => return Err(invalid(Field::ClientKey, text::FORM_CLIENT_PAIR)),
        };
        let files = ca.is_some() || client.is_some();
        match self.tls {
            TlsChoice::Verify => Ok(Tls::Verify(TlsFiles { ca, client })),
            TlsChoice::Auto if files => Err(invalid(Field::Tls, text::FORM_TLS_FILES_AUTO)),
            TlsChoice::Auto => Ok(Tls::Auto),
            TlsChoice::Off if files => Err(invalid(Field::Tls, text::FORM_TLS_FILES)),
            TlsChoice::Off => Ok(Tls::Disabled),
        }
    }

    /// Reads the Elasticsearch fields: the host and the port of a Cloud ID, and the
    /// options. Other engines get the default.
    fn elastic_options(
        &self,
        engine: Engine,
    ) -> Result<(ElasticOptions, Option<(String, u16)>), Invalid> {
        if engine != Engine::Elasticsearch {
            return Ok((ElasticOptions::default(), None));
        }
        let cloud_id = Some(self.trimmed(Field::CloudId))
            .filter(|text| !text.is_empty())
            .map(str::to_owned);
        let place = cloud_id
            .as_deref()
            .map(cloud_id_address)
            .transpose()
            .map_err(|message| invalid(Field::CloudId, message))?;
        if place.is_some() && self.tls == TlsChoice::Off {
            return Err(invalid(Field::Tls, text::FORM_CLOUD_ID_TLS));
        }
        let options = ElasticOptions {
            api_key: self.api_key,
            cloud_id,
        };
        Ok((options, place))
    }

    fn network_target(&self, engine: Engine) -> Result<NetworkTarget, Invalid> {
        let (elastic, cloud) = self.elastic_options(engine)?;
        let http = self.http_options(engine)?;
        let host = match &cloud {
            Some((host, _)) => host.as_str(),
            None => self.trimmed(Field::Host),
        };
        if host.is_empty() {
            return Err(invalid(Field::Host, text::FORM_NEEDS_HOST));
        }
        let user = if (engine == Engine::Elasticsearch && self.api_key)
            || (matches!(engine, Engine::Prometheus | Engine::Loki)
                && self.http_auth != HttpAuth::Basic)
        {
            ""
        } else {
            self.trimmed(Field::User)
        };
        if user.is_empty() && engine.needs_user() {
            return Err(invalid(Field::User, text::FORM_NEEDS_USER));
        }
        let srv = engine == Engine::Mongodb && self.srv;
        let address = if let Some((host, port)) = cloud.clone() {
            Address::Tcp { host, port }
        } else if host.starts_with('/') {
            Address::Socket(PathBuf::from(host))
        } else {
            let port = match self.trimmed(Field::Port) {
                _ if srv => engine.default_port(),
                "" => engine.default_port(),
                port => port
                    .parse()
                    .map_err(|_| invalid(Field::Port, text::form_needs_number(text::FIELD_PORT)))?,
            };
            Address::Tcp {
                host: host.to_owned(),
                port,
            }
        };
        let tls = match self.tls()? {
            // A Cloud ID always uses TLS.
            Tls::Auto if cloud.is_some() => Tls::Verify(TlsFiles::default()),
            tls => tls,
        };
        let database = Some(self.trimmed(Field::Database))
            .filter(|text| !text.is_empty() && engine != Engine::Elasticsearch);
        if database.is_some_and(|name| !engine.accepts_database(name)) {
            return Err(invalid(Field::Database, engine.database_error()));
        }
        if !engine.accepts_socket() && host.starts_with('/') {
            return Err(invalid(Field::Host, text::socket_refused(engine.label())));
        }
        if engine == Engine::Mongodb && host.contains(',') {
            return Err(invalid(Field::Host, text::MONGODB_ONE_HOST));
        }
        Ok(NetworkTarget {
            engine,
            address,
            user: user.to_owned(),
            password: self.password(),
            database: database.map(str::to_owned),
            tls,
            kafka: self.kafka_options(engine, None)?,
            databricks: self.databricks_options(engine)?,
            mongodb: if engine == Engine::Mongodb {
                MongoOptions {
                    srv,
                    params: self.mongodb_params.clone(),
                }
            } else {
                MongoOptions::default()
            },
            elastic,
            http,
            local_port: None,
        })
    }

    /// Reads the options of the HTTP API of Prometheus or Loki. Other engines get the
    /// default.
    fn http_options(&self, engine: Engine) -> Result<HttpOptions, Invalid> {
        if !matches!(engine, Engine::Prometheus | Engine::Loki) {
            return Ok(HttpOptions::default());
        }
        let text = self.trimmed(Field::Header);
        let header = if text.is_empty() {
            None
        } else {
            Some(
                http_header(text)
                    .map(|_| text.to_owned().into_boxed_str())
                    .map_err(|message| invalid(Field::Header, message))?,
            )
        };
        Ok(HttpOptions {
            auth: self.http_auth,
            header,
        })
    }

    /// Reads the Databricks fields. Other engines get the default.
    fn databricks_options(&self, engine: Engine) -> Result<DatabricksOptions, Invalid> {
        if engine != Engine::Databricks {
            return Ok(DatabricksOptions::default());
        }
        let warehouse = warehouse_id(self.trimmed(Field::Warehouse))
            .map_err(|message| invalid(Field::Warehouse, message))?;
        Ok(DatabricksOptions { warehouse })
    }

    /// Reads the Kafka fields. A registry of the connection text stays when the field is
    /// empty. Other engines get the default.
    fn kafka_options(
        &self,
        engine: Engine,
        uri: Option<KafkaOptions>,
    ) -> Result<KafkaOptions, Invalid> {
        if engine != Engine::Kafka {
            return Ok(KafkaOptions::default());
        }
        let uri = uri.unwrap_or_default();
        let url = self.trimmed(Field::RegistryUrl);
        let user = self.trimmed(Field::RegistryUser);
        let url = if url.is_empty() {
            uri.registry.map(|registry| registry.url)
        } else {
            Some(url.to_owned())
        };
        let registry = match url {
            Some(url) => {
                if !url.starts_with("http://") && !url.starts_with("https://") {
                    return Err(invalid(Field::RegistryUrl, text::FORM_REGISTRY_URL));
                }
                Some(Box::new(Registry {
                    url,
                    user: user.to_owned(),
                    password: Some(self.text(Field::RegistryPassword))
                        .filter(|text| !text.is_empty() && !user.is_empty())
                        .map(Secret::new),
                }))
            }
            None if !user.is_empty() => {
                return Err(invalid(Field::RegistryUrl, text::FORM_REGISTRY_URL));
            }
            None => None,
        };
        let group = consumer_group(self.trimmed(Field::ConsumerGroup))
            .map_err(|message| invalid(Field::ConsumerGroup, message))?;
        let topics = topic_filter(self.trimmed(Field::Topics))
            .map_err(|message| invalid(Field::Topics, message))?;
        let max_scan = match self.trimmed(Field::MaxScan) {
            "" => None,
            scan => Some(
                scan.parse::<u64>()
                    .ok()
                    .filter(|scan| *scan > 0)
                    .ok_or_else(|| invalid(Field::MaxScan, text::KAFKA_BAD_MAX_SCAN))?,
            ),
        };
        Ok(KafkaOptions {
            sasl: if self.use_uri { uri.sasl } else { self.sasl },
            registry,
            group: group.or(uri.group),
            topics: if topics.is_empty() {
                uri.topics
            } else {
                topics
            },
            max_scan,
            batch_messages: self.kafka_batch.0,
            batch_bytes: self.kafka_batch.1,
        })
    }

    fn uri_target(&self, engine: Engine) -> Result<NetworkTarget, Invalid> {
        let mut target =
            parse_uri(self.trimmed(Field::Uri)).map_err(|message| invalid(Field::Uri, message))?;
        if target.engine != engine {
            return Err(invalid(Field::Uri, text::FORM_URI_KIND));
        }
        // Only the text gives the password. The password field is for the host of the
        // other entry, and it is not on the screen here.
        target.kafka = self.kafka_options(engine, Some(target.kafka.clone()))?;
        Ok(target)
    }

    fn sqlite_target(&self) -> Result<SqliteTarget, Invalid> {
        let file = self.trimmed(Field::File);
        if file.is_empty() {
            return Err(invalid(Field::File, text::FORM_NEEDS_FILE));
        }
        if file.eq_ignore_ascii_case(":memory:") {
            // A database in memory needs no file, and it lives in one session.
            let mut target = SqliteTarget::in_memory();
            target.foreign_keys = self.foreign_keys;
            let seconds = self.number(Field::BusyTimeout, text::FIELD_BUSY)?;
            target.busy_timeout = Duration::from_secs(seconds);
            return Ok(target);
        }
        validate_path(Path::new(file)).map_err(|error| invalid(Field::File, error.message))?;
        let mut target = SqliteTarget::new(self.file_path(file)?);
        target.foreign_keys = self.foreign_keys;
        let seconds = self.number(Field::BusyTimeout, text::FIELD_BUSY)?;
        target.busy_timeout = Duration::from_secs(seconds);
        Ok(target)
    }

    /// Returns `true` when the file is the URL of a bucket. Then the form shows its keys.
    fn storage_bucket(&self) -> bool {
        DataUrl::parse(self.trimmed(Field::File)).is_ok_and(|url| url.scheme.is_bucket())
    }

    fn optional_text(&self, field: Field) -> Option<String> {
        Some(self.trimmed(field).to_owned()).filter(|text| !text.is_empty())
    }

    fn storage_secret(&self) -> Option<Secret> {
        Some(self.text(Field::StorageSecret))
            .filter(|text| !text.is_empty())
            .map(Secret::new)
    }

    fn duckdb_target(&self) -> Result<DuckdbTarget, Invalid> {
        let file = self.trimmed(Field::File);
        if file.is_empty() {
            return Err(invalid(Field::File, text::FORM_NEEDS_FILE));
        }
        if file.contains("://") {
            // A data file on the network. The user information of the URL stays in it.
            let url = DataUrl::parse(file).map_err(|reason| invalid(Field::File, reason))?;
            let mut target = DuckdbTarget::in_memory();
            if url.scheme.is_bucket() {
                let access_key = self
                    .optional_text(Field::StorageKey)
                    .or_else(|| url.access_key.clone());
                let secret = self.storage_secret();
                let region = self.optional_text(Field::StorageRegion);
                let endpoint = self.optional_text(Field::StorageEndpoint);
                if let Some(access_key) = access_key.filter(|key| !key.trim().is_empty()) {
                    target.storage = Some(Storage {
                        access_key,
                        secret,
                        region,
                        endpoint,
                    });
                } else if secret.is_some() || region.is_some() || endpoint.is_some() {
                    return Err(invalid(Field::StorageKey, text::FORM_STORAGE_NEEDS_KEY));
                }
            }
            target.source = DuckdbSource::DataUrl(url);
            target.read_only = self.read_only;
            return Ok(target);
        }
        if file.eq_ignore_ascii_case(":memory:") {
            // A database in memory needs no file, and it lives in one session.
            let mut target = DuckdbTarget::in_memory();
            target.read_only = self.read_only;
            return Ok(target);
        }
        let mut target = DuckdbTarget::new(self.file_path(file)?);
        target.read_only = self.read_only;
        Ok(target)
    }

    /// Returns the path of the SQLite file. A path that the user writes starts at the
    /// current folder, and it becomes a full path, so the test and the saved connection
    /// open the same file. A saved path keeps its meaning in the configuration.
    fn file_path(&self, file: &str) -> Result<PathBuf, Invalid> {
        if self.stored_file.as_deref() == Some(file) {
            return Ok(PathBuf::from(file));
        }
        std::path::absolute(file).map_err(|_| invalid(Field::File, text::FORM_NO_CURRENT_FOLDER))
    }

    /// Returns the folder of the connection. An empty field gives no folder.
    pub fn folder(&self) -> Result<Option<String>, Invalid> {
        let name = self.trimmed(Field::Folder);
        if name.is_empty() {
            return Ok(None);
        }
        match crate::store::config::folder_error(name) {
            Some(message) => Err(invalid(Field::Folder, message)),
            None => Ok(Some(name.to_owned())),
        }
    }

    /// Returns the command before the connection. An empty field gives no command.
    fn pre_connect(&self, source: &Source) -> Result<Option<String>, Invalid> {
        let command = self.trimmed(Field::PreConnect);
        let Source::Network(target) = source else {
            return Ok(None);
        };
        if command.is_empty() || !self.has_pre_connect() {
            return Ok(None);
        }
        let host = match &target.address {
            Address::Tcp { host, .. } => host.clone(),
            Address::Socket(path) => path.display().to_string(),
        };
        crate::connector::tunnel::check(command, target.engine, &host)
            .map_err(|message| invalid(Field::PreConnect, message))?;
        Ok(Some(command.to_owned()))
    }

    /// Builds the definition. The error names the field and holds no input, because a
    /// connection text can hold a password.
    pub fn definition(&self) -> Result<Definition, Invalid> {
        let name = self.trimmed(Field::Name);
        if name.is_empty() {
            return Err(invalid(Field::Name, text::FORM_NEEDS_NAME));
        }
        let source = match self.kind.engine() {
            None if self.kind == Kind::Duckdb => Source::Duckdb(self.duckdb_target()?),
            None => Source::Sqlite(self.sqlite_target()?),
            Some(engine) if self.use_uri => Source::Network(self.uri_target(engine)?),
            Some(engine) => Source::Network(self.network_target(engine)?),
        };
        let pre_connect = self.pre_connect(&source)?;
        let limit = self.number(Field::Pool, text::FIELD_POOL)?;
        if limit == 0 {
            return Err(invalid(Field::Pool, text::FORM_POOL_ZERO));
        }
        let mut definition = Definition::new(name, source);
        definition.pre_connect = pre_connect;
        definition.read_only = self.read_only;
        definition.production = self.production;
        definition.theme = self.theme.clone();
        definition.icon = self.icon;
        definition.folder = self.folder()?;
        definition.max_connections = usize::try_from(limit).unwrap_or(usize::MAX);
        if self.kind != Kind::Sqlite {
            definition.schemas = self.schemas()?;
        }
        if !self.kind.is_file() {
            let seconds = self.number(Field::ConnectTimeout, text::FIELD_CONNECT)?;
            if seconds == 0 {
                return Err(invalid(
                    Field::ConnectTimeout,
                    text::form_needs_number(text::FIELD_CONNECT),
                ));
            }
            definition.connect_timeout = Duration::from_secs(seconds);
        }
        // A limit of 0 seconds means that the statements have no time limit.
        let seconds = self.number(Field::SqlTimeout, text::FIELD_SQL_TIMEOUT)?;
        definition.sql_timeout = (seconds > 0).then(|| Duration::from_secs(seconds));
        // A limit of 0 seconds keeps the idle sessions open.
        let seconds = self.number(Field::IdleTimeout, text::FIELD_IDLE_TIMEOUT)?;
        definition.idle_timeout = (seconds > 0).then(|| Duration::from_secs(seconds));
        Ok(definition)
    }
}
