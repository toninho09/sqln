//! The run of the statement of a result on another connection of the same kind: a
//! temporary task of the pool, its rows in a new tab of the console, and then the
//! comparison of the two tabs.

use std::time::Instant;

use super::App;
use super::auth::Use;
use crate::exec::{
    ConnectionId, ConsoleId, ExecEvent, ExecutionEnd, ExecutionId, ReadLimit, RunOptions,
    SinkEvent, StatementStatus,
};
use crate::grid::Row as GridRow;
use crate::sql::is_plain_read;
use crate::ui::text;

/// One run on another connection. The task of `console` belongs to the run only.
pub(super) struct RemoteRead {
    /// The task of the run.
    console: ConsoleId,
    /// The console that shows the result, and the grid that the run copies.
    origin: ConsoleId,
    generation: u64,
    number: usize,
    connection: ConnectionId,
    execution: Option<ExecutionId>,
    started: Instant,
    columns: Vec<String>,
    rows: Vec<GridRow>,
    bytes: usize,
    cut: bool,
    failure: Option<String>,
}

impl App {
    /// Starts the choice of the connection for the statement of the active result.
    pub(super) fn start_remote_pick(&mut self) {
        let Some(console) = self.console_on_screen().then(|| self.console()) else {
            self.status = Some(text::ANALYSIS_UNAVAILABLE.into());
            return;
        };
        let Some(result) = self.active_result() else {
            self.status = Some(text::ANALYSIS_UNAVAILABLE.into());
            return;
        };
        let Some(own) = console.connection else {
            self.status = Some(text::NO_CONNECTION.to_owned());
            return;
        };
        let Some(dialect) = self.dialect_of(own) else {
            return;
        };
        let plain = console
            .statement_of(result)
            .is_some_and(|sql| result.source.alone && is_plain_read(sql, dialect));
        if !plain || !result.is_complete() || result.plan || result.diff {
            self.status = Some(text::REMOTE_NEEDS_STATEMENT.to_owned());
            return;
        }
        if console.is_busy() || !self.background.remote_runs.is_empty() {
            self.status = Some(text::REMOTE_BUSY.to_owned());
            return;
        }
        let generation = result.table.generation;
        let others: Vec<(ConnectionId, String)> = self
            .workspace
            .connections
            .iter()
            .filter(|item| item.id != own && item.dialect == dialect)
            .map(|item| (item.id, item.name.clone()))
            .collect();
        if others.is_empty() {
            self.status = Some(text::REMOTE_NO_OTHER.to_owned());
            return;
        }
        let console = console.id;
        self.modals.picker = Some(super::Picker {
            kind: super::PickerKind::RemoteRun {
                console,
                generation,
                connections: others.iter().map(|(id, _)| *id).collect(),
            },
            title: text::REMOTE_TITLE.to_owned(),
            cursor: 0,
            items: others.into_iter().map(|(_, name)| name).collect(),
            loading: false,
        });
    }

    /// Runs the statement of the result on the chosen connection.
    pub(super) fn choose_remote(
        &mut self,
        origin: ConsoleId,
        generation: u64,
        connection: ConnectionId,
    ) {
        if self.config_blocked() {
            return;
        }
        let Some(source) = self.console_by_id(origin).and_then(|console| {
            let result = console
                .results
                .iter()
                .find(|result| result.table.generation == generation)?;
            Some((
                console.statement_of(result)?.to_owned(),
                result.source.clone(),
                result.number,
            ))
        }) else {
            self.status = Some(crate::analysis::STALE_ERROR.into());
            return;
        };
        let (sql, source, number) = source;
        let Some(console) = self
            .runtime
            .manager
            .as_mut()
            .and_then(|manager| manager.open_console(connection))
        else {
            self.status = Some(text::REMOTE_NO_CONSOLE.to_owned());
            return;
        };
        self.background.remote_runs.push(RemoteRead {
            console,
            origin,
            generation,
            number,
            connection,
            execution: None,
            started: Instant::now(),
            columns: Vec::new(),
            rows: Vec::new(),
            bytes: 0,
            cut: false,
            failure: None,
        });
        self.authorize(
            connection,
            Use::RemoteRun {
                console,
                connection,
                statements: vec![sql],
                schema: source.schema,
                parameters: source.parameters,
            },
        );
    }

    /// Starts a run that the user authorized.
    pub(super) fn start_remote_read(
        &mut self,
        console: ConsoleId,
        connection: ConnectionId,
        statements: Vec<String>,
        options: (Option<String>, Vec<crate::sql::parameters::Parameter>),
    ) {
        let Some(manager) = &self.runtime.manager else {
            return;
        };
        let Some(read) = self
            .background
            .remote_runs
            .iter_mut()
            .find(|read| read.console == console && read.connection == connection)
        else {
            return;
        };
        let options = RunOptions {
            schema: options.0,
            parameters: options.1,
            copy_input: None,
            row_limit: None,
            row_limit_unattended: false,
            ..RunOptions::default()
        };
        read.started = Instant::now();
        read.execution = Some(manager.run(console, statements, options));
    }

    /// Ends a run without a result: a canceled password, or a connection that leaves.
    pub(super) fn cancel_remote(&mut self, console: ConsoleId) {
        if let Some(index) = self
            .background
            .remote_runs
            .iter()
            .position(|read| read.console == console)
        {
            let read = self.background.remote_runs.remove(index);
            self.runtime.budget.release(read.bytes);
            if let Some(manager) = &mut self.runtime.manager {
                manager.close_console(read.console);
            }
        }
    }

    pub(super) fn cancel_remote_runs_of(&mut self, connection: ConnectionId) {
        let consoles: Vec<ConsoleId> = self
            .background
            .remote_runs
            .iter()
            .filter(|read| read.connection == connection)
            .map(|read| read.console)
            .collect();
        for console in consoles {
            self.cancel_remote(console);
        }
    }

    /// Takes an event of a run. It returns false for any other event.
    pub(super) fn on_remote_event(&mut self, event: &mut ExecEvent) -> bool {
        let Some(console) = event.console() else {
            return false;
        };
        let Some(index) = self
            .background
            .remote_runs
            .iter()
            .position(|read| read.console == console)
        else {
            return false;
        };
        let read = &mut self.background.remote_runs[index];
        let current = event.execution().is_some() && event.execution() == read.execution;
        match event {
            ExecEvent::Sink(SinkEvent::Columns { key, columns, .. }) => {
                if current && key.index == 0 && read.columns.is_empty() {
                    read.columns = std::mem::take(columns);
                }
            }
            ExecEvent::Sink(SinkEvent::Rows { key, rows, bytes }) => {
                if current && key.index == 0 {
                    read.rows.append(rows);
                    read.bytes += *bytes;
                } else {
                    self.runtime.budget.release(*bytes);
                }
            }
            ExecEvent::Sink(SinkEvent::ResultDone { key, limit, .. }) => {
                if current && key.index == 0 && *limit != ReadLimit::None {
                    read.cut = true;
                }
            }
            ExecEvent::StatementFinished {
                status: StatementStatus::Error(message),
                ..
            } if current => {
                read.failure.get_or_insert_with(|| message.clone());
            }
            ExecEvent::ExecutionFinished { end, message, .. } if current => {
                let end = *end;
                let message = message.take();
                let read = self.background.remote_runs.remove(index);
                if let Some(manager) = &mut self.runtime.manager {
                    manager.close_console(read.console);
                }
                self.end_remote(read, end, message);
            }
            _ => {}
        }
        true
    }

    fn end_remote(&mut self, read: RemoteRead, end: ExecutionEnd, message: Option<String>) {
        if end != ExecutionEnd::Completed {
            self.runtime.budget.release(read.bytes);
            let reason = read.failure.or(message);
            self.status = Some(reason.unwrap_or_else(|| text::REMOTE_STOPPED.to_owned()));
            return;
        }
        let Some(name) = self
            .connection(read.connection)
            .map(|item| item.name.clone())
        else {
            self.runtime.budget.release(read.bytes);
            return;
        };
        let rows = read.rows.len();
        let summary = text::remote_summary(&name, rows, read.started.elapsed().as_secs_f64());
        let columns = read.columns;
        let same_columns = self
            .console_by_id(read.origin)
            .and_then(|console| {
                console
                    .results
                    .iter()
                    .find(|result| result.table.generation == read.generation)
            })
            .map(|result| (result.table.columns == columns, result.masked > 0));
        let Some((same_columns, masked)) = same_columns else {
            // The result is gone, so there is nothing to compare with.
            self.runtime.budget.release(read.bytes);
            self.status = Some(crate::analysis::STALE_ERROR.into());
            return;
        };
        let Some(console) = self.console_by_id(read.origin) else {
            self.runtime.budget.release(read.bytes);
            return;
        };
        let generation =
            console.show_remote(read.number, &name, columns, read.rows, read.bytes, summary);
        if read.cut {
            self.status = Some(text::REMOTE_CUT.to_owned());
        } else if !same_columns {
            self.status = Some(text::REMOTE_COLUMNS.to_owned());
        } else if masked {
            // Both sides would show the mask, so every hidden value would read as equal.
            self.status = Some(text::REMOTE_MASKED.to_owned());
        } else if self.console_on_screen()
            && self.console().id == read.origin
            && self
                .active_result()
                .is_some_and(|result| result.table.generation == read.generation)
        {
            self.start_compare_with(generation);
        }
    }
}
