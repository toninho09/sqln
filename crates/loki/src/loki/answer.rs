//! The answers of the server: logs, streams, and refusals as the grid shows them.

use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};
use std::sync::Arc;

use serde_json::{Map, Value};
use sqln_core::chart::ChartHint;
use tokio_tungstenite::tungstenite::error::Error as SocketError;

use super::*;
use crate::connector::api::{self, Answer};
use crate::connector::samples::{self as grids, Cell, Grid, List};
use crate::connector::{ErrorKind, ExecError};
use crate::text;

/// The path of a request of a list with the item of its filter.
pub(super) fn item_of(path: &str) -> Option<(List, String)> {
    let Ok(url) = reqwest::Url::parse("http://server").and_then(|url| url.join(path)) else {
        return None;
    };
    let list = match url.path().trim_end_matches('/') {
        RULES_PATH => List::Rules,
        "/prometheus/api/v1/alerts" => List::Alerts,
        _ => return None,
    };
    let item = url
        .query_pairs()
        .find(|(name, _)| name == "name")
        .map(|(_, item)| item.into_owned())
        .filter(|item| !item.is_empty())?;
    Some((list, item))
}

/// Checks if the server requires a range query for logs.
pub(super) fn refused_log_query(answer: &Answer) -> bool {
    const REFUSAL: &str = "log queries are not supported as an instant query type";
    answer.status == 400
        && (answer.text().is_some_and(|text| text.starts_with(REFUSAL))
            || answer.error().message.starts_with(REFUSAL))
}

/// Keeps the reason that Loki sends for an invalid LogQL query.
pub(super) fn logql_data(answer: &Answer) -> Result<api::Data, ExecError> {
    if answer.status == 400
        && let Some(reason) = answer.text().and_then(plain_reason)
    {
        return Err(ExecError::with_kind(ErrorKind::Syntax, reason));
    }
    answer.data()
}

fn plain_reason(body: &str) -> Option<&str> {
    let reason = body.trim();
    (!reason.is_empty() && !reason.starts_with(['{', '<'])).then_some(reason)
}

pub(super) fn is_query(path: &str) -> bool {
    matches!(
        path.trim_start_matches('/').split('?').next().unwrap_or(""),
        "loki/api/v1/query" | "loki/api/v1/query_range"
    )
}

/// Builds the grid of a log answer: one column for each label of its streams, then
/// `time` and `line`. A stream without one of the labels shows NULL in that column.
pub(super) fn logs(data: &Value, newest_first: bool) -> Result<Grid<'_>, ExecError> {
    let streams = data
        .get("result")
        .and_then(Value::as_array)
        .ok_or_else(|| ExecError::new(text::LOKI_BAD_ANSWER))?;
    let labels: Arc<[&str]> = streams
        .iter()
        .filter_map(|stream| stream.get("stream"))
        .filter_map(Value::as_object)
        .flat_map(|stream| stream.keys().map(String::as_str))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut columns: Vec<String> = labels.iter().map(|label| (*label).to_owned()).collect();
    let chart = Some(ChartHint::Events { time: labels.len() });
    columns.push("time".to_owned());
    columns.push("line".to_owned());
    let lines: Box<dyn Iterator<Item = (&Value, &Value)> + Send + '_> = if newest_first {
        Box::new(merge_logs(streams))
    } else {
        Box::new(
            streams
                .iter()
                .flat_map(|stream| stream_lines(stream).iter().map(move |line| (stream, line))),
        )
    };
    let rows = lines.map(move |(stream, line)| {
        let labels_of = stream.get("stream").and_then(Value::as_object);
        log_row(labels.iter().copied(), labels_of, line)
    });
    Ok(Grid {
        columns,
        rows: Box::new(rows),
        chart,
    })
}

fn stream_lines(stream: &Value) -> &[Value] {
    stream
        .get("values")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Merges streams in the default Loki order. Each stream already has this order.
fn merge_logs(streams: &[Value]) -> impl Iterator<Item = (&Value, &Value)> {
    let time = |line: &Value| line.get(0)?.as_str()?.parse::<i64>().ok();
    let mut next: BinaryHeap<_> = streams
        .iter()
        .enumerate()
        .filter_map(|(index, stream)| {
            Some((time(stream_lines(stream).first()?), Reverse(index), 0))
        })
        .collect();
    std::iter::from_fn(move || {
        let (_, Reverse(index), position) = next.pop()?;
        let stream = &streams[index];
        let lines = stream_lines(stream);
        if let Some(line) = lines.get(position + 1) {
            next.push((time(line), Reverse(index), position + 1));
        }
        Some((stream, &lines[position]))
    })
}

/// The cell of a time in nanoseconds, as the server writes it. A text that is not a
/// number stays as it came.
fn time_cell(time: Option<&Value>) -> Cell {
    match time.and_then(Value::as_str) {
        Some(text) => match text.parse::<i64>() {
            Ok(nanoseconds) => Cell::Text(
                chrono::DateTime::from_timestamp_nanos(nanoseconds)
                    .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true),
            ),
            Err(_) => Cell::Text(text.to_owned()),
        },
        None => Cell::Null,
    }
}

/// Builds the grid of a query: its logs, or its samples.
pub(super) fn query(data: &Value, newest_first: bool) -> Result<Grid<'_>, ExecError> {
    if data.get("resultType").and_then(Value::as_str) == Some("streams") {
        logs(data, newest_first)
    } else {
        grids::query(data).ok_or_else(|| ExecError::new(text::LOKI_BAD_ANSWER))
    }
}

/// Formats the labels in name order, with a quoted value for each label.
pub(super) fn label_pairs(stream: &Map<String, Value>) -> String {
    let mut labels: Vec<_> = stream.iter().collect();
    labels.sort_unstable_by_key(|(label, _)| *label);
    labels
        .into_iter()
        .map(|(label, value)| {
            format!(
                "{label}={}",
                Value::String(value.as_str().unwrap_or_default().to_owned())
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The canonical selector of a stream.
pub(super) fn selector(stream: &Map<String, Value>) -> String {
    format!("{{{}}}", label_pairs(stream))
}

/// The row of one log line, with the labels of its stream.
fn log_row<'a>(
    labels: impl Iterator<Item = &'a str>,
    stream: Option<&Map<String, Value>>,
    line: &Value,
) -> Vec<Cell> {
    let mut cells: Vec<Cell> = labels
        .map(|label| {
            stream
                .and_then(|stream| stream.get(label))
                .map_or(Cell::Null, Cell::of)
        })
        .collect();
    cells.extend(log_cells(line));
    cells
}

/// Returns the time and text of a log line.
pub(super) fn log_cells(line: &Value) -> [Cell; 2] {
    let mut parts = line.as_array().into_iter().flatten();
    [
        time_cell(parts.next()),
        parts.next().map_or(Cell::Null, Cell::of),
    ]
}

/// The error of a socket of the tail.
pub(super) fn socket_error(error: SocketError) -> ExecError {
    match error {
        SocketError::Capacity(_) => ExecError::with_kind(ErrorKind::Resource, text::LOKI_TOO_LARGE),
        SocketError::Io(error) => ExecError::with_kind(ErrorKind::Connection, error.to_string()),
        other => ExecError::with_kind(ErrorKind::Other, other.to_string()),
    }
}

/// Reads the refusal of the tail within a small limit. An answer of the server gives its
/// reason; another body gives the HTTP status.
pub(super) async fn refusal(mut response: reqwest::Response) -> ExecError {
    let status = response.status().as_u16();
    let mut body = Vec::new();
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) if chunk.len() <= REFUSAL_LIMIT - body.len() => {
                body.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            _ => return ExecError::with_kind(api::status_kind(status), api::status_text(status)),
        }
    }
    let reason = serde_json::from_slice::<Value>(&body)
        .ok()
        .and_then(|value| {
            value
                .get("error")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
        })
        .filter(|reason| !reason.is_empty())
        .or_else(|| {
            (status == 400)
                .then(|| std::str::from_utf8(&body).ok().and_then(plain_reason))
                .flatten()
                .map(str::to_owned)
        });
    ExecError::with_kind(
        api::status_kind(status),
        reason.unwrap_or_else(|| api::status_text(status)),
    )
}
