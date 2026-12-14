//! CQL of Cassandra and ScyllaDB. A keyspace is the schema of the explorer. CQL has no
//! joins, no subqueries, and no `OFFSET`, so it has its own language.

use super::{BASE, BinaryLiteral, Language, SqlDialect, Syntax};
use crate::catalog::RelationRef;
use crate::sql::Dialect;
use crate::sql::parameters::Parameter;
use crate::sql::quote_literal;
use crate::structure::{Scope, Section, SessionSignal, name_literal};

pub struct Cassandra;

const SYNTAX: Syntax = Syntax {
    slash_comment: true,
    backtick_identifier: false,
    dollar_quote: true,
    question_marker: true,
    binary_literal: BinaryLiteral::ZeroX,
    booleans: ("true", "false"),
    folds_to_lower: true,
    ..BASE
};

impl SqlDialect for Cassandra {
    fn language(&self) -> Language {
        Language::Cql
    }

    fn syntax(&self) -> &'static Syntax {
        &SYNTAX
    }

    /// `sqlparser` has no CQL dialect.
    fn parser(&self) -> Option<&'static dyn sqlparser::dialect::Dialect> {
        None
    }

    fn text_literal(&self, value: &str) -> String {
        quote_literal(value, Dialect::Cassandra)
    }

    /// The connector binds the values of a prepared statement in their order.
    fn parameter_marker(&self, _: usize, _: &mut Parameter) -> Result<String, String> {
        Ok("?".to_owned())
    }

    /// CQL cannot leave out the system keyspaces with a condition, so the columns of the
    /// connection include them. Cassandra has no foreign keys, no statistics of a table,
    /// and no session list.
    fn structure_sql(
        &self,
        scope: Scope,
        relation: &RelationRef,
        section: Section,
    ) -> Option<String> {
        let keyspace = name_literal(&relation.schema, Dialect::Cassandra);
        let table = name_literal(&relation.relation, Dialect::Cassandra);
        match (scope, section) {
            (Scope::Relation, Section::Columns) => Some(format!(
                "SELECT {COLUMN_DATA} FROM system_schema.columns \
                 WHERE keyspace_name = {keyspace} AND table_name = {table}"
            )),
            (Scope::Relation, Section::Indexes) => Some(format!(
                "SELECT index_name AS name, options, kind FROM system_schema.indexes \
                 WHERE keyspace_name = {keyspace} AND table_name = {table}"
            )),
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
            (Scope::Schema, _) => Some(format!(
                "SELECT {ALL_COLUMN_DATA} FROM system_schema.columns \
                 WHERE keyspace_name = {keyspace}"
            )),
            (Scope::Connection, _) => Some(format!(
                "SELECT {ALL_COLUMN_DATA} FROM system_schema.columns"
            )),
        }
    }

    fn signal_sql(&self, _: SessionSignal, _: u64) -> Option<String> {
        None
    }

    fn is_known_read(&self, sql: &str) -> bool {
        crate::sql::cql::is_known_read(sql)
    }

    fn changes_state(&self, sql: &str) -> bool {
        crate::sql::cql::changes_state(sql)
    }
}

/// The kind of a column tells its place in the key: `partition_key`, `clustering`,
/// `regular`, or `static`.
const COLUMN_DATA: &str = "column_name AS name, type, kind AS \"key\", position";

const ALL_COLUMN_DATA: &str = "keyspace_name AS \"schema\", table_name AS relation, \
     column_name AS name, type, kind AS \"key\"";
