//! A result sink for a test of a driver, and the readers of what it received.

use std::sync::Arc;

use sqln_core::grid::{Budget, Row, Value};
use sqln_core::sink::{ResultSink, SinkEvent, StatementKey};
use tokio::sync::mpsc::{Receiver, channel};

/// A sink of the first statement of a console with a row cap and a memory limit of 1 GiB.
pub fn new_sink(cap: usize) -> (ResultSink, Receiver<SinkEvent>) {
    sink_with_limit(cap, 1 << 30)
}

/// A sink with a row cap and a memory limit in bytes.
pub fn sink_with_limit(cap: usize, limit: usize) -> (ResultSink, Receiver<SinkEvent>) {
    let (events, inbox) = channel(1024);
    let key = StatementKey {
        console: 1,
        execution: 1,
        index: 0,
    };
    (
        ResultSink::new(key, events, Arc::new(Budget::new(limit)), cap),
        inbox,
    )
}

/// Reads the events that arrived: the last columns, all rows, and the notices.
pub fn received(inbox: &mut Receiver<SinkEvent>) -> (Vec<String>, Vec<Row>, Vec<String>) {
    let (mut columns, mut rows, mut notices) = (Vec::new(), Vec::new(), Vec::new());
    while let Ok(event) = inbox.try_recv() {
        match event {
            SinkEvent::Columns { columns: names, .. } => columns = names,
            SinkEvent::Rows { rows: batch, .. } => rows.extend(batch),
            SinkEvent::Notice { text, .. } => notices.push(text),
            _ => {}
        }
    }
    (columns, rows, notices)
}

/// Reads the events that arrived: the last columns with their types, and all rows.
pub fn received_types(
    inbox: &mut Receiver<SinkEvent>,
) -> (Vec<String>, Vec<Option<String>>, Vec<Row>) {
    let (mut columns, mut types, mut rows) = (Vec::new(), Vec::new(), Vec::new());
    while let Ok(event) = inbox.try_recv() {
        match event {
            SinkEvent::Columns {
                columns: names,
                types: kinds,
                ..
            } => {
                columns = names;
                types = kinds;
            }
            SinkEvent::Rows { rows: batch, .. } => rows.extend(batch),
            _ => {}
        }
    }
    (columns, types, rows)
}

/// The displayed text of each cell of a row. `NULL` is `None`.
pub fn cells(row: &Row) -> Vec<Option<String>> {
    row.cells()
        .map(|value| match value {
            Value::Null => None,
            other => Some(other.display()),
        })
        .collect()
}
