//! The flow of an import: the columns of the table, the dialog, the rows, and the report.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

mod rules;

use super::auth::Use;
use super::{App, DialogAction};
use crate::console::Phase;
use crate::exec::{
    ConnectionId, ConsoleId, ExecEvent, ExecutionEnd, ExecutionId, RunOptions, SinkEvent,
    StatementStatus,
};
use crate::export::time_stamp;
use crate::grid::Row as GridRow;
use crate::import::{ImportJob, ImportProgress, Probe, probe};
use crate::import_form::{ImportAction, ImportForm, ImportTable, ProbeRequest};
use crate::input::Action;
use crate::navigator::{Row, RowKind};
use crate::structure::{Scope, Section, structure_sql};
use crate::table::{TableTab, from_clause};
use crate::ui::text;

struct WriteRun {
    execution: ExecutionId,
    connection: ConnectionId,
    progress: Arc<ImportProgress>,
    log: std::path::PathBuf,
    created_table: bool,
}

/// What an import waits for.
enum Work {
    /// The database sends the columns of the table.
    Columns {
        execution: ExecutionId,
        rows: Vec<GridRow>,
    },
    /// The rows of the file go to the table.
    Writing(WriteRun),
}

pub(super) struct ImportRun {
    console: ConsoleId,
    work: Work,
    /// The reason of a failed statement.
    failure: Option<String>,
}

impl ImportRun {
    fn execution(&self) -> ExecutionId {
        match &self.work {
            Work::Columns { execution, .. } => *execution,
            Work::Writing(run) => run.execution,
        }
    }
}

/// What waits for the credentials of the connection.
pub(super) enum ImportStep {
    Columns(String),
    Write(Box<ImportJob>),
}

/// The channel of the answers of the file reads.
pub(super) struct ProbeChannel {
    sender: Sender<(u64, Probe)>,
    receiver: Receiver<(u64, Probe)>,
}

impl Default for ProbeChannel {
    fn default() -> Self {
        let (sender, receiver) = channel();
        Self { sender, receiver }
    }
}

impl App {
    /// Returns true when the tab on screen can open the import dialog.
    pub(super) fn can_import(&self) -> bool {
        let Some(tab) = self.table() else {
            return false;
        };
        self.connection_can_import(tab.connection)
            && tab.filters
            && !tab.is_view
            && !tab.is_busy()
            && !self.has_import(tab.id)
    }

    fn has_import(&self, id: ConsoleId) -> bool {
        self.background.imports.iter().any(|run| run.console == id)
    }

    /// Returns true when the row under the cursor of the navigator can receive a file.
    pub(super) fn can_import_row(&self) -> bool {
        let row = self
            .workspace
            .navigator
            .current(&self.workspace.connections);
        let Some(row) = row.filter(|row| row.kind == RowKind::Table) else {
            return false;
        };
        self.connection_can_import(self.workspace.connections[row.connection].id)
    }

    fn connection_can_import(&self, id: ConnectionId) -> bool {
        self.connection(id).is_some_and(|item| {
            crate::dialect::features(item.dialect).import().is_some() && !self.is_read_only(id)
        })
    }

    /// Opens the table of a row, and then its dialog. The first page uses the tab, so
    /// the dialog waits for the end of that page.
    pub(super) fn import_row(&mut self, row: &Row) {
        if !self.can_import_row() {
            return;
        }
        self.open_table(row);
        let Some(tab) = self.table().map(|tab| tab.id) else {
            return;
        };
        self.pending.import = Some(tab);
        self.continue_wanted_import();
    }

    /// Opens the dialog of a table that waited for its first page.
    pub(super) fn continue_wanted_import(&mut self) {
        let Some(id) = self.pending.import else {
            return;
        };
        let index = self.tabs.tables.iter().position(|tab| tab.id == id);
        let Some(tab) = index.map(|index| &self.tabs.tables[index]) else {
            self.pending.import = None;
            return;
        };
        if tab.is_busy() {
            return;
        }
        self.pending.import = None;
        if self.table().is_some_and(|tab| tab.id == id) {
            self.open_import();
        }
    }

    pub(super) fn clear_wanted_import(&mut self, id: ConsoleId) {
        if self.pending.import == Some(id) {
            self.pending.import = None;
        }
    }

    /// Reads the columns of the table. The dialog opens with their types.
    pub(super) fn open_import(&mut self) {
        if self.pending_edit_guard() {
            return;
        }
        if !self.can_import() || self.config_blocked() {
            return;
        }
        let Some(tab) = self.table() else {
            return;
        };
        let (id, connection) = (tab.id, tab.connection);
        let Some(dialect) = self.connection(connection).map(|item| item.dialect) else {
            return;
        };
        let sql = structure_sql(dialect, Scope::Relation, &tab.relation, Section::Columns);
        if let Some(sql) = sql {
            let step = ImportStep::Columns(sql);
            self.authorize(connection, Use::Import { console: id, step });
        }
    }

    /// Runs a step after the credentials.
    pub(super) fn start_import_step(&mut self, id: ConsoleId, step: ImportStep) {
        let Some(manager) = &self.runtime.manager else {
            return;
        };
        let Some(connection) = self
            .tabs
            .tables
            .iter()
            .find(|tab| tab.id == id)
            .map(|tab| tab.connection)
        else {
            return;
        };
        let work = match step {
            ImportStep::Columns(sql) => Work::Columns {
                execution: manager.run(
                    id,
                    vec![sql],
                    RunOptions {
                        skip_audit: true,
                        copy_input: None,
                        row_limit: None,
                        row_limit_unattended: false,
                        ..RunOptions::default()
                    },
                ),
                rows: Vec::new(),
            },
            ImportStep::Write(job) => {
                let job = *job;
                let progress = job.progress.clone();
                let log = job.log.clone();
                let created_table = job.create.is_some();
                Work::Writing(WriteRun {
                    execution: manager.import(id, job),
                    connection,
                    progress,
                    log,
                    created_table,
                })
            }
        };
        if let Some((phase, clock)) = self.tab_run(id) {
            *phase = Phase::Waiting;
            clock.start();
        }
        self.background.imports.push(ImportRun {
            console: id,
            work,
            failure: None,
        });
    }

    /// Takes an event of an import. It returns false for any other event, and the tab
    /// never sees these events, so its rows stay on the grid.
    pub(super) fn on_import_event(&mut self, event: &mut ExecEvent) -> bool {
        let Some(execution) = event.execution() else {
            return false;
        };
        let found = self
            .background
            .imports
            .iter()
            .position(|run| run.execution() == execution);
        let Some(index) = found else {
            return false;
        };
        match event {
            ExecEvent::Started { console, .. } => {
                if let Some((phase, _)) = self.tab_run(*console)
                    && *phase == Phase::Waiting
                {
                    *phase = Phase::Running;
                }
            }
            ExecEvent::Sink(SinkEvent::Rows { rows, bytes, .. }) => {
                self.runtime.budget.release(*bytes);
                if let Work::Columns { rows: kept, .. } = &mut self.background.imports[index].work {
                    kept.append(rows);
                }
            }
            ExecEvent::StatementFinished {
                status: StatementStatus::Error(message),
                ..
            } => self.background.imports[index].failure = Some(message.clone()),
            ExecEvent::ExecutionFinished { end, message, .. } => {
                let run = self.background.imports.remove(index);
                self.end_import(run, *end, message.take());
            }
            _ => {}
        }
        true
    }

    fn end_import(&mut self, run: ImportRun, end: ExecutionEnd, message: Option<String>) {
        let id = run.console;
        if let Some((phase, clock)) = self.tab_run(id) {
            *phase = Phase::Idle;
            clock.finish(end);
        }
        self.note_long_run(id);
        let failure = run.failure.or(message);
        match run.work {
            Work::Columns { rows, .. } => self.show_import_form(id, &rows, end, failure),
            Work::Writing(write) => self.show_import_report(id, &write, end, failure),
        }
    }

    fn show_import_form(
        &mut self,
        id: ConsoleId,
        rows: &[GridRow],
        end: ExecutionEnd,
        failure: Option<String>,
    ) {
        if let Some(message) = rules::columns_refusal(end, failure) {
            self.status = Some(message);
            return;
        }
        let tab = self.tabs.tables.iter().find(|tab| tab.id == id);
        let Some(table) = tab.and_then(|tab| self.import_table_of(tab, rows)) else {
            return;
        };
        // A change of tab during the read leaves the dialog without its table on screen.
        if self.table().is_some_and(|tab| tab.id == id) {
            let stamp = time_stamp();
            self.modals.import_form = Some(ImportForm::new(table, &self.choices.import, &stamp));
            // A read of an older dialog can have the number of a read of this one.
            self.background.import_probes = ProbeChannel::default();
        }
    }

    fn import_table_of(&self, tab: &TableTab, rows: &[GridRow]) -> Option<ImportTable> {
        let dialect = self.connection(tab.connection)?.dialect;
        let documents = crate::dialect::features(dialect).import()
            == Some(crate::dialect::ImportStyle::Documents);
        let mut columns = rules::table_columns(rows);
        // A document import names the index without quotes, and its `_id` column gives
        // the id of each document.
        let table = if documents {
            columns.insert(0, rules::id_column());
            tab.relation.relation.clone()
        } else {
            from_clause(&tab.relation, dialect)
        };
        Some(ImportTable {
            name: tab.relation.relation.clone(),
            table,
            schema: tab.relation.schema.clone(),
            dialect,
            columns,
        })
    }

    fn show_import_report(
        &mut self,
        id: ConsoleId,
        write: &WriteRun,
        end: ExecutionEnd,
        failure: Option<String>,
    ) {
        let refresh_catalog = write.created_table
            && (end == ExecutionEnd::Completed
                || self
                    .connection(write.connection)
                    .is_some_and(|item| crate::dialect::features(item.dialect).ddl_commits()));
        if refresh_catalog {
            self.reload_catalog(write.connection);
        }
        if !self.tabs.tables.iter().any(|tab| tab.id == id) {
            self.status = Some(text::import_closed(write.progress.rows()));
            return;
        }
        let log = write.log.display().to_string();
        let counts = rules::Counts {
            rows: write.progress.rows(),
            errors: write.progress.errors(),
            ignored: write.progress.ignored_keys(),
            log: &log,
        };
        let (title, body) = rules::report(&counts, end, failure);
        self.show_dialog(
            title,
            body,
            vec![(text::OPTION_CLOSE, DialogAction::Dismiss)],
        );
        if !write.created_table {
            self.reload_imported(id);
        }
    }

    /// Reads the table again. Only the tab on screen can start a read, so another tab
    /// keeps its rows until the user asks.
    fn reload_imported(&mut self, id: ConsoleId) {
        if self.table().is_some_and(|tab| tab.id == id) {
            self.apply_table();
        }
    }

    pub(super) fn on_import_action(&mut self, action: ImportAction) {
        match action {
            ImportAction::None => {}
            ImportAction::Cancel => self.modals.import_form = None,
            ImportAction::Import => {
                // The columns must come from the current file, also after a click.
                self.request_probe();
                self.confirm_import();
            }
            ImportAction::Browse => self.open_browser(),
        }
        self.request_probe();
    }

    /// Starts the read that the fields of the dialog ask for.
    pub(super) fn request_probe(&mut self) {
        let Some(form) = &mut self.modals.import_form else {
            return;
        };
        let Some(request) = form.probe_request() else {
            return;
        };
        let Some(manager) = &self.runtime.manager else {
            return;
        };
        let ProbeRequest {
            serial,
            path,
            options,
            detect,
        } = request;
        let sender = self.background.import_probes.sender.clone();
        manager.spawn_blocking(move || {
            let _ = sender.send((serial, probe(&path, options, detect)));
        });
    }

    /// Takes the answers of the reads. It returns true when the dialog changed.
    pub(super) fn poll_probes(&mut self) -> bool {
        let mut changed = false;
        while let Ok((serial, probe)) = self.background.import_probes.receiver.try_recv() {
            if let Some(form) = &mut self.modals.import_form {
                form.on_probe(serial, probe);
                changed = true;
            }
        }
        if changed {
            self.request_probe();
        }
        changed
    }

    /// A connection in production asks first, as a run of a change does.
    fn confirm_import(&mut self) {
        let Some(form) = &mut self.modals.import_form else {
            return;
        };
        if let Err(note) = form.job() {
            form.note = Some(note);
            return;
        }
        let shown = form.path_text().to_owned();
        let name = form.target_name().to_owned();
        let Some(connection) = self.table().and_then(|tab| self.connection(tab.connection)) else {
            return;
        };
        if connection.is_production() {
            let body = text::import_production(&shown, &name, connection.plain_name());
            self.show_dialog(
                text::TITLE_IMPORT_PRODUCTION,
                body,
                vec![
                    (text::OPTION_CANCEL, DialogAction::Dismiss),
                    (text::BUTTON_IMPORT, DialogAction::ImportConfirmed),
                ],
            );
        } else {
            self.start_import();
        }
    }

    pub(super) fn start_import(&mut self) {
        let Some(form) = &mut self.modals.import_form else {
            return;
        };
        let job = match form.job() {
            Ok(job) => job,
            Err(note) => {
                form.note = Some(note);
                return;
            }
        };
        let Some(form) = self.modals.import_form.take() else {
            return;
        };
        self.save_import_choices(form.choices(&job.path));
        let Some(tab) = self.table() else {
            return;
        };
        let (console, connection) = (tab.id, tab.connection);
        let step = ImportStep::Write(Box::new(job));
        self.authorize(connection, Use::Import { console, step });
    }

    /// Returns the progress of the tab on screen for the hint row.
    pub(super) fn import_progress(&self) -> Option<String> {
        let id = self.table()?.id;
        let run = self
            .background
            .imports
            .iter()
            .find(|run| run.console == id)?;
        let Work::Writing(write) = &run.work else {
            return None;
        };
        Some(text::import_progress(
            write.progress.rows(),
            write.progress.errors(),
            write.progress.percent(),
            self.shown_key(Action::Stop).as_deref(),
        ))
    }
}
