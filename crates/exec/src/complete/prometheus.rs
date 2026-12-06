//! The completion of a Prometheus statement: the words of PromQL, the metrics, and the
//! label names. A request of the REST API gets nothing in this version.

use super::keywords;
use super::vocabulary;
use super::{Builder, Completion, SuggestionKind};
use crate::catalog::{Catalog, Relation};
use crate::sql::prometheus::{LABELS, METRICS, last_clause_word};
use crate::sql::{Dialect, Statement};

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
        .is_some_and(crate::sql::prometheus::is_request_line)
    {
        return None;
    }
    let head = &sql[statement.start..cursor];
    let scanned = scan(head)?;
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
    scanned: &Scan,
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

/// One word or one punctuation mark of the text before the cursor.
struct Token {
    text: String,
    /// The byte where the token starts.
    start: usize,
    word: bool,
}

/// The tokens of the text before the cursor, the bracket open at it, and whether
/// whitespace ends right before it.
struct Scan {
    tokens: Vec<Token>,
    open: Option<char>,
    after_space: bool,
}

/// A word holds letters, digits, `_`, and `:`.
fn word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b':'
}

/// Reads the tokens before the cursor. A cursor in a comment or a string gets no tokens.
fn scan(head: &str) -> Option<Scan> {
    let bytes = head.as_bytes();
    let mut tokens = Vec::new();
    let mut stack: Vec<char> = Vec::new();
    let mut after_space = false;
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        match byte {
            b' ' | b'\t' | b'\r' | b'\n' => {
                at += 1;
                after_space = true;
            }
            b'#' => {
                // A comment runs to the end of the line.
                at += bytes[at..].iter().position(|byte| *byte == b'\n')?;
            }
            b'"' | b'\'' | b'`' => {
                // A string runs to its quote. A `\` hides the next byte.
                let quote = byte;
                let start = at;
                at += 1;
                loop {
                    let byte = *bytes.get(at)?;
                    at += 1;
                    if byte == b'\\' && quote != b'`' {
                        at += 1;
                    } else if byte == quote {
                        break;
                    }
                }
                tokens.push(Token {
                    text: String::from("string"),
                    start,
                    word: false,
                });
                after_space = false;
            }
            b'(' | b'{' | b'[' | b')' | b'}' | b']' => {
                if matches!(byte, b'(' | b'{' | b'[') {
                    stack.push(byte as char);
                } else {
                    stack.pop();
                }
                tokens.push(Token {
                    text: (byte as char).to_string(),
                    start: at,
                    word: false,
                });
                at += 1;
                after_space = false;
            }
            _ if word_byte(byte) => {
                let start = at;
                while at < bytes.len() && word_byte(bytes[at]) {
                    at += 1;
                }
                tokens.push(Token {
                    text: head[start..at].to_owned(),
                    start,
                    word: true,
                });
                after_space = false;
            }
            _ => {
                let ch = head[at..].chars().next().unwrap_or('\u{fffd}');
                tokens.push(Token {
                    text: ch.to_string(),
                    start: at,
                    word: false,
                });
                at += ch.len_utf8();
                after_space = false;
            }
        }
    }
    Some(Scan {
        tokens,
        open: stack.last().copied(),
        after_space,
    })
}
