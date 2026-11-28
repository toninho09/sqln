//! Completion of the MongoDB shell subset: the collections and methods after `db.`, the
//! methods of a collection and of `find`, and the `$` operators.

use super::{Completion, MAX_ITEMS, Suggestion, SuggestionKind};
use crate::catalog::Catalog;
use crate::sql::Statement;
use crate::sql::mongodb::{COLLECTION_METHODS, CURSOR_METHODS, DATABASE_METHODS, json_string};

/// The `$` words: query and update operators, pipeline stages, and expression operators.
pub(crate) const OPERATORS: &[&str] = &[
    "$addFields",
    "$addToSet",
    "$all",
    "$and",
    "$avg",
    "$bucket",
    "$concat",
    "$count",
    "$currentDate",
    "$dateToString",
    "$elemMatch",
    "$eq",
    "$exists",
    "$expr",
    "$facet",
    "$first",
    "$group",
    "$gt",
    "$gte",
    "$in",
    "$inc",
    "$last",
    "$limit",
    "$lookup",
    "$lt",
    "$lte",
    "$match",
    "$max",
    "$merge",
    "$min",
    "$mod",
    "$ne",
    "$nin",
    "$nor",
    "$not",
    "$or",
    "$out",
    "$project",
    "$pull",
    "$push",
    "$regex",
    "$rename",
    "$replaceRoot",
    "$sample",
    "$set",
    "$setOnInsert",
    "$size",
    "$skip",
    "$sort",
    "$sum",
    "$text",
    "$type",
    "$unset",
    "$unwind",
];

/// The words after `show`.
const SHOW_WORDS: &[&str] = &["collections", "databases", "dbs", "tables"];

fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' || byte >= 0x80
}

fn is_plain_name(name: &str) -> bool {
    name.bytes()
        .next()
        .is_some_and(|byte| !byte.is_ascii_digit())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// Returns the text before the cursor without spaces, line ends, and the word at the
/// cursor, so that `db .users\n  .` reads as `db.users.`.
fn compact(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Returns the name of the collection of `db.<name>.` or `db.getCollection("<name>").`
/// at the end of a compact text.
fn collection_before(compact: &str) -> Option<String> {
    let body = compact.strip_suffix('.')?;
    if let Some(open) = body.rfind("getCollection(") {
        let inside = body[open + "getCollection(".len()..].strip_suffix(')')?;
        return Some(inside.trim_matches(['"', '\'']).to_owned());
    }
    let start = body
        .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))
        .map_or(0, |at| at + 1);
    let path = body[start..].strip_prefix("db.")?;
    (!path.is_empty() && !path.ends_with('.')).then(|| path.to_owned())
}

/// The database of `db.getSiblingDB("<name>").` at the end of a compact text.
fn sibling_before(compact: &str) -> Option<String> {
    let body = compact.strip_suffix(").")?;
    let open = body.rfind("getSiblingDB(")?;
    let inside = &body[open + "getSiblingDB(".len()..];
    // A later call, such as `.getCollection("x")`, is not the database.
    (!inside.contains(')')).then(|| inside.trim_matches(['"', '\'']).to_owned())
}

struct Items {
    typed: String,
    items: Vec<Suggestion>,
}

impl Items {
    fn add(&mut self, label: &str, insert: String, kind: SuggestionKind, cursor_back: usize) {
        if !label.to_lowercase().starts_with(&self.typed) {
            return;
        }
        let cursor_offset = (cursor_back > 0).then(|| insert.len() - cursor_back);
        self.items.push(Suggestion {
            label: label.to_owned(),
            insert,
            kind,
            detail: None,
            cursor_offset,
        });
    }

    fn methods(&mut self, names: &[&str]) {
        for name in names {
            self.add(name, format!("{name}()"), SuggestionKind::Function, 1);
        }
    }

    fn collections(&mut self, catalog: Option<&Catalog>, database: Option<&str>) {
        let Some(catalog) = catalog else {
            return;
        };
        let Some(schema) = database
            .or(catalog.current_schema.as_deref())
            .and_then(|name| catalog.schema(name))
        else {
            return;
        };
        for relation in &schema.relations {
            let insert = if is_plain_name(&relation.name) {
                relation.name.clone()
            } else {
                format!("getCollection({})", json_string(&relation.name))
            };
            self.add(&relation.name, insert, SuggestionKind::Table, 0);
        }
    }
}

/// Completes the statement at the cursor. It returns `None` at the start of a
/// statement, where the start words of the dialect apply.
pub(crate) fn suggest(
    sql: &str,
    statement: &Statement,
    cursor: usize,
    catalog: Option<&Catalog>,
) -> Option<Completion> {
    let head = &sql[statement.start..cursor];
    let typed_start = head
        .bytes()
        .rposition(|byte| !is_name_byte(byte))
        .map_or(0, |at| at + 1);
    let typed = &head[typed_start..];
    let before = compact(&head[..typed_start]);
    if before.is_empty() {
        return None;
    }
    let mut items = Items {
        typed: typed.to_lowercase(),
        items: Vec::new(),
    };
    if typed.starts_with('$') {
        for word in OPERATORS {
            items.add(word, (*word).to_owned(), SuggestionKind::Keyword, 0);
        }
    } else if before == "show" {
        for word in SHOW_WORDS {
            items.add(word, (*word).to_owned(), SuggestionKind::Keyword, 0);
        }
    } else if before == "db." {
        items.collections(catalog, None);
        items.methods(DATABASE_METHODS);
    } else if let Some(database) = sibling_before(&before) {
        items.collections(catalog, Some(&database));
        items.methods(DATABASE_METHODS);
    } else if before.ends_with(").") {
        if before.contains(".find(") {
            items.methods(CURSOR_METHODS);
        } else if before.ends_with("getCollection(") || collection_before(&before).is_some() {
            items.methods(COLLECTION_METHODS);
        } else {
            return None;
        }
    } else if collection_before(&before).is_some() {
        items.methods(COLLECTION_METHODS);
    } else {
        return None;
    }
    items.items.truncate(MAX_ITEMS);
    Some(Completion {
        items: items.items,
        replace: cursor - typed.len()..cursor,
        missing_columns: Vec::new(),
    })
}
