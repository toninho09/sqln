//! Conservative validation of commands submitted by an assistant.

use super::Error;
use crate::sql::dialect::Language;
use crate::sql::{Dialect, TokenKind, is_plain_read, tokenize};
use sqlparser::ast::{ObjectName, ObjectNamePart, Query, Select, Statement, Visit, Visitor};
use sqlparser::parser::Parser;
use std::ops::ControlFlow;

fn refused() -> Error {
    Error::new(
        "read_only_refused",
        "This command is not a supported read. Without full access, assistants run only known reads, without writes, session changes, locks, or unknown functions. Send other SQL with edit_console: the user reviews and runs it. The user can also give full access in SQLN.",
    )
}

/// The reason that a statement of a command-line source does not parse.
fn unparsed(source: &str, message: impl std::fmt::Display, offset: usize) -> Error {
    Error::new(
        "invalid_sql",
        &format!(
            "The {source} statement does not parse: {message} Position: byte {offset} of the statement. Follow syntax.{source} of get_context."
        ),
    )
}

/// Validate each statement before any statement reaches the database.
pub fn validate(statements: &[String], dialect: Dialect) -> Result<(), Error> {
    if statements.is_empty() {
        return Err(refused());
    }
    for sql in statements {
        match dialect.language() {
            Language::Kafka => {
                // Each known Kafka command only reads. The runner refuses `TAIL` and
                // `EMIT CHANGES` outside a console, so an agent read always ends.
                if !crate::sql::is_known_kafka_read(sql) {
                    return Err(refused());
                }
                sqln_lang::kafka::command::parse(sql).map_err(|error| {
                    let at = error
                        .offset
                        .map(|offset| format!(" Position: byte {offset} of the statement."))
                        .unwrap_or_default();
                    Error::new(
                        "invalid_sql",
                        &format!(
                            "The Kafka statement does not parse: {}{at} Follow syntax.Kafka of get_context.",
                            error.message
                        ),
                    )
                })?;
            }
            Language::Mongodb => {
                // Keep the read policy refusal for commands that do not end.
                if sqln_lang::mongodb::is_continuous(sql) {
                    return Err(refused());
                }
                // A statement that does not parse gets the reason, so the agent can correct it.
                let command = sqln_lang::mongodb::parse_command(sql)
                    .map_err(|error| unparsed("MongoDB", &error.message, error.offset))?;
                if !sqln_lang::mongodb::is_read(&command) {
                    return Err(refused());
                }
            }
            Language::Elasticsearch => {
                // A statement that does not parse gets the reason, so the agent can correct it.
                let statement = sqln_lang::elasticsearch::parse(sql)
                    .map_err(|error| unparsed("Elasticsearch", &error.message, error.offset))?;
                if !sqln_lang::elasticsearch::is_read(&statement) {
                    return Err(refused());
                }
            }
            Language::Prometheus => {
                use crate::sql::request::Statement;
                use sqln_lang::prometheus;

                let statement = prometheus::parse_statement(sql)
                    .map_err(|error| unparsed("Prometheus", &error.message, error.offset))?;
                match statement {
                    Statement::Sql(expression) => {
                        prometheus::parse_window(&expression)
                            .map_err(|error| unparsed("Prometheus", &error, 0))?;
                    }
                    Statement::Rest(request) if !prometheus::is_read_request(&request) => {
                        return Err(refused());
                    }
                    Statement::Rest(_) => {}
                }
            }
            Language::Loki => {
                use crate::sql::request::Statement;
                use sqln_lang::loki;

                let statement = loki::parse_statement(sql)
                    .map_err(|error| unparsed("Loki", &error.message, error.offset))?;
                match statement {
                    // A live query sends rows until the user stops it, so an agent
                    // read cannot run it.
                    Statement::Sql(expression) if loki::is_continuous(&expression) => {
                        return Err(refused());
                    }
                    Statement::Sql(expression) => {
                        loki::parse_query(&expression)
                            .map_err(|error| unparsed("Loki", &error, 0))?;
                    }
                    Statement::Rest(request) if !loki::is_read_request(&request) => {
                        return Err(refused());
                    }
                    Statement::Rest(_) => {}
                }
            }
            Language::Cql => {
                // The server has no read-only session, so only the known reads run.
                if !crate::sql::cql::is_known_read(sql) {
                    return Err(refused());
                }
            }
            Language::Redis => {
                // The connector also checks the server's readonly flag at execution time.
                if !crate::sql::is_known_redis_read(sql) {
                    return Err(refused());
                }
                let words = crate::connector::redis::split_words(sql).map_err(|_| refused())?;
                if words.is_empty() {
                    return Err(refused());
                }
            }
            Language::Sql => {
                if !is_plain_read(sql, dialect) {
                    return Err(refused());
                }
                for token in tokenize(sql, dialect) {
                    if token.kind == TokenKind::Comment {
                        let comment = &sql[token.start()..token.end()];
                        if comment.starts_with("/*!")
                            || comment.starts_with("/*+")
                            || comment.starts_with("/*M!")
                        {
                            return Err(refused());
                        }
                    }
                }
                let parsed = Parser::parse_sql(
                    crate::sql::parser_dialect(dialect).ok_or_else(refused)?,
                    sql,
                )
                .map_err(|_| refused())?;
                let mut read = Read {
                    file_names: dialect.syntax().file_names,
                };
                if parsed.len() != 1 || parsed.visit(&mut read).is_break() {
                    return Err(refused());
                }
            }
        }
    }
    Ok(())
}

/// Characters of a file path or a URL. A table name rarely has them.
const PATH_CHARACTERS: [char; 4] = ['.', '/', '\\', ':'];

/// Formats that read a file when a quoted path follows them, as in Databricks.
const FILE_FORMATS: [&str; 9] = [
    "avro",
    "binaryfile",
    "csv",
    "delta",
    "json",
    "orc",
    "parquet",
    "text",
    "xml",
];

struct Read {
    /// The database reads a quoted table name as a file or a URL.
    file_names: bool,
}
impl Visitor for Read {
    type Break = ();
    fn pre_visit_statement(&mut self, statement: &Statement) -> ControlFlow<()> {
        match statement {
            Statement::Query(_)
            | Statement::ShowVariable { .. }
            | Statement::ShowVariables { .. }
            | Statement::ShowColumns { .. }
            | Statement::ShowTables { .. }
            | Statement::ShowCreate { .. }
            | Statement::ShowSchemas { .. }
            | Statement::ShowDatabases { .. }
            | Statement::ExplainTable { .. } => ControlFlow::Continue(()),
            _ => ControlFlow::Break(()),
        }
    }
    fn pre_visit_query(&mut self, query: &Query) -> ControlFlow<()> {
        if !query.locks.is_empty() || query.settings.is_some() || query.format_clause.is_some() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    }
    /// A string as a table name reads a file in DuckDB, and a quoted path does so in
    /// DuckDB and Databricks. These sources have no native read-only context that stops
    /// such reads, so the policy refuses these names.
    fn pre_visit_relation(&mut self, relation: &ObjectName) -> ControlFlow<()> {
        let mut format = false;
        for part in &relation.0 {
            let ObjectNamePart::Identifier(ident) = part else {
                return ControlFlow::Break(());
            };
            let quoted = ident.quote_style.is_some();
            // A quoted name after a format, such as ``parquet.`export` ``, is a path
            // without path characters.
            if ident.quote_style == Some('\'')
                || (self.file_names && quoted && (format || ident.value.contains(PATH_CHARACTERS)))
            {
                return ControlFlow::Break(());
            }
            format = !quoted
                && FILE_FORMATS
                    .iter()
                    .any(|name| ident.value.eq_ignore_ascii_case(name));
        }
        ControlFlow::Continue(())
    }
    fn pre_visit_select(&mut self, select: &Select) -> ControlFlow<()> {
        if select.into.is_some() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    }
}
