//! Kafka line commands and the SELECT subset. `complete::kafka` adds the words that
//! depend on the position.

use super::{CatalogSql, Commands, Engine, Features, ImportStyle, TimeRange, Vocabulary};
use crate::catalog::Catalog;
use crate::complete::Completion;
use crate::complete::keywords::{KAFKA_CLAUSES, KAFKA_COMMANDS, KAFKA_SELECT_WORDS};
use crate::sql::{Dialect, Statement};

pub struct Kafka;

const VOCABULARY: Vocabulary = Vocabulary {
    keywords: &[KAFKA_COMMANDS, KAFKA_CLAUSES, KAFKA_SELECT_WORDS],
    starters: &[KAFKA_COMMANDS],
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
    nulls_order: true,
    join_extra: "FULL JOIN",
    query_end: &[],
};

impl Features for Kafka {
    fn vocabulary(&self) -> &'static Vocabulary {
        &VOCABULARY
    }

    fn commands(&self) -> Option<&'static dyn Commands> {
        Some(&Kafka)
    }

    fn select_statement(
        &self,
        sql: &str,
        statement: &Statement,
        cursor: usize,
        catalog: Option<&Catalog>,
    ) -> Option<Completion> {
        let select = crate::sql::first_keyword(statement.text(sql), Dialect::Kafka)
            .is_some_and(|word| word.eq_ignore_ascii_case("SELECT"));
        select.then(|| {
            crate::complete::kafka::suggest(sql, (statement.start, statement.end), cursor, catalog)
        })
    }

    fn catalog_sql(&self) -> Option<&'static dyn CatalogSql> {
        None
    }

    fn ai_language(&self) -> &'static str {
        sqln_lang::kafka::GUIDE
    }

    fn engine(&self) -> Engine {
        Engine::Kafka
    }

    fn default_bound(&self, sql: &str, scan: u64) -> Option<String> {
        sqln_lang::kafka::command::bounded_read(sql, scan)
    }

    fn agent_name(&self) -> &'static str {
        "Kafka"
    }

    fn import(&self) -> Option<ImportStyle> {
        None
    }

    fn time_range(&self) -> Option<&'static dyn TimeRange> {
        None
    }

    fn prefix_folders(&self) -> Option<(&'static str, char)> {
        Some((sqln_lang::kafka::TOPICS, '.'))
    }
}

impl Commands for Kafka {
    fn command_argument(&self, command: &str, catalog: Option<&Catalog>) -> Option<Vec<String>> {
        let schema = sqln_lang::kafka::argument_schema(command)?;
        let names =
            catalog
                .and_then(|catalog| catalog.schema(schema))
                .map_or(Vec::new(), |schema| {
                    schema
                        .relations
                        .iter()
                        .map(|relation| relation.name.clone())
                        .collect()
                });
        Some(names)
    }

    fn command_line(&self, line: &str, cursor: usize, catalog: Option<&Catalog>) -> Completion {
        crate::complete::kafka::suggest_line(line, cursor, catalog)
    }
}
