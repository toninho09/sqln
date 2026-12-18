//! Coordination of pending table changes, review, authorization, and safe close.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Position;

mod rules;

use super::auth::Use;
use super::{App, DialogAction};
use crate::console::Phase;
use crate::data_edit::{DeleteToggle, Job, Outcome, Restore, SavedRow, keeps_number};
use crate::edit_form::{Body, EditForm};
use crate::exec::{ConnectionId, ConsoleId, ExecEvent, ExecutionEnd};
use crate::grid::paste::{PasteError, parse as parse_tsv};
use crate::grid::{Value, hex, parse_hex};
use crate::input::{Action, Chord, Lookup, Region};
use crate::mask::ColumnMask;
use crate::sql::literal::is_number;
use crate::table::{EditAfter, TableFocus};
use crate::ui::text;
use crate::ui::wrap::WrappedText;

/// The value that the cell form gives back.
enum CellValue {
    Text(String),
    Binary(Vec<u8>),
}

/// The decision of a press of the buttons of the cell form.
enum EditPress {
    Review {
        id: ConsoleId,
        apply: bool,
    },
    Cancel(ConsoleId),
    Set {
        id: ConsoleId,
        row: usize,
        col: usize,
        value: Option<CellValue>,
    },
    Note(String),
}

fn paste_error_text(error: PasteError) -> &'static str {
    match error {
        PasteError::Empty => text::EDIT_PASTE_EMPTY,
        PasteError::TooLarge => text::EDIT_PASTE_TOO_LARGE,
        PasteError::BadQuote => text::EDIT_PASTE_BAD_QUOTE,
    }
}

impl App {
    /// True when the connection of the table tab is not read only and its source edits
    /// rows in a transaction.
    fn table_writable(&self) -> bool {
        self.table().is_some_and(|tab| {
            !self.is_read_only(tab.connection)
                && self.connection(tab.connection).is_some_and(|connection| {
                    connection.capabilities.data_edit && connection.capabilities.transactions
                })
        })
    }

    /// The reason that blocks every edit of a table that has a hidden column: the grid
    /// holds `********`, so a write or a key of a `WHERE` would use the wrong value. The
    /// mask that produced the rows counts, as Hide columns can change while the grid is
    /// open, and so does the current one, which hides the column at the next read.
    pub(super) fn masked_refusal(&self) -> Option<String> {
        let tab = self.table()?;
        let hidden_now = || {
            self.connection(tab.connection)
                .and_then(|connection| connection.definition())
                .and_then(|definition| ColumnMask::new(&definition.mask_columns))
                .is_some_and(|mask| {
                    tab.result
                        .table
                        .columns
                        .iter()
                        .any(|column| mask.hides(column))
                })
        };
        (tab.result.masked > 0 || hidden_now()).then(|| text::EDIT_MASKED.to_owned())
    }

    /// The reasons that block a new pending insert row.
    pub(super) fn new_row_refusal(&self) -> Option<String> {
        rules::new_row_refusal(self.table(), self.table_writable())
            .or_else(|| self.masked_refusal())
    }

    /// The reasons that block the delete mark of the row of the cursor.
    pub(super) fn delete_row_refusal(&self) -> Option<String> {
        rules::delete_row_refusal(self.table(), self.table_writable())
            .or_else(|| self.masked_refusal())
    }

    pub(super) fn edit_refusal(&self) -> Option<String> {
        rules::cell_refusal(self.table()?, self.table_writable()).or_else(|| self.masked_refusal())
    }

    pub(super) fn can_edit_cell(&self) -> bool {
        self.table().is_some() && self.edit_refusal().is_none()
    }

    pub(super) fn pending_edit_guard(&mut self) -> bool {
        if self.table().is_some_and(rules::has_pending) {
            self.status = Some(text::EDIT_RESOLVE.to_owned());
            return true;
        }
        false
    }

    pub(super) fn edit_cell(&mut self, null: bool) {
        if self.config_blocked() {
            return;
        }
        if let Some(reason) = self.edit_refusal() {
            self.status = Some(reason.to_owned());
            return;
        }
        let Some(tab) = self.table() else {
            self.status = Some(text::EDIT_UNAVAILABLE.to_owned());
            return;
        };
        let (id, connection, row, col) = (
            tab.id,
            tab.connection,
            tab.result.view.row,
            tab.result.view.col,
        );
        if tab.edit_metadata.is_none() {
            let Some(dialect) = self.connection(connection).map(|item| item.dialect) else {
                return;
            };
            let job = Job::Inspect {
                relation: tab.relation.clone(),
                dialect,
                refresh: false,
            };
            if let Some(tab) = self.tabs.tables.iter_mut().find(|tab| tab.id == id) {
                tab.edit_after = Some(EditAfter::Cell { row, col, null });
            }
            self.authorize(connection, Use::Edit { console: id, job });
        } else {
            self.open_cell_editor(id, row, col, null);
        }
    }

    /// Reads the primary key of the table on screen, so the marks of an auto-refresh
    /// match the rows by key. A read-only table reads the key too; a view matches by
    /// position.
    pub(super) fn read_refresh_key(&mut self) {
        let Some(tab) = self.table() else { return };
        if tab.is_busy()
            || tab.is_view
            || tab.structure.is_some()
            || tab.edit_uncertain
            || tab.edit_metadata.is_some()
            || tab.edit_execution.is_some()
        {
            return;
        }
        let Some(dialect) = self.dialect_of(tab.connection) else {
            return;
        };
        let (id, connection) = (tab.id, tab.connection);
        let job = Job::Inspect {
            relation: tab.relation.clone(),
            dialect,
            refresh: true,
        };
        if let Some(tab) = self.table_mut() {
            tab.edit_after = Some(EditAfter::Refresh);
        }
        self.authorize(connection, Use::Edit { console: id, job });
    }

    pub(super) fn revert_cell(&mut self) {
        if self.config_blocked() {
            return;
        }
        if let Some(reason) = self.edit_refusal() {
            self.status = Some(reason.to_owned());
            return;
        }
        let Some(tab) = self.table() else {
            self.status = Some(text::EDIT_UNAVAILABLE.to_owned());
            return;
        };
        let (id, row, col) = (tab.id, tab.result.view.row, tab.result.view.col);
        let budget = &self.runtime.budget;
        let Some(index) = self.tabs.tables.iter().position(|tab| tab.id == id) else {
            return;
        };
        let tab = &mut self.tabs.tables[index];
        match tab
            .result
            .edits
            .revert_cell(&mut tab.result.table, row, col, budget)
        {
            Ok(()) => {
                self.reset_table_search(index);
                self.status = Some(text::EDIT_CELL_REVERTED.to_owned());
            }
            Err(reason) => self.status = Some(reason.to_string()),
        }
    }

    pub(super) fn paste_grid_from_clipboard(&mut self) {
        let Some(place) = self.paste_place() else {
            return;
        };
        let Some(text) = self.clipboard.borrow_mut().paste() else {
            self.status = Some(text::EDIT_PASTE_EMPTY.to_owned());
            return;
        };
        self.paste_grid_at(place, &text);
    }

    pub(super) fn paste_grid(&mut self, text: &str) {
        let Some(place) = self.paste_place() else {
            return;
        };
        self.paste_grid_at(place, text);
    }

    /// The console, connection, and top-left cell of the block, or none after a refusal.
    fn paste_place(&mut self) -> Option<(ConsoleId, ConnectionId, (usize, usize))> {
        if self.config_blocked() {
            return None;
        }
        if let Some(reason) = self.edit_refusal() {
            self.status = Some(reason.to_owned());
            return None;
        }
        let Some(tab) = self.table() else {
            self.status = Some(text::EDIT_UNAVAILABLE.to_owned());
            return None;
        };
        if tab.focus != TableFocus::Grid || tab.result.search.is_some() {
            return None;
        }
        let anchor = tab.result.view.selection(&tab.result.table).map_or(
            (tab.result.view.row, tab.result.view.col),
            |range| {
                let left = tab.result.table.model_at(range.left).unwrap_or(range.left);
                (range.top, left)
            },
        );
        Some((tab.id, tab.connection, anchor))
    }

    fn paste_grid_at(
        &mut self,
        (id, connection, (row, col)): (ConsoleId, ConnectionId, (usize, usize)),
        text: &str,
    ) {
        let block = match parse_tsv(text) {
            Ok(block) => block,
            Err(reason) => {
                self.status = Some(paste_error_text(reason).to_owned());
                return;
            }
        };
        let Some(tab) = self.tabs.tables.iter().find(|tab| tab.id == id) else {
            return;
        };
        if tab.edit_metadata.is_none() {
            let Some(dialect) = self.connection(connection).map(|item| item.dialect) else {
                return;
            };
            let job = Job::Inspect {
                relation: tab.relation.clone(),
                dialect,
                refresh: false,
            };
            if let Some(tab) = self.tabs.tables.iter_mut().find(|tab| tab.id == id) {
                tab.edit_after = Some(EditAfter::Paste { row, col, block });
            }
            self.authorize(connection, Use::Edit { console: id, job });
        } else {
            self.apply_paste_grid(id, row, col, &block);
        }
    }

    fn apply_paste_grid(&mut self, id: ConsoleId, row: usize, col: usize, block: &[Vec<String>]) {
        let Some(index) = self.tabs.tables.iter().position(|tab| tab.id == id) else {
            return;
        };
        let Some(metadata) = self.tabs.tables[index].edit_metadata.clone() else {
            self.status = Some(text::EDIT_UNAVAILABLE.to_owned());
            return;
        };
        let budget = &self.runtime.budget;
        let result = {
            let tab = &mut self.tabs.tables[index];
            tab.result
                .edits
                .paste_block(&mut tab.result.table, &metadata, row, col, block, budget)
        };
        match result {
            Ok(0) => self.status = Some(text::EDIT_PASTE_UNCHANGED.to_owned()),
            Ok(cells) => {
                let height = block.len();
                let width = block.iter().map(Vec::len).max().unwrap_or(1);
                if let Some(tab) = self.tabs.tables.get_mut(index) {
                    tab.result.view.move_to(
                        row + height - 1,
                        col + width - 1,
                        &tab.result.table,
                        false,
                    );
                    tab.result.view.anchor = Some((row, col));
                }
                self.reset_table_search(index);
                self.status = Some(text::edit_pasted(cells));
            }
            Err(reason) => self.status = Some(reason.to_string()),
        }
    }

    /// Appends one pending insert row, after the metadata read when needed.
    pub(super) fn new_row(&mut self) {
        if self.config_blocked() {
            return;
        }
        if let Some(reason) = self.new_row_refusal() {
            self.status = Some(reason.to_owned());
            return;
        }
        let Some(tab) = self.table() else {
            self.status = Some(text::EDIT_UNAVAILABLE.to_owned());
            return;
        };
        let (id, connection) = (tab.id, tab.connection);
        if tab.edit_metadata.is_none() {
            let Some(dialect) = self.connection(connection).map(|item| item.dialect) else {
                return;
            };
            let job = Job::Inspect {
                relation: tab.relation.clone(),
                dialect,
                refresh: false,
            };
            if let Some(tab) = self.tabs.tables.iter_mut().find(|tab| tab.id == id) {
                tab.edit_after = Some(EditAfter::NewRow);
            }
            self.authorize(connection, Use::Edit { console: id, job });
        } else {
            self.append_new_row(id);
        }
    }

    fn append_new_row(&mut self, id: ConsoleId) {
        if self.table().is_none_or(|tab| tab.id != id) {
            return;
        }
        let budget = &self.runtime.budget;
        let Some(index) = self.tabs.tables.iter().position(|tab| tab.id == id) else {
            return;
        };
        let tab = &mut self.tabs.tables[index];
        match tab.result.edits.new_row(&mut tab.result.table, budget) {
            Ok(row) => {
                let col = tab.result.view.col;
                tab.result.view.move_to(row, col, &tab.result.table, false);
                self.reset_table_search(index);
                self.status = Some(text::EDIT_ROW_ADDED.to_owned());
            }
            Err(reason) => self.status = Some(reason.to_string()),
        }
    }

    /// Toggles the delete mark of the row of the cursor, after the metadata read when
    /// needed.
    pub(super) fn toggle_delete_row(&mut self) {
        if self.config_blocked() {
            return;
        }
        if let Some(reason) = self.delete_row_refusal() {
            self.status = Some(reason.to_owned());
            return;
        }
        let Some(tab) = self.table() else {
            self.status = Some(text::EDIT_UNAVAILABLE.to_owned());
            return;
        };
        let (id, connection, row) = (tab.id, tab.connection, tab.result.view.row);
        if tab.edit_metadata.is_none() {
            let Some(dialect) = self.connection(connection).map(|item| item.dialect) else {
                return;
            };
            let job = Job::Inspect {
                relation: tab.relation.clone(),
                dialect,
                refresh: false,
            };
            if let Some(tab) = self.tabs.tables.iter_mut().find(|tab| tab.id == id) {
                tab.edit_after = Some(EditAfter::Delete { row });
            }
            self.authorize(connection, Use::Edit { console: id, job });
        } else {
            self.toggle_delete_row_at(id, row);
        }
    }

    fn toggle_delete_row_at(&mut self, id: ConsoleId, row: usize) {
        if self.table().is_none_or(|tab| tab.id != id) {
            return;
        }
        let budget = &self.runtime.budget;
        let Some(index) = self.tabs.tables.iter().position(|tab| tab.id == id) else {
            return;
        };
        let tab = &mut self.tabs.tables[index];
        let result = tab
            .result
            .edits
            .toggle_delete(&mut tab.result.table, row, budget);
        let note = match result {
            Ok(DeleteToggle::Marked) => Some(text::EDIT_ROW_MARKED),
            Ok(DeleteToggle::Unmarked) => Some(text::EDIT_ROW_UNMARKED),
            Ok(DeleteToggle::RemovedInsert) => {
                let col = tab.result.view.col;
                let at = tab.result.view.row;
                tab.result.view.move_to(at, col, &tab.result.table, false);
                Some(text::EDIT_INSERT_REMOVED)
            }
            Err(reason) => {
                self.status = Some(reason.to_string());
                None
            }
        };
        if let Some(note) = note {
            self.reset_table_search(index);
            self.status = Some(note.to_owned());
        }
    }

    /// A new search reads the new values instead of retaining old matches.
    fn reset_table_search(&mut self, index: usize) {
        let tab = &mut self.tabs.tables[index];
        if let Some(search) = &mut tab.result.search {
            let query = search.query().to_owned();
            *search = crate::grid::RowSearch::new((tab.result.view.row, tab.result.view.col));
            search.push_str(&query);
        }
    }

    fn open_cell_editor(&mut self, id: ConsoleId, row: usize, col: usize, null: bool) {
        let Some(tab) = self.table().filter(|tab| tab.id == id) else {
            return;
        };
        let Some(metadata) = &tab.edit_metadata else {
            return;
        };
        let Some(values) = tab.result.table.rows.get(row) else {
            return;
        };
        let check = if tab.result.edits.is_insert(row) {
            metadata.editable_insert(&tab.result.table.columns, col)
        } else {
            metadata.editable(&tab.result.table.columns, values, col)
        };
        if let Err(reason) = check {
            self.status = Some(reason.to_string());
            return;
        }
        if null {
            self.set_cell_value(id, row, col, None);
            return;
        }
        let cell = values.get(col);
        let binary = metadata.binary(col) || matches!(cell, Some(Value::Binary(_)));
        let value = if binary {
            match cell {
                Some(Value::Binary(bytes)) => hex(bytes.bytes()),
                _ => String::new(),
            }
        } else {
            values.text(col).unwrap_or_default()
        };
        let title = format!(
            "{} · {}.{}",
            text::EDIT_TITLE,
            tab.label(),
            tab.result.table.columns[col]
        );
        let mut editor = self.new_editor(&value, metadata.dialect);
        if binary {
            editor.use_hex_text(&value);
        } else {
            editor.use_literal_text(&value);
        }
        self.modals.edit_form = Some(EditForm {
            console: id,
            title,
            body: Body::Cell {
                row,
                col,
                editor: Box::new(editor),
                hex: binary,
                hex_supported: binary,
            },
            focus: 0,
            keys: Vec::new(),
            note: None,
            format_key: self.shown_key(Action::FormatSql),
        });
    }

    fn set_cell_value(
        &mut self,
        id: ConsoleId,
        row: usize,
        col: usize,
        value: Option<CellValue>,
    ) -> bool {
        let budget = &self.runtime.budget;
        let Some(index) = self.tabs.tables.iter().position(|tab| tab.id == id) else {
            return false;
        };
        let tab = &self.tabs.tables[index];
        let insert = tab.result.edits.is_insert(row);
        let result = (|| {
            let metadata = tab.edit_metadata.as_ref().ok_or(text::EDIT_UNAVAILABLE)?;
            let values = tab.result.table.rows.get(row).ok_or(text::EDIT_NO_CELL)?;
            if insert {
                metadata
                    .editable_insert(&tab.result.table.columns, col)
                    .map_err(|error| error.to_string())?;
            } else {
                metadata
                    .editable(&tab.result.table.columns, values, col)
                    .map_err(|error| error.to_string())?;
            }
            if value.is_none() && !metadata.table.columns[col].nullable {
                return Err(text::EDIT_NOT_NULL.to_owned());
            }
            Ok(())
        })();
        if let Err(reason) = result {
            self.edit_error(reason);
            return false;
        }
        let tab = &mut self.tabs.tables[index];
        // A number follows the column in a NULL cell or a pending insert row, and
        // the shape of the cell otherwise.
        let number_column = if insert {
            tab.edit_metadata
                .as_ref()
                .is_some_and(|metadata| metadata.numeric(col))
        } else {
            keeps_number(
                tab.edit_metadata.as_ref(),
                tab.result.table.rows[row].get(col).as_ref(),
                col,
            )
        };
        let value = match &value {
            None => Value::Null,
            Some(CellValue::Binary(bytes)) => Value::binary(bytes),
            Some(CellValue::Text(text)) if number_column && is_number(text) => Value::Number(text),
            Some(CellValue::Text(text)) => Value::Text(text),
        };
        let result = if tab.result.edits.is_insert(row) {
            tab.result
                .edits
                .set_insert(&mut tab.result.table, row, col, value, budget)
        } else {
            tab.result
                .edits
                .set(&mut tab.result.table, row, col, value, budget)
        };
        match result {
            Ok(()) => {
                // A new search reads the new values instead of retaining old matches.
                if let Some(search) = &mut tab.result.search {
                    let query = search.query().to_owned();
                    *search = crate::grid::RowSearch::new((row, col));
                    search.push_str(&query);
                }
                true
            }
            Err(reason) => {
                self.edit_error(reason.to_string());
                false
            }
        }
    }

    fn edit_error(&mut self, reason: String) {
        if let Some(form) = &mut self.modals.edit_form {
            form.note = Some(reason);
        } else {
            self.status = Some(reason);
        }
    }

    pub(super) fn review_edits(&mut self) {
        let Some(tab) = self.table() else { return };
        if tab.is_busy() || tab.edit_uncertain || tab.result.edits.is_empty() {
            self.status = Some(
                if tab.edit_uncertain {
                    text::EDIT_COMMIT_UNKNOWN
                } else {
                    text::EDIT_NO_CHANGES
                }
                .to_owned(),
            );
            return;
        }
        let Some(metadata) = tab.edit_metadata.clone() else {
            return;
        };
        let id = tab.id;
        let changes = tab.result.edits.changes();
        self.start_edit_job(id, Job::Review { metadata, changes });
    }

    fn request_apply_edits(&mut self, id: ConsoleId) {
        let Some(index) = self.tabs.tables.iter().position(|tab| tab.id == id) else {
            return;
        };
        if self.tabs.tables[index].edit_uncertain
            || self.tabs.tables[index].is_busy()
            || self.config_blocked()
        {
            return;
        }
        let connection = self.tabs.tables[index].connection;
        if self.is_read_only(connection) {
            self.status = Some(text::EDIT_UNAVAILABLE.to_owned());
            return;
        }
        self.modals.edit_form = None;
        if let Some(item) = self
            .connection(connection)
            .filter(|item| item.is_production())
        {
            let body = text::edit_production(&self.tabs.tables[index].label(), item.plain_name());
            self.show_dialog(
                text::EDIT_REVIEW,
                body,
                vec![
                    (text::OPTION_CANCEL, DialogAction::CancelEdits(id)),
                    (text::EDIT_APPLY, DialogAction::ApplyEdits(id)),
                ],
            );
        } else {
            self.apply_edits(id);
        }
    }

    pub(super) fn apply_edits(&mut self, id: ConsoleId) {
        if self.config_blocked() {
            self.cancel_edits(id);
            return;
        }
        let Some(tab) = self.tabs.tables.iter().find(|tab| tab.id == id) else {
            return;
        };
        if tab.is_busy() || tab.edit_uncertain || self.is_read_only(tab.connection) {
            return;
        }
        let Some(metadata) = tab.edit_metadata.clone() else {
            return;
        };
        let changes = tab.result.edits.changes();
        if changes.is_empty() {
            return;
        }
        let connection = tab.connection;
        let snapshot =
            |index: usize| {
                tab.result
                    .edits
                    .rows
                    .get(&index)
                    .map(|pending| pending.current.clone())
                    .or_else(|| {
                        tab.result.table.rows.get(index).and_then(|row| {
                            SavedRow::reserve(row.clone(), &self.runtime.budget).ok()
                        })
                    })
            };
        let restore = snapshot(tab.result.view.row).map(|cursor| Restore {
            view: tab.result.view,
            cursor,
            anchor: tab.result.view.anchor.and_then(|(row, _)| snapshot(row)),
            columns: tab.result.table.columns.clone(),
            primary: metadata.table.primary.clone(),
        });
        if let Some(tab) = self.tabs.tables.iter_mut().find(|tab| tab.id == id) {
            tab.edit_restore = restore;
        }
        self.authorize(
            connection,
            Use::Edit {
                console: id,
                job: Job::Apply { metadata, changes },
            },
        );
    }

    pub(super) fn start_edit_job(&mut self, id: ConsoleId, job: Job) {
        let Some(index) = self.tabs.tables.iter().position(|tab| tab.id == id) else {
            return;
        };
        let review = matches!(&job, Job::Review { .. });
        let refresh = matches!(&job, Job::Inspect { refresh: true, .. });
        if self.tabs.tables[index].edit_uncertain
            || (!review && !refresh && self.is_read_only(self.tabs.tables[index].connection))
        {
            self.tabs.tables[index].phase = Phase::Idle;
            self.tabs.tables[index].edit_close = false;
            self.exiting = false;
            self.status = Some(text::EDIT_UNAVAILABLE.to_owned());
            return;
        }
        let Some(manager) = &self.runtime.manager else {
            return;
        };
        let tab = &mut self.tabs.tables[index];
        let execution = manager.edit(id, job);
        tab.edit_execution = Some(execution);
        tab.phase = Phase::Waiting;
        tab.run.start();
    }

    pub(super) fn on_edit_event(&mut self, event: &mut ExecEvent) -> bool {
        let Some(id) = event.console() else {
            return false;
        };
        let Some(index) = self.tabs.tables.iter().position(|tab| tab.id == id) else {
            return matches!(event, ExecEvent::EditFinished { .. });
        };
        let Some(execution) = self.tabs.tables[index].edit_execution else {
            return matches!(event, ExecEvent::EditFinished { .. });
        };
        if event.execution() != Some(execution) {
            return false;
        }
        match event {
            ExecEvent::Started { .. } => self.tabs.tables[index].phase = Phase::Running,
            ExecEvent::EditFinished { result, .. } => {
                let result = std::mem::replace(
                    result,
                    Err(crate::data_edit::Failure {
                        message: String::new(),
                        uncertain: false,
                    }),
                );
                let can_show_review = self.table_index() == Some(index)
                    && !self.modal_is_open()
                    && self.modals.form.is_none();
                let tab = &mut self.tabs.tables[index];
                tab.edit_execution = None;
                tab.phase = Phase::Idle;
                tab.run.finish(if result.is_ok() {
                    ExecutionEnd::Completed
                } else {
                    ExecutionEnd::Failed
                });
                match result {
                    Ok(Outcome::Metadata(metadata)) => {
                        tab.edit_metadata = Some(*metadata);
                        match tab.edit_after.take() {
                            Some(EditAfter::Cell { row, col, null }) => {
                                self.open_cell_editor(id, row, col, null);
                            }
                            Some(EditAfter::NewRow) => self.append_new_row(id),
                            Some(EditAfter::Delete { row }) => {
                                self.toggle_delete_row_at(id, row);
                            }
                            Some(EditAfter::Paste { row, col, block }) => {
                                self.apply_paste_grid(id, row, col, &block);
                            }
                            Some(EditAfter::Refresh) | None => {}
                        }
                    }
                    Ok(Outcome::Review(contents)) => {
                        if can_show_review {
                            self.modals.edit_form = Some(EditForm {
                                console: id,
                                title: format!("{} · {}", text::EDIT_REVIEW, tab.label()),
                                body: Body::Review {
                                    contents: Box::new(WrappedText::new(contents)),
                                    scroll: 0,
                                },
                                focus: 0,
                                keys: Vec::new(),
                                note: None,
                                format_key: None,
                            });
                        } else {
                            tab.edit_close = false;
                            self.exiting = false;
                            self.status = Some(text::EDIT_REVIEW_AGAIN.to_owned());
                        }
                    }
                    Ok(Outcome::Applied) => {
                        tab.result.edits = Default::default();
                        self.status = Some(text::EDIT_SAVED.to_owned());
                        let close = tab.edit_close;
                        tab.edit_close = false;
                        if close {
                            self.close_table(index);
                            if self.exiting {
                                self.continue_exit();
                            }
                        } else {
                            tab.pending = true;
                            tab.edit_reload = true;
                            if self.table_index() == Some(index) {
                                self.reload_saved_table();
                            }
                        }
                    }
                    // The key read of an auto-refresh changes nothing, so its failure
                    // says nothing.
                    Err(_) if matches!(tab.edit_after, Some(EditAfter::Refresh)) => {
                        tab.edit_after = None;
                    }
                    Err(error) => {
                        tab.edit_restore = None;
                        tab.edit_uncertain = error.uncertain;
                        tab.edit_after = None;
                        tab.edit_close = false;
                        self.exiting = false;
                        self.status =
                            Some(format!("{} {}", error.message, text::EDIT_KEEP_PENDING));
                    }
                }
            }
            ExecEvent::ExecutionFinished { message, .. } => {
                let tab = &mut self.tabs.tables[index];
                tab.edit_execution = None;
                tab.edit_after = None;
                tab.edit_restore = None;
                tab.phase = Phase::Idle;
                tab.edit_close = false;
                tab.run.finish(ExecutionEnd::Failed);
                self.exiting = false;
                self.status = Some(
                    message
                        .take()
                        .unwrap_or_else(|| text::EDIT_STOPPED.to_owned()),
                );
            }
            _ => {}
        }
        true
    }

    pub(super) fn discard_edits(&mut self, id: ConsoleId) {
        let budget = &self.runtime.budget;
        let Some(index) = self.tabs.tables.iter().position(|tab| tab.id == id) else {
            return;
        };
        let tab = &mut self.tabs.tables[index];
        if tab.is_busy() {
            self.status = Some(text::TABLE_BUSY.to_owned());
            return;
        }
        match tab.result.edits.discard(&mut tab.result.table, budget) {
            Err(reason) => self.status = Some(reason.to_string()),
            Ok(()) => {
                // The removed rows of an insert can hold the cursor or the selection.
                let (at, col) = (tab.result.view.row, tab.result.view.col);
                tab.result.view.move_to(at, col, &tab.result.table, false);
                tab.result.search = None;
                tab.edit_restore = None;
                let reload = tab.edit_uncertain;
                tab.edit_uncertain = false;
                tab.edit_metadata = None;
                let close = tab.edit_close;
                tab.edit_close = false;
                if close {
                    self.close_table(index);
                    if self.exiting {
                        self.continue_exit();
                    }
                } else if reload {
                    tab.pending = true;
                    if self.table_index() == Some(index) {
                        self.reload_saved_table();
                    }
                }
            }
        }
    }

    pub(super) fn cancel_edits(&mut self, id: ConsoleId) {
        self.modals.edit_form = None;
        self.exiting = false;
        if let Some(tab) = self.tabs.tables.iter_mut().find(|tab| tab.id == id) {
            tab.edit_close = false;
        }
    }

    pub(super) fn confirm_discard_edits(&mut self) {
        let Some(tab) = self.table() else { return };
        self.show_dialog(
            text::EDIT_REVIEW,
            text::EDIT_DISCARD_QUESTION.to_owned(),
            vec![
                (text::OPTION_CANCEL, DialogAction::CancelEdits(tab.id)),
                (text::EDIT_DISCARD, DialogAction::DiscardEdits(tab.id)),
            ],
        );
    }

    pub(super) fn edit_close_guard(&mut self, index: usize) -> bool {
        let tab = &self.tabs.tables[index];
        if tab.edit_execution.is_some() || (tab.is_busy() && !tab.result.edits.is_empty()) {
            self.status = Some(text::TABLE_BUSY.to_owned());
            self.exiting = false;
            return true;
        }
        if tab.result.edits.is_empty() {
            return false;
        }
        let id = tab.id;
        let uncertain = tab.edit_uncertain;
        let body = format!(
            "{}\n{}",
            tab.label(),
            if uncertain {
                text::EDIT_COMMIT_UNKNOWN
            } else {
                text::EDIT_CLOSE_QUESTION
            }
        );
        self.tabs.tables[index].edit_close = true;
        let mut options = vec![(text::OPTION_CANCEL, DialogAction::CancelEdits(id))];
        if !uncertain {
            options.push((text::EDIT_APPLY, DialogAction::ReviewEdits(id)));
        }
        options.push((text::EDIT_DISCARD, DialogAction::DiscardEdits(id)));
        self.show_dialog(text::EDIT_REVIEW, body, options);
        true
    }

    pub(super) fn on_edit_key(&mut self, key: KeyEvent) {
        let Some(form) = &self.modals.edit_form else {
            return;
        };
        let id = form.console;
        if key.code == KeyCode::Esc && !form.keys.is_empty() {
            if let Some(form) = self.modals.edit_form.as_mut() {
                form.keys.clear();
            }
            return;
        }
        let review = matches!(form.body, Body::Review { .. });
        if key.code == KeyCode::Esc
            && let Some(form) = self.modals.edit_form.as_mut()
            && let Body::Cell { editor, .. } = &mut form.body
            && editor.search().is_some()
        {
            editor.on_key(key, None);
            return;
        }
        let Some(form) = self.modals.edit_form.as_ref() else {
            return;
        };
        let escape = key.code == KeyCode::Esc
            && match &form.body {
                Body::Cell { editor, .. } => !self.vim() || !editor.is_inserting(),
                _ => true,
            };
        if escape {
            self.cancel_edits(id);
            return;
        }
        if key.code == KeyCode::Tab || key.code == KeyCode::BackTab {
            let count = if review { 3 } else { 5 };
            if let Some(form) = self.modals.edit_form.as_mut() {
                form.focus = crate::cycle::step(form.focus, count, key.code == KeyCode::Tab);
            }
            return;
        }
        if key.code == KeyCode::F(2)
            || (key.code == KeyCode::Char('s') && key.modifiers.contains(KeyModifiers::CONTROL))
        {
            self.edit_button(1);
            return;
        }
        if key.code == KeyCode::Enter && form.focus > 0 {
            self.edit_button(form.focus);
            return;
        }
        if let Some(form) = &mut self.modals.edit_form {
            match &mut form.body {
                Body::Cell {
                    editor,
                    hex,
                    hex_supported,
                    ..
                } if form.focus == 0 => {
                    let text_key = editor.is_inserting()
                        && (key.modifiers - KeyModifiers::SHIFT).is_empty()
                        && matches!(key.code, KeyCode::Char(_));
                    if text_key && form.keys.is_empty() {
                        editor.on_key(key, None);
                    } else {
                        let mut keys = std::mem::take(&mut form.keys);
                        keys.push(Chord::from_event(key));
                        let lookup = match self.config.keymap.sequence(Region::Editor, &keys) {
                            Lookup::None => self.config.keymap.sequence(Region::Global, &keys),
                            found => found,
                        };
                        match lookup {
                            Lookup::Action(Action::FormatSql) => {
                                if *hex {
                                    *hex = false;
                                    form.note = None;
                                } else if *hex_supported {
                                    *hex = true;
                                    form.note = None;
                                } else {
                                    form.note = editor.format_json().err().map(str::to_owned);
                                }
                            }
                            Lookup::Action(action) => editor.on_command(action, None),
                            Lookup::Sequence => form.keys = keys,
                            Lookup::None => editor.on_key(key, None),
                        }
                    }
                }
                Body::Review { scroll, .. } => match key.code {
                    KeyCode::Down => *scroll = scroll.saturating_add(1),
                    KeyCode::Up => *scroll = scroll.saturating_sub(1),
                    KeyCode::PageDown => *scroll = scroll.saturating_add(10),
                    KeyCode::PageUp => *scroll = scroll.saturating_sub(10),
                    _ => {}
                },
                _ => {}
            }
        }
    }

    fn edit_button(&mut self, button: usize) {
        if button == 4 {
            if let Some(form) = &mut self.modals.edit_form {
                let mut note = None;
                if let Body::Cell {
                    editor,
                    hex,
                    hex_supported,
                    ..
                } = &mut form.body
                {
                    if *hex {
                        *hex = false;
                    } else if *hex_supported {
                        *hex = true;
                    } else {
                        note = editor.format_json().err().map(str::to_owned);
                    }
                }
                form.note = note;
            }
            return;
        }
        let press = match &self.modals.edit_form {
            None => return,
            Some(form) => match &form.body {
                Body::Review { .. } => EditPress::Review {
                    id: form.console,
                    apply: button == 1,
                },
                Body::Cell {
                    row,
                    col,
                    editor,
                    hex,
                    ..
                } => {
                    let id = form.console;
                    let (row, col) = (*row, *col);
                    if button == 3 {
                        EditPress::Cancel(id)
                    } else if button == 1 {
                        let value = editor.text();
                        if *hex {
                            match parse_hex(&value) {
                                Ok(bytes) => EditPress::Set {
                                    id,
                                    row,
                                    col,
                                    value: Some(CellValue::Binary(bytes)),
                                },
                                Err(error) => {
                                    EditPress::Note(text::edit_hex_error(error.index, error.reason))
                                }
                            }
                        } else {
                            EditPress::Set {
                                id,
                                row,
                                col,
                                value: Some(CellValue::Text(value)),
                            }
                        }
                    } else {
                        EditPress::Set {
                            id,
                            row,
                            col,
                            value: None,
                        }
                    }
                }
            },
        };
        match press {
            EditPress::Review { id, apply } => {
                if apply {
                    self.request_apply_edits(id);
                } else {
                    self.cancel_edits(id);
                }
            }
            EditPress::Cancel(id) => self.cancel_edits(id),
            EditPress::Set {
                id,
                row,
                col,
                value,
            } => {
                if self.set_cell_value(id, row, col, value) {
                    self.modals.edit_form = None;
                }
            }
            EditPress::Note(message) => self.edit_error(message),
        }
    }

    /// Opens the editor of the cell that the value window shows.
    pub(crate) fn edit_overlay_cell(&mut self, cell: super::CellRef) {
        if let Some(index) = self
            .tabs
            .tables
            .iter()
            .position(|tab| tab.id == cell.console)
        {
            let tab = &mut self.tabs.tables[index];
            let table = &tab.result.table;
            tab.result.view.move_to(cell.row, cell.col, table, false);
        }
        self.edit_cell(false);
    }

    pub(super) fn on_edit_mouse(&mut self, mouse: MouseEvent) {
        if let Some(form) = &mut self.modals.edit_form
            && let Body::Cell { editor, .. } = &mut form.body
            && editor.dragging_scrollbar()
        {
            editor.on_mouse(mouse);
            return;
        }
        let position = Position::new(mouse.column, mouse.row);
        if mouse.kind == MouseEventKind::Down(MouseButton::Left)
            && self.view.layout.edit.controls.contains(position)
        {
            if let Some((button, _)) = self
                .view
                .layout
                .edit
                .buttons
                .iter()
                .find(|(_, rect)| rect.contains(position))
            {
                self.edit_button(*button);
            }
            return;
        }
        if let Some(form) = &mut self.modals.edit_form {
            match &mut form.body {
                Body::Cell { editor, .. } if self.view.layout.edit.contents.contains(position) => {
                    form.focus = 0;
                    editor.on_mouse(mouse);
                }
                Body::Review { scroll, .. } => match mouse.kind {
                    MouseEventKind::ScrollDown => *scroll = scroll.saturating_add(3),
                    MouseEventKind::ScrollUp => *scroll = scroll.saturating_sub(3),
                    _ => {}
                },
                _ => {}
            }
        }
    }
}
