//! The contract of the connectors and the drivers, at the paths of the old
//! `connector` module. Each driver is a Cargo feature; a build without one opens an
//! [`Unavailable`] connector for its connections.

use std::sync::Arc;

use async_trait::async_trait;
pub use sqln_session::connector::*;
use sqln_sql::sql::Dialect;

use self::target::{Engine, NetworkTarget};
use sqln_store::store::connection::{Definition, Source};

#[cfg(feature = "postgres")]
pub mod postgres {
    pub use sqln_postgres::*;
}

#[cfg(feature = "mysql")]
pub mod mysql {
    pub use sqln_mysql::*;
}

pub mod sqlite {
    pub use sqln_session::connector::sqlite::*;
    #[cfg(feature = "sqlite")]
    pub use sqln_sqlite::*;
}

pub mod duckdb {
    #[cfg(feature = "duckdb")]
    pub use sqln_duckdb::*;
    pub use sqln_session::connector::duckdb::*;

    #[cfg(not(feature = "duckdb"))]
    pub fn extension_installed(_extension: Extension) -> Result<bool, super::ConnectError> {
        Err(unavailable())
    }

    #[cfg(not(feature = "duckdb"))]
    pub fn install_extension(_extension: Extension) -> Result<(), super::ConnectError> {
        Err(unavailable())
    }

    #[cfg(not(feature = "duckdb"))]
    fn unavailable() -> super::ConnectError {
        super::ConnectError::new("This build does not include DuckDB. Enable the duckdb feature.")
    }
}

pub mod redis {
    #[cfg(feature = "redis")]
    pub use sqln_redis::*;
    pub use sqln_session::connector::redis::*;
}

pub mod kafka {
    #[cfg(feature = "kafka")]
    pub use sqln_kafka::*;
    pub use sqln_lang::kafka::*;
}

#[cfg(feature = "databricks")]
pub mod databricks {
    pub use sqln_databricks::*;
}

#[cfg(feature = "clickhouse")]
pub mod clickhouse {
    pub use sqln_http::clickhouse::*;
}

#[cfg(feature = "trino")]
pub mod trino {
    pub use sqln_http::trino::*;
}

#[cfg(feature = "libsql")]
pub mod libsql {
    pub use sqln_http::libsql::*;
}

#[cfg(feature = "mongodb")]
pub mod mongodb {
    pub use sqln_mongodb::*;
}

#[cfg(feature = "elasticsearch")]
pub mod elasticsearch {
    pub use sqln_http::elasticsearch::*;
}

#[cfg(feature = "cassandra")]
pub mod cassandra {
    pub use sqln_cassandra::*;
}

#[cfg(feature = "prometheus")]
pub mod prometheus {
    pub use sqln_http::prometheus::*;
}

#[cfg(feature = "loki")]
pub mod loki {
    pub use sqln_http::loki::*;
}

/// The connector of a source whose driver is not in this build. It keeps the dialect of
/// the source, so the connection stays visible and editable, and each connection
/// attempt explains the missing feature.
pub struct Unavailable {
    dialect: Dialect,
    driver: &'static str,
    feature: &'static str,
}

impl Unavailable {
    pub fn new(dialect: Dialect, driver: &'static str, feature: &'static str) -> Self {
        Self {
            dialect,
            driver,
            feature,
        }
    }

    /// The connector of a network engine whose feature is not in this build.
    pub fn network(engine: Engine) -> Self {
        Self::new(engine.dialect(), engine.label(), engine.id())
    }

    /// The text of each connection attempt.
    pub fn message(&self) -> String {
        format!(
            "This build of sqln has no {} driver. Install a build with the `{}` feature.",
            self.driver, self.feature
        )
    }
}

#[async_trait]
impl Connector for Unavailable {
    fn dialect(&self) -> Dialect {
        self.dialect
    }

    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError> {
        Err(ConnectError::new(self.message()))
    }
}

/// Opens the connector of a network address.
pub fn network_connector(target: NetworkTarget) -> Arc<dyn Connector> {
    install_languages();
    match target.engine {
        #[cfg(feature = "postgres")]
        Engine::Postgres => Arc::new(postgres::PostgresConnector::new(target)),
        #[cfg(feature = "mysql")]
        Engine::MySql => Arc::new(mysql::MySqlConnector::new(target)),
        #[cfg(feature = "redis")]
        Engine::Redis => Arc::new(redis::RedisConnector::new(target)),
        #[cfg(feature = "kafka")]
        Engine::Kafka => Arc::new(kafka::KafkaConnector::new(target)),
        #[cfg(feature = "databricks")]
        Engine::Databricks => Arc::new(databricks::DatabricksConnector::new(target)),
        #[cfg(feature = "clickhouse")]
        Engine::ClickHouse => Arc::new(clickhouse::ClickHouseConnector::new(target)),
        #[cfg(feature = "trino")]
        Engine::Trino => Arc::new(trino::TrinoConnector::new(target)),
        #[cfg(feature = "libsql")]
        Engine::Libsql => Arc::new(libsql::LibsqlConnector::new(target)),
        #[cfg(feature = "mongodb")]
        Engine::Mongodb => Arc::new(mongodb::MongoConnector::new(target)),
        #[cfg(feature = "elasticsearch")]
        Engine::Elasticsearch => Arc::new(elasticsearch::ElasticConnector::new(target)),
        #[cfg(feature = "cassandra")]
        Engine::Cassandra => Arc::new(cassandra::CassandraConnector::new(target)),
        #[cfg(feature = "prometheus")]
        Engine::Prometheus => Arc::new(prometheus::PrometheusConnector::new(target)),
        #[cfg(feature = "loki")]
        Engine::Loki => Arc::new(loki::LokiConnector::new(target)),
        #[allow(unreachable_patterns)]
        engine => Arc::new(Unavailable::network(engine)),
    }
}

/// Opens the connector of a saved definition.
/// Gives the rules of the languages that live in their own crates to `sqln-sql`. Each
/// entry point that reads a console calls it; a second call does nothing.
pub fn install_languages() {
    sqln_lang::install();
}

/// Creates a new SQLite file from a script. A build without the SQLite driver refuses.
pub fn create_sqlite_file(path: &std::path::Path, script: &str) -> Result<(), String> {
    #[cfg(feature = "sqlite")]
    return sqlite::create_file(path, script);
    #[cfg(not(feature = "sqlite"))]
    {
        let _ = (path, script);
        Err("This build has no SQLite driver. Build SQLN with the `sqlite` feature.".to_owned())
    }
}

pub fn open(definition: &Definition) -> Arc<dyn Connector> {
    install_languages();
    match definition.resolved_source() {
        #[cfg(feature = "sqlite")]
        Source::Sqlite(target) => Arc::new(sqlite::SqliteConnector::new(target)),
        #[cfg(not(feature = "sqlite"))]
        Source::Sqlite(_) => Arc::new(Unavailable::new(Dialect::Sqlite, "SQLite", "sqlite")),
        #[cfg(feature = "duckdb")]
        Source::Duckdb(target) => Arc::new(duckdb::DuckdbConnector::new(duckdb::DuckdbTarget {
            // DuckDB applies read-only when the file opens, so the definition decides
            // it here, in one place.
            read_only: definition.read_only,
            ..target
        })),
        #[cfg(not(feature = "duckdb"))]
        Source::Duckdb(_) => Arc::new(Unavailable::new(Dialect::DuckDb, "DuckDB", "duckdb")),
        Source::Network(target) => match (&definition.pre_connect, &definition.password_command) {
            (Some(command), _) => Arc::new(tunnel::TunnelConnector::new(
                target,
                command.clone(),
                network_connector,
            )),
            (None, Some(command)) => Arc::new(token::TokenConnector::new(
                target,
                command.clone(),
                network_connector,
            )),
            (None, None) => network_connector(target),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connector::sqlite::SqliteTarget;

    fn connect_error(connector: &dyn Connector) -> String {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("test runtime");
        match runtime.block_on(connector.connect()) {
            Ok(_) => panic!("the connector connected"),
            Err(error) => error.message,
        }
    }

    #[test]
    fn unavailable_keeps_dialect_and_names_the_feature() {
        let connector = Unavailable::new(Dialect::Kafka, "Kafka", "kafka");
        assert_eq!(connector.dialect(), Dialect::Kafka);
        let message = connect_error(&connector);
        assert!(message.contains("no Kafka driver"), "{message}");
        assert!(message.contains("`kafka` feature"), "{message}");
    }

    #[test]
    fn unavailable_network_engine_names_its_label_and_feature() {
        let connector = Unavailable::network(Engine::Libsql);
        assert_eq!(connector.dialect(), Dialect::Sqlite);
        let message = connect_error(&connector);
        assert!(message.contains("no libSQL/Turso driver"), "{message}");
        assert!(message.contains("`libsql` feature"), "{message}");
    }

    #[cfg(not(feature = "sqlite"))]
    #[test]
    fn build_without_sqlite_opens_unavailable_connector() {
        let definition = Definition::sqlite(SqliteTarget::new("missing.db"));
        let connector = open(&definition);
        assert_eq!(connector.dialect(), Dialect::Sqlite);
        let message = connect_error(connector.as_ref());
        assert!(message.contains("no SQLite driver"), "{message}");
    }

    #[cfg(feature = "sqlite")]
    #[test]
    fn build_with_sqlite_opens_the_driver() {
        let definition = Definition::sqlite(SqliteTarget::new("missing.db"));
        let connector = open(&definition);
        assert_eq!(connector.dialect(), Dialect::Sqlite);
        let message = connect_error(connector.as_ref());
        assert!(!message.contains("driver"), "{message}");
    }
}
