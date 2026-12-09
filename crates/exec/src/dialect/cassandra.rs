//! The completion words of CQL. CQL is a command-line dialect, but each statement
//! completes as SQL, with these words.

use super::{CatalogSql, Commands, Engine, Features, ImportStyle, TimeRange, Vocabulary};
use crate::catalog::Catalog;
use crate::complete::Completion;
use crate::sql::cql::GUIDE;
use crate::sql::{Dialect, Statement};

pub struct Cassandra;

const KEYWORDS: &[&str] = &[
    "ADD",
    "ALLOW",
    "ALTER",
    "AND",
    "APPLY",
    "AS",
    "ASC",
    "BATCH",
    "BEGIN",
    "BY",
    "CLUSTERING",
    "CONTAINS",
    "COUNTER",
    "CREATE",
    "DELETE",
    "DESC",
    "DESCRIBE",
    "DISTINCT",
    "DROP",
    "EXISTS",
    "FILTERING",
    "FROM",
    "FROZEN",
    "GRANT",
    "IF",
    "IN",
    "INDEX",
    "INSERT",
    "INTO",
    "JSON",
    "KEY",
    "KEYSPACE",
    "LIMIT",
    "LIST",
    "MATERIALIZED",
    "NOT",
    "NULL",
    "ORDER",
    "PARTITION",
    "PER",
    "PRIMARY",
    "REPLICATION",
    "REVOKE",
    "ROLE",
    "SELECT",
    "SET",
    "STATIC",
    "TABLE",
    "TIMESTAMP",
    "TOKEN",
    "TRUNCATE",
    "TTL",
    "TYPE",
    "UNLOGGED",
    "UPDATE",
    "USE",
    "USING",
    "VALUES",
    "VIEW",
    "WHERE",
    "WITH",
    "WRITETIME",
];

const STARTERS: &[&str] = &[
    "ALTER", "BEGIN", "CREATE", "DELETE", "DESCRIBE", "DROP", "GRANT", "INSERT", "LIST", "REVOKE",
    "SELECT", "TRUNCATE", "UPDATE", "USE",
];

const TYPES: &[&str] = &[
    "ascii",
    "bigint",
    "blob",
    "boolean",
    "counter",
    "date",
    "decimal",
    "double",
    "duration",
    "float",
    "frozen",
    "inet",
    "int",
    "list",
    "map",
    "set",
    "smallint",
    "text",
    "time",
    "timestamp",
    "timeuuid",
    "tinyint",
    "tuple",
    "uuid",
    "varchar",
    "varint",
];

const FUNCTIONS: &[(&str, &str)] = &[
    ("avg", "avg(column)"),
    ("count", "count(*)"),
    ("currentDate", "currentDate()"),
    ("currentTimestamp", "currentTimestamp()"),
    ("max", "max(column)"),
    ("maxTimeuuid", "maxTimeuuid(time)"),
    ("min", "min(column)"),
    ("minTimeuuid", "minTimeuuid(time)"),
    ("now", "now()"),
    ("sum", "sum(column)"),
    ("toDate", "toDate(value)"),
    ("toJson", "toJson(value)"),
    ("toTimestamp", "toTimestamp(value)"),
    ("token", "token(partition_key)"),
    ("ttl", "ttl(column)"),
    ("uuid", "uuid()"),
    ("writetime", "writetime(column)"),
];

const VOCABULARY: Vocabulary = Vocabulary {
    keywords: &[KEYWORDS],
    starters: &[STARTERS],
    types: TYPES,
    cast_types: None,
    functions: &[FUNCTIONS],
    ilike: false,
    alter_table_actions: &["ADD", "DROP", "RENAME", "WITH"],
    modify_column: false,
    alter_column_type: false,
    column_options: &["PRIMARY KEY", "STATIC"],
    integer_options: &[],
    integer_key_autoincrement: false,
    nulls_order: false,
    join_extra: "",
    query_end: &["ALLOW FILTERING"],
};

impl Features for Cassandra {
    fn vocabulary(&self) -> &'static Vocabulary {
        &VOCABULARY
    }

    fn commands(&self) -> Option<&'static dyn Commands> {
        None
    }

    /// Each CQL statement completes as SQL: names of the catalog and the words above.
    fn select_statement(
        &self,
        sql: &str,
        statement: &Statement,
        cursor: usize,
        catalog: Option<&Catalog>,
    ) -> Option<Completion> {
        Some(crate::complete::suggest_sql(
            sql,
            std::slice::from_ref(statement),
            cursor,
            Dialect::Cassandra,
            catalog,
        ))
    }

    fn catalog_sql(&self) -> Option<&'static dyn CatalogSql> {
        None
    }

    fn ai_language(&self) -> &'static str {
        GUIDE
    }

    fn engine(&self) -> Engine {
        Engine::Cassandra
    }

    fn default_bound(&self, _: &str, _: u64) -> Option<String> {
        None
    }

    fn agent_name(&self) -> &'static str {
        "Cassandra"
    }

    fn import(&self) -> Option<ImportStyle> {
        None
    }

    fn time_range(&self) -> Option<&'static dyn TimeRange> {
        None
    }
}
