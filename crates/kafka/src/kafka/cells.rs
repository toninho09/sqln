//! Message cells: headers, decoded values, and the rows of the grid.

use std::collections::HashMap;

use serde_json::Value as Json;

use self::decode::Decoded;
use super::*;
use crate::MAX_NOTICES;
use crate::grid::{Row, RowWriter, Value};
use crate::sink::{Flow, ResultSink};

/// Reads the headers as a JSON object. A repeated name holds a list. A value that is not
/// UTF-8 becomes `0x` and its hex digits.
pub(super) fn headers_json(headers: &[(String, Option<Vec<u8>>)]) -> Option<Json> {
    if headers.is_empty() {
        return None;
    }
    // One pass counts the names, so a repeated one costs no second walk per header.
    let mut counts: HashMap<&str, usize> = HashMap::with_capacity(headers.len());
    for (name, _) in headers {
        *counts.entry(name.as_str()).or_default() += 1;
    }
    let mut map = serde_json::Map::new();
    for (name, value) in headers {
        let value = match value {
            None => Json::Null,
            Some(bytes) => match std::str::from_utf8(bytes) {
                Ok(text) => Json::String(text.to_owned()),
                Err(_) => {
                    let mut hex = String::with_capacity(2 + 2 * bytes.len());
                    for byte in bytes {
                        use std::fmt::Write as _;
                        let _ = write!(hex, "{byte:02x}");
                    }
                    Json::String(format!("0x{hex}"))
                }
            },
        };
        if counts[name.as_str()] == 1 {
            map.insert(name.clone(), value);
        } else if let Json::Array(items) = map
            .entry(name.clone())
            .or_insert_with(|| Json::Array(Vec::new()))
        {
            items.push(value);
        }
    }
    Some(Json::Object(map))
}

/// Pushes a decoded key or value. Without a reader of its text, the text of a payload of
/// the registry stays unwritten and the cell is null: a projection drops that column.
pub(super) fn push_decoded(row: &mut RowWriter, decoded: &Decoded, text: bool) {
    match decoded {
        Decoded::Null => row.push(Value::Null),
        Decoded::Text(text) => row.push(Value::Text(text)),
        Decoded::Bytes(bytes) => row.push(Value::binary(bytes)),
        Decoded::Json { .. } => match text.then(|| decoded.text()).flatten() {
            Some(text) => row.push(Value::Text(text)),
            None => row.push(Value::Null),
        },
    }
}

/// The notices of a read, without repeats and with a limit.
#[derive(Default)]
pub(super) struct Notices {
    pub(super) texts: Vec<String>,
    pub(super) more: usize,
}

impl Notices {
    pub(super) fn add(&mut self, text: String) {
        if self.texts.contains(&text) {
            return;
        }
        if self.texts.len() < MAX_NOTICES {
            self.texts.push(text);
        } else {
            self.more += 1;
        }
    }

    pub(super) async fn send(self, sink: &mut ResultSink) {
        if !self.texts.is_empty() || self.more > 0 {
            sink.notices(self.texts, self.more).await;
        }
    }
}

pub(super) async fn set_columns(columns: &[&str], sink: &mut ResultSink) {
    sink.set_columns(columns.iter().map(|name| (*name).to_owned()).collect())
        .await;
}

pub(super) fn list_text(numbers: &[i32]) -> String {
    numbers
        .iter()
        .map(i32::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

pub(super) fn number_row(cells: &[Option<String>]) -> Row {
    let mut row = RowWriter::default();
    for cell in cells {
        match cell {
            Some(text) if text.parse::<f64>().is_ok() => row.push(Value::Number(text)),
            Some(text) => row.push(Value::Text(text)),
            None => row.push(Value::Null),
        }
    }
    row.finish()
}

/// Sends rows to the sink. It returns false when the sink accepts no more rows.
pub(super) async fn push_rows(rows: Vec<Row>, sink: &mut ResultSink) -> bool {
    for row in rows {
        if sink.push(row).await != Flow::Continue {
            return false;
        }
    }
    true
}
