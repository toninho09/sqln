//! The MongoDB shell subset of SQLN. This text is not SQL, so the lexer and the splitter
//! use their MongoDB paths, and most rules here are not read.

use super::{BASE, Language, SqlDialect, Syntax};
use crate::catalog::RelationRef;
use crate::sql::mongodb::json_string;
use crate::sql::parameters::Parameter;
use crate::structure::{Scope, Section, SessionSignal};

pub struct Mongodb;

impl SqlDialect for Mongodb {
    fn language(&self) -> Language {
        Language::Mongodb
    }

    fn syntax(&self) -> &'static Syntax {
        &BASE
    }

    fn parser(&self) -> Option<&'static dyn sqlparser::dialect::Dialect> {
        None
    }

    /// A JSON string, which the shell reads with the same escapes.
    fn text_literal(&self, value: &str) -> String {
        json_string(value)
    }

    fn parameter_marker(&self, _: usize, _: &mut Parameter) -> Result<String, String> {
        Err("A MongoDB connection has no query parameters.".to_owned())
    }

    fn structure_sql(&self, _: Scope, _: &RelationRef, _: Section) -> Option<String> {
        None
    }

    fn signal_sql(&self, _: SessionSignal, _: u64) -> Option<String> {
        None
    }
}
