//! Opening the table, column, or object under the cursor of the editor.

use super::App;
use crate::catalog::RelationRef;
use crate::complete::lookup::{Resolved, resolve};
use crate::connection::CatalogState;
use crate::exec::{ConnectionId, ConsoleId};
use crate::sql::Dialect;
use crate::ui::text;

impl App {
    pub(super) fn open_object(&mut self) {
        if self.config_blocked() {
            return;
        }
        if !self.editor_has_focus() {
            self.status = Some(text::OBJECT_UNAVAILABLE.to_owned());
            return;
        }
        let console = self.console().id;
        let Some(connection) = self.console().connection else {
            self.status = Some(text::OBJECT_UNAVAILABLE.to_owned());
            return;
        };
        let dialect = self.console().editor.dialect();
        if dialect.is_command_line() {
            self.status = Some(text::OBJECT_UNAVAILABLE.to_owned());
            return;
        }
        let loaded = self
            .connection(connection)
            .is_some_and(|item| item.catalog_state() == CatalogState::Loaded);
        if !loaded {
            let sql = self.console().editor.text();
            let cursor = self.console_mut().editor.cursor_offset();
            self.pending.open_object = Some((console, sql, cursor));
            // A read on its way ends the wait; a cached catalog already opened it.
            if !self.ensure_active_catalog() {
                self.pending.open_object = None;
                return;
            }
            self.status = Some(text::SCHEMA_LOADING.to_owned());
            return;
        }
        let sql = self.console().editor.text();
        let cursor = self.console_mut().editor.cursor_offset();
        self.open_object_at(console, connection, dialect, &sql, cursor);
    }

    fn open_object_at(
        &mut self,
        console: ConsoleId,
        connection: ConnectionId,
        dialect: Dialect,
        sql: &str,
        cursor: usize,
    ) {
        let Some(index) = self
            .tabs
            .consoles
            .iter()
            .position(|item| item.id == console)
        else {
            return;
        };
        self.catalog_for(index);
        let resolved = {
            let Some(catalog) = self.connection(connection).and_then(|item| item.catalog()) else {
                return;
            };
            let statements = crate::sql::split(sql, dialect);
            resolve(sql, &statements, cursor, dialect, catalog)
        };
        match resolved {
            Ok(Resolved::Relation {
                schema,
                relation,
                view,
            }) => self.open_relation(connection, RelationRef { schema, relation }, view, None),
            Ok(Resolved::Column {
                schema,
                relation,
                view,
            }) => self.open_relation(connection, RelationRef { schema, relation }, view, None),
            Ok(Resolved::Object(target)) => self.start_definition(connection, target),
            Err(error) => self.status = Some(error.to_string()),
        }
    }

    /// Tries the pending open when the catalog of its connection arrives.
    pub(super) fn finish_open_object(&mut self, connection: ConnectionId, ok: bool) {
        let belongs = self
            .pending
            .open_object
            .as_ref()
            .is_some_and(|(console, _, _)| {
                self.tabs
                    .consoles
                    .iter()
                    .find(|item| item.id == *console)
                    .is_some_and(|item| item.connection == Some(connection))
            });
        if !belongs {
            return;
        }
        let Some((console, sql, cursor)) = self.pending.open_object.take() else {
            return;
        };
        if !ok {
            return;
        }
        let active = self.console().id == console
            && self.console_on_screen()
            && !self.workspace.navigator_focused;
        if !active {
            return;
        }
        let dialect = self.console().editor.dialect();
        self.open_object_at(console, connection, dialect, &sql, cursor);
    }
}
