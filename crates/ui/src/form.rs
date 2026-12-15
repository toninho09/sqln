//! The connection form. It holds text only, and it builds a definition on request.

use std::collections::HashMap;

use zeroize::Zeroizing;

use crate::connection::{
    DEFAULT_BUSY_SECONDS, DEFAULT_CONNECT_SECONDS, DEFAULT_IDLE_SECONDS, DEFAULT_POOL_LIMIT,
    DEFAULT_SQL_SECONDS, Definition, Source,
};
use crate::connector::Failure;
use crate::connector::target::{Address, Engine, HttpAuth, NetworkTarget, Sasl, SourceKind, Tls};
use crate::exec::ConnectionId;
use crate::mark_list::MarkList;
use crate::store::Scope;
use crate::store::config::{ConnectionIcon, CredentialName, ThemeName};
use crate::ui::theme::ThemeCatalog;

mod edit;

mod build;
mod schema_list;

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
    /// The names of the result columns whose values the grid, the copy, the export, and the
    /// agent show as `********`. A name can hold `*` as a wildcard.
    MaskColumns,
    /// The statements that each session runs after it connects, separated by `;`.
    StartupSql,
    ConnectTimeout,
    SqlTimeout,
    IdleTimeout,
    /// The command that runs before the connection, such as `ssh -L`.
    PreConnect,
    /// The command that gives the password at each new session, such as
    /// `aws rds generate-db-auth-token`.
    PasswordCommand,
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
            | Field::PasswordCommand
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
        self.is_path() || matches!(self, Field::Schemas | Field::StartupSql)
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
    pub kind: SourceKind,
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
            kind: SourceKind::Postgres,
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
        form.set(Field::MaskColumns, definition.mask_columns.join(", "));
        form.set(
            Field::StartupSql,
            definition.startup_sql.clone().unwrap_or_default(),
        );
        form.set(
            Field::PreConnect,
            definition.pre_connect.clone().unwrap_or_default(),
        );
        form.set(
            Field::PasswordCommand,
            definition.password_command.clone().unwrap_or_default(),
        );
        match &definition.source {
            Source::Sqlite(target) => {
                form.kind = SourceKind::Sqlite;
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
                form.kind = SourceKind::Duckdb;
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
        self.kind = SourceKind::of(target.engine);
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

    pub fn set(&mut self, field: Field, value: String) {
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
            SourceKind::Sqlite => {
                fields.extend([Field::File, Field::ForeignKeys, Field::BusyTimeout])
            }
            SourceKind::Duckdb => {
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
                let cloud = self.kind == SourceKind::Elasticsearch
                    && !self.trimmed(Field::CloudId).is_empty();
                if self.kind == SourceKind::Elasticsearch {
                    fields.push(Field::CloudId);
                }
                if !cloud {
                    fields.push(Field::Host);
                }
                if self.kind == SourceKind::Mongodb {
                    fields.push(Field::Srv);
                }
                // A SRV host has no port.
                if !(self.kind == SourceKind::Mongodb && self.srv) && !cloud {
                    fields.push(Field::Port);
                }
                if !matches!(
                    self.kind,
                    SourceKind::Kafka
                        | SourceKind::Libsql
                        | SourceKind::Elasticsearch
                        | SourceKind::Prometheus
                        | SourceKind::Loki
                ) {
                    fields.push(Field::Database);
                }
                // Databricks and libSQL read only the token, in the password field. An
                // API key of Elasticsearch needs no user.
                match self.kind {
                    SourceKind::Databricks => fields.push(Field::Warehouse),
                    SourceKind::Libsql => {}
                    SourceKind::Elasticsearch => {
                        fields.push(Field::ElasticAuth);
                        if !self.api_key {
                            fields.push(Field::User);
                        }
                    }
                    SourceKind::Prometheus | SourceKind::Loki => {
                        fields.push(Field::HttpAuth);
                        if self.http_auth == HttpAuth::Basic {
                            fields.push(Field::User);
                        }
                    }
                    _ => fields.push(Field::User),
                }
                // A password command gives the password, so no field keeps one.
                if !self.uses_password_command() {
                    fields.push(Field::Password);
                }
                if self.has_password_command() {
                    fields.push(Field::PasswordCommand);
                }
                if matches!(self.kind, SourceKind::Prometheus | SourceKind::Loki) {
                    fields.push(Field::Header);
                }
                if self.kind == SourceKind::Kafka {
                    fields.push(Field::Sasl);
                }
                if !self.uses_password_command() {
                    fields.push(Field::Credential);
                }
                fields.extend([
                    Field::Tls,
                    Field::CaFile,
                    Field::ClientCertificate,
                    Field::ClientKey,
                ]);
            }
        }
        if self.kind == SourceKind::Kafka {
            fields.extend([
                Field::RegistryUrl,
                Field::RegistryUser,
                Field::RegistryPassword,
            ]);
        }
        if self.has_schemas() {
            fields.push(Field::Schemas);
        }
        if self.kind == SourceKind::Kafka {
            fields.extend([Field::ConsumerGroup, Field::Topics, Field::MaxScan]);
        }
        fields.push(Field::Pool);
        // SQLN only reads from Kafka, so the flag has no effect there.
        if self.kind != SourceKind::Kafka {
            fields.push(Field::ReadOnly);
        }
        fields.push(Field::Production);
        fields.push(Field::MaskColumns);
        if self.kind.has_startup_sql() {
            fields.push(Field::StartupSql);
        }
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

    /// Returns true for a source whose password a command can give.
    fn has_password_command(&self) -> bool {
        self.kind
            .engine()
            .is_some_and(Engine::accepts_password_command)
    }

    /// Returns true when a password command gives the password of the form.
    pub fn uses_password_command(&self) -> bool {
        self.has_password_command() && !self.trimmed(Field::PasswordCommand).is_empty()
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
            SourceKind::Sqlite
                | SourceKind::Libsql
                | SourceKind::Kafka
                | SourceKind::Elasticsearch
                | SourceKind::Prometheus
                | SourceKind::Loki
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
}
