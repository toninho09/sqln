//! The completion of a Prometheus statement: the words of PromQL, the metrics, and the
//! label names. A request of the REST API gets nothing in this version.

use super::keywords;
use super::scan::{Token, scan};
use super::vocabulary;
use super::{Builder, Completion, SuggestionKind};
use crate::catalog::{Catalog, Relation};
use crate::sql::{Dialect, Statement};
use sqln_rest_lang::prometheus::{LABELS, METRICS, last_clause_word};

/// Returns the completion of a Prometheus statement at the cursor, or `None`.
pub(crate) fn suggest(
    sql: &str,
    statement: &Statement,
    cursor: usize,
    catalog: Option<&Catalog>,
) -> Option<Completion> {
    let text = &sql[statement.start..];
    // A request of the REST API gets no suggestions.
    if text
        .lines()
        .map(str::trim_start)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .is_some_and(sqln_rest_lang::prometheus::is_request_line)
    {
        return None;
    }
    let head = &sql[statement.start..cursor];
    let scanned = scan(head)?;
    // A string that is open at the cursor gets no suggestions.
    if scanned.unterminated {
        return None;
    }
    // The word at the cursor, when the cursor ends one.
    let typed = scanned
        .tokens
        .last()
        .filter(|token| token.word && token.start + token.text.len() == head.len())
        .map(|token| token.text.as_str());
    // A matcher starts after `{` or `,`. Its value gets no suggestions.
    if scanned.open == Some('{') {
        return previous(&scanned, typed.is_some())
            .filter(|token| matches!(token.text.as_str(), "{" | ","))
            .map(|_| labels(typed.unwrap_or(""), cursor, catalog));
    }
    let tail = &sql[cursor..];
    let Some(word) = typed else {
        return end_of_expression(head, &scanned, cursor, tail, catalog);
    };
    // A number or a duration, such as `5m`, gets no words.
    if word.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let builder = words(word, Dialect::Prometheus);
    if metric_position(previous(&scanned, true)) {
        return Some(with_metrics(builder, word, cursor, tail, catalog));
    }
    Some(builder.finish(cursor - word.len()..cursor, word))
}

/// The keywords and the functions of the vocabulary, filtered by the typed word.
fn words(word: &str, dialect: Dialect) -> Builder {
    let mut builder = Builder::new(word, None, dialect);
    for (name, signature) in vocabulary::functions(dialect) {
        builder.add_function(name, signature);
    }
    for keyword in keywords::all(dialect) {
        builder.add_keyword(keyword);
    }
    builder
}

/// The label names of the catalog, between `{` and its `}`.
fn labels(typed: &str, cursor: usize, catalog: Option<&Catalog>) -> Completion {
    let mut builder = Builder::new(typed, None, Dialect::Prometheus);
    for relation in relations(catalog, LABELS) {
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

/// Adds metrics and joins a quoted metric with an existing label selector.
fn with_metrics(
    mut builder: Builder,
    word: &str,
    cursor: usize,
    tail: &str,
    catalog: Option<&Catalog>,
) -> Completion {
    for relation in relations(catalog, METRICS) {
        builder.add_name_with(&relation.name, SuggestionKind::Table, None, str::to_owned);
    }
    let mut completion = builder.finish(cursor - word.len()..cursor, word);
    let mut needs_matcher = false;
    for item in &mut completion.items {
        if item.kind == SuggestionKind::Table
            && (!bare_name(&item.label, true)
                || keywords::is_keyword(&item.label, Dialect::Prometheus))
        {
            item.insert = format!("{{__name__={}", string_literal(&item.label));
            needs_matcher = true;
        }
    }
    if !needs_matcher {
        return completion;
    }
    if let Some(matchers) = tail.trim_start().strip_prefix('{') {
        let opener = &tail[..tail.len() - matchers.len()];
        completion.replace.end += opener.len();
        let matchers = matchers.trim_start();
        for item in &mut completion.items {
            if item.kind == SuggestionKind::Table && item.insert.starts_with('{') {
                if !matchers.is_empty() && !matchers.starts_with('}') {
                    item.insert.push(',');
                }
            } else {
                item.cursor_offset.get_or_insert(item.insert.len());
                item.insert.push_str(opener);
            }
        }
    } else {
        for item in &mut completion.items {
            if item.kind == SuggestionKind::Table && item.insert.starts_with('{') {
                item.insert.push('}');
            }
        }
    }
    completion
}

fn bare_name(name: &str, metric: bool) -> bool {
    let letter = |c: char| c.is_ascii_alphabetic() || c == '_' || (metric && c == ':');
    let mut chars = name.chars();
    chars.next().is_some_and(letter) && chars.all(|c| letter(c) || c.is_ascii_digit())
}

fn string_literal(name: &str) -> String {
    // A JSON string uses escapes that PromQL accepts.
    serde_json::Value::String(name.to_owned()).to_string()
}

/// The words at the end of an expression, where no word ends at the cursor: `STEP`
/// after `OVER`, `OVER` and `AT` after a complete expression, and the metrics after an
/// operator.
fn end_of_expression(
    head: &str,
    scanned: &super::scan::Scan,
    cursor: usize,
    tail: &str,
    catalog: Option<&Catalog>,
) -> Option<Completion> {
    let previous = scanned.tokens.last();
    if let Some((word, value)) = last_clause_word(head) {
        // `STEP` and `AT` end the clause. `OVER` with its window can take a `STEP`.
        if word != "OVER" || value.is_empty() || !scanned.after_space {
            return None;
        }
        let mut builder = Builder::new("", None, Dialect::Prometheus);
        builder.add_keyword("STEP");
        return Some(builder.finish(cursor..cursor, ""));
    }
    let mut builder = Builder::new("", None, Dialect::Prometheus);
    if scanned.after_space && completes(previous) {
        builder.add_keyword("OVER");
        builder.add_keyword("AT");
        return Some(builder.finish(cursor..cursor, ""));
    }
    if metric_position(previous) {
        return Some(with_metrics(builder, "", cursor, tail, catalog));
    }
    None
}

/// The token before the word at the cursor, or the last token.
fn previous(scanned: &super::scan::Scan, word: bool) -> Option<&Token> {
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

/// A metric goes where the previous token is not a name, a `)`, a `]`, or a value.
fn metric_position(previous: Option<&Token>) -> bool {
    match previous {
        None => true,
        Some(token) if token.word => keywords::is_keyword(&token.text, Dialect::Prometheus),
        Some(token) => !matches!(token.text.as_str(), ")" | "]"),
    }
}

/// True when the token can end an expression: a word, or a closing bracket.
fn completes(previous: Option<&Token>) -> bool {
    match previous {
        None => false,
        Some(token) if token.word => true,
        Some(token) => matches!(token.text.as_str(), ")" | "]" | "}"),
    }
}

/// The relations of one schema of the catalog.
fn relations<'a>(catalog: Option<&'a Catalog>, schema: &str) -> impl Iterator<Item = &'a Relation> {
    catalog
        .and_then(|catalog| catalog.schema(schema))
        .into_iter()
        .flat_map(|schema| schema.relations.iter())
}
