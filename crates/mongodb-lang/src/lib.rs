//! The MongoDB shell subset of SQLN: the reader, the commands that it gives, and the
//! rules that the interface and the agent read. The driver crate runs the commands.

mod command;
mod dialect;
mod parse;
mod value;

pub use command::{
    COLLECTION_METHODS, CURSOR_METHODS, Command, DATABASE_METHODS, Output, Target, is_read,
};
pub use parse::{Action, Call, ParseError, Shell, parse, parse_value};
pub use value::{DateValue, Document, Value, field, json_string, push_json_string};

pub(crate) use sqln_core::catalog;
pub(crate) use sqln_sql::{sql, structure};

use crate::catalog::RelationRef;
use crate::sql::{Dialect, TokenKind, tokenize};

/// The compact syntax guide that the AI completion and the MCP agents read.
pub const GUIDE: &str = include_str!("guide.md");

/// The column of a result of documents.
pub const DOCUMENT_COLUMN: &str = "document";
/// The column of a result of single values, such as a count.
pub const VALUE_COLUMN: &str = "value";

/// Reads a statement and returns its command.
pub fn parse_command(text: &str) -> Result<Command, ParseError> {
    command::command(&parse(text)?)
}

/// Returns true only for a statement that reads. A statement that does not parse
/// returns false.
pub fn is_known_read(text: &str) -> bool {
    parse_command(text).is_ok_and(|command| is_read(&command))
}

/// Returns true for a write of each document: `updateMany` or `deleteMany` with an empty
/// filter, also in `runCommand`. A statement that does not parse returns false.
pub fn lacks_filter(text: &str) -> bool {
    parse_command(text).is_ok_and(|command| command::lacks_filter(&command))
}

/// Returns true for `watch()` or a `$changeStream` pipeline, which do not end.
pub fn is_continuous(text: &str) -> bool {
    parse(text).is_ok_and(|shell| command::is_continuous(&shell))
}

/// Names that can hold a password, such as the `pwd` field of `createUser`.
const SECRET_NAMES: &[&str] = &[
    "pwd",
    "password",
    "createUser",
    "updateUser",
    "changeUserPassword",
    "authenticate",
];

/// Returns true for a statement that can hold a password. The check reads names and
/// the texts in quotes, so `{"pwd": …}` also counts.
pub fn is_secret(text: &str) -> bool {
    tokenize(text, Dialect::Mongodb).iter().any(|token| {
        let word = &text[token.start()..token.end()];
        let name = match token.kind {
            TokenKind::Word => word,
            // An open text has no closing quote, and it can end in any character.
            TokenKind::String if token.closed => &word[1..word.len() - 1],
            TokenKind::String => &word[1..],
            _ => return false,
        };
        SECRET_NAMES
            .iter()
            .any(|secret| name.eq_ignore_ascii_case(secret))
    })
}

/// Checks that a text is one document, such as the filter of a collection tab. Blank
/// text is an empty document.
pub fn check_document(text: &str) -> Result<(), String> {
    match parse_value(text) {
        Ok(Value::Document(_)) => Ok(()),
        Ok(_) => Err("Write one document, such as {status: \"A\"}.".to_owned()),
        Err(error) => Err(error.message),
    }
}

fn collection_text(relation: &RelationRef) -> String {
    format!(
        "db.getSiblingDB({}).getCollection({})",
        json_string(&relation.schema),
        json_string(&relation.relation)
    )
}

fn document_text(text: &str) -> &str {
    if text.trim().is_empty() {
        "{}"
    } else {
        text.trim()
    }
}

/// Builds the statement of one page of a collection tab. `filter` and `order` must pass
/// `check_document`.
pub fn collection_page(
    relation: &RelationRef,
    filter: &str,
    order: &str,
    offset: usize,
    count: usize,
) -> Result<String, String> {
    check_document(filter)?;
    check_document(order)?;
    // Each text has its own lines, so a `//` comment in a field cannot remove the rest.
    let mut text = format!(
        "{}.find(\n{}\n)",
        collection_text(relation),
        document_text(filter)
    );
    if !order.trim().is_empty() {
        text.push_str(&format!("\n.sort(\n{}\n)", order.trim()));
    }
    text.push_str(&format!("\n.skip({offset}).limit({count})"));
    Ok(text)
}

/// Builds the statement of the count of a collection tab.
pub fn collection_count(relation: &RelationRef, filter: &str) -> Option<String> {
    check_document(filter).ok()?;
    Some(format!(
        "{}.countDocuments(\n{}\n)",
        collection_text(relation),
        document_text(filter)
    ))
}

/// Gives the rules of the MongoDB language to `sqln-sql`. A second call does nothing.
pub fn install() {
    sql::dialect::register(Dialect::Mongodb, &dialect::Mongodb);
}
