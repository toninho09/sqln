//! Reads one statement of an Elasticsearch or OpenSearch console: a REST request in the
//! form of the Kibana console, or a SQL statement.

use serde_json::value::RawValue;

use super::{Dialect, TokenKind, tokenize};

/// The HTTP method of a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Head,
    Post,
    Put,
    Delete,
    Patch,
}

impl Method {
    pub const ALL: [Self; 6] = [
        Self::Get,
        Self::Head,
        Self::Post,
        Self::Put,
        Self::Delete,
        Self::Patch,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Head => "HEAD",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Delete => "DELETE",
            Self::Patch => "PATCH",
        }
    }

    /// Reads a method name in upper case or in lower case.
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|method| method.as_str().eq_ignore_ascii_case(word))
    }
}

/// The body of a request, ready to send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Body {
    pub text: String,
    /// True for newline-delimited JSON, as `_bulk` and `_msearch` read it.
    pub ndjson: bool,
}

/// One REST request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub method: Method,
    /// The path with its query, always with a `/` first.
    pub path: String,
    pub body: Option<Body>,
}

impl Request {
    /// Returns the parts of the path without the query, without empty parts.
    pub fn segments(&self) -> Vec<&str> {
        segments(&self.path)
    }
}

/// One statement of the console.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Statement {
    Rest(Request),
    /// The SQL text without its comments.
    Sql(String),
}

/// A statement that cannot go to the server. `offset` is a byte of the statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub offset: usize,
}

impl ParseError {
    fn new(message: impl Into<String>, offset: usize) -> Self {
        Self {
            message: message.into(),
            offset,
        }
    }
}

/// Returns the parts of a path without the query, without empty parts.
pub fn segments(path: &str) -> Vec<&str> {
    let path = path.split_once('?').map_or(path, |(path, _)| path);
    path.split('/').filter(|part| !part.is_empty()).collect()
}

/// Reads the first line of a request: a method and exactly one path. `DELETE FROM` is
/// the start of a SQL statement, not a request.
pub fn request_line(line: &str) -> Option<(Method, &str)> {
    let mut words = line.split_ascii_whitespace();
    let method = Method::parse(words.next()?)?;
    let path = words.next()?;
    if words.next().is_some() || path.eq_ignore_ascii_case("FROM") {
        return None;
    }
    Some((method, path))
}

/// Reads one statement. The text starts at the first token of the statement.
pub fn parse(text: &str) -> Result<Statement, ParseError> {
    let line_end = text.find('\n').unwrap_or(text.len());
    let Some((method, path)) = request_line(&text[..line_end]) else {
        return Ok(Statement::Sql(without_comments(text).trim().to_owned()));
    };
    let path_offset = text.find(path).unwrap_or(0);
    let path = checked_path(path).map_err(|message| ParseError::new(message, path_offset))?;
    let body = body(&text[line_end..], &path).map_err(|mut error| {
        error.offset += line_end;
        error
    })?;
    Ok(Statement::Rest(Request { method, path, body }))
}

/// Puts a `/` before a path and refuses a path that the URL would change.
fn checked_path(path: &str) -> Result<String, String> {
    if path.contains('#') {
        return Err("A path cannot hold #. Write %23 instead.".to_owned());
    }
    if path.chars().any(char::is_control) {
        return Err("A path cannot hold a control character.".to_owned());
    }
    if path.contains("://") {
        return Err(
            "Write the path only, such as /my-index/_search. The connection gives the host."
                .to_owned(),
        );
    }
    let place = path.split_once('?').map_or(path, |(place, _)| place);
    // The URL reads `\` as `/` and removes `.` and `..`, also as `%2e`. The read rule
    // sees the path as written, so both forms must be the same.
    if place.contains('\\') {
        return Err("A path cannot hold \\. Write %5C instead.".to_owned());
    }
    if segments(place).iter().any(|part| {
        let part = part.to_ascii_lowercase().replace("%2e", ".");
        part == "." || part == ".."
    }) {
        return Err("A path cannot hold . or .. as a part. Write the full path.".to_owned());
    }
    Ok(if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{path}")
    })
}

/// Returns true for a path whose body is newline-delimited JSON.
fn is_ndjson_path(path: &str) -> bool {
    segments(path)
        .iter()
        .any(|part| matches!(*part, "_bulk" | "_msearch"))
}

/// Writes a text as a JSON string.
pub fn json_string(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_owned())
}

/// Replaces each comment with spaces, so each byte keeps its place, and each `"""`
/// string of the Kibana console with a JSON string.
fn clean_text(text: &str) -> Result<String, ParseError> {
    let mut clean = String::with_capacity(text.len());
    let mut last = 0;
    for token in tokenize(text, Dialect::Elasticsearch) {
        clean.push_str(&text[last..token.start()]);
        let piece = &text[token.start()..token.end()];
        match token.kind {
            TokenKind::Comment => {
                clean.extend(piece.bytes().map(|b| if b == b'\n' { '\n' } else { ' ' }))
            }
            TokenKind::String if piece.starts_with("\"\"\"") => {
                if !token.closed || piece.len() < 6 || !piece.ends_with("\"\"\"") {
                    return Err(ParseError::new(
                        "Close the \"\"\" text with \"\"\".",
                        token.start(),
                    ));
                }
                clean.push_str(&json_string(&piece[3..piece.len() - 3]));
            }
            _ => clean.push_str(piece),
        }
        last = token.end();
    }
    clean.push_str(&text[last..]);
    Ok(clean)
}

fn without_comments(text: &str) -> String {
    let mut clean = String::with_capacity(text.len());
    let mut last = 0;
    for token in tokenize(text, Dialect::Elasticsearch) {
        clean.push_str(&text[last..token.start()]);
        let piece = &text[token.start()..token.end()];
        if token.kind == TokenKind::Comment {
            clean.push(' ');
        } else {
            clean.push_str(piece);
        }
        last = token.end();
    }
    clean.push_str(&text[last..]);
    clean
}

/// Returns the byte of a line and a column of serde_json, which count from 1.
fn line_offset(text: &str, line: usize, column: usize) -> usize {
    let start: usize = text
        .split_inclusive('\n')
        .take(line.saturating_sub(1))
        .map(str::len)
        .sum();
    (start + column.saturating_sub(1)).min(text.len())
}

/// Reads the body: one JSON value, or one value on each line for `_bulk`.
fn body(text: &str, path: &str) -> Result<Option<Body>, ParseError> {
    let clean = clean_text(text)?;
    if clean.trim().is_empty() {
        return Ok(None);
    }
    let mut values = Vec::new();
    for value in serde_json::Deserializer::from_str(&clean).into_iter::<Box<RawValue>>() {
        let value = value.map_err(|error| {
            ParseError::new(
                format!("The body is not valid JSON: {error}."),
                line_offset(&clean, error.line(), error.column()),
            )
        })?;
        values.push(compact_json(value.get()));
    }
    let ndjson = values.len() > 1 || is_ndjson_path(path);
    let mut text = values.join("\n");
    if ndjson {
        text.push('\n');
    }
    Ok(Some(Body { text, ndjson }))
}

/// Removes the spaces outside the strings of a valid JSON text.
pub fn compact_json(json: &str) -> String {
    let mut text = String::with_capacity(json.len());
    let mut in_string = false;
    let mut escape = false;
    for c in json.chars() {
        if in_string {
            text.push(c);
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
            text.push(c);
        } else if !c.is_whitespace() {
            text.push(c);
        }
    }
    text
}

/// Returns true for a SQL statement of an Elasticsearch console, not a request.
pub fn is_sql(text: &str, dialect: Dialect) -> bool {
    dialect.language() == super::dialect::Language::Elasticsearch
        && matches!(parse(text), Ok(Statement::Sql(_)))
}

/// Writes a name or a value for a URL. Only the unreserved characters stay.
pub fn encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}
