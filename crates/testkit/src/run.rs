//! The result of one execution, as the events of the manager report it.

use std::sync::Arc;

use sqln_core::grid::{Row, Value};
use sqln_exec::command_log::LogEvent;
use sqln_exec::exec::{
    ExecEvent, ExecutionEnd, ExecutionId, ReadLimit, ReadProgress, SinkEvent, StatementStatus,
};
use sqln_session::connector::{Fix, TransactionState};

/// The events of one execution. The lists of the statements have one item for each
/// statement that ended.
#[derive(Debug, Default)]
pub struct Run {
    pub columns: Vec<Vec<String>>,
    pub types: Vec<Vec<Option<String>>>,
    pub rows: Vec<Row>,
    pub bytes: usize,
    pub statuses: Vec<StatementStatus>,
    pub limits: Vec<ReadLimit>,
    pub changed: Vec<Option<u64>>,
    /// The `LIMIT` that each statement received from SQLN.
    pub added_limits: Vec<usize>,
    pub error_offsets: Vec<Option<usize>>,
    /// The configuration fix of each statement end.
    pub fixes: Vec<Option<Fix>>,
    /// The row count and the limit of each result.
    pub results: Vec<(usize, ReadLimit)>,
    pub notices: Vec<String>,
    /// The text of each command that the command log received.
    pub commands: Vec<String>,
    /// The counts that the read sent with its columns.
    pub progress: Option<Arc<ReadProgress>>,
    pub transaction: Option<TransactionState>,
    pub confirm_close: bool,
    pub end: Option<ExecutionEnd>,
    pub message: Option<String>,
    /// The configuration fix of the execution failure.
    pub fix: Option<Fix>,
}

impl Run {
    /// Reads events from `next` until the execution ends.
    pub fn collect(execution: ExecutionId, mut next: impl FnMut() -> ExecEvent) -> Self {
        let mut run = Self::default();
        loop {
            match next() {
                ExecEvent::CommandLog {
                    event: LogEvent::Started { text, .. },
                    ..
                } => run.commands.push(text),
                ExecEvent::Sink(SinkEvent::Columns {
                    columns,
                    types,
                    progress,
                    ..
                }) => {
                    run.columns.push(columns);
                    run.types.push(types);
                    run.progress = run.progress.take().or(progress);
                }
                ExecEvent::Sink(SinkEvent::Rows { rows, bytes, .. }) => {
                    run.rows.extend(rows);
                    run.bytes += bytes;
                }
                ExecEvent::Sink(SinkEvent::ResultDone { rows, limit, .. }) => {
                    run.results.push((rows, limit))
                }
                ExecEvent::Sink(SinkEvent::Notice { text, .. }) => run.notices.push(text),
                ExecEvent::LimitAdded { rows, .. } => run.added_limits.push(rows),
                ExecEvent::StatementFinished {
                    status,
                    end,
                    error_offset,
                    fix,
                    ..
                } => {
                    run.statuses.push(status);
                    run.limits
                        .push(end.map_or(ReadLimit::None, |end| end.limit));
                    run.changed.push(end.and_then(|end| end.changed));
                    run.error_offsets.push(error_offset);
                    run.fixes.push(fix);
                }
                ExecEvent::TransactionChanged { state, .. } => run.transaction = Some(state),
                ExecEvent::ConfirmClose { .. } => run.confirm_close = true,
                ExecEvent::ExecutionFinished {
                    execution: finished,
                    end,
                    message,
                    fix,
                    ..
                } if finished == execution => {
                    run.end = Some(end);
                    run.message = message;
                    run.fix = fix;
                    return run;
                }
                _ => {}
            }
        }
    }

    /// Returns the text of a cell.
    pub fn text(&self, row: usize, column: usize) -> String {
        match self.rows[row].get(column).unwrap() {
            Value::Text(text) | Value::Number(text) => text.to_string(),
            other => panic!("not text: {other:?}"),
        }
    }

    /// Returns the rows as texts. See [`texts`].
    pub fn grid(&self) -> Vec<Vec<String>> {
        self.rows.iter().map(texts).collect()
    }

    /// Returns one column of each row.
    pub fn column(&self, name: &str) -> Vec<String> {
        let index = self.columns[0]
            .iter()
            .position(|column| column == name)
            .unwrap();
        self.grid()
            .into_iter()
            .map(|row| row[index].clone())
            .collect()
    }

    /// Returns the error of the first statement that failed.
    pub fn error(&self) -> &str {
        self.statuses
            .iter()
            .find_map(|status| match status {
                StatementStatus::Error(message) => Some(message.as_str()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no error: {self:?}"))
    }
}

/// Returns the cells of a row as texts. `NULL` and binary values have a label.
pub fn texts(row: &Row) -> Vec<String> {
    row.cells()
        .map(|value| match value {
            Value::Null => "NULL".to_owned(),
            Value::Text(text) | Value::Number(text) => text.to_string(),
            Value::Binary(_) => "BINARY".to_owned(),
        })
        .collect()
}
