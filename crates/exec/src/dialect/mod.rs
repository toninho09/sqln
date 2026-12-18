//! The features of each dialect in executions: the completion of words and command
//! lines, the plan, the diagram, the AI rules, and the family of the catalog reads. Each
//! dialect has one file here, and `features` is the only `match` that chooses it. The
//! lexical rules are in `sqln_sql::sql::dialect`.

mod cassandra;
mod clickhouse;
mod databricks;
mod duckdb;
mod elasticsearch;
mod kafka;
mod loki;
mod mongodb;
mod mysql;
mod postgres;
mod prometheus;
mod redis;
mod sqlite;
mod trino;

use crate::catalog::Catalog;
use crate::complete::Completion;
use crate::import::infer::Kind;
use crate::plan::PlanSyntax;
use crate::sql::window::Window;
use crate::sql::{Dialect, Statement};

/// The SQL family whose catalog reads, DDL, and data edits a dialect follows: the schema
/// compare, the DDL of an object, and the edit of table rows. A dialect chooses one family
/// in its file, or `None` when it has none of these features. A new family needs a new arm
/// in each `match` on `Family`, and the compiler shows each one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Postgres,
    MySql,
    /// `ALTER TABLE` adds only simple columns, and a rebuild makes each other change.
    Sqlite,
}

impl Family {
    /// The script runs in one transaction, with the schema in `search_path`.
    pub fn transactional_ddl(self) -> bool {
        match self {
            Family::Postgres => true,
            Family::MySql | Family::Sqlite => false,
        }
    }

    /// Each key has a name of its own.
    pub fn named_keys(self) -> bool {
        match self {
            Family::Postgres | Family::MySql => true,
            Family::Sqlite => false,
        }
    }

    /// The clause after a read that locks its row until the end of a data edit.
    pub fn row_lock(self) -> &'static str {
        match self {
            Family::Postgres | Family::MySql => " FOR UPDATE",
            // SQLite locks the whole database with `BEGIN IMMEDIATE`.
            Family::Sqlite => "",
        }
    }

    /// The statement that starts the transaction of a data edit.
    pub fn edit_begin(self) -> &'static str {
        match self {
            Family::Postgres | Family::MySql => "BEGIN",
            Family::Sqlite => "BEGIN IMMEDIATE",
        }
    }

    /// An update that keeps each value reports zero changed rows, as in MySQL.
    pub fn counts_changed_values(self) -> bool {
        match self {
            Family::MySql => true,
            Family::Postgres | Family::Sqlite => false,
        }
    }

    /// A data edit needs a transactional table engine (InnoDB), as in MySQL.
    pub fn checks_table_engine(self) -> bool {
        match self {
            Family::MySql => true,
            Family::Postgres | Family::Sqlite => false,
        }
    }

    /// Writes an insert where every column takes its default.
    pub fn insert_defaults(self, table: &str) -> String {
        match self {
            Family::MySql => format!("INSERT INTO {table} () VALUES ();"),
            Family::Postgres | Family::Sqlite => format!("INSERT INTO {table} DEFAULT VALUES;"),
        }
    }

    /// A column can be `GENERATED ALWAYS AS IDENTITY`, which refuses an explicit value.
    pub fn always_identity(self) -> bool {
        match self {
            Family::Postgres => true,
            Family::MySql | Family::Sqlite => false,
        }
    }
}

/// Returns the family of a dialect, or `None` for a source without these features.
pub fn family(dialect: Dialect) -> Option<Family> {
    Some(features(dialect).catalog_sql()?.family())
}

/// The engine of a dialect, which names its mark in the icon set of a theme. A new
/// engine needs a new arm in each `match` on `Engine`, and the compiler shows each one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Postgres,
    MySql,
    Sqlite,
    DuckDb,
    Redis,
    Kafka,
    Databricks,
    ClickHouse,
    Trino,
    Mongodb,
    Elasticsearch,
    Cassandra,
    /// Prometheus, over its HTTP API.
    Prometheus,
    /// Grafana Loki, over its HTTP API.
    Loki,
}

/// How a dialect loads the rows of a file into a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportStyle {
    /// SQL `INSERT` statements, which a transaction can undo.
    Rows,
    /// The documents of one `_bulk` request for each batch, without a transaction. The
    /// `_id` column gives the id of a document.
    Documents,
}

/// How a dialect writes an `INSERT` that meets a row with the same key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Upsert {
    /// `ON CONFLICT (keys) DO NOTHING | DO UPDATE SET c = excluded.c`.
    OnConflict,
    /// `ON DUPLICATE KEY UPDATE c = VALUES(c)`, or `c = c` to skip a row.
    OnDuplicate,
}

/// The words that completion offers for a dialect. A slice of lists keeps shared lists
/// in one place.
#[derive(Clone, Copy, Debug)]
pub struct Vocabulary {
    pub keywords: &'static [&'static [&'static str]],
    /// The words that start a statement.
    pub starters: &'static [&'static [&'static str]],
    pub types: &'static [&'static str],
    /// The types after `CAST`, when they are not `types`.
    pub cast_types: Option<&'static [&'static str]>,
    /// The functions with their signatures.
    pub functions: &'static [&'static [(&'static str, &'static str)]],
    /// The source has `ILIKE`.
    pub ilike: bool,
    /// The actions after `ALTER TABLE name`.
    pub alter_table_actions: &'static [&'static str],
    /// `MODIFY` and `CHANGE` change a column, as in MySQL.
    pub modify_column: bool,
    /// `ALTER COLUMN … TYPE` changes the type of a column, as in PostgreSQL.
    pub alter_column_type: bool,
    /// The options of each column definition, after the common ones.
    pub column_options: &'static [&'static str],
    /// The options of an integer column, after `column_options`.
    pub integer_options: &'static [&'static str],
    /// `INTEGER PRIMARY KEY` accepts `AUTOINCREMENT`, as in SQLite.
    pub integer_key_autoincrement: bool,
    /// `ORDER BY` accepts `NULLS FIRST` and `NULLS LAST`.
    pub nulls_order: bool,
    /// The join that completion adds after the common joins.
    pub join_extra: &'static str,
    /// The words that end a query after its other clauses, such as `ALLOW FILTERING` in
    /// CQL. Completion offers them after `FROM`, `WHERE`, `GROUP BY`, `ORDER BY`, and
    /// `LIMIT`, and never in the list of `SELECT`.
    pub query_end: &'static [&'static str],
}

/// The features of one dialect. The required items have no default, so a new dialect
/// must decide each one. The optional groups, `commands`, `catalog_sql`, and
/// `time_range`, are one decision each. The import items after `import` default to a
/// source without that feature.
pub trait Features: Sync {
    fn vocabulary(&self) -> &'static Vocabulary;
    /// The completion of command lines, or `None` when the source has no line commands.
    fn commands(&self) -> Option<&'static dyn Commands>;
    /// The completion of a SELECT statement of the command line, or `None` for a source
    /// without a SELECT subset.
    fn select_statement(
        &self,
        sql: &str,
        statement: &Statement,
        cursor: usize,
        catalog: Option<&Catalog>,
    ) -> Option<Completion>;
    /// The catalog SQL of the dialect: the family, the plan, the diagram, and the AI
    /// comments. `None` for a source without these features.
    fn catalog_sql(&self) -> Option<&'static dyn CatalogSql>;
    /// The line of the AI system message that names the language.
    fn ai_language(&self) -> &'static str;
    /// The engine of the dialect, which names its mark in the icon set of a theme.
    fn engine(&self) -> Engine;
    /// The statement of an agent read with a bound that the agent did not write, or
    /// `None` when the statement keeps its text. A Kafka read without a bound examines
    /// the whole topic, so it gets `SCAN scan`.
    fn default_bound(&self, sql: &str, scan: u64) -> Option<String>;
    /// The name of the dialect in the MCP replies, such as `dialect` of `get_context` and
    /// the key of `syntax`. Agents rely on it, so it never changes with a Rust rename.
    fn agent_name(&self) -> &'static str;
    /// How the import loads a file, or `None` for a source without an import.
    fn import(&self) -> Option<ImportStyle>;
    /// How an import skips or updates a row that exists, or `None` for a source that
    /// only adds rows.
    fn upsert(&self) -> Option<Upsert> {
        None
    }
    /// True when an import can send each batch as `COPY ... FROM STDIN`, which is much
    /// faster than an `INSERT` of the same rows.
    fn copy_import(&self) -> bool {
        false
    }
    /// True when an import can create the table of the file.
    fn creates_table(&self) -> bool {
        false
    }
    /// True when `CREATE TABLE` commits the transaction, so a failed import keeps it.
    fn ddl_commits(&self) -> bool {
        false
    }
    /// The type of a column that an import creates for this kind of value.
    fn import_type(&self, _kind: Kind) -> &'static str {
        "text"
    }
    /// The clause of the range bar of a time series result, or `None` for a source
    /// without one.
    fn time_range(&self) -> Option<&'static dyn TimeRange>;
    /// The schema whose relations the explorer puts in prefix folders, and the character
    /// that ends a prefix, or `None`.
    fn prefix_folders(&self) -> Option<(&'static str, char)> {
        None
    }
    /// The parts that all the names of a list of the schema hold. The explorer writes the
    /// names without them. Empty when the names stay whole.
    fn shared_parts(&self, _schema: &str, _names: &mut dyn Iterator<Item = &str>) -> Vec<String> {
        Vec::new()
    }
    /// The name without the shared parts, or `None` when the name stays whole.
    fn short_name(&self, _name: &str, _shared: &[String]) -> Option<String> {
        None
    }
}

/// The completion of the line commands of a source, such as the Kafka commands.
pub trait Commands: Sync {
    /// The names of the catalog that complete the argument of a command word, or `None`
    /// when the command takes no catalog name.
    fn command_argument(&self, command: &str, catalog: Option<&Catalog>) -> Option<Vec<String>>;
    /// The completion of a command line with two or more words before the word at the
    /// cursor.
    fn command_line(&self, line: &str, cursor: usize, catalog: Option<&Catalog>) -> Completion;
}

/// The range bar of a time series language: the `OVER`, `STEP`, and `LIMIT` clauses of
/// an expression. The interface builds the bar and the new statement from it.
pub trait TimeRange: Sync {
    /// The range, the step, and the limit of an expression, or `None` for a request or a
    /// live query. The limit is `None` for a language without a `LIMIT` clause, and a
    /// missing clause gives an empty text.
    fn bar_text(&self, sql: &str) -> Option<(String, String, Option<String>)>;
    /// The expression without its clauses, and its window. The error names the bad value.
    fn expression(&self, text: &str) -> Result<(String, Option<Window>), String>;
    /// Returns true when the text is an expression, not a request.
    fn is_expression(&self, text: &str) -> bool;
    /// The refusal of a statement that is not an expression.
    fn read_only_text(&self) -> &'static str;
    /// Returns true when an empty range keeps the `AT` time of the expression.
    fn keeps_at(&self) -> bool;
}

/// The catalog SQL of a SQL dialect with catalog reads, DDL, and data edits.
pub trait CatalogSql: Sync {
    /// The family of the catalog reads, DDL, and data edits.
    fn family(&self) -> Family;
    /// The plan of a statement.
    fn plan(&self) -> &'static PlanSyntax;
    /// The column query and the key query of a diagram. `schema` is a literal already.
    fn diagram_sql(&self, schema: &str) -> [String; 2];
    /// The query of the comments of a schema for AI metadata, or `None` when the
    /// database has no comment catalog. `schema` is a literal already.
    fn ai_comments_sql(&self, schema: &str) -> Option<String>;
    /// The query of the views, the routines, and the triggers that use a relation or a
    /// column, or `None` when the database has no such catalog. See
    /// [`crate::usage::usage_sql`] for its rows.
    fn usage_sql(&self, _names: &crate::usage::UsageNames) -> Option<String> {
        None
    }
}

/// Returns the features of a dialect.
pub fn features(dialect: Dialect) -> &'static dyn Features {
    match dialect {
        Dialect::Postgres => &postgres::Postgres,
        Dialect::MySql
        | Dialect::MySqlNoBackslash
        | Dialect::MySqlAnsiQuotes
        | Dialect::MySqlAnsiNoBackslash => &mysql::MySql,
        Dialect::Sqlite => &sqlite::Sqlite,
        Dialect::DuckDb => &duckdb::DuckDb,
        Dialect::Redis => &redis::Redis,
        Dialect::Kafka => &kafka::Kafka,
        Dialect::Databricks => &databricks::Databricks,
        Dialect::ClickHouse => &clickhouse::ClickHouse,
        Dialect::Trino => &trino::Trino,
        Dialect::Mongodb => &mongodb::Mongodb,
        Dialect::Elasticsearch => &elasticsearch::Elasticsearch,
        Dialect::Cassandra => &cassandra::Cassandra,
        Dialect::Prometheus => &prometheus::Prometheus,
        Dialect::Loki => &loki::Loki,
    }
}
