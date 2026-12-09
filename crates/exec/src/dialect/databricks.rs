//! The completion words of Databricks SQL.

use super::{CatalogSql, Commands, Engine, Features, ImportStyle, TimeRange, Vocabulary};
use crate::catalog::Catalog;
use crate::complete::Completion;
use crate::complete::keywords::{COMMON, STARTERS};
use crate::complete::vocabulary::COMMON_FUNCTIONS;
use crate::sql::Statement;

pub struct Databricks;

const KEYWORDS: &[&str] = &[
    "CATALOG",
    "CATALOGS",
    "DESCRIBE",
    "EXPLODE",
    "LATERAL",
    "OPTIMIZE",
    "PIVOT",
    "QUALIFY",
    "RLIKE",
    "SHOW",
    "TABLESAMPLE",
    "UNPIVOT",
    "USING",
    "VOLUME",
];

const STARTERS_EXTRA: &[&str] = &["DESCRIBE", "SHOW", "USE"];

const TYPES: &[&str] = &[
    "ARRAY",
    "BIGINT",
    "BINARY",
    "BOOLEAN",
    "DATE",
    "DECIMAL",
    "DOUBLE",
    "FLOAT",
    "INT",
    "INTERVAL",
    "MAP",
    "SMALLINT",
    "STRING",
    "STRUCT",
    "TIMESTAMP",
    "TIMESTAMP_NTZ",
    "TINYINT",
    "VARIANT",
];

const VOCABULARY: Vocabulary = Vocabulary {
    keywords: &[COMMON, KEYWORDS],
    starters: &[STARTERS, STARTERS_EXTRA],
    types: TYPES,
    cast_types: None,
    functions: &[COMMON_FUNCTIONS],
    ilike: true,
    alter_table_actions: &[],
    modify_column: false,
    alter_column_type: false,
    column_options: &[],
    integer_options: &[],
    integer_key_autoincrement: false,
    nulls_order: true,
    join_extra: "FULL JOIN",
    query_end: &[],
};

impl Features for Databricks {
    fn vocabulary(&self) -> &'static Vocabulary {
        &VOCABULARY
    }

    fn commands(&self) -> Option<&'static dyn Commands> {
        None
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

    fn catalog_sql(&self) -> Option<&'static dyn CatalogSql> {
        None
    }

    fn ai_language(&self) -> &'static str {
        "Write Databricks SQL. Name a table as catalog.schema.table. Quote an identifier \
         with backticks only when it needs quotes."
    }

    fn engine(&self) -> Engine {
        Engine::Databricks
    }

    fn default_bound(&self, _: &str, _: u64) -> Option<String> {
        None
    }

    fn agent_name(&self) -> &'static str {
        "Databricks"
    }

    fn import(&self) -> Option<ImportStyle> {
        Some(ImportStyle::Rows)
    }

    fn time_range(&self) -> Option<&'static dyn TimeRange> {
        None
    }
}
