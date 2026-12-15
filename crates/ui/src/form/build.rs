//! Building a definition from the text of the form. Each check names the field that fails.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::*;
use crate::connection::{Definition, Source};
use crate::connector::duckdb::{DataUrl, DuckdbSource, DuckdbTarget, Storage};
use crate::connector::sqlite::{SqliteTarget, validate_path};
use crate::connector::target::{
    Address, ClientCertificate, DatabricksOptions, ElasticOptions, Engine, HttpAuth, HttpOptions,
    KafkaOptions, MongoOptions, NetworkTarget, Registry, Secret, Tls, TlsFiles, cloud_id_address,
    consumer_group, http_header, parse_uri, topic_filter, warehouse_id,
};
use crate::ui::text;

impl ConnectionForm {
    /// Returns the column names to hide, one for each item of the comma list.
    pub fn mask_columns(&self) -> Result<Vec<String>, Invalid> {
        let names = schema_names(self.text(Field::MaskColumns));
        if names.len() > 32
            || names
                .iter()
                .any(|name| name.chars().count() > 128 || name.contains(char::is_control))
        {
            return Err(invalid(Field::MaskColumns, text::FORM_MASK_COLUMNS_LONG));
        }
        Ok(names)
    }

    /// Returns the startup SQL of the field, or `None` when it is empty or the source has
    /// none. A read-only or production connection takes only session settings.
    pub fn startup_sql(&self) -> Result<Option<String>, Invalid> {
        let sql = self.trimmed(Field::StartupSql);
        if sql.is_empty() || !self.kind.has_startup_sql() {
            return Ok(None);
        }
        match self
            .kind
            .startup_sql_refusal(sql, self.read_only || self.production)
        {
            Some(reason) => Err(invalid(Field::StartupSql, reason)),
            None => Ok(Some(sql.to_owned())),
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

    pub(super) fn number(&self, field: Field, label: &str) -> Result<u64, Invalid> {
        self.trimmed(field)
            .parse()
            .map_err(|_| invalid(field, text::form_needs_number(label)))
    }

    fn optional_path(&self, field: Field) -> Option<PathBuf> {
        Some(self.trimmed(field))
            .filter(|text| !text.is_empty())
            .map(PathBuf::from)
    }

    pub(super) fn password(&self) -> Option<Secret> {
        Some(self.text(Field::Password))
            .filter(|text| !text.is_empty())
            .map(Secret::new)
    }

    /// A remote address without TLS is the explicit choice of the TLS field. TLS files
    /// need the explicit verification.
    pub(super) fn tls(&self) -> Result<Tls, Invalid> {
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
    pub(super) fn storage_bucket(&self) -> bool {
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
    pub(super) fn pre_connect(&self, source: &Source) -> Result<Option<String>, Invalid> {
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

    /// Returns the command that gives the password. An empty field gives no command.
    pub(super) fn password_command(&self, source: &Source) -> Result<Option<String>, Invalid> {
        let command = self.trimmed(Field::PasswordCommand);
        let Source::Network(target) = source else {
            return Ok(None);
        };
        if command.is_empty() || !self.has_password_command() {
            return Ok(None);
        }
        crate::connector::token::check(command, target.engine)
            .map_err(|message| invalid(Field::PasswordCommand, message))?;
        if !self.trimmed(Field::PreConnect).is_empty() && self.has_pre_connect() {
            return Err(invalid(
                Field::PasswordCommand,
                text::PASSWORD_COMMAND_PRE_CONNECT,
            ));
        }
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
            None if self.kind == SourceKind::Duckdb => Source::Duckdb(self.duckdb_target()?),
            None => Source::Sqlite(self.sqlite_target()?),
            Some(engine) if self.use_uri => Source::Network(self.uri_target(engine)?),
            Some(engine) => Source::Network(self.network_target(engine)?),
        };
        let pre_connect = self.pre_connect(&source)?;
        let password_command = self.password_command(&source)?;
        let mut source = source;
        if password_command.is_some()
            && let Source::Network(target) = &mut source
        {
            // The command gives the password, so the definition keeps none.
            target.password = None;
        }
        let limit = self.number(Field::Pool, text::FIELD_POOL)?;
        if limit == 0 {
            return Err(invalid(Field::Pool, text::FORM_POOL_ZERO));
        }
        let mut definition = Definition::new(name, source);
        definition.pre_connect = pre_connect;
        definition.password_command = password_command;
        definition.mask_columns = self.mask_columns()?;
        definition.startup_sql = self.startup_sql()?;
        definition.read_only = self.read_only;
        definition.production = self.production;
        definition.theme = self.theme.clone();
        definition.icon = self.icon;
        definition.folder = self.folder()?;
        definition.max_connections = usize::try_from(limit).unwrap_or(usize::MAX);
        if self.kind != SourceKind::Sqlite {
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
