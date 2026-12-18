//! SQL text analysis. This module accepts incomplete text and never fails.

mod classify;
pub mod clause;
pub mod cql;
mod derived;
pub mod diagnostics;
pub mod dialect;
mod fingerprint;
pub mod format;
mod lexer;
pub mod literal;
mod no_where;
pub mod parameters;
pub mod request;
mod risk;
mod statement;
mod subquery;
pub mod window;

pub use classify::{
    CopyDirection, CopyStdio, TransactionControl, changes_rows, changes_state,
    changes_without_result, commits_implicitly, copy_stdio, counts_rows, first_keyword,
    is_continuous, is_known_kafka_read, is_known_read, is_known_redis_read, is_plain_read,
    is_secret, is_session_setup, keeps_session_state, production_row_limit,
    removes_prepared_statements, transaction_control, with_row_limit,
};
pub use derived::derived_columns;
pub use fingerprint::{Fingerprint, fingerprint};
pub use format::format_statement;
pub use lexer::{Lexer, Token, TokenKind, tokenize};
pub use no_where::lacks_where;
pub use risk::{RunRisk, run_risk};
pub use statement::{Statement, split, split_tokens, statement_at};
pub use subquery::subquery_at;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    Postgres,
    MySql,
    /// MySQL with the mode `NO_BACKSLASH_ESCAPES`, which a session reads from the server:
    /// a backslash inside a string is a plain character. The user cannot choose it, so
    /// `ALL` does not hold it.
    MySqlNoBackslash,
    /// MySQL with the mode `ANSI_QUOTES`: `"…"` is a name, not a string.
    MySqlAnsiQuotes,
    /// MySQL with the modes `ANSI_QUOTES` and `NO_BACKSLASH_ESCAPES`.
    MySqlAnsiNoBackslash,
    Sqlite,
    DuckDb,
    /// Redis and Valkey commands. This text is not SQL.
    Redis,
    /// Kafka line commands and the SELECT subset of SQLN.
    Kafka,
    /// Databricks SQL on a SQL warehouse.
    Databricks,
    ClickHouse,
    /// Trino SQL on a coordinator, over the REST protocol.
    Trino,
    /// The MongoDB shell subset of SQLN. This text is not SQL.
    Mongodb,
    /// Elasticsearch and OpenSearch: REST requests of the Kibana console, and SQL.
    Elasticsearch,
    /// CQL of Cassandra and ScyllaDB.
    Cassandra,
    /// Prometheus: PromQL and the requests of its HTTP API.
    Prometheus,
    /// Grafana Loki: LogQL and the requests of its HTTP API. This text is not SQL.
    Loki,
}

impl Dialect {
    pub const ALL: [Dialect; 14] = [
        Dialect::Postgres,
        Dialect::MySql,
        Dialect::Sqlite,
        Dialect::DuckDb,
        Dialect::Redis,
        Dialect::Kafka,
        Dialect::Databricks,
        Dialect::ClickHouse,
        Dialect::Trino,
        Dialect::Mongodb,
        Dialect::Elasticsearch,
        Dialect::Cassandra,
        Dialect::Prometheus,
        Dialect::Loki,
    ];

    /// Returns the name of the dialect on the command line.
    pub fn name(self) -> &'static str {
        match self {
            Dialect::Postgres => "postgres",
            Dialect::MySql
            | Dialect::MySqlNoBackslash
            | Dialect::MySqlAnsiQuotes
            | Dialect::MySqlAnsiNoBackslash => "mysql",
            Dialect::Sqlite => "sqlite",
            Dialect::DuckDb => "duckdb",
            Dialect::Redis => "redis",
            Dialect::Kafka => "kafka",
            Dialect::Databricks => "databricks",
            Dialect::ClickHouse => "clickhouse",
            Dialect::Trino => "trino",
            Dialect::Mongodb => "mongodb",
            Dialect::Elasticsearch => "elasticsearch",
            Dialect::Cassandra => "cassandra",
            Dialect::Prometheus => "prometheus",
            Dialect::Loki => "loki",
        }
    }

    /// Returns the dialect without the modes of a server session, so two connections to
    /// the same kind of database compare equal. Each MySQL mode gives `MySql`.
    pub fn base(self) -> Self {
        match self {
            Dialect::MySqlNoBackslash
            | Dialect::MySqlAnsiQuotes
            | Dialect::MySqlAnsiNoBackslash => Dialect::MySql,
            dialect => dialect,
        }
    }

    /// Returns the MySQL dialect of the modes that a session reads from `@@SESSION.sql_mode`.
    pub fn mysql_with_modes(no_backslash: bool, ansi_quotes: bool) -> Self {
        match (no_backslash, ansi_quotes) {
            (false, false) => Dialect::MySql,
            (true, false) => Dialect::MySqlNoBackslash,
            (false, true) => Dialect::MySqlAnsiQuotes,
            (true, true) => Dialect::MySqlAnsiNoBackslash,
        }
    }

    /// Finds the dialect of a command-line name.
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|dialect| dialect.name() == name)
    }

    /// Returns true for a source with native commands instead of SQL. Redis and Kafka
    /// use `#` line comments, and Kafka also accepts SELECT, without the relational SQL
    /// features. MongoDB uses its shell subset. Elasticsearch takes REST requests, and its
    /// SQL statements have their own rules in `sqln-lang`. CQL looks like SQL,
    /// but it has no joins, subqueries, or `OFFSET`.
    pub fn is_command_line(self) -> bool {
        self.language() != dialect::Language::Sql
    }
}

/// The schema of the Prometheus explorer that holds the labels.
pub const PROMETHEUS_LABELS: &str = "labels";

/// Returns true when the explorer of a source hides a schema, such as the labels that
/// only the completion of Prometheus reads.
pub fn hidden_schema(language: dialect::Language, schema: &str) -> bool {
    match language {
        dialect::Language::Prometheus => schema == PROMETHEUS_LABELS,
        _ => false,
    }
}

pub fn parser_dialect(dialect: Dialect) -> Option<&'static dyn sqlparser::dialect::Dialect> {
    dialect.sql().parser()
}

/// Wraps a name in `open` quotes and doubles the quotes inside the name.
pub fn quote_with(name: &str, open: char) -> String {
    let mut quoted = String::with_capacity(name.len() + 2);
    quoted.push(open);
    for (index, part) in name.split(open).enumerate() {
        if index > 0 {
            quoted.push(open);
            quoted.push(open);
        }
        quoted.push_str(part);
    }
    quoted.push(open);
    quoted
}

/// Writes a name with the identifier quotes of the dialect. It always quotes.
pub fn quote_identifier(name: &str, dialect: Dialect) -> String {
    quote_with(name, dialect.syntax().identifier_quote)
}

/// Returns the relation as the `FROM` clause writes it.
pub fn from_clause(relation: &crate::catalog::RelationRef, dialect: Dialect) -> String {
    // DuckDB names a schema of an attached database as `catalog.schema`, and each part
    // needs its own quotes.
    let schema = if dialect.syntax().dotted_schema {
        relation
            .schema
            .split('.')
            .map(|part| quote_identifier(part, dialect))
            .collect::<Vec<_>>()
            .join(".")
    } else {
        quote_identifier(&relation.schema, dialect)
    };
    format!("{schema}.{}", quote_identifier(&relation.relation, dialect))
}

/// Writes a PostgreSQL literal in the `E` form, which does not change with
/// `standard_conforming_strings`. Other text cannot end this literal early.
pub fn escape_literal(text: &str) -> String {
    format!("E{}", quote_with(&text.replace('\\', "\\\\"), '\''))
}

/// Writes text as a string literal of the dialect. MySQL also reads a backslash as an escape.
/// Databricks also writes a `'` inside the text with a backslash.
pub fn quote_literal(text: &str, dialect: Dialect) -> String {
    let syntax = dialect.syntax();
    let text = if syntax.literal_backslash {
        std::borrow::Cow::Owned(text.replace('\\', "\\\\"))
    } else {
        std::borrow::Cow::Borrowed(text)
    };
    if syntax.backslash_quote {
        format!("'{}'", text.replace('\'', "\\'"))
    } else {
        quote_with(&text, '\'')
    }
}
