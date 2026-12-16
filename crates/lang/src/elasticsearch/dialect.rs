//! Elasticsearch and OpenSearch. The console takes REST requests and SQL, so the lexer
//! and the splitter use their own paths. These rules serve the SQL statements and the
//! requests of the structure tab.

use crate::catalog::RelationRef;
use crate::elasticsearch::encode;
use crate::sql::Dialect;
use crate::sql::dialect::{BASE, Language, SqlDialect, Syntax};
use crate::sql::parameters::Parameter;
use crate::sql::quote_literal;
use crate::structure::{Scope, Section, SessionSignal};

pub struct Elasticsearch;

const SYNTAX: Syntax = Syntax {
    hash_comment: true,
    backtick_identifier: false,
    question_marker: true,
    booleans: ("TRUE", "FALSE"),
    ..BASE
};

/// The columns of the index list of a structure tab.
const INDEX_LIST: &str =
    "GET /_cat/indices?format=json&h=index,health,status,docs.count,store.size&s=index";

impl SqlDialect for Elasticsearch {
    fn language(&self) -> Language {
        Language::Elasticsearch
    }

    fn syntax(&self) -> &'static Syntax {
        &SYNTAX
    }

    fn parser(&self) -> Option<&'static dyn sqlparser::dialect::Dialect> {
        None
    }

    fn text_literal(&self, value: &str) -> String {
        quote_literal(value, Dialect::Elasticsearch)
    }

    /// The SQL of both servers binds `?` markers in order.
    fn parameter_marker(&self, _: usize, _: &mut Parameter) -> Result<String, String> {
        Ok("?".to_owned())
    }

    /// The fields of the mapping of an index, and the list of the indices. The server has
    /// no keys, no indexes as SQL has them, and no list of sessions.
    fn structure_sql(
        &self,
        scope: Scope,
        relation: &RelationRef,
        section: Section,
    ) -> Option<String> {
        match (scope, section) {
            (Scope::Relation, Section::Columns) => {
                Some(format!("GET /{}/_mapping", encode(&relation.relation)))
            }
            (Scope::Relation, _)
            | (
                Scope::Sessions
                | Scope::Locks
                | Scope::Queries
                | Scope::TableSizes
                | Scope::UnusedIndexes
                | Scope::Statements,
                _,
            ) => None,
            (Scope::Schema | Scope::Connection, _) => Some(INDEX_LIST.to_owned()),
        }
    }

    fn signal_sql(&self, _: SessionSignal, _: u64) -> Option<String> {
        None
    }

    fn is_known_read(&self, sql: &str) -> bool {
        crate::elasticsearch::is_known_read(sql)
    }

    fn is_secret(&self, sql: &str) -> bool {
        crate::elasticsearch::is_secret(sql)
    }
}
