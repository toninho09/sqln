//! Prometheus. The console takes PromQL and the requests of its HTTP API, so the lexer
//! and the splitter use their own paths. These rules serve the structure tab.

use crate::catalog::RelationRef;
use crate::prometheus::structure_sql;
use crate::sql::Dialect;
use crate::sql::dialect::{BASE, Backslash, Language, SqlDialect, Syntax};
use crate::sql::parameters::Parameter;
use crate::sql::quote_literal;
use crate::structure::{Scope, Section, SessionSignal};

pub struct Prometheus;

const SYNTAX: Syntax = Syntax {
    hash_comment: true,
    string_backslash: Backslash::Always,
    double_quote_string: true,
    backtick_identifier: false,
    question_marker: false,
    at_marker: false,
    booleans: ("true", "false"),
    ..BASE
};

impl SqlDialect for Prometheus {
    fn language(&self) -> Language {
        Language::Prometheus
    }

    fn syntax(&self) -> &'static Syntax {
        &SYNTAX
    }

    fn parser(&self) -> Option<&'static dyn sqlparser::dialect::Dialect> {
        None
    }

    fn text_literal(&self, value: &str) -> String {
        quote_literal(value, Dialect::Prometheus)
    }

    /// The API binds no markers, so the marker of SQL is a plain `?`.
    fn parameter_marker(&self, _: usize, _: &mut Parameter) -> Result<String, String> {
        Ok("?".to_owned())
    }

    /// The labels of a metric, the metadata of a metric, and one item of the other lists.
    /// The server has no indexes, no keys, and no list of sessions.
    fn structure_sql(
        &self,
        scope: Scope,
        relation: &RelationRef,
        section: Section,
    ) -> Option<String> {
        structure_sql(scope, relation, section)
    }

    fn signal_sql(&self, _: SessionSignal, _: u64) -> Option<String> {
        None
    }

    fn is_known_read(&self, sql: &str) -> bool {
        crate::prometheus::is_known_read(sql)
    }

    fn is_secret(&self, sql: &str) -> bool {
        crate::prometheus::is_secret(sql)
    }
}
