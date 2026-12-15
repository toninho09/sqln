//! The saved definition of a connection and the limits of its executions.

use std::path::PathBuf;
use std::time::Duration;

use super::Scope;
use super::config::DEFAULT_CAP_IN_SQL;
use crate::connector::duckdb::{DuckdbSource, DuckdbTarget, Storage};
use crate::connector::sqlite::SqliteTarget;
use crate::connector::target::{
    Address, ConnectionOptions, Engine, NetworkTarget, OptionName, Secret, Tls,
};
use crate::grid::DEFAULT_LIMIT;

pub const DEFAULT_POOL_LIMIT: usize = 5;
pub const DEFAULT_CONNECT_SECONDS: u64 = 30;
pub const DEFAULT_SQL_SECONDS: u64 = 30;
/// An idle session of the pool closes after this time.
pub const DEFAULT_IDLE_SECONDS: u64 = 300;
pub const DEFAULT_BUSY_SECONDS: u64 = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Sqlite(SqliteTarget),
    Duckdb(DuckdbTarget),
    Network(NetworkTarget),
}

/// The configuration of one connection, without any session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Definition {
    pub name: String,
    pub source: Source,
    pub read_only: bool,
    /// Shows a mark on screen, and a run that can change data asks first.
    pub production: bool,
    pub max_connections: usize,
    pub connect_timeout: Duration,
    /// The time limit of one statement. `None` runs without a limit.
    pub sql_timeout: Option<Duration>,
    /// An idle session of the pool closes after this time. `None` keeps it open.
    pub idle_timeout: Option<Duration>,
    /// The folder of the relative paths. Without a folder, the working folder applies.
    pub base: Option<PathBuf>,
    /// The theme of the tabs of this connection. `None` uses the default theme.
    pub theme: Option<super::config::ThemeName>,
    /// The icon in the list of connections. `None` uses the icon of the database.
    pub icon: Option<super::config::ConnectionIcon>,
    /// The folder of the connection in the explorer. `None` puts it at the top level.
    pub folder: Option<String>,
    /// The schemas, or the Redis databases, that the catalog keeps. An empty list keeps
    /// all. The current schema always stays.
    pub schemas: Vec<String>,
    /// The command that runs before the connection, such as `ssh -L`. It forwards a
    /// local port that SQLN chooses.
    pub pre_connect: Option<String>,
    /// The command that gives the password at each new session, such as
    /// `aws rds generate-db-auth-token`. SQLN keeps no password for the connection.
    pub password_command: Option<String>,
    /// The patterns of the names of the columns that every result hides. A pattern can
    /// hold `*`, and the case does not matter.
    pub mask_columns: Vec<String>,
    /// The statements that each session of the pool runs before it is handed out, such as
    /// `SET search_path = app`. `None` runs nothing.
    pub startup_sql: Option<String>,
}

impl Definition {
    pub fn new(name: impl Into<String>, source: Source) -> Self {
        Self {
            name: name.into(),
            source,
            read_only: false,
            production: false,
            max_connections: DEFAULT_POOL_LIMIT,
            connect_timeout: Duration::from_secs(DEFAULT_CONNECT_SECONDS),
            sql_timeout: Some(Duration::from_secs(DEFAULT_SQL_SECONDS)),
            idle_timeout: Some(Duration::from_secs(DEFAULT_IDLE_SECONDS)),
            base: None,
            theme: None,
            icon: None,
            folder: None,
            schemas: Vec::new(),
            pre_connect: None,
            password_command: None,
            mask_columns: Vec::new(),
            startup_sql: None,
        }
    }

    /// Returns the command that the user must trust before it runs: the command before the
    /// connection, or the password command. A password command has a prefix, so a command
    /// that moves from one field to the other asks again. A command before the connection
    /// that starts with the prefix of a password gets a prefix of its own, so each text of
    /// a field has one key.
    pub fn trusted_command(&self) -> Option<std::borrow::Cow<'_, str>> {
        const PASSWORD: &str = "password: ";
        match (&self.pre_connect, &self.password_command) {
            (Some(command), _) if command.starts_with(PASSWORD) => {
                Some(format!("before: {command}").into())
            }
            (Some(command), _) => Some(command.as_str().into()),
            (None, Some(command)) => Some(format!("{PASSWORD}{command}").into()),
            (None, None) => None,
        }
    }

    fn resolve(&self, path: &std::path::Path) -> PathBuf {
        match &self.base {
            Some(base) => base.join(path),
            None => path.to_owned(),
        }
    }

    /// Returns the source with the relative paths of the files in the base folder.
    pub fn resolved_source(&self) -> Source {
        match &self.source {
            Source::Sqlite(target) => Source::Sqlite(SqliteTarget {
                source: match &target.source {
                    crate::connector::sqlite::SqliteSource::File(path) => {
                        crate::connector::sqlite::SqliteSource::File(self.resolve(path))
                    }
                    memory => memory.clone(),
                },
                ..target.clone()
            }),
            Source::Duckdb(target) => Source::Duckdb(DuckdbTarget {
                source: match &target.source {
                    DuckdbSource::File(path) => DuckdbSource::File(self.resolve(path)),
                    DuckdbSource::Data(path) => DuckdbSource::Data(self.resolve(path)),
                    memory => memory.clone(),
                },
                ..target.clone()
            }),
            Source::Network(target) => {
                let mut target = target.clone();
                if let Tls::Verify(files) = &mut target.tls {
                    files.ca = files.ca.as_deref().map(|path| self.resolve(path));
                    if let Some(client) = &mut files.client {
                        client.certificate = self.resolve(&client.certificate);
                        client.key = self.resolve(&client.key);
                    }
                }
                Source::Network(target)
            }
        }
    }

    /// Returns a definition for a file, with the file name as its name.
    pub fn sqlite(target: SqliteTarget) -> Self {
        let name = match &target.source {
            crate::connector::sqlite::SqliteSource::File(path) => path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned(),
            crate::connector::sqlite::SqliteSource::Memory => ":memory:".to_owned(),
        };
        Self::new(name, Source::Sqlite(target))
    }

    /// Returns a definition for a DuckDB file, with the file name as its name.
    pub fn duckdb(target: DuckdbTarget) -> Self {
        let name = match &target.source {
            DuckdbSource::File(path) | DuckdbSource::Data(path) => path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned(),
            DuckdbSource::DataUrl(url) => url.label(),
            DuckdbSource::Memory => ":memory:".to_owned(),
        };
        Self::new(name, Source::Duckdb(target))
    }

    /// Returns the limits of this connection on top of the application settings.
    /// A database in memory lives in one session, so the pool holds one place and no
    /// idle timeout closes it.
    pub fn settings(&self, base: &Settings) -> Settings {
        let memory = match &self.source {
            Source::Sqlite(target) => target.is_memory(),
            Source::Duckdb(target) => target.is_memory(),
            Source::Network(_) => false,
        };
        let max_scan = match &self.source {
            Source::Network(target) => target.kafka.max_scan,
            _ => None,
        };
        Settings {
            read_only: self.read_only || base.read_only,
            max_scan: max_scan.unwrap_or(base.max_scan),
            max_connections: if memory { 1 } else { self.max_connections },
            connect_timeout: self.connect_timeout,
            sql_timeout: self.sql_timeout,
            idle_timeout: if memory { None } else { self.idle_timeout },
            mask: sqln_core::mask::ColumnMask::new(&self.mask_columns).map(std::sync::Arc::new),
            audit: base
                .audit
                .as_ref()
                .filter(|_| self.production)
                .map(|sink| sink.for_connection(&self.name)),
            startup_sql: self.startup_sql.clone(),
            ..base.clone()
        }
    }

    /// Writes the connection options of the command line. An option that does not
    /// apply to the source is refused with the reason.
    pub fn apply(&mut self, options: &ConnectionOptions) -> Result<(), String> {
        let kafka =
            matches!(&self.source, Source::Network(target) if target.engine == Engine::Kafka);
        let rules = [
            (
                OptionName::ForeignKeys,
                matches!(self.source, Source::Sqlite(_)),
                "SQLite",
            ),
            (
                OptionName::BusyTimeout,
                matches!(self.source, Source::Sqlite(_)),
                "SQLite",
            ),
            (OptionName::RegistryUser, kafka, "Kafka"),
            (OptionName::MaxScan, kafka, "Kafka"),
            (OptionName::BatchMessages, kafka, "Kafka"),
            (OptionName::BatchBytes, kafka, "Kafka"),
            (
                OptionName::ConnectTimeout,
                matches!(self.source, Source::Network(_)),
                "network connections",
            ),
        ];
        if let Some((name, _, place)) = rules
            .into_iter()
            .find(|(name, valid, _)| !valid && options.has(*name))
        {
            return Err(format!("{} is valid only for {place}.", name.title()));
        }
        if kafka && options.read_only.is_some() {
            return Err("Read only has no effect on Kafka. SQLN only reads from Kafka.".to_owned());
        }
        if let Some(read_only) = options.read_only {
            self.read_only = read_only;
            // DuckDB applies the mode only when the database opens.
            if let Source::Duckdb(target) = &mut self.source {
                target.read_only = read_only;
            }
        }
        if let Some(production) = options.production {
            self.production = production;
        }
        if let Some(pool) = options.pool {
            self.max_connections = pool;
        }
        if let Some(time) = options.connect_timeout {
            self.connect_timeout = time;
        }
        if let Some(time) = options.sql_timeout {
            self.sql_timeout = time;
        }
        if let Some(time) = options.idle_timeout {
            self.idle_timeout = time;
        }
        match &mut self.source {
            Source::Sqlite(target) => {
                if options.foreign_keys.is_some() {
                    target.foreign_keys = options.foreign_keys;
                }
                if let Some(time) = options.busy_timeout {
                    target.busy_timeout = time;
                }
            }
            Source::Network(target) => {
                if options.max_scan.is_some() {
                    target.kafka.max_scan = options.max_scan;
                }
                if options.batch_messages.is_some() {
                    target.kafka.batch_messages = options.batch_messages;
                }
                if options.batch_bytes.is_some() {
                    target.kafka.batch_bytes = options.batch_bytes;
                }
                if let Some(user) = &options.registry_user {
                    let registry = target.kafka.registry.as_mut().ok_or(
                        "Registry user needs a Schema Registry. Add registry=<url> to the URI.",
                    )?;
                    registry.user = user.clone();
                }
            }
            Source::Duckdb(_) => {}
        }
        Ok(())
    }

    /// Returns this definition without the password of the session.
    pub fn without_password(&self) -> Self {
        let mut definition = self.clone();
        if let Source::Network(target) = &mut definition.source {
            target.password = None;
            if let Some(registry) = &mut target.kafka.registry {
                registry.password = None;
            }
        }
        definition
    }

    /// Keeps a session password only when the destination and transport context match.
    pub fn keep_password_of(&mut self, old: &Self) {
        let same = match (self.resolved_source(), old.resolved_source()) {
            (Source::Network(new), Source::Network(old)) => {
                new.engine == old.engine
                    && new.user == old.user
                    && new.address == old.address
                    && new.tls == old.tls
            }
            _ => false,
        };
        if same
            && let (Source::Network(new), Source::Network(old)) = (&mut self.source, &old.source)
            && new.password.is_none()
        {
            new.password.clone_from(&old.password);
        }
        // The registry password follows the same rule with its own destination.
        if let (Source::Network(new), Source::Network(old)) = (&mut self.source, &old.source)
            && let (Some(new), Some(old)) = (&mut new.kafka.registry, &old.kafka.registry)
            && new.url == old.url
            && new.user == old.user
            && new.password.is_none()
        {
            new.password.clone_from(&old.password);
        }
    }

    /// The credentials of the bucket of a data file at a URL.
    pub fn storage(&self) -> Option<&Storage> {
        match &self.source {
            Source::Duckdb(target) if matches!(target.source, DuckdbSource::DataUrl(_)) => {
                target.storage.as_ref()
            }
            _ => None,
        }
    }

    /// True when the connection signs in: a network connection, or a DuckDB connection
    /// that reads a bucket with keys.
    pub fn has_credentials(&self) -> bool {
        match &self.source {
            Source::Network(_) => true,
            Source::Duckdb(target) => matches!(
                &target.source,
                DuckdbSource::DataUrl(url) if url.scheme.is_bucket()
            ),
            Source::Sqlite(_) => false,
        }
    }

    /// The password of the session, when the user typed one.
    pub fn password(&self) -> Option<Secret> {
        match &self.source {
            Source::Network(target) => target.password.clone(),
            Source::Duckdb(target) => target
                .storage
                .as_ref()
                .and_then(|storage| storage.secret.clone()),
            Source::Sqlite(_) => None,
        }
    }

    /// Sets the password of the session. The configuration file never receives it.
    pub fn set_password(&mut self, password: Option<Secret>) {
        match &mut self.source {
            Source::Network(target) => target.password = password,
            Source::Duckdb(target) => {
                let key = match &target.source {
                    DuckdbSource::DataUrl(url) if url.scheme.is_bucket() => {
                        url.access_key.clone().unwrap_or_default()
                    }
                    _ => return,
                };
                let storage = target.storage.get_or_insert_with(|| Storage {
                    access_key: key,
                    secret: None,
                    region: None,
                    endpoint: None,
                });
                storage.secret = password;
            }
            Source::Sqlite(_) => {}
        }
    }

    /// Writes the destination, without the password.
    pub fn summary(&self) -> String {
        match &self.source {
            Source::Sqlite(target) => match &target.source {
                crate::connector::sqlite::SqliteSource::File(path) => path.display().to_string(),
                crate::connector::sqlite::SqliteSource::Memory => {
                    ":memory: (until disconnect)".to_owned()
                }
            },
            Source::Duckdb(target) => match &target.source {
                DuckdbSource::File(path) => format!("DuckDB {}", path.display()),
                DuckdbSource::Data(path) => format!("DuckDB view of {}", path.display()),
                // The secret goes to the endpoint, which a project file can set.
                DuckdbSource::DataUrl(url) => match target
                    .storage
                    .as_ref()
                    .and_then(|storage| storage.endpoint.as_deref())
                {
                    Some(endpoint) => format!(
                        "DuckDB view of {} via {}",
                        url.url,
                        crate::grid::printable(endpoint)
                    ),
                    None => format!("DuckDB view of {}", url.url),
                },
                DuckdbSource::Memory => "DuckDB :memory: (until disconnect)".to_owned(),
            },
            Source::Network(target) => {
                let tls = match target.tls {
                    Tls::Disabled => "no TLS",
                    Tls::Verify(_) => "TLS",
                    Tls::Auto => "auto TLS",
                };
                let engine = target.engine.label();
                let place = match &target.address {
                    Address::Tcp { host, port } => format!("{host}:{port}"),
                    Address::Socket(path) => path.display().to_string(),
                };
                match target.user.as_str() {
                    "" => format!("{engine} {place} · {tls}"),
                    user => format!("{engine} {user}@{place} · {tls}"),
                }
            }
        }
    }
}

/// The identity of a saved connection. It does not change when the name changes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ConnectionKey {
    pub scope: Scope,
    pub id: String,
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub row_cap: usize,
    /// The rows of one page in a table tab.
    pub page_size: usize,
    /// `None` runs without a time limit.
    pub sql_timeout: Option<Duration>,
    /// An idle session of the pool closes after this time. `None` keeps it open.
    pub idle_timeout: Option<Duration>,
    pub connect_timeout: Duration,
    /// The time that a statement has to answer after a cancellation.
    pub stop_grace: Duration,
    pub max_connections: usize,
    pub budget_bytes: usize,
    pub read_only: bool,
    /// True adds `LIMIT` with the row cap to a plain read without its own limit.
    pub cap_in_sql: bool,
    /// The `SCAN` that a Kafka read without its own `SCAN` gets.
    pub max_scan: u64,
    /// Where the statements of a production connection go. `None` records nothing:
    /// the preference is off, or the connection is not production.
    pub audit: Option<super::audit::AuditSink>,
    /// The columns that the results of this connection hide. `None` hides nothing.
    pub mask: Option<std::sync::Arc<sqln_core::mask::ColumnMask>>,
    /// The statements that each new session runs, before the context of a console.
    /// `None` runs nothing.
    pub startup_sql: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            row_cap: 1_000,
            page_size: 100,
            sql_timeout: Some(Duration::from_secs(30)),
            idle_timeout: Some(Duration::from_secs(DEFAULT_IDLE_SECONDS)),
            connect_timeout: Duration::from_secs(30),
            stop_grace: Duration::from_secs(5),
            max_connections: 5,
            budget_bytes: DEFAULT_LIMIT,
            read_only: false,
            cap_in_sql: DEFAULT_CAP_IN_SQL,
            max_scan: sqln_lang::kafka::command::DEFAULT_SCAN,
            audit: None,
            mask: None,
            startup_sql: None,
        }
    }
}
