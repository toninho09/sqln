//! The structure, the sessions, and the locks of a table or a connection.

use crate::app::guard::short;
use crate::app::{App, DialogAction};
use crate::catalog::RelationRef;
use crate::exec::{ConnectionId, ConsoleId};
use crate::navigator::{Row, RowKind};
use crate::structure::{
    Scope, Section, SessionSignal, Structure, has_locks, has_monitor, has_sessions, structure_sql,
};
use crate::table::TableTab;
use crate::ui::text;

impl App {
    /// Opens the structure of a navigator row. A column shows the structure of its table.
    pub(in crate::app) fn open_row_structure(&mut self, row: &Row) {
        let item = &self.workspace.connections[row.connection];
        let connection = item.id;
        let (scope, relation, name) = match row.kind {
            RowKind::Connection => (Scope::Connection, RelationRef::default(), item.name.clone()),
            RowKind::Schema => {
                let schema = row.name(&self.workspace.connections).to_owned();
                let relation = RelationRef {
                    schema: schema.clone(),
                    relation: String::new(),
                };
                (Scope::Schema, relation, schema)
            }
            RowKind::Table | RowKind::View | RowKind::Column => {
                let Some(relation) = row.relation_ref(&self.workspace.connections) else {
                    return;
                };
                let name = relation.relation.clone();
                (Scope::Relation, relation, name)
            }
            RowKind::Prefix => {
                self.status = Some(text::NOT_FOR_FOLDER.to_owned());
                return;
            }
            RowKind::Folder | RowKind::Consoles | RowKind::Console => return,
            RowKind::More(_) => {
                self.status = Some(text::NOT_FOR_MORE_ROW.to_owned());
                return;
            }
            RowKind::Group(_) | RowKind::Object(_) => {
                self.status = Some(text::NOT_FOR_OBJECT.to_owned());
                return;
            }
        };
        self.open_structure(connection, scope, relation, name);
    }

    /// Opens the sessions of the server of a navigator row.
    pub(in crate::app) fn open_row_sessions(&mut self, row: &Row) {
        self.open_sessions_of(self.workspace.connections[row.connection].id);
    }

    pub(in crate::app) fn open_row_locks(&mut self, row: &Row) {
        self.open_locks_of(self.workspace.connections[row.connection].id);
    }

    /// Opens the lock waits of the connection that `Ctrl+W L` names.
    pub(in crate::app) fn open_locks(&mut self) {
        match self.sessions_connection() {
            Some(connection) => self.open_locks_of(connection),
            None => self.status = Some(text::NO_SELECTED_CONNECTION.to_owned()),
        }
    }

    pub(super) fn open_locks_of(&mut self, connection: ConnectionId) {
        let Some(name) = self.connection(connection).map(|item| item.name.clone()) else {
            return;
        };
        self.open_structure(connection, Scope::Locks, RelationRef::default(), name);
    }

    /// Returns true when the navigator row belongs to a source with lock waits.
    pub(in crate::app) fn can_open_locks(&self) -> bool {
        self.workspace
            .navigator
            .current(&self.workspace.connections)
            .is_some_and(|row| has_locks(self.workspace.connections[row.connection].dialect))
    }

    /// Opens the monitor list of `scope` for the server of a navigator row.
    pub(in crate::app) fn open_row_monitor(&mut self, row: &Row, scope: Scope) {
        let connection = self.workspace.connections[row.connection].id;
        let Some(name) = self.connection(connection).map(|item| item.name.clone()) else {
            return;
        };
        self.open_structure(connection, scope, RelationRef::default(), name);
    }

    /// Returns true when the navigator row belongs to a source with the list of `scope`.
    pub(in crate::app) fn can_open_row_monitor(&self, scope: Scope) -> bool {
        self.workspace
            .navigator
            .current(&self.workspace.connections)
            .is_some_and(|row| {
                has_monitor(self.workspace.connections[row.connection].dialect, scope)
            })
    }

    /// Opens the monitor list of `scope` for the connection that `Ctrl+W Q`, `Ctrl+W Z`,
    /// and `Ctrl+W U` name.
    pub(in crate::app) fn open_monitor(&mut self, scope: Scope) {
        let Some(connection) = self.sessions_connection() else {
            self.status = Some(text::NO_SELECTED_CONNECTION.to_owned());
            return;
        };
        let Some(name) = self.connection(connection).map(|item| item.name.clone()) else {
            return;
        };
        self.open_structure(connection, scope, RelationRef::default(), name);
    }

    /// Returns true when the connection of `sessions_connection` has the list of `scope`.
    pub(in crate::app) fn can_open_monitor(&self, scope: Scope) -> bool {
        self.sessions_connection().is_some_and(|id| {
            self.connection(id)
                .is_some_and(|item| has_monitor(item.dialect, scope))
        })
    }

    /// Opens the sessions of the connection that `Ctrl+W S` names.
    pub(in crate::app) fn open_sessions(&mut self) {
        match self.sessions_connection() {
            Some(connection) => self.open_sessions_of(connection),
            None => self.status = Some(text::NO_SELECTED_CONNECTION.to_owned()),
        }
    }

    pub(super) fn open_sessions_of(&mut self, connection: ConnectionId) {
        let Some(name) = self.connection(connection).map(|item| item.name.clone()) else {
            return;
        };
        self.open_structure(connection, Scope::Sessions, RelationRef::default(), name);
    }

    /// Returns the connection of the open tab. With the focus in the navigator, or
    /// without a connection in the tab, the row decides.
    pub(in crate::app) fn sessions_connection(&self) -> Option<ConnectionId> {
        let row = self
            .workspace
            .navigator
            .current(&self.workspace.connections);
        let row = row.map(|row| self.workspace.connections[row.connection].id);
        if self.workspace.navigator_focused {
            return row;
        }
        self.tab_connection().map(|item| item.id).or(row)
    }

    /// Returns true when the navigator row belongs to a source with sessions.
    pub(in crate::app) fn can_open_sessions(&self) -> bool {
        self.workspace
            .navigator
            .current(&self.workspace.connections)
            .is_some_and(|row| has_sessions(self.workspace.connections[row.connection].dialect))
    }

    /// Returns true when a key can send a signal to the session under the cursor.
    pub(in crate::app) fn can_signal_session(&self) -> bool {
        self.table().is_some_and(|tab| {
            tab.takes_signals()
                && tab.loaded() > 0
                && !tab.is_busy()
                && !self.is_read_only(tab.connection)
        })
    }

    /// Asks before a signal to the session under the cursor.
    pub(super) fn ask_session_signal(&mut self, signal: SessionSignal) {
        let Some(connection) = self
            .table()
            .filter(|tab| tab.takes_signals())
            .map(|tab| tab.connection)
        else {
            return;
        };
        if self.refuse_read_only_signal(connection) {
            return;
        }
        let Some(tab) = self.table() else {
            return;
        };
        if tab.is_busy() {
            self.status = Some(text::TABLE_BUSY.to_owned());
            return;
        }
        let console = tab.id;
        let Some(row) = tab.result.table.rows.get(tab.result.view.row) else {
            return;
        };
        let cell = |column: usize| row.get(column).map(|value| value.full_text());
        let Some(session) = cell(0).and_then(|text| text.parse::<u64>().ok()) else {
            return;
        };
        let user = cell(1).unwrap_or_default();
        let query = cell(row.columns().saturating_sub(1)).unwrap_or_default();
        let blocking = tab.shows_locks();
        let chain = tab
            .result
            .table
            .columns
            .iter()
            .position(|name| name == "chain")
            .and_then(cell)
            .filter(|_| blocking);
        let body = text::session_signal_body(
            signal,
            session,
            &user,
            &short(&query),
            blocking,
            chain.as_deref(),
        );
        let (title, option) = match signal {
            SessionSignal::CancelQuery => (text::TITLE_CANCEL_QUERY, text::OPTION_CANCEL_QUERY),
            SessionSignal::EndSession => (text::TITLE_END_SESSION, text::OPTION_END_SESSION),
        };
        self.show_dialog(
            title,
            body,
            vec![
                (text::OPTION_CANCEL, DialogAction::Dismiss),
                (
                    option,
                    DialogAction::SessionSignal(console, signal, session),
                ),
            ],
        );
    }

    /// Returns true when the connection is read-only. The status line then gives the reason.
    pub(super) fn refuse_read_only_signal(&mut self, connection: ConnectionId) -> bool {
        let read_only = self.is_read_only(connection);
        if read_only {
            self.status = Some(text::SESSIONS_READ_ONLY.to_owned());
        }
        read_only
    }

    /// Sends the signal that the user confirmed. The tab must still be on screen, and the
    /// read-only mode can start while the question is open.
    pub(in crate::app) fn send_session_signal(
        &mut self,
        console: ConsoleId,
        signal: SessionSignal,
        session: u64,
    ) {
        let Some(connection) = self
            .table()
            .filter(|tab| tab.id == console)
            .map(|tab| tab.connection)
        else {
            return;
        };
        if self.refuse_read_only_signal(connection) {
            return;
        }
        let Some(dialect) = self.ready_table() else {
            return;
        };
        self.run_page(TableTab::signal_request(dialect, signal, session));
    }

    /// Shows the end of a signal and reads the sessions again. A tab that is not on
    /// screen reads them when it comes back.
    pub(in crate::app) fn finish_session_signal(&mut self, index: usize) {
        if let Some(note) = self.tabs.tables[index].signal_note.take() {
            self.status = Some(note.to_owned());
            if self.table_index() == Some(index) {
                self.apply_table();
            }
        }
    }

    /// Opens the structure of the table tab on screen.
    pub(super) fn open_table_structure(&mut self) {
        if let Some(tab) = self.table().filter(|tab| tab.structure.is_none()) {
            let (connection, relation) = (tab.connection, tab.relation.clone());
            let name = relation.relation.clone();
            self.open_structure(connection, Scope::Relation, relation, name);
        }
    }

    /// Opens a structure tab. A structure that is open only gets the focus. For a source
    /// without structure, the status line gives the reason.
    pub(in crate::app) fn open_structure(
        &mut self,
        connection: ConnectionId,
        scope: Scope,
        relation: RelationRef,
        name: String,
    ) {
        if self.config_blocked() {
            return;
        }
        let Some(dialect) = self.dialect_of(connection) else {
            return;
        };
        if structure_sql(dialect, scope, &relation, Section::Columns).is_none() {
            let reason = match scope {
                Scope::Sessions => text::SESSIONS_REFUSED,
                Scope::Locks => text::LOCKS_REFUSED,
                Scope::Queries => text::QUERIES_REFUSED,
                Scope::TableSizes => text::TABLE_SIZES_REFUSED,
                Scope::UnusedIndexes => text::UNUSED_INDEXES_REFUSED,
                Scope::Statements => text::STATEMENTS_REFUSED,
                _ => text::STRUCTURE_REFUSED,
            };
            self.status = Some(reason.to_owned());
            return;
        }
        if let Some(index) = self
            .tabs
            .tables
            .iter()
            .position(|tab| tab.shows_structure(connection, scope, &relation))
        {
            self.select_table(index);
            self.workspace.navigator_focused = false;
            return;
        }
        let Some(id) = self
            .runtime
            .manager
            .as_mut()
            .and_then(|manager| manager.open_console(connection))
        else {
            return;
        };
        let mut tab = self.new_table_tab(id, connection, relation, false);
        tab.filters = false;
        tab.structure = Some(Structure::new(scope, name));
        self.tabs.tables.push(tab);
        let index = self.tabs.tables.len() - 1;
        self.select_table(index);
        self.workspace.navigator_focused = false;
        self.apply_table();
    }

    /// Shows a section of the structure tab on screen. The grid reads it again.
    pub(in crate::app) fn show_section(&mut self, section: Section) {
        if self.ready_table().is_none() {
            return;
        }
        if let Some(tab) = self.table_mut() {
            tab.set_section(section);
        }
        self.apply_table();
    }
}
