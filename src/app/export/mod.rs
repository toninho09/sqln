//! The flow of an export: the dialog, its questions, the rows, and the end of the file.

use std::ops::Range;
use std::path::PathBuf;
use std::time::Instant;

mod rules;
mod runs;

pub(super) use self::runs::Exports;

use self::rules::{Ending, console_all_rows, destination_of, result_in, shown_path};
use super::{App, DialogAction, Picker, PickerKind};
use crate::console::{Phase, RunClock, Signal};
use crate::exec::{
    ConsoleId, ExecEvent, ExecutionEnd, ExecutionId, ReadLimit, RunOptions, StatementStatus,
};
use crate::export::{CopyFormat, ExportOptions, ExportWriter, time_stamp};
use crate::export_form::{AllRows, ExportForm, ExportRequest, ExportSource, RowChoice};
use crate::input::Action;
use crate::result::ResultTab;
use crate::sql::Dialect;
use crate::table::from_clause;
use crate::ui::text;

/// What an export waits for.
enum Work {
    /// The database sends the rows of this execution to the file.
    Reading(ExecutionId),
    /// The interface writes the rows of the grid, one slice at each step of the main loop.
    Writing {
        result: usize,
        rows: Range<usize>,
        columns: Range<usize>,
        /// The model columns of a selection in a grid with a column layout, in view
        /// order. `None` writes `columns`.
        picked: Option<Vec<usize>>,
    },
    /// A question asks what to do with the file. See `runs::Owner`.
    Asking,
}

struct ExportRun {
    console: ConsoleId,
    destination: PathBuf,
    replace: bool,
    writer: ExportWriter,
    work: Work,
    /// The reason of a failed read.
    failure: Option<String>,
}

/// A read of all rows that waits for credentials.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ExportRead {
    pub sql: String,
    pub parameters: Vec<crate::sql::parameters::Parameter>,
    pub schema: Option<String>,
    pub destination: PathBuf,
    pub replace: bool,
    pub options: ExportOptions,
}

impl App {
    fn active_tab_id(&self) -> ConsoleId {
        if let Some(tab) = self.compare() {
            return tab.sides[0].id;
        }
        self.table().map_or(self.console().id, |tab| tab.id)
    }

    pub(super) fn active_result(&self) -> Option<&ResultTab> {
        if self.diagram_index().is_some() {
            return None;
        }
        if let Some(tab) = self.compare() {
            return tab.done.then_some(&tab.result);
        }
        let result = match self.table() {
            Some(tab) => Some(&tab.result),
            None => {
                let console = self.console();
                console.results.get(console.active)
            }
        };
        result.filter(|result| !result.table.columns.is_empty())
    }

    /// Returns true when the tab on screen can open the export dialog.
    pub(super) fn can_export(&self) -> bool {
        let id = self.active_tab_id();
        let busy = match (self.compare(), self.table()) {
            (Some(tab), _) => tab.is_busy(),
            (None, Some(tab)) => tab.is_busy(),
            (None, None) => self.console().is_busy(),
        };
        !busy && self.active_result().is_some() && !self.has_export(id)
    }

    /// Returns true when an export uses the results of this tab.
    pub(super) fn has_export(&self, id: ConsoleId) -> bool {
        self.background.exports.uses(id)
    }

    pub(super) fn tab_run(&mut self, id: ConsoleId) -> Option<(&mut Phase, &mut RunClock)> {
        if let Some(index) = self.tabs.tables.iter().position(|tab| tab.id == id) {
            let tab = &mut self.tabs.tables[index];
            return Some((&mut tab.phase, &mut tab.run));
        }
        if let Some(index) = self.tabs.compares.iter().position(|tab| tab.owns(id)) {
            let tab = &mut self.tabs.compares[index];
            return Some((&mut tab.phase, &mut tab.run));
        }
        let console = self.console_by_id(id)?;
        Some((&mut console.phase, &mut console.run))
    }

    fn all_rows(&self, result: &ResultTab, dialect: Dialect) -> AllRows {
        // A compare holds each difference in its grid.
        if self.compare().is_some() {
            return AllRows::Complete;
        }
        let table = self.table();
        let complete = match table {
            Some(tab) => !tab.has_more && tab.limit == ReadLimit::None && result.is_complete(),
            None => result.is_complete(),
        };
        if complete {
            AllRows::Complete
        } else if dialect.is_command_line() {
            AllRows::Refused(text::EXPORT_ALL_SOURCE)
        } else if table.is_some() {
            AllRows::Available
        } else {
            console_all_rows(self.console(), result, dialect)
        }
    }

    /// Opens the formats of "Copy as" for the selection, or for the cell at the cursor.
    pub(super) fn open_copy_as(&mut self) {
        let rows = self
            .active_result()
            .is_some_and(|result| !result.table.rows.is_empty());
        let Some(dialect) = self.tab_connection().map(|item| item.dialect) else {
            return;
        };
        if !rows {
            return;
        }
        let formats = CopyFormat::offered(dialect, self.copy_statement().is_some());
        self.modals.picker = Some(Picker {
            items: formats
                .iter()
                .map(|format| text::copy_format_name(*format).to_owned())
                .collect(),
            kind: PickerKind::CopyAs { formats },
            title: text::TITLE_COPY_AS.to_owned(),
            cursor: 0,
            loading: false,
        });
    }

    /// Copies the selection in a format. A note tells what the text does not hold.
    pub(super) fn copy_as(&mut self, format: CopyFormat) {
        let (Some(source), Some(result)) = (self.export_source(), self.active_result()) else {
            return;
        };
        let statement = self.copy_statement();
        let effects = rules::copy_effects(result, &source, format, statement.as_deref());
        self.apply(effects);
    }

    /// Returns the statement of the active result for "Copy as": the read of a table
    /// tab, or the statement of a console result. A comparison and a plan have none.
    fn copy_statement(&self) -> Option<String> {
        if self.compare().is_some() {
            return None;
        }
        if let Some(tab) = self.table() {
            let dialect = self.tab_connection()?.dialect;
            return tab.read_sql(dialect);
        }
        let result = self.active_result()?;
        self.console().statement_of(result).map(str::to_owned)
    }

    fn export_source(&self) -> Option<ExportSource> {
        let result = self.active_result()?;
        let dialect = self.tab_connection()?.dialect;
        let (name, table) = match (self.compare(), self.table()) {
            (Some(tab), _) => (tab.label(), String::new()),
            (None, Some(tab)) => match &tab.structure {
                Some(structure) => (structure.name.clone(), String::new()),
                None => (
                    tab.relation.relation.clone(),
                    from_clause(&tab.relation, dialect),
                ),
            },
            (None, None) => (self.console().name.clone(), String::new()),
        };
        let selection = result
            .view
            .selection(&result.table)
            .map(|range| (range.bottom - range.top + 1, range.right - range.left + 1));
        Some(ExportSource {
            name,
            table,
            dialect,
            loaded: result.table.rows.len(),
            selection,
            all_rows: self.all_rows(result, dialect),
            types: result.column_types.clone(),
        })
    }

    pub(super) fn open_export(&mut self) {
        if self.pending_edit_guard() {
            return;
        }
        if !self.can_export() || self.config_blocked() {
            return;
        }
        if let Some(source) = self.export_source() {
            let form = ExportForm::new(source, &self.choices.export, &time_stamp());
            self.modals.export_form = Some(form);
        }
    }

    pub(super) fn on_export_request(&mut self, request: ExportRequest) {
        match request {
            ExportRequest::None => {}
            ExportRequest::Cancel => self.modals.export_form = None,
            ExportRequest::Export => self.confirm_export(),
            ExportRequest::Browse => self.open_browser(),
        }
    }

    fn confirm_export(&mut self) {
        let Some(form) = &self.modals.export_form else {
            return;
        };
        let checked = form
            .options()
            .and_then(|_| destination_of(form.path_text()))
            .and_then(|path| {
                let used = self
                    .background
                    .exports
                    .position(|run| run.destination == path)
                    .is_some();
                if used {
                    Err(text::EXPORT_IN_USE.to_owned())
                } else {
                    Ok(path)
                }
            });
        match checked {
            Err(note) => {
                if let Some(form) = &mut self.modals.export_form {
                    form.note = Some(note);
                }
            }
            Ok(path) if path.symlink_metadata().is_ok() => self.show_dialog(
                text::TITLE_EXPORT_EXISTS,
                text::export_exists(&shown_path(&path)),
                vec![
                    (text::OPTION_CANCEL, DialogAction::Dismiss),
                    (text::OPTION_EXPORT_REPLACE, DialogAction::ExportReplace),
                ],
            ),
            Ok(_) => self.start_export(false),
        }
    }

    pub(super) fn start_export(&mut self, replace: bool) {
        let Some(form) = self.modals.export_form.take() else {
            return;
        };
        let (Ok(options), Ok(destination)) = (form.options(), destination_of(form.path_text()))
        else {
            return;
        };
        self.save_export_choices(form.choices(&destination));
        if form.rows == RowChoice::AllRows {
            self.request_read(destination, replace, options);
        } else {
            self.write_loaded(form.rows, destination, replace, options);
        }
    }

    /// Asks for the credentials of the connection, as a page or a run does.
    fn request_read(&mut self, destination: PathBuf, replace: bool, options: ExportOptions) {
        let id = self.active_tab_id();
        let source = match self.table() {
            Some(tab) => {
                let Some(sql) = tab.read_sql(options.dialect) else {
                    self.status = Some(
                        if tab.structure.is_some() {
                            text::STRUCTURE_REFUSED
                        } else {
                            text::TABLE_TEXT_REFUSED
                        }
                        .to_owned(),
                    );
                    return;
                };
                Some((sql, None, Some(tab.connection)))
            }
            None => {
                let console = self.console();
                console.results.get(console.active).and_then(|result| {
                    console.statement_of(result).map(|sql| {
                        (
                            sql.to_owned(),
                            result.source.schema.clone(),
                            console.connection,
                        )
                    })
                })
            }
        };
        let Some((sql, schema, Some(connection))) = source else {
            return;
        };
        let parameters = if self.table().is_none() {
            let console = self.console();
            console
                .results
                .get(console.active)
                .map(|result| result.source.parameters.clone())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let read = ExportRead {
            sql,
            parameters,
            schema,
            destination,
            replace,
            options,
        };
        self.authorize(connection, super::auth::Use::Export { console: id, read });
    }

    /// Creates the file and starts the read. The file waits for the credentials, so a
    /// refused password leaves nothing on the disk.
    pub(super) fn start_read(&mut self, id: ConsoleId, read: ExportRead) {
        let ExportRead {
            sql,
            parameters,
            schema,
            destination,
            replace,
            options,
        } = read;
        let writer = match ExportWriter::create(&destination, options) {
            Ok(writer) => writer,
            Err(error) => {
                if let Some((phase, _)) = self.tab_run(id) {
                    *phase = Phase::Idle;
                }
                self.status = Some(text::export_failed(&error.to_string()));
                return;
            }
        };
        let (Some(manager), true) = (&self.runtime.manager, self.tab_exists(id)) else {
            writer.discard();
            return;
        };
        let run = RunOptions {
            manual: false,
            schema,
            only_schema: false,
            row_cap: None,
            export: Some(writer.clone()),
            stream: false,
            continue_on_error: false,
            hold_transaction: false,
            untimed: false,
            parameters,
            live: false,
            skip_audit: false,
            copy_input: None,
            row_limit: None,
            row_limit_unattended: false,
        };
        let execution = manager.run(id, vec![sql], run);
        if let Some((phase, clock)) = self.tab_run(id) {
            *phase = Phase::Waiting;
            clock.start();
        }
        self.background.exports.start(ExportRun {
            console: id,
            destination,
            replace,
            writer,
            work: Work::Reading(execution),
            failure: None,
        });
    }

    fn tab_exists(&self, id: ConsoleId) -> bool {
        self.tabs.tables.iter().any(|tab| tab.id == id)
            || self.tabs.consoles.iter().any(|console| console.id == id)
    }

    fn write_loaded(
        &mut self,
        choice: RowChoice,
        destination: PathBuf,
        replace: bool,
        options: ExportOptions,
    ) {
        let id = self.active_tab_id();
        let console = self.console();
        let index = console.active;
        let Some(result) = self.active_result() else {
            return;
        };
        let table = &result.table;
        let selection = result
            .view
            .selection(table)
            .filter(|_| choice == RowChoice::Selection);
        // A file of the whole result has all the columns in the order of the database.
        // A selection has the columns of the view, in view order.
        let picked = selection
            .filter(|_| !table.layout.is_plain_order())
            .map(|range| table.view_columns(range.left, range.right));
        let (rows, columns) = selection
            .map_or((0..table.rows.len(), 0..table.columns.len()), |range| {
                (range.top..range.bottom + 1, range.left..range.right + 1)
            });
        let names = match &picked {
            Some(picked) => picked
                .iter()
                .map(|column| table.columns[*column].clone())
                .collect(),
            None => table.columns[columns.clone()].to_vec(),
        };
        let writer = match ExportWriter::create(&destination, options) {
            Ok(writer) => writer,
            Err(error) => {
                self.status = Some(text::export_failed(&error.to_string()));
                return;
            }
        };
        writer.start(&names);
        if let Some((phase, clock)) = self.tab_run(id) {
            *phase = Phase::Running;
            clock.start();
        }
        self.background.exports.start(ExportRun {
            console: id,
            destination,
            replace,
            writer,
            work: Work::Writing {
                result: index,
                rows,
                columns,
                picked,
            },
            failure: None,
        });
    }

    /// Returns true when an export has rows of the grid to write.
    pub(super) fn exports_have_work(&self) -> bool {
        self.background.exports.has_writes()
    }

    /// Writes rows of the grid until the deadline.
    pub(super) fn continue_exports(&mut self, deadline: Instant) {
        for index in (0..self.background.exports.len()).rev() {
            if self.write_slice(index, deadline) {
                let run = self.background.exports.remove(index);
                self.end_export(run, ExecutionEnd::Completed, None);
            }
        }
    }

    /// Returns true at the end of the rows of one export.
    fn write_slice(&mut self, index: usize, deadline: Instant) -> bool {
        let run = self.background.exports.run_mut(index);
        let Work::Writing {
            result,
            rows,
            columns,
            picked,
        } = &mut run.work
        else {
            return false;
        };
        let Some(source) = result_in(&self.tabs, run.console, *result) else {
            run.failure = Some(text::EXPORT_RESULT_CLOSED.to_owned());
            return true;
        };
        for row in rows.by_ref() {
            let written = match picked {
                Some(picked) => source
                    .table
                    .cells_of(row, picked)
                    .map(|cells| run.writer.write_row(cells.into_iter())),
                None => source
                    .table
                    .cells_in(row, columns)
                    .map(|cells| run.writer.write_row(cells)),
            };
            let Some(written) = written else {
                run.failure = Some(text::EXPORT_RESULT_CLOSED.to_owned());
                return true;
            };
            if !written {
                return true;
            }
            if Instant::now() >= deadline {
                break;
            }
        }
        rows.start >= rows.end
    }

    /// Takes an event of an export. It returns false for any other event, and the
    /// tab never sees these events, so its results stay on the grid.
    pub(super) fn on_export_event(&mut self, event: &ExecEvent) -> bool {
        let Some(execution) = event.execution() else {
            return false;
        };
        let reading = |run: &ExportRun| matches!(run.work, Work::Reading(id) if id == execution);
        let Some(index) = self.background.exports.position(reading) else {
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
            ExecEvent::StatementFinished {
                status: StatementStatus::Error(message),
                ..
            } => self.background.exports.run_mut(index).failure = Some(message.clone()),
            ExecEvent::ConfirmClose { console, .. } => {
                self.on_signal(*console, Signal::ConfirmClose);
            }
            ExecEvent::ExecutionFinished { end, message, .. } => {
                let run = self.background.exports.remove(index);
                self.end_export(run, *end, message.clone());
            }
            _ => {}
        }
        true
    }

    /// Stops a write of grid rows. It returns false for a tab without one.
    pub(super) fn stop_export(&mut self, id: ConsoleId) -> bool {
        let writing =
            |run: &ExportRun| run.console == id && matches!(run.work, Work::Writing { .. });
        let Some(index) = self.background.exports.position(writing) else {
            return false;
        };
        let run = self.background.exports.remove(index);
        self.end_export(run, ExecutionEnd::Stopped, None);
        true
    }

    fn end_export(&mut self, mut run: ExportRun, end: ExecutionEnd, message: Option<String>) {
        let id = run.console;
        if let Some((phase, clock)) = self.tab_run(id) {
            *phase = Phase::Idle;
            clock.finish(end);
        }
        self.note_long_run(id);
        run.writer.seal();
        let failure = run
            .failure
            .take()
            .or(message)
            .or_else(|| run.writer.error());
        let closing = self
            .console_by_id(id)
            .is_some_and(|console| console.closing);
        match rules::ending(closing, end, failure.as_deref(), run.writer.rows()) {
            Ending::Discard => run.writer.discard(),
            Ending::Promote => self.promote_export(run),
            Ending::Refused(message) => {
                run.writer.discard();
                self.status = Some(message);
            }
            Ending::AskAboutPart => self.ask_about_part(run, failure.as_deref()),
        }
        self.on_signal(
            id,
            Signal::ExecutionFinished {
                schema_changed: false,
            },
        );
    }

    /// Gives the file its final name. After a failure, a question keeps the rows: the
    /// first option tries again and changes no other file, so `Esc` loses nothing.
    fn promote_export(&mut self, run: ExportRun) {
        let result = if run.replace {
            run.writer.promote(&run.destination)
        } else {
            run.writer.promote_new(&run.destination)
        };
        let path = shown_path(&run.destination);
        let error = match result {
            Ok(()) => {
                let mut status = text::export_done(run.writer.rows(), &path);
                for warning in run.writer.warnings() {
                    status.push(' ');
                    status.push_str(&warning);
                }
                self.status = Some(status);
                return;
            }
            Err(error) => error,
        };
        let appeared = !run.replace && error.kind() == std::io::ErrorKind::AlreadyExists;
        let reason = (!appeared).then(|| error.to_string());
        let body = text::export_not_saved(run.writer.rows(), &path, reason.as_deref());
        let id = run.console;
        let mut options = vec![(text::OPTION_RETRY, DialogAction::ExportKeep(id))];
        if appeared {
            options.push((
                text::OPTION_EXPORT_REPLACE,
                DialogAction::ExportReplacePart(id),
            ));
        }
        options.push((text::OPTION_EXPORT_DELETE, DialogAction::ExportDelete(id)));
        self.background.exports.ask(run);
        self.show_dialog(text::TITLE_EXPORT_NOT_SAVED, body, options);
    }

    /// The first option keeps the partial file, so `Esc` deletes nothing. It keeps the
    /// choice of the start: a file that another program wrote during the export stays.
    fn ask_about_part(&mut self, run: ExportRun, failure: Option<&str>) {
        let id = run.console;
        let body = text::export_part(run.writer.rows(), failure, run.replace);
        self.background.exports.ask(run);
        self.show_dialog(
            text::TITLE_EXPORT_PART,
            body,
            vec![
                (text::OPTION_EXPORT_KEEP, DialogAction::ExportKeep(id)),
                (text::OPTION_EXPORT_DELETE, DialogAction::ExportDelete(id)),
            ],
        );
    }

    pub(super) fn keep_export(&mut self, id: ConsoleId) {
        if let Some(run) = self.background.exports.take_answered(id) {
            self.promote_export(run);
        }
        self.continue_exit_after_export();
    }

    /// The user chose to replace the file that appeared during the export.
    pub(super) fn replace_with_export(&mut self, id: ConsoleId) {
        if let Some(mut run) = self.background.exports.take_answered(id) {
            run.replace = true;
            self.promote_export(run);
        }
        self.continue_exit_after_export();
    }

    pub(super) fn delete_export(&mut self, id: ConsoleId) {
        if let Some(run) = self.background.exports.take_answered(id) {
            run.writer.discard();
            self.status = Some(text::EXPORT_DELETED.to_owned());
        }
        self.continue_exit_after_export();
    }

    /// A quit that waited for the question of an export goes on after the answer.
    fn continue_exit_after_export(&mut self) {
        if self.exiting {
            self.continue_exit();
        }
    }

    pub(super) fn is_exporting(&self, id: ConsoleId) -> bool {
        self.background.exports.running(id).is_some()
    }

    /// Returns the progress of the tab on screen for the hint row.
    pub(super) fn export_progress(&self) -> Option<String> {
        let run = self.background.exports.running(self.active_tab_id())?;
        Some(text::export_progress(
            run.writer.rows(),
            &shown_path(&run.destination),
            self.shown_key(Action::Stop).as_deref(),
        ))
    }
}
