//! The completion of a Loki statement: the words of LogQL, the label names, the label
//! values of the streams of the catalog, and the clause words. A request of the REST API
//! gets nothing in this version.

use super::keywords;
use super::scan::{Scan, Token, scan};
use super::vocabulary;
use super::{Builder, Completion, SuggestionKind};
use crate::catalog::{Catalog, Relation};
use crate::sql::{Dialect, Statement};
use sqln_rest_lang::loki::{LABELS, STREAMS, last_clause_word};

/// Returns the completion of a Loki statement at the cursor, or `None`.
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
        .is_some_and(sqln_rest_lang::loki::is_request_line)
    {
        return None;
    }
    let head = &sql[statement.start..cursor];
    let scanned = scan(head)?;
    if scanned.unterminated {
        // Only the value of a label gets suggestions inside a string.
        let (label, prefix, quote) = value_position(&scanned, head)?;
        let start = cursor - prefix.len();
        return Some(values(&label, prefix, start, cursor, Some(quote), catalog));
    }
    // The word at the cursor, when the cursor ends one.
    let typed = scanned
        .tokens
        .last()
        .filter(|token| token.word && token.start + token.text.len() == head.len())
        .map(|token| token.text.as_str());
    if scanned.open == Some('{') {
        return inside_selector(&scanned, typed, cursor, catalog);
    }
    let Some(word) = typed else {
        return end_of_expression(head, &scanned, cursor, catalog);
    };
    // A number or a duration, such as `5m`, gets no words.
    if word.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let builder = words(word);
    if stream_position(previous(&scanned, true)) {
        return Some(with_streams(builder, word, cursor, catalog));
    }
    Some(builder.finish(cursor - word.len()..cursor, word))
}

/// The completion inside a selector: a label name after `{` or `,`, or the value of a
/// label after `=` or `=~`.
fn inside_selector(
    scanned: &Scan,
    typed: Option<&str>,
    cursor: usize,
    catalog: Option<&Catalog>,
) -> Option<Completion> {
    let last = scanned.tokens.last()?;
    // The cursor is right after `=` or `=~`: the value starts there.
    if matches!(last.text.as_str(), "=" | "=~" | "!=" | "!~") {
        let label = scanned.tokens.get(scanned.tokens.len().checked_sub(2)?)?;
        if !label.word {
            return None;
        }
        return Some(values(&label.text, "", cursor, cursor, None, catalog));
    }
    if previous(scanned, typed.is_some())
        .is_some_and(|token| matches!(token.text.as_str(), "{" | ","))
    {
        return Some(labels(typed.unwrap_or_default(), cursor, catalog));
    }
    None
}

/// The label and the text of its value at the cursor, when a string of a selector is
/// open at the cursor, such as `{job="ap`.
fn value_position<'a>(scanned: &Scan, head: &'a str) -> Option<(String, &'a str, u8)> {
    if !scanned.unterminated || scanned.open != Some('{') {
        return None;
    }
    let last = scanned.tokens.last()?;
    let operator = scanned.tokens.get(scanned.tokens.len().checked_sub(2)?)?;
    if !matches!(operator.text.as_str(), "=" | "=~" | "!=" | "!~") {
        return None;
    }
    let label = scanned.tokens.get(scanned.tokens.len().checked_sub(3)?)?;
    if !label.word {
        return None;
    }
    // The token of a string starts at its quote. The text after the quote is the prefix.
    let quote = *head.as_bytes().get(last.start)?;
    Some((label.text.clone(), head.get(last.start + 1..)?, quote))
}

/// The keywords and the functions of the vocabulary, filtered by the typed word.
fn words(word: &str) -> Builder {
    let mut builder = Builder::new(word, None, Dialect::Loki);
    // LogQL words are lowercase. SQLN clause words are uppercase.
    builder.uppercase_keywords = true;
    for (name, signature) in vocabulary::functions(Dialect::Loki) {
        builder.add_function(name, signature);
    }
    for keyword in keywords::all(Dialect::Loki) {
        builder.add_keyword(keyword);
    }
    builder
}

/// The label names of the catalog, between `{` and its `}`.
fn labels(typed: &str, cursor: usize, catalog: Option<&Catalog>) -> Completion {
    let mut builder = Builder::new(typed, None, Dialect::Loki);
    for relation in relations(catalog, LABELS) {
        builder.add_name_with(&relation.name, SuggestionKind::Column, None, |name| {
            if bare_name(name) {
                name.to_owned()
            } else {
                string_literal(name)
            }
        });
    }
    builder.finish(cursor - typed.len()..cursor, typed)
}

/// The values of one label in the streams of the catalog, as string literals. A string
/// that is open at the cursor gets the value without its quotes.
fn values(
    label: &str,
    typed: &str,
    start: usize,
    cursor: usize,
    quote: Option<u8>,
    catalog: Option<&Catalog>,
) -> Completion {
    let mut builder = Builder::new(typed, None, Dialect::Loki);
    let mut seen = std::collections::BTreeSet::new();
    for value in relations(catalog, STREAMS)
        .filter_map(|relation| stream_label(&relation.name, label))
        .filter(|value| seen.insert(value.clone()))
    {
        if quote == Some(b'`') && value.contains('`') {
            continue;
        }
        let literal = string_literal(&value);
        let escaped = &literal[1..literal.len() - 1];
        let insert = match quote {
            Some(b'`') => &value,
            Some(_) => escaped,
            None => &literal,
        };
        let name = if quote == Some(b'"') { escaped } else { &value };
        builder.add_name_with(name, SuggestionKind::Value, None, |_| insert.to_owned());
    }
    builder.finish(start..cursor, typed)
}

/// Adds the streams of the catalog to a builder.
fn with_streams(
    mut builder: Builder,
    word: &str,
    cursor: usize,
    catalog: Option<&Catalog>,
) -> Completion {
    for relation in relations(catalog, STREAMS) {
        builder.add_name_with(&relation.name, SuggestionKind::Table, None, str::to_owned);
    }
    builder.finish(cursor - word.len()..cursor, word)
}

fn bare_name(name: &str) -> bool {
    let letter = |c: char| c.is_ascii_alphabetic() || c == '_';
    let mut chars = name.chars();
    chars.next().is_some_and(letter) && chars.all(|c| letter(c) || c.is_ascii_digit())
}

fn string_literal(name: &str) -> String {
    // A JSON string uses escapes that LogQL accepts.
    serde_json::Value::String(name.to_owned()).to_string()
}

/// The value of one label in the name of a stream, such as `{job="api"}`.
fn stream_label(name: &str, label: &str) -> Option<String> {
    let inner = name.strip_prefix('{')?.strip_suffix('}')?;
    for part in split_matchers(inner) {
        let (key, value) = part.split_once('=')?;
        if key == label {
            return serde_json::from_str::<String>(value).ok();
        }
    }
    None
}

/// The matchers of a selector, split at the commas outside the strings.
fn split_matchers(inner: &str) -> Vec<&str> {
    let bytes = inner.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0;
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'"' => {
                at += 1;
                while at < bytes.len() && bytes[at] != b'"' {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
            }
            b',' => {
                parts.push(inner[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
        at += 1;
    }
    parts.push(inner[start..].trim());
    parts.retain(|part| !part.is_empty());
    parts
}

/// The words at the end of an expression, where no word ends at the cursor: the clause
/// words after a complete expression, and the streams after an operator.
fn end_of_expression(
    head: &str,
    scanned: &Scan,
    cursor: usize,
    catalog: Option<&Catalog>,
) -> Option<Completion> {
    let previous = scanned.tokens.last();
    if let Some((word, value)) = last_clause_word(head) {
        // `AT`, `STEP` and `LIMIT` end their part. `TAIL` ends the statement.
        let next = match (word, value.is_empty()) {
            ("OVER", true) => return None,
            ("OVER", false) => &["STEP", "LIMIT"][..],
            ("AT", false) | ("STEP", false) => &["LIMIT"][..],
            ("LIMIT", false) => &["TAIL"][..],
            _ => return None,
        };
        if !scanned.after_space {
            return None;
        }
        let mut builder = Builder::new("", None, Dialect::Loki);
        for word in next {
            builder.add_keyword(word);
        }
        return Some(builder.finish(cursor..cursor, ""));
    }
    let mut builder = Builder::new("", None, Dialect::Loki);
    if scanned.after_space && completes(previous) {
        for word in ["OVER", "AT", "LIMIT", "TAIL"] {
            builder.add_keyword(word);
        }
        return Some(builder.finish(cursor..cursor, ""));
    }
    if stream_position(previous) {
        return Some(with_streams(builder, "", cursor, catalog));
    }
    None
}

/// The token before the word at the cursor, or the last token.
fn previous(scanned: &Scan, word: bool) -> Option<&Token> {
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

/// A stream selector goes where the previous token is not a name, a `)`, a `]`, a `}`,
/// or a value.
fn stream_position(previous: Option<&Token>) -> bool {
    match previous {
        None => true,
        Some(token) if token.word => keywords::is_keyword(&token.text, Dialect::Loki),
        Some(token) => !matches!(token.text.as_str(), ")" | "]" | "}"),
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
