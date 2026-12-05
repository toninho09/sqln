//! Completion of the MongoDB shell subset: the collections and methods after `db.`, the
//! methods of a collection and of `find`, and the `$` operators.

use super::items::Items;
use super::{Completion, SuggestionKind};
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
        .trim_end_matches(|c: char| c.is_alphanumeric() || matches!(c, '_' | '.'))
        .len();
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

/// Adds the collections of a database, or of the current one.
fn add_collections(items: &mut Items, catalog: Option<&Catalog>, database: Option<&str>) {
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
        items.add(&relation.name, insert, SuggestionKind::Table);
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
    let mut items = Items::new(typed);
    if typed.starts_with('$') {
        items.words(OPERATORS);
    } else if before == "show" {
        items.words(SHOW_WORDS);
    } else if before == "db." {
        add_collections(&mut items, catalog, None);
        items.calls(DATABASE_METHODS);
    } else if let Some(database) = sibling_before(&before) {
        add_collections(&mut items, catalog, Some(&database));
        items.calls(DATABASE_METHODS);
    } else if before.ends_with(").") {
        if before.contains(".find(") {
            items.calls(CURSOR_METHODS);
        } else if before.ends_with("getCollection(") || collection_before(&before).is_some() {
            items.calls(COLLECTION_METHODS);
        } else {
            return None;
        }
    } else if collection_before(&before).is_some() {
        items.calls(COLLECTION_METHODS);
    } else {
        return None;
    }
    Some(items.finish(cursor - typed.len()..cursor, Vec::new()))
}
