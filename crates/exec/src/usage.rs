//! Where a table or a column is used: the database query of the views and the routines,
//! and the reader of its rows.

use crate::dialect::features;
use crate::grid::Row;
use crate::sql::Dialect;
use crate::sql::literal::text_literal;
use crate::structure::name_literal;

/// The names of a usage query, as literals of the dialect.
pub struct UsageNames {
    pub schema: String,
    pub relation: String,
    pub column: Option<String>,
    /// The pattern that finds the relation name as a whole word, or `None` when the name
    /// has a character that a pattern cannot hold.
    pub relation_pattern: Option<String>,
    pub column_pattern: Option<String>,
    /// The `LIKE` pattern of the relation name, for a database without patterns.
    pub relation_like: String,
}

/// What uses the table or the column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsageKind {
    View,
    Routine,
    Trigger,
}

/// A view, a routine, or a trigger that uses the table or the column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Usage {
    pub kind: UsageKind,
    pub schema: String,
    pub name: String,
    /// The database found the name in the text of the object, not in its dependencies.
    pub text_match: bool,
}

/// Returns the query of the objects that use a relation or one of its columns, or `None`
/// when the database has no such catalog. Its rows hold the kind, the schema, the name,
/// and `text` for a match by text.
pub fn usage_sql(
    dialect: Dialect,
    schema: &str,
    relation: &str,
    column: Option<&str>,
) -> Option<String> {
    let sql = features(dialect).catalog_sql()?;
    let names = UsageNames {
        schema: name_literal(schema, dialect),
        relation: name_literal(relation, dialect),
        column: column.map(|column| name_literal(column, dialect)),
        relation_pattern: word_pattern(relation).map(|pattern| text_literal(&pattern, dialect)),
        column_pattern: column
            .and_then(word_pattern)
            .map(|pattern| text_literal(&pattern, dialect)),
        relation_like: text_literal(&format!("%{}%", like_text(relation)), dialect),
    };
    sql.usage_sql(&names)
}

/// Reads the rows of a usage query. It skips the relation itself and a row of an
/// unknown kind.
pub fn read_usages(rows: &[Row], schema: &str, relation: &str) -> Vec<Usage> {
    rows.iter()
        .filter_map(|row| {
            let kind = match row.text(0)?.as_str() {
                "view" => UsageKind::View,
                "routine" => UsageKind::Routine,
                "trigger" => UsageKind::Trigger,
                _ => return None,
            };
            let usage = Usage {
                kind,
                schema: row.text(1).unwrap_or_default(),
                name: row.text(2)?,
                text_match: row.text(3).as_deref() == Some("text"),
            };
            let itself = usage.kind == UsageKind::View
                && usage.name.eq_ignore_ascii_case(relation)
                && usage.schema.eq_ignore_ascii_case(schema);
            (!itself).then_some(usage)
        })
        .collect()
}

/// The characters around a whole word: not a letter, a digit, `_`, or `$`. The POSIX
/// class works in PostgreSQL, MySQL, and MariaDB, without a backslash.
const EDGE: &str = "[^[:alnum:]_$]";

/// Returns the pattern that finds a name as a whole word, or `None` when the name holds
/// a character that a bracket cannot hold.
pub fn word_pattern(name: &str) -> Option<String> {
    let mut body = String::new();
    for c in name.chars() {
        if c.is_alphanumeric() || c == '_' {
            body.push(c);
        } else if matches!(c, '\\' | '^' | ']' | '[') || c.is_control() {
            return None;
        } else {
            body.push('[');
            body.push(c);
            body.push(']');
        }
    }
    (!body.is_empty()).then(|| format!("(^|{EDGE}){body}({EDGE}|$)"))
}

/// Writes a name for a `LIKE` pattern without `%`. A `_` stays: it matches any
/// character, so the match is wider and the row says `text match`.
fn like_text(name: &str) -> String {
    name.replace('%', "")
}

/// Returns the number of the first line of a saved text that names the relation, or the
/// column when there is one, from 1. A text that does not name the relation gives `None`,
/// so a common column name such as `id` matches only next to its table. The match is a
/// whole word and ignores the case.
pub fn naming_line(text: &str, relation: &str, column: Option<&str>) -> Option<usize> {
    let relation = relation.to_lowercase();
    let lines: Vec<String> = text.lines().map(str::to_lowercase).collect();
    let first = lines.iter().position(|line| has_word(line, &relation))?;
    let found = match column {
        None => first,
        Some(column) => {
            let column = column.to_lowercase();
            lines.iter().position(|line| has_word(line, &column))?
        }
    };
    Some(found + 1)
}

/// Returns true when `word` stands in `line` between two characters that are not part of
/// a name.
fn has_word(line: &str, word: &str) -> bool {
    if word.is_empty() {
        return false;
    }
    let edge = |c: Option<char>| !c.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$');
    line.match_indices(word).any(|(start, _)| {
        edge(line[..start].chars().next_back()) && edge(line[start + word.len()..].chars().next())
    })
}
