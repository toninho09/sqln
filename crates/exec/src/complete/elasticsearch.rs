//! Completion of an Elasticsearch console: the indices and the endpoints in the path of
//! a request, the keys of the Query DSL and the fields of the index in a body, and SQL in
//! the SQL statements.

use super::{Completion, MAX_ITEMS, Suggestion, SuggestionKind, suggest_sql};
use crate::catalog::{Catalog, Columns, RelationRef};
use crate::sql::elasticsearch::{CATALOG_SCHEMA, DSL_WORDS, ENDPOINTS, Method, request_line};
use crate::sql::{Dialect, Statement};

/// The words after `_cat/`. Each one asks for JSON, so the grid shows a table.
const CAT_WORDS: &[&str] = &[
    "aliases?format=json",
    "allocation?format=json",
    "count?format=json",
    "health?format=json",
    "indices?format=json",
    "nodes?format=json",
    "shards?format=json",
    "thread_pool?format=json",
];

struct Items {
    typed: String,
    items: Vec<Suggestion>,
}

impl Items {
    fn new(typed: &str) -> Self {
        Self {
            typed: typed.to_lowercase(),
            items: Vec::new(),
        }
    }

    fn add(&mut self, label: &str, insert: String, kind: SuggestionKind) {
        if label.to_lowercase().starts_with(&self.typed)
            && !self.items.iter().any(|item| item.label == label)
        {
            self.items.push(Suggestion {
                label: label.to_owned(),
                insert,
                kind,
                detail: None,
                cursor_offset: None,
            });
        }
    }

    fn finish(mut self, replace: std::ops::Range<usize>, missing: Vec<RelationRef>) -> Completion {
        self.items.truncate(MAX_ITEMS);
        Completion {
            items: self.items,
            replace,
            missing_columns: missing,
        }
    }
}

fn relations(catalog: Option<&Catalog>) -> impl Iterator<Item = &crate::catalog::Relation> {
    catalog
        .and_then(|catalog| catalog.schema(CATALOG_SCHEMA))
        .into_iter()
        .flat_map(|schema| schema.relations.iter())
}

/// Completes the path of a request line. `path` is the text of the path before the
/// cursor.
fn path(path: &str, cursor: usize, catalog: Option<&Catalog>) -> Completion {
    let (folder, part) = path.rsplit_once('/').unwrap_or(("", path));
    let mut items = Items::new(part);
    let folder = folder.trim_start_matches('/');
    if folder.ends_with("_cat") {
        for word in CAT_WORDS {
            items.add(word, (*word).to_owned(), SuggestionKind::Keyword);
        }
    } else {
        if folder.is_empty() && !part.starts_with('_') {
            for relation in relations(catalog) {
                items.add(&relation.name, relation.name.clone(), SuggestionKind::Table);
            }
        }
        for endpoint in ENDPOINTS {
            items.add(endpoint, (*endpoint).to_owned(), SuggestionKind::Keyword);
        }
    }
    items.finish(cursor - part.len()..cursor, Vec::new())
}

/// Completes a word of a JSON body: a key of the Query DSL, or a field of the index of
/// the path. A word after `"` gets no quotes of its own.
fn body(sql: &str, index: Option<&str>, cursor: usize, catalog: Option<&Catalog>) -> Completion {
    let before = &sql[..cursor];
    let start = before
        .rfind(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.' | '-' | '@')))
        .map_or(0, |at| at + c_len(before, at));
    let typed = &before[start..];
    let quoted = before[..start].ends_with('"');
    let insert = |word: &str| {
        if quoted {
            word.to_owned()
        } else {
            format!("\"{word}\"")
        }
    };
    let mut items = Items::new(typed);
    let mut missing = Vec::new();
    if let Some(index) = index {
        match relations(catalog)
            .find(|relation| relation.name == index)
            .map(|relation| &relation.columns)
        {
            Some(Columns::Loaded(columns)) => {
                for column in columns {
                    items.add(column, insert(column), SuggestionKind::Column);
                }
            }
            Some(Columns::NotLoaded) => missing.push(RelationRef {
                schema: CATALOG_SCHEMA.to_owned(),
                relation: index.to_owned(),
            }),
            None => {}
        }
    }
    for word in DSL_WORDS {
        items.add(word, insert(word), SuggestionKind::Keyword);
    }
    items.finish(start..cursor, missing)
}

/// Returns the length of the character at a byte.
fn c_len(text: &str, at: usize) -> usize {
    text[at..].chars().next().map_or(1, char::len_utf8)
}

/// Completes the statement at the cursor. It returns `None` for the first word of a
/// statement, where the start words of the dialect apply.
pub(crate) fn suggest(
    sql: &str,
    statement: &Statement,
    cursor: usize,
    catalog: Option<&Catalog>,
) -> Option<Completion> {
    let text = &sql[statement.start..];
    let line_end = statement.start + text.find('\n').unwrap_or(text.len());
    let first_line = &sql[statement.start..line_end];
    if cursor <= line_end {
        let head = &sql[statement.start..cursor];
        let mut words = head.split_ascii_whitespace();
        let first = words.next()?;
        let typed_path = words.next();
        let ends_with_space = head.ends_with(|c: char| c.is_ascii_whitespace());
        if words.next().is_none() && Method::parse(first).is_some() {
            return match (typed_path, ends_with_space) {
                // The cursor is still in the method word.
                (None, false) => None,
                (None, true) => Some(path("", cursor, catalog)),
                (Some(typed), false) => Some(path(typed, cursor, catalog)),
                (Some(_), true) => Some(Completion {
                    replace: cursor..cursor,
                    ..Completion::default()
                }),
            };
        }
        if typed_path.is_none() && !ends_with_space {
            return None;
        }
    } else if let Some((_, path)) = request_line(first_line) {
        let index = crate::sql::elasticsearch::segments(path)
            .first()
            .copied()
            .filter(|part| !part.starts_with('_'));
        return Some(body(sql, index, cursor, catalog));
    }
    Some(suggest_sql(
        sql,
        std::slice::from_ref(statement),
        cursor,
        Dialect::Elasticsearch,
        catalog,
    ))
}
