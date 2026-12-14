//! The completion words of DuckDB. It uses the PostgreSQL lists.

use super::postgres::{ALTER_TABLE_ACTIONS, FUNCTIONS, KEYWORDS, STARTERS_EXTRA, TYPES};
use super::{CatalogSql, Commands, Engine, Features, ImportStyle, TimeRange, Upsert, Vocabulary};
use crate::catalog::Catalog;
use crate::complete::Completion;
use crate::complete::keywords::{COMMON, STARTERS};
use crate::complete::vocabulary::COMMON_FUNCTIONS;
use crate::import::infer::Kind;
use crate::sql::Statement;

pub struct DuckDb;

const VOCABULARY: Vocabulary = Vocabulary {
    keywords: &[COMMON, KEYWORDS],
    starters: &[STARTERS, STARTERS_EXTRA],
    types: TYPES,
    cast_types: None,
    functions: &[COMMON_FUNCTIONS, FUNCTIONS],
    ilike: false,
    alter_table_actions: ALTER_TABLE_ACTIONS,
    modify_column: false,
    alter_column_type: false,
    column_options: &[],
    integer_options: &[],
    integer_key_autoincrement: false,
    nulls_order: true,
    join_extra: "FULL JOIN",
    query_end: &[],
};

impl Features for DuckDb {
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
        "Write DuckDB SQL. Quote an identifier with double quotes only when it needs quotes."
    }

    fn engine(&self) -> Engine {
        Engine::DuckDb
    }

    fn default_bound(&self, _: &str, _: u64) -> Option<String> {
        None
    }

    fn agent_name(&self) -> &'static str {
        "DuckDb"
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
            Kind::Integer => "BIGINT",
            Kind::Decimal => "DECIMAL(38,18)",
            Kind::Date => "DATE",
            Kind::Timestamp => "TIMESTAMP",
            Kind::Text => "VARCHAR",
        }
    }

    fn time_range(&self) -> Option<&'static dyn TimeRange> {
        None
    }
}
