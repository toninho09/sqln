//! The completion words of SQLite.

use super::{
    CatalogSql, Commands, Engine, Family, Features, ImportStyle, TimeRange, Upsert, Vocabulary,
};
use crate::catalog::Catalog;
use crate::complete::Completion;
use crate::complete::keywords::{COMMON, STARTERS};
use crate::complete::vocabulary::COMMON_FUNCTIONS;
use crate::diagram::sql::{sqlite_columns, sqlite_keys};
use crate::import::infer::Kind;
use crate::plan::{PlanFormat, PlanSyntax};
use crate::sql::Statement;

pub struct Sqlite;

const KEYWORDS: &[&str] = &[
    "ABORT",
    "ATTACH",
    "AUTOINCREMENT",
    "CONFLICT",
    "DATABASE",
    "DEFERRED",
    "DETACH",
    "EXCLUSIVE",
    "GLOB",
    "IMMEDIATE",
    "INDEXED",
    "MATCH",
    "PRAGMA",
    "RAISE",
    "REGEXP",
    "REINDEX",
    "RENAME",
    "REPLACE",
    "RETURNING",
    "ROWID",
    "TEMP",
    "TEMPORARY",
    "VACUUM",
    "VIRTUAL",
    "WITHOUT",
];

const STARTERS_EXTRA: &[&str] = &["ATTACH", "DETACH", "PRAGMA", "REPLACE", "VACUUM"];

const TYPES: &[&str] = &["INTEGER", "REAL", "TEXT", "BLOB", "NUMERIC"];

const FUNCTIONS: &[(&str, &str)] = &[
    ("SUBSTR", "SUBSTR(text, start, length)"),
    ("GROUP_CONCAT", "GROUP_CONCAT(expression, separator)"),
    ("IFNULL", "IFNULL(value, fallback)"),
    ("DATE", "DATE(value, modifier, ...)"),
    ("TIME", "TIME(value, modifier, ...)"),
    ("DATETIME", "DATETIME(value, modifier, ...)"),
    ("STRFTIME", "STRFTIME(format, value, modifier, ...)"),
    ("JULIANDAY", "JULIANDAY(value, modifier, ...)"),
    ("JSON_EXTRACT", "JSON_EXTRACT(document, path, ...)"),
];

/// SQLite cannot run the statement in a plan.
const PLAN: PlanSyntax = PlanSyntax {
    explain: "EXPLAIN QUERY PLAN ",
    analyze: None,
    format: PlanFormat::SqliteRows,
};

const VOCABULARY: Vocabulary = Vocabulary {
    keywords: &[COMMON, KEYWORDS],
    starters: &[STARTERS, STARTERS_EXTRA],
    types: TYPES,
    cast_types: None,
    functions: &[COMMON_FUNCTIONS, FUNCTIONS],
    ilike: false,
    alter_table_actions: &["ADD COLUMN", "DROP COLUMN", "RENAME COLUMN", "RENAME TO"],
    modify_column: false,
    alter_column_type: false,
    column_options: &[],
    integer_options: &[],
    integer_key_autoincrement: true,
    nulls_order: true,
    join_extra: "FULL JOIN",
    query_end: &[],
};

impl Features for Sqlite {
    fn vocabulary(&self) -> &'static Vocabulary {
        &VOCABULARY
    }

    fn commands(&self) -> Option<&'static dyn Commands> {
        None
    }

    fn catalog_sql(&self) -> Option<&'static dyn CatalogSql> {
        Some(&Sqlite)
    }

    fn select_statement(
        &self,
        _: &str,
        _: &Statement,
        _: usize,
        _: Option<&Catalog>,
    ) -> Option<Completion> {
        None
    }

    fn ai_language(&self) -> &'static str {
        "Write SQLite SQL. Quote an identifier with double quotes only when it needs quotes."
    }

    fn engine(&self) -> Engine {
        Engine::Sqlite
    }

    fn default_bound(&self, _: &str, _: u64) -> Option<String> {
        None
    }

    fn agent_name(&self) -> &'static str {
        "Sqlite"
    }

    fn import(&self) -> Option<ImportStyle> {
        Some(ImportStyle::Rows)
    }

    fn upsert(&self) -> Option<Upsert> {
        Some(Upsert::OnConflict)
    }

    fn creates_table(&self) -> bool {
        true
    }

    fn import_type(&self, kind: Kind) -> &'static str {
        match kind {
            Kind::Integer => "INTEGER",
            Kind::Decimal => "NUMERIC",
            Kind::Date => "TEXT",
            Kind::Timestamp => "TEXT",
            Kind::Text => "TEXT",
        }
    }

    fn time_range(&self) -> Option<&'static dyn TimeRange> {
        None
    }
}

impl CatalogSql for Sqlite {
    fn family(&self) -> Family {
        Family::Sqlite
    }

    fn plan(&self) -> &'static PlanSyntax {
        &PLAN
    }

    fn diagram_sql(&self, schema: &str) -> [String; 2] {
        [sqlite_columns(schema), sqlite_keys(schema)]
    }

    /// SQLite has no comment catalog.
    fn ai_comments_sql(&self, _: &str) -> Option<String> {
        None
    }

    /// SQLite has no pattern function: the views and the triggers match the name with
    /// `LIKE`, which ignores the case of ASCII letters.
    fn usage_sql(&self, names: &crate::usage::UsageNames) -> Option<String> {
        Some(format!(
            "SELECT type AS kind, 'main' AS schema_name, name, 'text' AS found FROM sqlite_schema WHERE type IN ('view', 'trigger') AND name <> {} AND sql LIKE {} ORDER BY 1, 2, 3",
            names.relation, names.relation_like
        ))
    }
}
