//! Elasticsearch and OpenSearch: REST requests and SQL. `complete::elasticsearch` adds
//! the words that depend on the position.

use super::{Engine, Family, Features, ImportStyle, Vocabulary};
use crate::catalog::Catalog;
use crate::complete::Completion;
use crate::complete::keywords::{COMMON, ELASTIC_STARTERS};
use crate::complete::vocabulary::COMMON_FUNCTIONS;
use crate::plan::PlanSyntax;
use crate::sql::Statement;
use sqln_rest_lang::elasticsearch::GUIDE;

pub struct Elasticsearch;

const KEYWORDS: &[&str] = &[
    "DESCRIBE", "FROZEN", "HEAD", "PATCH", "POST", "PUT", "RLIKE", "SHOW",
];

const TYPES: &[&str] = &[
    "BOOLEAN", "BYTE", "DATE", "DATETIME", "DOUBLE", "FLOAT", "INTEGER", "IP", "KEYWORD", "LONG",
    "SHORT", "TEXT", "TIME",
];

const FUNCTIONS: &[(&str, &str)] = &[
    ("DATE_TRUNC", "DATE_TRUNC(unit, date)"),
    ("HISTOGRAM", "HISTOGRAM(field, interval)"),
    ("MATCH", "MATCH(field, text)"),
    ("QUERY", "QUERY(text)"),
    ("SCORE", "SCORE()"),
];

const VOCABULARY: Vocabulary = Vocabulary {
    keywords: &[COMMON, KEYWORDS, ELASTIC_STARTERS],
    starters: &[ELASTIC_STARTERS],
    types: TYPES,
    cast_types: None,
    functions: &[COMMON_FUNCTIONS, FUNCTIONS],
    ilike: false,
    alter_table_actions: &[],
    modify_column: false,
    alter_column_type: false,
    column_options: &[],
    integer_options: &[],
    integer_key_autoincrement: false,
    nulls_order: true,
    join_extra: "",
    query_end: &[],
};

impl Features for Elasticsearch {
    fn vocabulary(&self) -> &'static Vocabulary {
        &VOCABULARY
    }

    fn command_argument(&self, _: &str, _: Option<&Catalog>) -> Option<Vec<String>> {
        None
    }

    fn command_line(&self, _: &str, _: usize, _: Option<&Catalog>) -> Option<Completion> {
        None
    }

    /// Each statement completes here: a request in its path and its body, and SQL as
    /// SQL.
    fn select_statement(
        &self,
        sql: &str,
        statement: &Statement,
        cursor: usize,
        catalog: Option<&Catalog>,
    ) -> Option<Completion> {
        crate::complete::elasticsearch::suggest(sql, statement, cursor, catalog)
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
        Engine::Elasticsearch
    }

    fn family(&self) -> Option<Family> {
        None
    }

    fn default_bound(&self, _: &str, _: u64) -> Option<String> {
        None
    }

    fn agent_name(&self) -> &'static str {
        "Elasticsearch"
    }

    fn import(&self) -> Option<ImportStyle> {
        Some(ImportStyle::Documents)
    }
}
