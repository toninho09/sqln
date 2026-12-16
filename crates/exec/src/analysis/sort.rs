//! The order of loaded rows by the values of one column, for a click on a header.

use std::cmp::Ordering;

use super::profile::decimal_cmp;
use crate::compare::data::decimal;
use crate::grid::{ResultTable, Value};

/// The value of a cell as the order compares it.
enum Key<'a> {
    /// A number in the form of `decimal`.
    Number(String),
    Text(&'a str),
    Binary(&'a [u8]),
    Null,
}

fn key(value: Option<Value<'_>>) -> Key<'_> {
    match value {
        Some(Value::Number(text)) => decimal(text).map_or(Key::Text(text), Key::Number),
        Some(Value::Text(text)) => Key::Text(text),
        Some(Value::Binary(bytes)) => Key::Binary(bytes.bytes()),
        Some(Value::Null) | None => Key::Null,
    }
}

/// Numbers come first, then text, then bytes, and `NULL` comes last.
fn compare(a: &Key<'_>, b: &Key<'_>) -> Ordering {
    match (a, b) {
        (Key::Number(a), Key::Number(b)) => decimal_cmp(a, b),
        (Key::Text(a), Key::Text(b)) => a.cmp(b),
        (Key::Binary(a), Key::Binary(b)) => a.cmp(b),
        _ => rank(a).cmp(&rank(b)),
    }
}

fn rank(key: &Key<'_>) -> u8 {
    match key {
        Key::Number(_) => 0,
        Key::Text(_) => 1,
        Key::Binary(_) => 2,
        Key::Null => 3,
    }
}

/// Returns the rows of `table` in the order of `column`, as indexes of the current rows.
/// The descending order is the exact reverse, so `NULL` comes first. Equal values keep
/// the order of `tie`, the place of each row in the read.
pub fn sorted_rows(
    table: &ResultTable,
    column: usize,
    descending: bool,
    tie: &[usize],
) -> Vec<usize> {
    let keys: Vec<Key<'_>> = table.rows.iter().map(|row| key(row.get(column))).collect();
    let mut order: Vec<usize> = (0..keys.len()).collect();
    order.sort_by(|&a, &b| {
        let by_value = compare(&keys[a], &keys[b]);
        let by_value = if descending {
            by_value.reverse()
        } else {
            by_value
        };
        by_value.then_with(|| tie.get(a).cmp(&tie.get(b)))
    });
    order
}
