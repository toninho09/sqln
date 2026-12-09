//! The helpers that the completions of LogQL and PromQL share: the tokens around the
//! cursor, the relations of the catalog, and the label names of a selector.

use super::scan::{Scan, Token};
use super::{Builder, Completion, SuggestionKind};
use crate::catalog::{Catalog, Relation};
use crate::sql::Dialect;

/// The label names of the schema `labels` of the catalog, between `{` and its `}`.
pub(super) fn labels(
    typed: &str,
    cursor: usize,
    catalog: Option<&Catalog>,
    dialect: Dialect,
    labels: &str,
) -> Completion {
    let mut builder = Builder::new(typed, None, dialect);
    for relation in relations(catalog, labels) {
        builder.add_name_with(&relation.name, SuggestionKind::Column, None, |name| {
            if bare_name(name, false) {
                name.to_owned()
            } else {
                string_literal(name)
            }
        });
    }
    builder.finish(cursor - typed.len()..cursor, typed)
}

/// True when the name needs no quotes. A metric name also accepts `:`.
pub(super) fn bare_name(name: &str, metric: bool) -> bool {
    let letter = |c: char| c.is_ascii_alphabetic() || c == '_' || (metric && c == ':');
    let mut chars = name.chars();
    chars.next().is_some_and(letter) && chars.all(|c| letter(c) || c.is_ascii_digit())
}

/// The name as a string literal. A JSON string uses escapes that LogQL and PromQL accept.
pub(super) fn string_literal(name: &str) -> String {
    serde_json::Value::String(name.to_owned()).to_string()
}

/// The token before the word at the cursor, or the last token.
pub(super) fn previous(scanned: &Scan, word: bool) -> Option<&Token> {
    if word {
        scanned
            .tokens
            .len()
            .checked_sub(2)
            .map(|at| &scanned.tokens[at])
    } else {
        scanned.tokens.last()
    }
}

/// True when the token can end an expression: a word, or a closing bracket.
pub(super) fn completes(previous: Option<&Token>) -> bool {
    match previous {
        None => false,
        Some(token) if token.word => true,
        Some(token) => matches!(token.text.as_str(), ")" | "]" | "}"),
    }
}

/// The relations of one schema of the catalog.
pub(super) fn relations<'a>(
    catalog: Option<&'a Catalog>,
    schema: &str,
) -> impl Iterator<Item = &'a Relation> {
    catalog
        .and_then(|catalog| catalog.schema(schema))
        .into_iter()
        .flat_map(|schema| schema.relations.iter())
}
