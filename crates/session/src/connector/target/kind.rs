//! The kind of a saved connection: one network engine, or a file source.

use serde::{Deserialize, Serialize};

use super::Engine;
use crate::text;

/// The kind of a connection: the `kind` of `config.json` and the choice of the form. A
/// network kind has an `Engine`, and SQLite and DuckDB open a file. A saved file holds
/// the lowercase name, so a name must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    Postgres,
    MySql,
    Sqlite,
    Duckdb,
    Redis,
    Kafka,
    Databricks,
    ClickHouse,
    Trino,
    Libsql,
    Mongodb,
    Elasticsearch,
    Cassandra,
    Prometheus,
    Loki,
}

impl SourceKind {
    /// The kinds in the order of the choice of the connection form.
    pub const FORM_ORDER: [SourceKind; 15] = [
        SourceKind::Postgres,
        SourceKind::MySql,
        SourceKind::Databricks,
        SourceKind::ClickHouse,
        SourceKind::Trino,
        SourceKind::Sqlite,
        SourceKind::Libsql,
        SourceKind::Redis,
        SourceKind::Mongodb,
        SourceKind::Elasticsearch,
        SourceKind::Cassandra,
        SourceKind::Prometheus,
        SourceKind::Loki,
        SourceKind::Duckdb,
        SourceKind::Kafka,
    ];

    /// Returns the engine of a network connection. SQLite and DuckDB have no engine.
    pub fn engine(self) -> Option<Engine> {
        match self {
            SourceKind::Postgres => Some(Engine::Postgres),
            SourceKind::MySql => Some(Engine::MySql),
            SourceKind::Redis => Some(Engine::Redis),
            SourceKind::Kafka => Some(Engine::Kafka),
            SourceKind::Databricks => Some(Engine::Databricks),
            SourceKind::ClickHouse => Some(Engine::ClickHouse),
            SourceKind::Trino => Some(Engine::Trino),
            SourceKind::Libsql => Some(Engine::Libsql),
            SourceKind::Mongodb => Some(Engine::Mongodb),
            SourceKind::Elasticsearch => Some(Engine::Elasticsearch),
            SourceKind::Cassandra => Some(Engine::Cassandra),
            SourceKind::Prometheus => Some(Engine::Prometheus),
            SourceKind::Loki => Some(Engine::Loki),
            SourceKind::Sqlite | SourceKind::Duckdb => None,
        }
    }

    /// The kind of a network engine, the reverse of `engine`.
    pub fn of(engine: Engine) -> Self {
        match engine {
            Engine::Postgres => SourceKind::Postgres,
            Engine::MySql => SourceKind::MySql,
            Engine::Redis => SourceKind::Redis,
            Engine::Kafka => SourceKind::Kafka,
            Engine::Databricks => SourceKind::Databricks,
            Engine::ClickHouse => SourceKind::ClickHouse,
            Engine::Trino => SourceKind::Trino,
            Engine::Libsql => SourceKind::Libsql,
            Engine::Mongodb => SourceKind::Mongodb,
            Engine::Elasticsearch => SourceKind::Elasticsearch,
            Engine::Cassandra => SourceKind::Cassandra,
            Engine::Prometheus => SourceKind::Prometheus,
            Engine::Loki => SourceKind::Loki,
        }
    }

    /// Returns the name of the source for the user.
    pub fn label(self) -> &'static str {
        match self {
            SourceKind::Sqlite => text::VALUE_SQLITE,
            SourceKind::Duckdb => text::VALUE_DUCKDB,
            _ => self.engine().map_or("", Engine::label),
        }
    }

    /// Returns true for a source with session state that runs startup SQL.
    pub fn has_startup_sql(self) -> bool {
        matches!(
            self,
            SourceKind::Postgres | SourceKind::MySql | SourceKind::Sqlite | SourceKind::Duckdb
        )
    }

    /// The dialect that reads the startup SQL of this kind, before a session tells the
    /// exact one.
    pub fn startup_dialect(self) -> crate::sql::Dialect {
        match self {
            SourceKind::MySql => crate::sql::Dialect::MySql,
            SourceKind::Sqlite => crate::sql::Dialect::Sqlite,
            SourceKind::Duckdb => crate::sql::Dialect::DuckDb,
            _ => crate::sql::Dialect::Postgres,
        }
    }

    /// Returns why a connection of this kind refuses its startup SQL. A read-only or
    /// production connection (`guarded`) runs only statements that set the session.
    pub fn startup_sql_refusal(self, sql: &str, guarded: bool) -> Option<&'static str> {
        if !self.has_startup_sql() {
            return Some(text::STARTUP_SQL_SOURCE);
        }
        if sql.chars().count() > 4096 || sql.chars().any(|c| c.is_control() && !c.is_whitespace()) {
            return Some(text::STARTUP_SQL_LONG);
        }
        let dialect = self.startup_dialect();
        let refused = guarded
            && crate::sql::split(sql, dialect).iter().any(|statement| {
                !crate::sql::is_session_setup(&sql[statement.start..statement.end], dialect)
            });
        refused.then_some(text::STARTUP_SQL_GUARDED)
    }

    /// Returns true for a source that holds one file.
    pub fn is_file(self) -> bool {
        self.engine().is_none()
    }
}
