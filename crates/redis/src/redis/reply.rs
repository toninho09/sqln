//! Replies of the server: errors, cells, and the rows of the grid.

use redis::{ErrorKind, RedisError, ServerErrorKind, Value as Reply};

use super::*;
use crate::grid::{Row, RowWriter, Value};
use crate::sink::{Flow, ResultSink};
use crate::text;
use crate::{ErrorKind as Kind, ExecError, Fix, describe};

pub(super) fn exec_error(error: &RedisError) -> ExecError {
    let kind = error_kind(error);
    // A replica answers `READONLY` to a write.
    let fix = (error.kind() == ErrorKind::Server(ServerErrorKind::ReadOnly))
        .then_some(Fix::ServerReadOnly);
    match (error.code(), error.detail()) {
        (Some(code), Some(detail)) => ExecError::with_kind(kind, format!("{code} {detail}")),
        _ => ExecError::with_kind(kind, describe(error)),
    }
    .fix(fix)
}

/// The kind of a Redis error, from the kind of the library and the code of the server.
pub(super) fn error_kind(error: &RedisError) -> Kind {
    if error.is_timeout() {
        return Kind::Timeout;
    }
    if error.is_connection_dropped() || error.is_connection_refusal() || error.is_io_error() {
        return Kind::Connection;
    }
    match error.kind() {
        ErrorKind::AuthenticationFailed => Kind::Auth,
        ErrorKind::Server(ServerErrorKind::NoPerm) => Kind::Permission,
        ErrorKind::Server(ServerErrorKind::ReadOnly) => Kind::Permission,
        ErrorKind::Server(ServerErrorKind::BusyLoading) => Kind::Resource,
        _ => match error.code() {
            Some("NOAUTH" | "WRONGPASS") => Kind::Auth,
            Some("OOM") => Kind::Resource,
            _ => Kind::Other,
        },
    }
}

/// Writes a reply as text, for a value inside another value.
pub(super) fn reply_text(reply: &Reply) -> String {
    let list = |items: &[Reply]| {
        let items: Vec<String> = items.iter().map(reply_text).collect();
        items.join(", ")
    };
    match reply {
        Reply::Nil => "nil".to_owned(),
        Reply::Okay => "OK".to_owned(),
        Reply::Int(number) => number.to_string(),
        Reply::Double(number) => number.to_string(),
        Reply::Boolean(value) => value.to_string(),
        Reply::SimpleString(text) => text.clone(),
        Reply::VerbatimString { text, .. } => text.clone(),
        // Bytes that are not UTF-8 use the hexadecimal form of a binary cell.
        Reply::BulkString(bytes) => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            Err(_) => crate::grid::hex(bytes),
        },
        Reply::Array(items) | Reply::Set(items) => format!("[{}]", list(items)),
        Reply::Map(pairs) => {
            let pairs: Vec<String> = pairs
                .iter()
                .map(|(key, value)| format!("{}: {}", reply_text(key), reply_text(value)))
                .collect();
            format!("{{{}}}", pairs.join(", "))
        }
        Reply::Attribute { data, .. } => reply_text(data),
        other => format!("{other:?}"),
    }
}

/// Writes the value of one cell of the grid.
fn write_cell(row: &mut RowWriter, reply: &Reply) {
    match reply {
        Reply::Nil => row.push(Value::Null),
        Reply::Int(number) => row.push(Value::Number(&number.to_string())),
        Reply::Double(number) => row.push(Value::Number(&number.to_string())),
        Reply::BulkString(bytes) => row.push(match std::str::from_utf8(bytes) {
            Ok(text) => Value::Text(text),
            Err(_) => Value::binary(bytes),
        }),
        Reply::Attribute { data, .. } => write_cell(row, data),
        other => row.push(Value::Text(&reply_text(other))),
    }
}

pub(super) fn row(cells: &[&Reply]) -> Row {
    let mut row = RowWriter::default();
    cells.iter().for_each(|reply| write_cell(&mut row, reply));
    row.finish()
}

/// Writes a reply as a grid, with its columns and rows. `None` is a reply without data:
/// `OK` reports only the end of a command.
pub fn reply_grid(reply: &Reply) -> Option<(Vec<&'static str>, Vec<Row>)> {
    match reply {
        Reply::Okay => None,
        Reply::Attribute { data, .. } => reply_grid(data),
        Reply::Array(items) | Reply::Set(items) => Some((
            vec![text::REDIS_COLUMN_VALUE],
            items.iter().map(|item| row(&[item])).collect(),
        )),
        Reply::Map(pairs) => Some((
            vec![text::REDIS_COLUMN_FIELD, text::REDIS_COLUMN_VALUE],
            pairs
                .iter()
                .map(|(key, value)| row(&[key, value]))
                .collect(),
        )),
        other => Some((vec![text::REDIS_COLUMN_VALUE], vec![row(&[other])])),
    }
}

/// Returns each stream of an `XREAD` answer with its entries. RESP3 gives a map; RESP2
/// gives a list of pairs. A time limit without entries gives nil.
pub(super) fn stream_entries(reply: &Reply) -> Vec<(&Reply, &Reply)> {
    match reply {
        Reply::Map(pairs) => pairs
            .iter()
            .map(|(name, entries)| (name, entries))
            .collect(),
        Reply::Attribute { data, .. } => stream_entries(data),
        other => items(other)
            .iter()
            .filter_map(|pair| match items(pair) {
                [name, entries] => Some((name, entries)),
                _ => None,
            })
            .collect(),
    }
}

/// Returns the items of a list or of a set. Any other reply has no items.
pub(super) fn items(reply: &Reply) -> &[Reply] {
    match reply {
        Reply::Array(items) | Reply::Set(items) => items,
        _ => &[],
    }
}

/// Builds the rows of a hash or a set from the flat items of `SCAN`. A broken reply
/// can end with a group without its last values, so each row grows with nulls.
pub(super) fn scan_rows(found: &[Reply], columns: usize) -> Vec<Row> {
    found
        .chunks(columns)
        .map(|cells| {
            let mut row = RowWriter::default();
            cells.iter().for_each(|reply| write_cell(&mut row, reply));
            (cells.len()..columns).for_each(|_| row.push(Value::Null));
            row.finish()
        })
        .collect()
}

/// Reads the numbers of the databases with keys from the text of `INFO keyspace`.
pub fn keyspace_databases(info: &str) -> Vec<u32> {
    info.lines()
        .filter_map(|line| line.strip_prefix("db")?.split_once(':')?.0.parse().ok())
        .collect()
}

/// Sorts the names of databases by number, without repeats.
pub(super) fn sorted_numbers(names: impl Iterator<Item = String>) -> Vec<String> {
    let mut numbers: Vec<String> = names.collect();
    numbers.sort_by_key(|number| number.parse::<u32>().unwrap_or(u32::MAX));
    numbers.dedup();
    numbers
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

pub(super) async fn set_columns(columns: &[&str], sink: &mut ResultSink) {
    sink.set_columns(columns.iter().map(|name| (*name).to_owned()).collect())
        .await;
}

/// Returns true when a reply had data for the grid.
pub(super) async fn show(reply: &Reply, sink: &mut ResultSink) -> bool {
    let Some((columns, rows)) = reply_grid(reply) else {
        return false;
    };
    set_columns(&columns, sink).await;
    push_rows(rows, sink).await;
    sink.close_result().await;
    true
}

/// The parts of `start..=stop`, each with at most `RANGE_STEP` items. A range that
/// ends before its start gives no part.
pub(super) fn range_parts(start: i64, stop: i64) -> impl Iterator<Item = (i64, i64)> {
    let mut first = start;
    let mut open = start <= stop;
    std::iter::from_fn(move || {
        if !open {
            return None;
        }
        let part = (first, stop.min(first.saturating_add(RANGE_STEP - 1)));
        open = part.1 < stop;
        first = part.1.saturating_add(1);
        Some(part)
    })
}

/// The smallest stream id after `id`, as the start of the next `XRANGE`. A `(` before the
/// id would need Redis 6.2.
pub(super) fn next_stream_id(id: &[u8]) -> Option<Vec<u8>> {
    let (time, sequence) = std::str::from_utf8(id).ok()?.split_once('-')?;
    let (time, sequence): (u64, u64) = (time.parse().ok()?, sequence.parse().ok()?);
    let next = match sequence.checked_add(1) {
        Some(sequence) => format!("{time}-{sequence}"),
        None => format!("{}-0", time.checked_add(1)?),
    };
    Some(next.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::Value;

    #[test]
    fn nested_bytes_that_are_not_utf8_show_in_hexadecimal() {
        let reply = Reply::Array(vec![Reply::Array(vec![
            Reply::BulkString(vec![0xff, 0x00]),
            Reply::BulkString(b"text".to_vec()),
        ])]);
        let (_, rows) = reply_grid(&reply).unwrap();
        assert_eq!(rows[0].text(0).as_deref(), Some("[0xFF00, text]"));
    }

    #[test]
    fn a_short_group_of_a_scan_grows_with_nulls() {
        let item = |text: &str| Reply::BulkString(text.as_bytes().to_vec());
        let found = vec![item("a"), item("1"), item("b")];
        let rows = scan_rows(&found, 2);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].columns(), 2);
        assert_eq!(
            rows[1].columns(),
            2,
            "the row of a broken reply keeps its width"
        );
        assert_eq!(rows[1].get(1), Some(Value::Null));
    }

    #[test]
    fn range_parts_cut_the_range_in_steps_and_stop_at_the_end() {
        assert_eq!(
            range_parts(0, 2_499).collect::<Vec<_>>(),
            [(0, 999), (1_000, 1_999), (2_000, 2_499)]
        );
        assert_eq!(
            range_parts(1_300, 2_499).collect::<Vec<_>>(),
            [(1_300, 2_299), (2_300, 2_499)]
        );
        assert_eq!(range_parts(998, 1_001).collect::<Vec<_>>(), [(998, 1_001)]);
        assert_eq!(range_parts(0, 0).collect::<Vec<_>>(), [(0, 0)]);
        assert_eq!(range_parts(5, 2).collect::<Vec<_>>(), []);
        // A stop at the limit of the type ends the parts and does not wrap.
        let parts = range_parts(i64::MAX - 1, i64::MAX).collect::<Vec<_>>();
        assert_eq!(parts, [(i64::MAX - 1, i64::MAX)]);
    }
}
