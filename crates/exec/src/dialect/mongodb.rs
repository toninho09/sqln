//! The MongoDB shell subset. `complete::mongodb` adds the words that depend on the
//! position.

use super::{Engine, Family, Features, ImportStyle, Vocabulary};
use crate::catalog::Catalog;
use crate::complete::Completion;
use crate::complete::keywords::{MONGODB_STARTERS, MONGODB_WORDS};
use crate::plan::PlanSyntax;
use crate::sql::Statement;
use crate::sql::mongodb::{COLLECTION_METHODS, CURSOR_METHODS, DATABASE_METHODS, GUIDE};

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

    fn command_argument(&self, _: &str, _: Option<&Catalog>) -> Option<Vec<String>> {
        None
    }

    fn command_line(&self, _: &str, _: usize, _: Option<&Catalog>) -> Option<Completion> {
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

    fn plan(&self) -> Option<&'static PlanSyntax> {
        None
    }

    fn diagram_sql(&self, _: &str) -> Option<[String; 2]> {
        None
    }

    fn ai_language(&self) -> &'static str {
        GUIDE
    }

    fn ai_comments_sql(&self, _: &str) -> Option<String> {
        None
    }

    fn engine(&self) -> Engine {
        Engine::Mongodb
    }

    fn family(&self) -> Option<Family> {
        None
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
}
