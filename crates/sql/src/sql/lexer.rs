use std::cell::Cell;

use super::Dialect;
use super::dialect::{Backslash, Language, Syntax};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    /// A keyword or an identifier without quotes.
    Word,
    Number,
    String,
    QuotedIdentifier,
    Comment,
    /// One ASCII character, such as an operator or a delimiter.
    Punctuation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    /// False for an unterminated token and for a line comment.
    pub closed: bool,
    // The editor keeps one token for each word of a script, so each byte counts.
    start: u32,
    end: u32,
}

impl Token {
    pub fn start(&self) -> usize {
        self.start as usize
    }

    pub fn end(&self) -> usize {
        self.end as usize
    }
}

/// Produces tokens from text. A statement splitter can set `pos` to skip text.
#[derive(Clone)]
pub struct Lexer<'a> {
    sql: &'a str,
    language: Language,
    syntax: &'static Syntax,
    pub pos: usize,
    previous: Option<Token>,
    kafka_select: bool,
    command_start: bool,
    /// The last line that `line_end` found: a byte of the line and the end of the line.
    line: Cell<(usize, usize)>,
}

impl<'a> Lexer<'a> {
    pub fn new(sql: &'a str, dialect: Dialect) -> Self {
        Self {
            sql,
            language: dialect.language(),
            syntax: dialect.syntax(),
            pos: 0,
            previous: None,
            kafka_select: false,
            command_start: true,
            line: Cell::new((1, 0)),
        }
    }

    /// Returns the end of the line of `start`. It keeps the result, because a scan for
    /// each token of a long line takes quadratic time.
    fn line_end(&self, start: usize) -> usize {
        let (from, end) = self.line.get();
        if (from..=end).contains(&start) {
            return end;
        }
        let end = skip_line(self.sql.as_bytes(), start);
        self.line.set((start, end));
        end
    }

    fn read_token(&self, start: usize) -> (TokenKind, usize, bool) {
        use TokenKind::{Comment, Punctuation, QuotedIdentifier, String};

        let bytes = self.sql.as_bytes();
        let syntax = self.syntax;
        let byte = bytes[start];

        match self.language {
            Language::Mongodb => return self.read_mongodb_token(start),
            Language::Elasticsearch | Language::Prometheus | Language::Loki => {
                return self.read_request_token(start);
            }
            Language::Redis | Language::Kafka => return self.read_command_token(start),
            Language::Sql | Language::Cql => {}
        }
        if bytes[start..].starts_with(b"--")
            && (!syntax.dash_comment_needs_space
                || bytes.get(start + 2).is_none_or(u8::is_ascii_whitespace))
        {
            return (Comment, skip_line(bytes, start), false);
        }
        if syntax.hash_comment && byte == b'#' {
            return (Comment, skip_line(bytes, start), false);
        }
        if syntax.slash_comment && bytes[start..].starts_with(b"//") {
            return (Comment, skip_line(bytes, start), false);
        }
        if bytes[start..].starts_with(b"/*") {
            let (end, closed) = skip_block_comment(bytes, start, syntax.nested_block_comment);
            return (Comment, end, closed);
        }

        match byte {
            b'\'' => {
                let backslash = match syntax.string_backslash {
                    Backslash::Never => false,
                    Backslash::Always => true,
                    Backslash::AfterEscapePrefix => self.after_escape_prefix(start),
                };
                let (end, closed) = skip_quoted(bytes, start, b'\'', backslash);
                (String, end, closed)
            }
            b'"' => {
                let string = syntax.double_quote_string;
                let backslash = string && syntax.string_backslash != Backslash::Never;
                let (end, closed) = skip_quoted(bytes, start, b'"', backslash);
                (if string { String } else { QuotedIdentifier }, end, closed)
            }
            b'`' if syntax.backtick_identifier => {
                let (end, closed) = skip_quoted(bytes, start, b'`', false);
                (QuotedIdentifier, end, closed)
            }
            b'[' if syntax.bracket_identifier => {
                let (end, closed) = skip_bracket(bytes, start);
                (QuotedIdentifier, end, closed)
            }
            b'$' if syntax.dollar_quote && !self.after_word(start) => {
                match dollar_tag_end(bytes, start) {
                    Some(tag_end) => {
                        let (end, closed) = skip_dollar_quote(bytes, start, tag_end);
                        (String, end, closed)
                    }
                    None => (Punctuation, start + 1, true),
                }
            }
            _ => read_plain(bytes, start),
        }
    }

    /// Reads a token of a command line. A `#` starts a comment only at the start of a
    /// line, because `#` is a valid part of a key. Only Kafka SELECT permits multiline quotes.
    fn read_command_token(&self, start: usize) -> (TokenKind, usize, bool) {
        let bytes = self.sql.as_bytes();
        let line_end = self.line_end(start);
        match bytes[start] {
            b'#' if self.starts_line(start) => (TokenKind::Comment, line_end, false),
            quote @ (b'"' | b'\'') => {
                let end = if self.kafka_select {
                    bytes.len()
                } else {
                    line_end
                };
                let name = self.language == Language::Kafka
                    && quote == b'"'
                    && start > 0
                    && bytes[start - 1] == b'.';
                let (end, closed) = skip_quoted(&bytes[..end], start, quote, !name);
                let kind = if name {
                    TokenKind::QuotedIdentifier
                } else {
                    TokenKind::String
                };
                (kind, end, closed)
            }
            _ => read_plain(bytes, start),
        }
    }

    /// Reads a token of the MongoDB shell: `//` and `/* */` comments, quotes that end
    /// at the line end, `/re/` after a delimiter, and names with `$`.
    fn read_mongodb_token(&self, start: usize) -> (TokenKind, usize, bool) {
        let bytes = self.sql.as_bytes();
        let line_end = self.line_end(start);
        if bytes[start..].starts_with(b"//") {
            return (TokenKind::Comment, line_end, false);
        }
        if bytes[start..].starts_with(b"/*") {
            let (end, closed) = skip_block_comment(bytes, start, false);
            return (TokenKind::Comment, end, closed);
        }
        match bytes[start] {
            quote @ (b'"' | b'\'') => {
                let (end, closed) = skip_quoted(&bytes[..line_end], start, quote, true);
                (TokenKind::String, end, closed)
            }
            b'/' if self.previous.is_none_or(|token| {
                token.kind == TokenKind::Punctuation
                    && matches!(bytes[token.start()], b'(' | b',' | b':' | b'[')
            }) =>
            {
                let (end, closed) = skip_regex(&bytes[..line_end], start);
                (TokenKind::String, end, closed)
            }
            b'$' => {
                let mut end = start + 1;
                while end < bytes.len() && is_word_byte(bytes[end]) {
                    end += 1;
                }
                (TokenKind::Word, end, true)
            }
            _ => read_plain(bytes, start),
        }
    }

    /// Reads a token of an Elasticsearch console: the path of a request line as one
    /// string, `"""` texts, JSON strings that end at the line end, SQL strings, and the
    /// comments `#`, `//`, `--`, and `/* */`.
    fn read_request_token(&self, start: usize) -> (TokenKind, usize, bool) {
        let bytes = self.sql.as_bytes();
        if let Some(end) = self.request_path_end(start) {
            return (TokenKind::String, end, true);
        }
        let line_end = self.line_end(start);
        if bytes[start..].starts_with(b"\"\"\"") {
            return match self.sql[start + 3..].find("\"\"\"") {
                Some(offset) => (TokenKind::String, start + 3 + offset + 3, true),
                None => (TokenKind::String, self.before_request(start), false),
            };
        }
        if bytes[start] == b'#'
            || bytes[start..].starts_with(b"//")
            || bytes[start..].starts_with(b"--")
        {
            return (TokenKind::Comment, line_end, false);
        }
        if bytes[start..].starts_with(b"/*") {
            let (end, closed) = skip_block_comment(bytes, start, false);
            return (TokenKind::Comment, end, closed);
        }
        match bytes[start] {
            b'`' if self.language == Language::Loki => match self.sql[start + 1..].find('`') {
                Some(offset) => (TokenKind::String, start + offset + 2, true),
                None => (TokenKind::String, bytes.len(), false),
            },
            b'"' => {
                let (end, closed) = skip_quoted(&bytes[..line_end], start, b'"', true);
                (TokenKind::String, end, closed)
            }
            b'\'' => {
                let backslash = matches!(self.language, Language::Prometheus | Language::Loki);
                let (end, closed) = skip_quoted(bytes, start, b'\'', backslash);
                let end = if closed {
                    end
                } else {
                    self.before_request(start)
                };
                (TokenKind::String, end, closed)
            }
            _ => read_plain(bytes, start),
        }
    }

    /// Returns the end of the line before the next request line, or the end of the text.
    /// A text without its closing quote ends there, so it does not hide the requests
    /// after it.
    fn before_request(&self, start: usize) -> usize {
        let bytes = self.sql.as_bytes();
        let mut end = self.line_end(start);
        while end < bytes.len() {
            let next = skip_line(bytes, end + 1);
            if super::elasticsearch::request_line(&self.sql[end + 1..next]).is_some() {
                break;
            }
            end = next;
        }
        end
    }

    /// Returns the end of the path when `start` is the path of a request line: the
    /// token before it is a method at the start of its line, and the line holds only
    /// the method and the path.
    fn request_path_end(&self, start: usize) -> Option<usize> {
        let previous = self
            .previous
            .filter(|token| token.kind == TokenKind::Word)?;
        let between = &self.sql[previous.end()..start];
        if between.contains('\n') || !self.starts_line(previous.start()) {
            return None;
        }
        let line_end = self.line_end(start);
        super::elasticsearch::request_line(&self.sql[previous.start()..line_end])?;
        let end = self.sql[start..line_end]
            .find(|c: char| c.is_ascii_whitespace())
            .map_or(line_end, |offset| start + offset);
        Some(end)
    }

    fn starts_line(&self, start: usize) -> bool {
        starts_line(self.sql, start)
    }

    /// PostgreSQL continues a word with `$`, so `a$$b$` is one name and opens no quote.
    fn after_word(&self, start: usize) -> bool {
        let bytes = self.sql.as_bytes();
        let mut before = start;
        while before > 0 && bytes[before - 1] == b'$' {
            before -= 1;
        }
        // The `$` of a token before, such as the end of `$$a$$`, continues no word.
        if let Some(previous) = self
            .previous
            .filter(|token| token.kind == TokenKind::String)
        {
            before = before.max(previous.end().min(start));
        }
        before > 0 && is_word_byte(bytes[before - 1])
    }

    /// Returns true for the PostgreSQL form `E'text'`.
    fn after_escape_prefix(&self, start: usize) -> bool {
        self.previous.is_some_and(|token| {
            token.end() == start
                && token.kind == TokenKind::Word
                && self.sql[token.start()..token.end()].eq_ignore_ascii_case("e")
        })
    }
}

impl Iterator for Lexer<'_> {
    type Item = Token;

    fn next(&mut self) -> Option<Token> {
        let bytes = self.sql.as_bytes();
        while self.pos < bytes.len() && bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
        if self.pos >= bytes.len() {
            return None;
        }
        let start = self.pos;
        let (kind, end, closed) = self.read_token(start);
        // A text of 4 GiB ends here. The rest stays one piece without tokens.
        let token = Token {
            kind,
            closed,
            start: u32::try_from(start).ok()?,
            end: u32::try_from(end).ok()?,
        };
        if self.language == Language::Kafka && kind != TokenKind::Comment {
            let starts_command = self.command_start
                || (!self.kafka_select
                    && self
                        .previous
                        .is_some_and(|previous| self.sql[previous.end()..start].contains('\n')));
            if starts_command {
                self.kafka_select =
                    kind == TokenKind::Word && self.sql[start..end].eq_ignore_ascii_case("SELECT");
                self.command_start = false;
            }
            if self.kafka_select && kind == TokenKind::Punctuation && &self.sql[start..end] == ";" {
                self.kafka_select = false;
                self.command_start = true;
            }
        }
        self.pos = end;
        self.previous = Some(token);
        Some(token)
    }
}

pub fn tokenize(sql: &str, dialect: Dialect) -> Vec<Token> {
    let mut tokens: Vec<Token> = Lexer::new(sql, dialect).collect();
    // The editor keeps this list until the next edit.
    tokens.shrink_to_fit();
    tokens
}

pub(super) fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

/// Reads a word, a number, or one character.
fn read_plain(bytes: &[u8], start: usize) -> (TokenKind, usize, bool) {
    let byte = bytes[start];
    if !is_word_byte(byte) {
        return (TokenKind::Punctuation, start + 1, true);
    }
    let mut end = start;
    while end < bytes.len() && is_word_byte(bytes[end]) {
        end += 1;
    }
    let kind = if byte.is_ascii_digit() {
        TokenKind::Number
    } else {
        TokenKind::Word
    };
    (kind, end, true)
}

fn skip_quoted(bytes: &[u8], open: usize, quote: u8, backslash: bool) -> (usize, bool) {
    let mut pos = open + 1;
    while pos < bytes.len() {
        let byte = bytes[pos];
        if backslash && byte == b'\\' {
            pos += 2;
        } else if byte == quote {
            if bytes.get(pos + 1) == Some(&quote) {
                pos += 2;
            } else {
                return (pos + 1, true);
            }
        } else {
            pos += 1;
        }
    }
    (bytes.len(), false)
}

/// Skips `/pattern/flags`. A `/` inside `[...]` does not end the pattern.
fn skip_regex(bytes: &[u8], open: usize) -> (usize, bool) {
    let mut pos = open + 1;
    let mut class = false;
    while pos < bytes.len() {
        match bytes[pos] {
            b'\\' => pos += 2,
            b'[' => {
                class = true;
                pos += 1;
            }
            b']' => {
                class = false;
                pos += 1;
            }
            b'/' if !class => {
                pos += 1;
                while pos < bytes.len() && bytes[pos].is_ascii_alphabetic() {
                    pos += 1;
                }
                return (pos, true);
            }
            _ => pos += 1,
        }
    }
    (bytes.len(), false)
}

fn skip_bracket(bytes: &[u8], open: usize) -> (usize, bool) {
    match bytes[open..].iter().position(|byte| *byte == b']') {
        Some(offset) => (open + offset + 1, true),
        None => (bytes.len(), false),
    }
}

fn skip_block_comment(bytes: &[u8], open: usize, nested: bool) -> (usize, bool) {
    let mut depth = 1;
    let mut pos = open + 2;
    while pos < bytes.len() {
        if nested && bytes[pos..].starts_with(b"/*") {
            depth += 1;
            pos += 2;
        } else if bytes[pos..].starts_with(b"*/") {
            depth -= 1;
            pos += 2;
            if depth == 0 {
                return (pos, true);
            }
        } else {
            pos += 1;
        }
    }
    (bytes.len(), false)
}

/// Returns true when only spaces stand before a byte on its line.
pub(super) fn starts_line(sql: &str, at: usize) -> bool {
    sql[..at]
        .bytes()
        .rev()
        .find(|byte| *byte == b'\n' || !byte.is_ascii_whitespace())
        .is_none_or(|byte| byte == b'\n')
}

fn skip_line(bytes: &[u8], open: usize) -> usize {
    bytes[open..]
        .iter()
        .position(|byte| *byte == b'\n')
        .map_or(bytes.len(), |offset| open + offset)
}

fn dollar_tag_end(bytes: &[u8], open: usize) -> Option<usize> {
    let mut pos = open + 1;
    while pos < bytes.len() && is_word_byte(bytes[pos]) {
        pos += 1;
    }
    let tag_starts_with_digit = bytes.get(open + 1).is_some_and(u8::is_ascii_digit);
    (bytes.get(pos) == Some(&b'$') && !tag_starts_with_digit).then_some(pos + 1)
}

fn skip_dollar_quote(bytes: &[u8], open: usize, tag_end: usize) -> (usize, bool) {
    let tag = &bytes[open..tag_end];
    let mut pos = tag_end;
    while pos + tag.len() <= bytes.len() {
        if &bytes[pos..pos + tag.len()] == tag {
            return (pos + tag.len(), true);
        }
        pos += 1;
    }
    (bytes.len(), false)
}
