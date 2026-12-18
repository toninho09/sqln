//! The table, column, or object under the cursor of the editor or the explorer: open it,
//! show what uses it, or show its columns.

use super::{App, Overlay, OverlayOpen};
use crate::catalog::RelationRef;
use crate::complete::lookup::{Resolved, resolve};
use crate::connection::CatalogState;
use crate::exec::{ConnectionId, ConsoleId};
use crate::grid::printable;
use crate::navigator::RowKind;
use crate::sql::Dialect;
use crate::ui::text;
use crate::ui::wrap::WrappedText;

/// What a command does with the name under the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ObjectIntent {
    /// Opens the table tab or the DDL.
    Open,
    /// Shows what uses the table or the column.
    Usages,
    /// Shows the columns of the table in a window.
    Peek,
}

/// A table or a view, and the column of the cursor when there is one.
pub(super) struct Inspected {
    pub connection: ConnectionId,
    pub relation: RelationRef,
    pub view: bool,
    pub column: Option<String>,
}

impl App {
    /// Returns true when the editor has a name that "Open object" can resolve.
    pub(super) fn can_open_object(&self) -> bool {
        let console = self.console();
        self.editor_has_focus()
            && self.console_on_screen()
            && console.connection.is_some()
            && !self.association_pending(console.id)
            && !console.editor.dialect().is_command_line()
            && !console.editor.is_blank()
    }

    /// Returns true when "Where used" and the column window have a name to act on: a
    /// table, view, or column row of the explorer, or a name in the editor.
    pub(super) fn can_inspect_object(&self) -> bool {
        if self.workspace.navigator_focused {
            return self.explorer_inspected().is_some();
        }
        self.can_open_object()
    }

    /// The table, view, or column of the explorer row.
    fn explorer_inspected(&self) -> Option<Inspected> {
        let connections = &self.workspace.connections;
        let row = self.workspace.navigator.current(connections)?;
        let column = match row.kind {
            RowKind::Table | RowKind::View => None,
            RowKind::Column => Some(row.name(connections).to_owned()),
            _ => return None,
        };
        Some(Inspected {
            connection: connections[row.connection].id,
            relation: row.relation_ref(connections)?,
            view: row.kind == RowKind::View,
            column,
        })
    }

    pub(super) fn open_object(&mut self, intent: ObjectIntent) {
        if self.config_blocked() {
            return;
        }
        if intent != ObjectIntent::Open && self.workspace.navigator_focused {
            match self.explorer_inspected() {
                Some(target) => self.inspect(intent, target),
                None => self.status = Some(refusal(intent).to_owned()),
            }
            return;
        }
        if !self.editor_has_focus() {
            self.status = Some(refusal(intent).to_owned());
            return;
        }
        let console = self.console().id;
        let Some(connection) = self.console().connection else {
            self.status = Some(refusal(intent).to_owned());
            return;
        };
        let dialect = self.console().editor.dialect();
        if dialect.is_command_line() {
            self.status = Some(refusal(intent).to_owned());
            return;
        }
        let loaded = self
            .connection(connection)
            .is_some_and(|item| item.catalog_state() == CatalogState::Loaded);
        if !loaded {
            let sql = self.console().editor.text();
            let cursor = self.console_mut().editor.cursor_offset();
            self.pending.open_object = Some((console, sql, cursor, intent));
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
        self.open_object_at((console, connection, dialect), &sql, cursor, intent);
    }

    fn open_object_at(
        &mut self,
        (console, connection, dialect): (ConsoleId, ConnectionId, Dialect),
        sql: &str,
        cursor: usize,
        intent: ObjectIntent,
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
        let target = match resolved {
            Ok(Resolved::Relation {
                schema,
                relation,
                view,
            }) => Inspected {
                connection,
                relation: RelationRef { schema, relation },
                view,
                column: None,
            },
            Ok(Resolved::Column {
                schema,
                relation,
                view,
                column,
            }) => Inspected {
                connection,
                relation: RelationRef { schema, relation },
                view,
                column: Some(column),
            },
            Ok(Resolved::Object(target)) if intent == ObjectIntent::Open => {
                self.start_definition(connection, target);
                return;
            }
            Ok(Resolved::Object(_)) => {
                self.status = Some(refusal(intent).to_owned());
                return;
            }
            Err(error) => {
                self.status = Some(error.to_string());
                return;
            }
        };
        self.inspect(intent, target);
    }

    fn inspect(&mut self, intent: ObjectIntent, target: Inspected) {
        match intent {
            ObjectIntent::Open => {
                self.open_relation(target.connection, target.relation, target.view, None);
            }
            ObjectIntent::Usages => self.start_usages(target),
            ObjectIntent::Peek => self.peek_columns(target),
        }
    }

    /// Tries the pending open when the catalog of its connection arrives.
    pub(super) fn finish_open_object(&mut self, connection: ConnectionId, ok: bool) {
        let belongs = self
            .pending
            .open_object
            .as_ref()
            .is_some_and(|(console, _, _, _)| {
                self.tabs
                    .consoles
                    .iter()
                    .find(|item| item.id == *console)
                    .is_some_and(|item| item.connection == Some(connection))
            });
        if !belongs {
            return;
        }
        let Some((console, sql, cursor, intent)) = self.pending.open_object.take() else {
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
        self.open_object_at((console, connection, dialect), &sql, cursor, intent);
    }
}

/// The refusal of a command without a name to act on.
fn refusal(intent: ObjectIntent) -> &'static str {
    match intent {
        ObjectIntent::Open => text::OBJECT_UNAVAILABLE,
        ObjectIntent::Usages => text::USAGES_NEED_RELATION,
        ObjectIntent::Peek => text::PEEK_NEED_RELATION,
    }
}

impl App {
    /// Shows the columns of a relation in a window. Columns that are not in the catalog
    /// are read first, and their arrival opens the window.
    pub(super) fn peek_columns(&mut self, target: Inspected) {
        let name = format!("{}.{}", target.relation.schema, target.relation.relation);
        let found = self
            .connection(target.connection)
            .and_then(|item| item.catalog())
            .and_then(|catalog| {
                catalog.relation(Some(&target.relation.schema), &target.relation.relation)
            })
            .map(|(_, relation)| {
                sqln_ui::peek::column_window(&name, relation, target.column.as_deref())
            });
        match found {
            Some(Some((window, line))) => {
                let open = OverlayOpen::Relation(target.connection, target.relation, target.view);
                self.modals.overlay = Some(Overlay {
                    _analysis_memory: None,
                    _ai_memory: None,
                    title: window.title,
                    contents: WrappedText::with_indent(window.text, window.indent),
                    footer: window.footer,
                    scroll: line,
                    dragging: false,
                    other: None,
                    showing_json: false,
                    row: None,
                    edit: None,
                    open: Some(open),
                });
            }
            Some(None) if self.pending.peek.is_none() => {
                let (connection, relation) = (target.connection, target.relation.clone());
                self.pending.peek = Some(target);
                self.request_columns(connection, relation.clone());
                let asked = self
                    .connection(connection)
                    .is_some_and(|item| item.requested_columns.contains(&relation));
                if !asked {
                    // No read could start. Keep a status that tells why.
                    self.pending.peek = None;
                    if self.status.is_none() {
                        self.status = Some(text::peek_no_columns(&printable(&name)));
                    }
                } else if self.pending.peek.is_some() {
                    self.status = Some(text::SCHEMA_LOADING.to_owned());
                }
            }
            _ => self.status = Some(text::peek_no_columns(&printable(&name))),
        }
    }

    /// Stops the column window that waits for the columns of the relation.
    pub(super) fn stop_peek(&mut self, connection: ConnectionId, relation: &RelationRef) {
        self.pending
            .peek
            .take_if(|peek| peek.connection == connection && peek.relation == *relation);
    }

    /// Opens the waiting column window when the columns of its relation arrive.
    pub(super) fn continue_peek(&mut self, connection: ConnectionId, relation: &RelationRef) {
        let waits = self
            .pending
            .peek
            .as_ref()
            .is_some_and(|peek| peek.connection == connection && peek.relation == *relation);
        if !waits {
            return;
        }
        if let Some(target) = self.pending.peek.take() {
            self.status = None;
            self.peek_columns(target);
        }
    }
}
