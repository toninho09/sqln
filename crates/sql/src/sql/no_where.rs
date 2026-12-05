//! The check of an `UPDATE` or a `DELETE` without `WHERE`, which asks before the run.
//! It helps the user. It is not a security boundary.

use std::borrow::Cow;

use super::classify::{VERBS, is_any, main_verb, top_level_words};
use super::dialect::Language;
use super::lexer::{TokenKind, tokenize};
use super::{Dialect, split};

/// The two spellings of `ANALYZE`, which PostgreSQL both accepts.
const ANALYZE: &[&str] = &["ANALYZE", "ANALYSE"];
/// The words of a PL/pgSQL block that can come before a statement.
const BLOCK_WORDS: &[&str] = &["BEGIN", "THEN", "ELSE", "LOOP"];

/// Returns true for an `UPDATE` or a `DELETE` without `WHERE`:
/// - in the main level, also after `EXPLAIN ANALYZE`, the `ANALYZE` of MariaDB, or
///   `PREPARE … AS`;
/// - in parentheses, such as a `WITH` part of PostgreSQL;
/// - in an executable comment of MySQL, which the server runs;
/// - in the body of a `DO` block;
/// - in the text of `PREPARE … FROM '…'` of MySQL.
///
/// A `WHERE` in a subquery does not limit the rows of the statement. In MongoDB, it is
/// `updateMany` or `deleteMany` with an empty filter.
pub fn lacks_where(sql: &str, dialect: Dialect) -> bool {
    if dialect.language() == Language::Mongodb {
        return super::mongodb::lacks_filter(sql);
    }
    if dialect.is_command_line() && !super::elasticsearch::is_sql(sql, dialect) {
        return false;
    }
    let sql = open_executable_comments(sql, dialect);
    let sql = sql.as_ref();
    main_lacks_where(sql, dialect)
        || inner_lacks_where(sql, dialect)
        || do_bodies(sql, dialect)
            .into_iter()
            .any(|body| block_lacks_where(body, dialect))
        || prepared_text(sql, dialect)
            .is_some_and(|text| main_lacks_where(text, dialect) || inner_lacks_where(text, dialect))
}

/// Checks the statement of the main level.
fn main_lacks_where(sql: &str, dialect: Dialect) -> bool {
    let mut words = top_level_words(sql, dialect);
    let first = words.first().copied().unwrap_or_default();
    let explain = first.eq_ignore_ascii_case("EXPLAIN");
    let runs = is_any(first, ANALYZE)
        || first.eq_ignore_ascii_case("PREPARE")
        || (explain && explain_runs(sql, dialect));
    if explain && !runs {
        return false;
    }
    if runs {
        let verb = words.iter().position(|word| is_any(word, VERBS));
        words.drain(..verb.unwrap_or(words.len()));
    }
    is_write(main_verb(&words)) && !has_where(&words)
}

fn is_write(verb: Option<&str>) -> bool {
    verb.is_some_and(|verb| is_any(verb, &["UPDATE", "DELETE"]))
}

fn has_where(words: &[&str]) -> bool {
    words.iter().any(|word| word.eq_ignore_ascii_case("WHERE"))
}

/// Returns true for `EXPLAIN` with `ANALYZE` before the statement, also in the options of
/// PostgreSQL, such as `EXPLAIN (ANALYZE, BUFFERS)`. The database then runs the statement.
fn explain_runs(sql: &str, dialect: Dialect) -> bool {
    tokenize(sql, dialect)
        .iter()
        .filter(|token| token.kind == TokenKind::Word)
        .map(|token| &sql[token.start()..token.end()])
        .take_while(|word| !is_any(word, VERBS))
        .any(|word| is_any(word, ANALYZE))
}

/// One level of parentheses: its first word, its verb, and true after a `WHERE` of this
/// level. After `WITH`, the verb is the first verb of the level, as in `main_verb`.
struct Level<'a> {
    first: Option<&'a str>,
    verb: Option<&'a str>,
    filtered: bool,
}

/// Returns true for parentheses that start with `UPDATE` or `DELETE` and hold no `WHERE`
/// in their own level, such as `WITH d AS (DELETE FROM t RETURNING *) SELECT …`.
fn inner_lacks_where(sql: &str, dialect: Dialect) -> bool {
    let mut levels: Vec<Level<'_>> = Vec::new();
    let lacks = |level: &Level<'_>| is_write(level.verb) && !level.filtered;
    for token in tokenize(sql, dialect) {
        let text = &sql[token.start()..token.end()];
        match token.kind {
            TokenKind::Punctuation if text == "(" => levels.push(Level {
                first: None,
                verb: None,
                filtered: false,
            }),
            TokenKind::Punctuation if text == ")" => {
                if levels.pop().is_some_and(|level| lacks(&level)) {
                    return true;
                }
            }
            TokenKind::Word => {
                if let Some(level) = levels.last_mut() {
                    let first = *level.first.get_or_insert(text);
                    if level.verb.is_none() {
                        if !first.eq_ignore_ascii_case("WITH") {
                            level.verb = Some(first);
                        } else if is_any(text, VERBS) {
                            level.verb = Some(text);
                        }
                    }
                    level.filtered |= text.eq_ignore_ascii_case("WHERE");
                }
            }
            TokenKind::Comment => {}
            _ => {
                if let Some(level) = levels.last_mut()
                    && level.first.is_none()
                {
                    level.first = Some("");
                    level.verb = Some("");
                }
            }
        }
    }
    levels.iter().any(lacks)
}

/// Writes the text of each executable comment of MySQL in its place, without the
/// version number, so the checks read what the server runs.
fn open_executable_comments(sql: &str, dialect: Dialect) -> Cow<'_, str> {
    if !dialect.syntax().executable_comment || !(sql.contains("/*!") || sql.contains("/*M!")) {
        return Cow::Borrowed(sql);
    }
    let mut open = String::with_capacity(sql.len());
    let mut at = 0;
    for token in tokenize(sql, dialect) {
        let text = &sql[token.start()..token.end()];
        let Some(rest) = text
            .strip_prefix("/*!")
            .or_else(|| text.strip_prefix("/*M!"))
            .filter(|_| token.kind == TokenKind::Comment)
        else {
            continue;
        };
        let body = rest.strip_suffix("*/").unwrap_or(rest);
        let body = body.trim_start_matches(|c: char| c.is_ascii_digit());
        open.push_str(&sql[at..token.start()]);
        open.push(' ');
        open.push_str(body);
        open.push(' ');
        at = token.end();
    }
    open.push_str(&sql[at..]);
    Cow::Owned(open)
}

/// Returns the text inside each string of a `DO` block, such as `$$ … $$` or `'…'`. The
/// language can also be a string, so each string counts as a body.
fn do_bodies(sql: &str, dialect: Dialect) -> Vec<&str> {
    let tokens = tokenize(sql, dialect);
    let mut code = tokens
        .iter()
        .filter(|token| token.kind != TokenKind::Comment);
    let starts_do = code
        .next()
        .is_some_and(|first| sql[first.start()..first.end()].eq_ignore_ascii_case("DO"));
    if !starts_do {
        return Vec::new();
    }
    code.filter(|token| token.kind == TokenKind::String)
        .filter_map(|token| string_body(&sql[token.start()..token.end()]))
        .collect()
}

/// Returns the text of `PREPARE name FROM '…'`, the form of MySQL.
fn prepared_text(sql: &str, dialect: Dialect) -> Option<&str> {
    let tokens = tokenize(sql, dialect);
    let code: Vec<_> = tokens
        .iter()
        .filter(|token| token.kind != TokenKind::Comment)
        .take(4)
        .collect();
    let word = |index: usize| {
        code.get(index)
            .map_or("", |token| &sql[token.start()..token.end()])
    };
    if !word(0).eq_ignore_ascii_case("PREPARE") || !word(2).eq_ignore_ascii_case("FROM") {
        return None;
    }
    let text = code
        .get(3)
        .filter(|token| token.kind == TokenKind::String)?;
    string_body(&sql[text.start()..text.end()])
}

/// Returns the text inside a string: `$tag$ … $tag$`, or quotes.
fn string_body(text: &str) -> Option<&str> {
    if let Some(rest) = text.strip_prefix('$') {
        // The tag ends at the second `$`.
        let tag_end = rest.find('$')? + 2;
        let inner = &text[tag_end..];
        return Some(inner.strip_suffix(&text[..tag_end]).unwrap_or(inner));
    }
    let quote = text.get(..1)?;
    let inner = &text[1..];
    Some(inner.strip_suffix(quote).unwrap_or(inner))
}

/// Checks each statement of a block. A statement can come after a word of the block,
/// such as `BEGIN DELETE FROM t;` or `IF x THEN UPDATE t SET a = 1;`.
fn block_lacks_where(body: &str, dialect: Dialect) -> bool {
    split(body, dialect).iter().any(|statement| {
        let text = statement.text(body);
        let words = top_level_words(text, dialect);
        let start = words.iter().enumerate().position(|(index, word)| {
            is_write(Some(word)) && (index == 0 || is_any(words[index - 1], BLOCK_WORDS))
        });
        start.is_some_and(|start| !has_where(&words[start..])) || inner_lacks_where(text, dialect)
    })
}
