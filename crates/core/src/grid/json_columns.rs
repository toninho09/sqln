//! The keys of a JSON column as new columns. The reader keeps the order of the keys and
//! each digit of a number, so it does not build a `serde_json::Value`.

use std::collections::{HashMap, HashSet};

use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde_json::value::RawValue;

use super::json::FORMAT_LIMIT;
use super::{ResultTable, Row, RowWriter, Value, row_cost};

/// The most new columns of one expansion.
pub const MAX_KEYS: usize = 64;

/// The columns and the rows of an expanded result.
#[derive(Debug)]
pub struct Expanded {
    pub columns: Vec<String>,
    pub rows: Vec<Row>,
    /// The memory of the rows, as the budget counts it.
    pub bytes: usize,
    /// The new columns.
    pub keys: usize,
    /// True when the values had more keys than `MAX_KEYS`.
    pub cut: bool,
}

/// The first level of a JSON object, in the order of the text.
struct Members<'a>(Vec<(String, &'a RawValue)>);

impl<'de> Deserialize<'de> for Members<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Fields;
        impl<'de> Visitor<'de> for Fields {
            type Value = Members<'de>;
            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a JSON object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut members: Vec<(String, &'de RawValue)> = Vec::new();
                let mut places: HashMap<String, usize> = HashMap::new();
                while let Some((key, value)) = map.next_entry::<String, &'de RawValue>()? {
                    // A repeated key keeps its first place and its last value, as most
                    // readers do.
                    match places.get(&key) {
                        Some(&place) => members[place].1 = value,
                        None => {
                            places.insert(key.clone(), members.len());
                            members.push((key, value));
                        }
                    }
                }
                Ok(Members(members))
            }
        }
        deserializer.deserialize_map(Fields)
    }
}

/// Returns the members of a JSON object, or `None` for other text and for a value above
/// the input limit.
fn members(text: &str) -> Option<Vec<(String, &RawValue)>> {
    let body = text.trim();
    if body.len() > FORMAT_LIMIT || !body.starts_with('{') {
        return None;
    }
    serde_json::from_str::<Members<'_>>(body)
        .ok()
        .map(|members| members.0)
}

/// The text of a value of a member: a string without its quotes, a number with each
/// digit, and an object or an array as JSON text.
fn member_value(raw: &RawValue) -> (Option<String>, bool) {
    let text = raw.get();
    match text.as_bytes().first() {
        Some(b'"') => (serde_json::from_str::<String>(text).ok(), false),
        Some(b'n') if text == "null" => (None, false),
        Some(b'-' | b'0'..=b'9') => (Some(text.to_owned()), true),
        _ => (Some(text.to_owned()), false),
    }
}

/// Adds a column for each first-level key of the JSON objects of a column, in the order
/// of the first row that has the key. A row without the key, with invalid JSON, or with
/// a value above the input limit has `NULL` there. An object column of an expanded tab
/// expands again, to the next level. It returns `None` when no loaded value is a JSON
/// object with a key that is not a column yet.
pub fn expand_json(table: &ResultTable, column: usize) -> Option<Expanded> {
    let name = table.columns.get(column)?;
    let mut keys: Vec<String> = Vec::new();
    // Each key that the loop saw once, kept or not.
    let mut seen: HashSet<&str> = HashSet::new();
    let existing: HashSet<&str> = table.columns.iter().map(String::as_str).collect();
    let mut cut = false;
    let mut parsed: Vec<Option<Vec<(String, &RawValue)>>> = Vec::with_capacity(table.rows.len());
    for row in &table.rows {
        let members = match row.get(column) {
            Some(Value::Text(text)) => members(text),
            _ => None,
        };
        parsed.push(members);
    }
    for members in parsed.iter().flatten() {
        for (key, _) in members {
            if !seen.insert(key.as_str()) {
                continue;
            }
            // A key that is already a column, after an earlier `J`, stays out.
            if existing.contains(format!("{name}.{key}").as_str()) {
                continue;
            }
            if keys.len() == MAX_KEYS {
                cut = true;
            } else {
                keys.push(key.clone());
            }
        }
    }
    if keys.is_empty() {
        return None;
    }
    let mut columns = table.columns.clone();
    columns.extend(keys.iter().map(|key| format!("{name}.{key}")));
    let mut rows = Vec::with_capacity(table.rows.len());
    let mut bytes = 0;
    let mut writer = RowWriter::default();
    let places: HashMap<&str, usize> = keys
        .iter()
        .enumerate()
        .map(|(place, key)| (key.as_str(), place))
        .collect();
    let mut found: Vec<Option<&RawValue>> = vec![None; keys.len()];
    for (row, members) in table.rows.iter().zip(&parsed) {
        for value in row.cells() {
            writer.push(value);
        }
        found.fill(None);
        for (key, raw) in members.iter().flatten() {
            if let Some(&place) = places.get(key.as_str()) {
                found[place] = Some(*raw);
            }
        }
        for raw in &found {
            match raw.map(member_value) {
                Some((Some(text), true)) => writer.push(Value::Number(&text)),
                Some((Some(text), false)) => writer.push(Value::Text(&text)),
                _ => writer.push(Value::Null),
            }
        }
        let row = writer.finish();
        bytes += row_cost(&row);
        rows.push(row);
    }
    Some(Expanded {
        columns,
        rows,
        bytes,
        keys: keys.len(),
        cut,
    })
}
