//! The MongoDB shell subset. `complete::mongodb` adds the words that depend on the
//! position.

use super::{CatalogSql, Commands, Engine, Features, ImportStyle, TimeRange, Vocabulary};
use crate::catalog::Catalog;
use crate::complete::Completion;
use crate::complete::keywords::{MONGODB_STARTERS, MONGODB_WORDS};
use crate::sql::Statement;
use sqln_lang::mongodb::{COLLECTION_METHODS, CURSOR_METHODS, DATABASE_METHODS, GUIDE};

pub struct Mongodb;

const VOCABULARY: Vocabulary = Vocabulary {
    keywords: &[
        MONGODB_STARTERS,
        MONGODB_WORDS,
        DATABASE_METHODS,
        COLLECTION_METHODS,
        CURSOR_METHODS,
    ],
    starters: &[MONGODB_STARTERS],
    types: &[],
    cast_types: None,
    functions: &[],
    ilike: false,
    alter_table_actions: &[],
    modify_column: false,
    alter_column_type: false,
    column_options: &[],
    integer_options: &[],
    integer_key_autoincrement: false,
    nulls_order: false,
    join_extra: "",
    query_end: &[],
};

impl Features for Mongodb {
    fn vocabulary(&self) -> &'static Vocabulary {
        &VOCABULARY
    }

    fn commands(&self) -> Option<&'static dyn Commands> {
        None
    }

    /// Each MongoDB statement completes here, because a statement can use more lines.
    fn select_statement(
        &self,
        sql: &str,
        statement: &Statement,
        cursor: usize,
        catalog: Option<&Catalog>,
    ) -> Option<Completion> {
        crate::complete::mongodb::suggest(sql, statement, cursor, catalog)
    }

    fn catalog_sql(&self) -> Option<&'static dyn CatalogSql> {
        None
    }

    fn ai_language(&self) -> &'static str {
        GUIDE
    }

    fn engine(&self) -> Engine {
        Engine::Mongodb
    }

    fn default_bound(&self, _: &str, _: u64) -> Option<String> {
        None
    }

    fn agent_name(&self) -> &'static str {
        "MongoDB"
    }

    fn import(&self) -> Option<ImportStyle> {
        None
    }

    fn time_range(&self) -> Option<&'static dyn TimeRange> {
        None
    }
}
