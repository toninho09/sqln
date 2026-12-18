//! Transfer of rows to a table of another connection, in its own tab.

use crossterm::event::{KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Position;

use super::auth::Use;
use super::tables::{Screen, Tab};
use super::{App, DialogAction};
use crate::catalog::RelationRef;
use crate::compare::sql::transfer_columns_sql;
use crate::exec::{ConnectionId, ConsoleId, RunOptions};
use crate::input::Action;
use crate::table_sql;
use crate::transfer_form::{Field, Request, Source, Target, TransferForm};
use crate::transfer_tab::{TransferRead, TransferTab};
use crate::ui::text;

impl App {
    pub fn transfers(&self) -> &[TransferTab] {
        &self.tabs.transfers
    }

    pub(super) fn transfer_index(&self) -> Option<usize> {
        self.tabs.transfer_index()
    }

    pub fn transfer(&self) -> Option<&TransferTab> {
        self.transfer_index()
            .map(|index| &self.tabs.transfers[index])
    }

    fn transfer_source_connection(&self) -> Option<ConnectionId> {
        match self.tabs.screen {
            Screen::Table(index) => Some(self.tabs.tables[index].connection),
            Screen::Console => self.console().connection,
            Screen::Diagram(_) | Screen::Compare(_) | Screen::Transfer(_) => None,
        }
    }

    fn transfer_targets(&self, source: ConnectionId) -> Vec<Target> {
        self.workspace
            .connections
            .iter()
            .filter(|item| {
                item.id != source
                    && !item.dialect.is_command_line()
                    && item.capabilities.transactions
                    && !self.is_read_only(item.id)
            })
            .map(|item| Target {
                id: item.id,
                name: item.name.clone(),
                schema: item
                    .default_schema
                    .clone()
                    .unwrap_or_else(|| match item.dialect {
                        crate::sql::Dialect::Sqlite | crate::sql::Dialect::DuckDb => {
                            "main".to_owned()
                        }
                        crate::sql::Dialect::Postgres => "public".to_owned(),
                        _ => String::new(),
                    }),
            })
            .collect()
    }

    pub(super) fn can_transfer(&self) -> bool {
        if matches!(
            self.tabs.screen,
            Screen::Diagram(_) | Screen::Compare(_) | Screen::Transfer(_)
        ) {
            return false;
        }
        let Some(source) = self.transfer_source_connection() else {
            return false;
        };
        if self.transfer_targets(source).is_empty() {
            return false;
        }
        let Some(result) = self.active_result() else {
            return false;
        };
        if result.table.columns.is_empty() || result.masked > 0 {
            return false;
        }
        if self.table().is_none() && !result.is_complete() {
            return false;
        }
        if self
            .table()
            .is_some_and(|tab| !tab.result.edits.is_empty() || tab.edit_uncertain || tab.is_busy())
        {
            return false;
        }
        if self.table().is_none() && self.console().is_busy() {
            return false;
        }
        self.masked_refusal().is_none()
    }

    pub(super) fn open_transfer(&mut self) {
        if self.config_blocked() {
            return;
        }
        let Some(source) = self.transfer_source_connection() else {
            self.status = Some(text::TRANSFER_REFUSED.to_owned());
            return;
        };
        if self
            .table()
            .is_some_and(|tab| !tab.result.edits.is_empty() || tab.edit_uncertain)
            && self.pending_edit_guard()
        {
            return;
        }
        let Some(result) = self.active_result() else {
            self.status = Some(text::TRANSFER_REFUSED.to_owned());
            return;
        };
        if result.table.columns.is_empty() {
            self.status = Some(text::TRANSFER_NO_COLUMNS.to_owned());
            return;
        }
        if self.table().is_none() && result.table.rows.is_empty() {
            self.status = Some(text::TRANSFER_NO_ROWS.to_owned());
            return;
        }
        if self.table().is_none() && !result.is_complete() {
            self.status = Some(text::TRANSFER_PARTIAL.to_owned());
            return;
        }
        if result.masked > 0 || self.masked_refusal().is_some() {
            self.status = Some(text::TRANSFER_MASKED.to_owned());
            return;
        }
        let targets = self.transfer_targets(source);
        if targets.is_empty() {
            self.status = Some(text::TRANSFER_NO_TARGET.to_owned());
            return;
        }
        let name = if let Some(tab) = self.table() {
            tab.label()
        } else {
            format!("{} · {}", self.console().name, result.label())
        };
        let source = Source {
            name,
            columns: result.table.columns.len(),
            rows: result.table.rows.len(),
        };
        self.modals.transfer_form = Some(TransferForm::new(source, targets));
    }

    pub(super) fn on_transfer_key(&mut self, key: KeyEvent) {
        let request = match &mut self.modals.transfer_form {
            None => return,
            Some(form) => form.on_key(key),
        };
        self.on_transfer_request(request);
    }

    fn on_transfer_request(&mut self, request: Request) {
        match request {
            Request::None => {}
            Request::Cancel => self.modals.transfer_form = None,
            Request::Transfer => self.confirm_transfer(),
            Request::KeyList => self.open_key_list(),
        }
    }

    /// A click chooses a field or a button, the `...` button of the key opens the column
    /// list, and in the open list a click marks a column and the wheel moves.
    pub(super) fn on_transfer_mouse(&mut self, mouse: MouseEvent) {
        let position = Position::new(mouse.column, mouse.row);
        let layout = &self.view.layout.transfer_form;
        let (list_area, first) = layout.list;
        let key_button = layout
            .key_button
            .is_some_and(|area| area.contains(position));
        let field = layout
            .fields
            .iter()
            .find(|(_, area)| area.contains(position))
            .map(|(field, _)| *field);
        let button = layout
            .buttons
            .iter()
            .find(|(_, area)| area.contains(position))
            .map(|(button, _)| *button);
        let cursor = field
            .and_then(|field| crate::ui::kit::input::click_char(&layout.texts, &field, position));
        let Some(form) = &mut self.modals.transfer_form else {
            return;
        };
        if let Some(open) = &mut form.key_list {
            match mouse.kind {
                MouseEventKind::Down(MouseButton::Left)
                    if !open.loading && list_area.contains(position) =>
                {
                    open.list
                        .toggle(first + usize::from(mouse.row - list_area.y));
                }
                MouseEventKind::ScrollUp => open.list.move_by(-1),
                MouseEventKind::ScrollDown => open.list.move_by(1),
                _ => {}
            }
            return;
        }
        if mouse.kind != MouseEventKind::Down(MouseButton::Left) {
            return;
        }
        form.note = None;
        let request = if key_button {
            form.focus_on(Field::Key);
            Request::KeyList
        } else if let Some(field) = field {
            form.focus_on(field);
            if let Some(cursor) = cursor
                && form.focus == field
            {
                form.set_cursor(cursor);
            }
            form.press()
        } else if let Some(button) = button {
            form.focus_on(if button == 0 {
                Field::Transfer
            } else {
                Field::Cancel
            });
            form.press()
        } else {
            Request::None
        };
        self.on_transfer_request(request);
    }

    /// Opens the list of the columns of the target table for the upsert key. A catalog
    /// without the columns asks the connection for them, and the list waits.
    fn open_key_list(&mut self) {
        let Some(form) = &self.modals.transfer_form else {
            return;
        };
        let Some(target) = form.current().cloned() else {
            self.set_transfer_note(text::TRANSFER_NO_TARGET.to_owned());
            return;
        };
        let table = form.table_text();
        if table.is_empty() {
            self.set_transfer_note(text::TRANSFER_TABLE_NEEDED.to_owned());
            return;
        }
        let schema = form.schema_text();
        let found = self
            .connection(target.id)
            .and_then(|connection| connection.catalog())
            .and_then(|catalog| {
                catalog.relation((!schema.is_empty()).then_some(schema.as_str()), &table)
            })
            .map(|(found, relation)| {
                let columns = match &relation.columns {
                    crate::catalog::Columns::Loaded(columns) => Some(columns.clone()),
                    crate::catalog::Columns::NotLoaded => None,
                };
                (
                    RelationRef {
                        schema: found.name.clone(),
                        relation: relation.name.clone(),
                    },
                    columns,
                )
            });
        let Some((relation, columns)) = found else {
            self.set_transfer_note(text::transfer_key_list_missing(&table));
            return;
        };
        let wait = columns.is_none();
        if let Some(form) = &mut self.modals.transfer_form {
            form.note = None;
            form.open_key_list(target.id, relation.clone(), columns);
        }
        if wait {
            self.request_columns(target.id, relation);
        }
    }

    /// Fills the open key list with the columns that arrived, or closes it with the
    /// reason of a failed read.
    pub(super) fn fill_key_list(
        &mut self,
        id: ConnectionId,
        relation: &RelationRef,
        columns: Result<&[String], &str>,
    ) {
        if let Some(form) = &mut self.modals.transfer_form {
            match columns {
                Ok(columns) => form.fill_key_list(id, relation, columns.to_vec()),
                Err(reason) => form.fail_key_list(id, relation, reason.to_owned()),
            }
        }
    }

    fn set_transfer_note(&mut self, note: String) {
        if let Some(form) = &mut self.modals.transfer_form {
            form.note = Some(note);
        } else {
            self.status = Some(note);
        }
    }

    fn confirm_transfer(&mut self) {
        let Some(form) = &self.modals.transfer_form else {
            return;
        };
        let Some(target) = form.current().cloned() else {
            self.set_transfer_note(text::TRANSFER_NO_TARGET.to_owned());
            return;
        };
        let schema = form.schema_text();
        let table = form.table_text();
        let mode = form.mode;
        let key = form.key_columns();
        let source_name = form.source.name.clone();
        if table.is_empty() {
            self.set_transfer_note(text::TRANSFER_TABLE_NEEDED.to_owned());
            return;
        }
        let Some(source_connection) = self.transfer_source_connection() else {
            self.set_transfer_note(text::TRANSFER_REFUSED.to_owned());
            return;
        };
        if source_connection == target.id {
            self.set_transfer_note(text::TRANSFER_NO_TARGET.to_owned());
            return;
        }
        let Some(result) = self.active_result() else {
            self.set_transfer_note(text::TRANSFER_REFUSED.to_owned());
            return;
        };
        if result.masked > 0 || self.masked_refusal().is_some() {
            self.set_transfer_note(text::TRANSFER_MASKED.to_owned());
            return;
        }
        if !matches!(self.tabs.screen, Screen::Table(_)) && !result.is_complete() {
            self.set_transfer_note(text::TRANSFER_PARTIAL.to_owned());
            return;
        }
        if self.is_read_only(target.id) {
            self.set_transfer_note(text::TRANSFER_NO_TARGET.to_owned());
            return;
        }
        let Some(item) = self.connection(target.id) else {
            self.set_transfer_note(text::TRANSFER_NO_TARGET.to_owned());
            return;
        };
        if !item.capabilities.transactions || item.dialect.is_command_line() {
            self.set_transfer_note(text::TRANSFER_NO_TARGET.to_owned());
            return;
        }
        let target_dialect = item.dialect;
        let schema = if schema.is_empty() {
            match target_dialect {
                crate::sql::Dialect::Sqlite | crate::sql::Dialect::DuckDb => "main".to_owned(),
                crate::sql::Dialect::Postgres => "public".to_owned(),
                _ => schema,
            }
        } else {
            schema
        };
        let Some(target_query) = transfer_columns_sql(target_dialect, &schema, &table) else {
            self.set_transfer_note(text::TRANSFER_TARGET_READ.to_owned());
            return;
        };
        let target_place = if schema.is_empty() {
            format!("{} · {table}", target.name)
        } else {
            format!("{} · {schema}.{table}", target.name)
        };
        let relation = RelationRef {
            schema: schema.clone(),
            relation: table.clone(),
        };
        let screen = self.tabs.screen;
        let source_label = if let Screen::Table(index) = screen {
            let tab = &self.tabs.tables[index];
            tab.label()
        } else {
            format!("{} · {}", self.console().name, result.label())
        };
        let source_connection_name = self
            .connection(source_connection)
            .map_or_else(String::new, |item| item.name.clone());
        let mut source_read = None;
        let mut loaded = None;
        if let Screen::Table(index) = screen {
            let tab = &self.tabs.tables[index];
            let query = table_sql::select_sql(
                tab.dialect,
                &tab.relation,
                tab.applied_filter(),
                tab.applied_order(),
            );
            if !table_sql::is_one_statement(&query, tab.dialect) {
                self.set_transfer_note(text::TRANSFER_REFUSED.to_owned());
                return;
            }
            let Some(manager) = self.runtime.manager.as_mut() else {
                return;
            };
            let Some(source_id) = manager.open_console(source_connection) else {
                self.set_transfer_note(text::TRANSFER_REFUSED.to_owned());
                return;
            };
            source_read = Some(TransferRead {
                id: source_id,
                connection: source_connection,
                name: source_connection_name,
                dialect: tab.dialect,
                schema: tab.relation.schema.clone(),
                table: Some(tab.relation.relation.clone()),
                query,
                execution: None,
                columns: Vec::new(),
                rows: Vec::new(),
                end: None,
                limit: crate::exec::ReadLimit::None,
                bytes: 0,
            });
        } else {
            loaded = Some((result.table.columns.clone(), result.table.rows.clone()));
        }
        let Some(target_id) = self
            .runtime
            .manager
            .as_mut()
            .and_then(|manager| manager.open_console(target.id))
        else {
            if let Some(read) = &source_read
                && let Some(manager) = self.runtime.manager.as_mut()
            {
                manager.close_console(read.id);
            }
            self.set_transfer_note(text::TRANSFER_NO_TARGET.to_owned());
            return;
        };
        let target_read = TransferRead {
            id: target_id,
            connection: target.id,
            name: target.name.clone(),
            dialect: target_dialect,
            schema: schema.clone(),
            table: Some(table.clone()),
            query: target_query,
            execution: None,
            columns: Vec::new(),
            rows: Vec::new(),
            end: None,
            limit: crate::exec::ReadLimit::None,
            bytes: 0,
        };
        let opened = self.next_tab_place();
        let mut tab = TransferTab::new(
            opened,
            source_name,
            table,
            source_label,
            target_place,
            source_read,
            target_read,
            relation,
            mode,
        );
        tab.key = key;
        if let Some((columns, rows)) = loaded {
            let budget = self.runtime.budget.clone();
            if let Err(reason) = tab.with_loaded(columns, rows, &budget) {
                if let Some(manager) = self.runtime.manager.as_mut() {
                    for id in tab.console_ids() {
                        manager.close_console(id);
                    }
                }
                self.set_transfer_note(reason);
                return;
            }
        }
        self.modals.transfer_form = None;
        self.workspace.navigator_focused = false;
        self.tabs.transfers.push(tab);
        self.select_transfer(self.tabs.transfers.len() - 1);
        self.read_transfer();
    }

    pub(super) fn select_transfer(&mut self, index: usize) {
        if index < self.tabs.transfers.len() {
            self.console_mut().editor.close_suggestions();
            if self.transfer_index() != Some(index) {
                self.leave_tab();
            }
            self.tabs.screen = Screen::Transfer(index);
        }
    }

    pub(super) fn read_transfer(&mut self) {
        let Some(index) = self.transfer_index() else {
            return;
        };
        if self.config_blocked() {
            return;
        }
        let (target_connection, source_connection, target_use, source_use) = {
            let tab = &self.tabs.transfers[index];
            if tab.is_busy() {
                self.status = Some(text::TABLE_BUSY.to_owned());
                return;
            }
            let target_use = Use::Compare {
                console: tab.target.id,
                connection: tab.target.connection,
                statements: vec![tab.target.query.clone()],
                schema: tab.target.schema.clone(),
                untimed: false,
            };
            let source_use = tab.source.as_ref().map(|read| Use::Compare {
                console: read.id,
                connection: read.connection,
                statements: vec![read.query.clone()],
                schema: read.schema.clone(),
                untimed: true,
            });
            (
                tab.target.connection,
                tab.source.as_ref().map(|read| read.connection),
                target_use,
                source_use,
            )
        };
        let budget = self.runtime.budget.clone();
        self.tabs.transfers[index].begin(&budget);
        self.authorize(target_connection, target_use);
        if let (Some(connection), Some(action)) = (source_connection, source_use) {
            self.authorize(connection, action);
        }
    }

    pub(super) fn cancel_transfer_side(&mut self, console: ConsoleId) {
        let budget = self.runtime.budget.clone();
        if let Some(tab) = self.tabs.transfers.iter_mut().find(|tab| tab.owns(console)) {
            tab.canceled(console, &budget);
        }
    }

    pub(super) fn start_transfer_read(
        &mut self,
        console: ConsoleId,
        connection: ConnectionId,
        statements: Vec<String>,
        (schema, untimed): (String, bool),
    ) -> bool {
        let Some(tab) = self.tabs.transfers.iter_mut().find(|tab| tab.owns(console)) else {
            return false;
        };
        let belongs = (tab.target.id == console && tab.target.connection == connection)
            || tab
                .source
                .as_ref()
                .is_some_and(|read| read.id == console && read.connection == connection);
        if !belongs {
            return true;
        }
        let Some(manager) = &self.runtime.manager else {
            return true;
        };
        let options = RunOptions {
            row_cap: Some(usize::MAX),
            schema: Some(schema),
            only_schema: true,
            untimed,
            skip_audit: !untimed,
            copy_input: None,
            row_limit: None,
            row_limit_unattended: false,
            ..RunOptions::default()
        };
        let execution = self.agent.run(manager, console, statements, options);
        tab.started(console, execution);
        true
    }

    pub(super) fn start_transfer_run(
        &mut self,
        console: ConsoleId,
        connection: ConnectionId,
        statements: Vec<String>,
        schema: String,
    ) {
        let Some(manager) = &self.runtime.manager else {
            return;
        };
        let Some(tab) = self
            .tabs
            .transfers
            .iter_mut()
            .find(|tab| tab.target.id == console)
        else {
            return;
        };
        if tab.target.connection != connection {
            return;
        }
        let options = RunOptions {
            manual: false,
            schema: (!schema.is_empty()).then_some(schema),
            only_schema: false,
            row_cap: None,
            export: None,
            stream: true,
            continue_on_error: false,
            hold_transaction: false,
            untimed: false,
            parameters: Vec::new(),
            live: false,
            skip_audit: false,
            copy_input: None,
            row_limit: None,
            row_limit_unattended: false,
        };
        let execution = manager.run(console, statements, options);
        tab.started_run(execution);
    }

    fn run_transfer_tab(&mut self, index: usize) {
        if self.config_blocked() {
            return;
        }
        let (plan, busy, connection) = match self.tabs.transfers.get(index) {
            Some(tab) => (tab.statement_plan(), tab.is_busy(), tab.target.connection),
            None => return,
        };
        let Some(plan) = plan else {
            self.status = Some(text::TRANSFER_SCRIPT_NEEDED.to_owned());
            return;
        };
        if busy {
            self.status = Some(text::TABLE_BUSY.to_owned());
            return;
        }
        let warning = self.run_warning(connection, &plan);
        if let Some(warning) = warning {
            self.show_dialog(
                text::TITLE_TRANSFER,
                warning,
                vec![
                    (text::OPTION_CANCEL, DialogAction::Dismiss),
                    (text::TRANSFER_RUN, DialogAction::TransferRunNow(index)),
                ],
            );
            return;
        }
        self.authorize_transfer_run(index);
    }

    fn authorize_transfer_run(&mut self, index: usize) {
        let Some(tab) = self.tabs.transfers.get(index) else {
            return;
        };
        if !tab.done || tab.statements.is_empty() {
            return;
        }
        let console = tab.target.id;
        let connection = tab.target.connection;
        let statements = tab.statements.clone();
        let schema = tab.target.schema.clone();
        self.authorize(
            connection,
            Use::TransferRun {
                console,
                connection,
                statements,
                schema,
            },
        );
    }

    pub(super) fn run_transfer_now(&mut self, index: usize) {
        self.authorize_transfer_run(index);
    }

    fn stop_transfer(&mut self, index: usize) {
        let (ids, busy) = match self.tabs.transfers.get(index) {
            Some(tab) => (tab.console_ids(), tab.is_busy()),
            None => return,
        };
        if !busy {
            return;
        }
        for id in &ids {
            self.cancel_auth_console(*id);
        }
        if let Some(manager) = &self.runtime.manager {
            for id in ids {
                manager.stop(id);
            }
        }
        if let Some(tab) = self.tabs.transfers.get_mut(index) {
            tab.phase = crate::console::Phase::Stopping;
        }
    }

    pub(super) fn perform_on_transfer(&mut self, action: Action) -> bool {
        let Some(index) = self.transfer_index() else {
            return false;
        };
        match action {
            Action::Run => {
                self.run_transfer_tab(index);
                true
            }
            Action::CompareScript => {
                let Some(tab) = self.tabs.transfers.get(index) else {
                    return true;
                };
                if !tab.done || tab.script.is_empty() {
                    self.status = Some(text::TRANSFER_SCRIPT_NEEDED.to_owned());
                    return true;
                }
                let connection = tab.target.connection;
                let schema = (!tab.target.schema.is_empty()).then(|| tab.target.schema.clone());
                let script = tab.script.clone();
                self.open_text_console(connection, schema, &script);
                true
            }
            Action::CompareCopy => {
                let Some(tab) = self.tabs.transfers.get(index) else {
                    return true;
                };
                if !tab.done || tab.script.is_empty() {
                    self.status = Some(text::TRANSFER_SCRIPT_NEEDED.to_owned());
                    return true;
                }
                let script = tab.script.clone();
                self.copy(&script);
                true
            }
            Action::GridReload => {
                self.read_transfer();
                true
            }
            Action::Stop => {
                self.stop_transfer(index);
                true
            }
            Action::CloseTab => {
                self.close_transfer(index);
                true
            }
            Action::Transfer => {
                self.open_transfer();
                true
            }
            _ => false,
        }
    }

    pub(super) fn close_transfer(&mut self, index: usize) {
        self.close_or_ask(Tab::Transfer(index));
    }

    pub(super) fn transfer_command_available(&self, action: Action) -> bool {
        let Some(tab) = self.transfer() else {
            return false;
        };
        match action {
            Action::Run | Action::CompareScript | Action::CompareCopy => {
                tab.done && !tab.script.is_empty()
            }
            Action::GridReload => !tab.is_busy(),
            Action::Stop => tab.is_busy(),
            Action::CloseTab => true,
            Action::GridCopy
            | Action::GridCopyAs
            | Action::GridFormat
            | Action::GridFind
            | Action::GridSelectAll
            | Action::GridOpenValue
            | Action::GridOpenRow => tab.done && !tab.result.table.rows.is_empty(),
            Action::GridUp
            | Action::GridDown
            | Action::GridLeft
            | Action::GridRight
            | Action::GridPageUp
            | Action::GridPageDown
            | Action::GridFirstRow
            | Action::GridLastRow
            | Action::GridFirstColumn
            | Action::GridLastColumn => tab.done,
            _ => false,
        }
    }
}
