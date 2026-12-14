//! Trino SQL. A schema name of the catalog is always `catalog.schema`, because a Trino
//! server holds many catalogs, and the explorer shows the schemas of the start catalog.

use super::{BASE, Language, SqlDialect, Syntax};
use crate::catalog::RelationRef;
use crate::sql::parameters::Parameter;
use crate::sql::{Dialect, quote_identifier, quote_literal};
use crate::structure::{Scope, Section, SessionSignal, name_literal};

pub struct Trino;

const SYNTAX: Syntax = Syntax {
    backtick_identifier: false,
    question_marker: false,
    identifier_quote: '"',
    booleans: ("true", "false"),
    dotted_schema: true,
    folds_to_lower: true,
    ..BASE
};

impl SqlDialect for Trino {
    fn language(&self) -> Language {
        Language::Sql
    }

    fn syntax(&self) -> &'static Syntax {
        &SYNTAX
    }

    fn parser(&self) -> Option<&'static dyn sqlparser::dialect::Dialect> {
        Some(&sqlparser::dialect::GenericDialect {})
    }

    fn text_literal(&self, value: &str) -> String {
        quote_literal(value, Dialect::Trino)
    }

    /// The connector does not bind parameters.
    fn parameter_marker(&self, _: usize, _: &mut Parameter) -> Result<String, String> {
        Err("Trino connections do not support query parameters.".to_owned())
    }

    /// The structure shows only the columns: the connectors of Trino differ in keys and
    /// indexes, and the sessions of the cluster are queries without a signal that SQLN
    /// can send by a number.
    fn structure_sql(
        &self,
        scope: Scope,
        relation: &RelationRef,
        section: Section,
    ) -> Option<String> {
        let table = name_literal(&relation.relation, Dialect::Trino);
        match (scope, section) {
            (Scope::Relation, Section::Columns) => {
                let (catalog, schema) = split(&relation.schema);
                Some(format!(
                    "SELECT column_name AS name, data_type AS type, is_nullable AS nullable, \
                     column_default AS \"default\" \
                     FROM {}information_schema.columns \
                     WHERE table_schema = {} AND table_name = {table} \
                     ORDER BY ordinal_position",
                    catalog_prefix(catalog),
                    name_literal(schema, Dialect::Trino)
                ))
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
            (Scope::Schema, _) => {
                let (catalog, schema) = split(&relation.schema);
                Some(all_columns(
                    catalog,
                    &format!(
                        " AND table_schema = {}",
                        name_literal(schema, Dialect::Trino)
                    ),
                ))
            }
            (Scope::Connection, _) => Some(all_columns(None, "")),
        }
    }

    fn signal_sql(&self, _: SessionSignal, _: u64) -> Option<String> {
        None
    }
}

/// Splits a `catalog.schema` name. A name without a dot is a schema of the session catalog.
fn split(name: &str) -> (Option<&str>, &str) {
    match name.split_once('.') {
        Some((catalog, schema)) => (Some(catalog), schema),
        None => (None, name),
    }
}

/// The `"catalog".` that starts the name of `information_schema`, or nothing for the
/// catalog of the session.
fn catalog_prefix(catalog: Option<&str>) -> String {
    catalog.map_or_else(String::new, |name| {
        format!("{}.", quote_identifier(name, Dialect::Trino))
    })
}

fn all_columns(catalog: Option<&str>, filter: &str) -> String {
    format!(
        "SELECT table_schema AS \"schema\", table_name AS relation, column_name AS name, \
         data_type AS type, is_nullable AS nullable, column_default AS \"default\" \
         FROM {}information_schema.columns \
         WHERE table_schema <> 'information_schema'{filter} \
         ORDER BY 1, table_name, ordinal_position",
        catalog_prefix(catalog)
    )
}
