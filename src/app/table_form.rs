//! The table form: it opens from a row of the explorer, reads the table in a temporary
//! task of the pool, and writes the DDL of the changes in a new console. It runs nothing.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

use super::App;
use crate::catalog::{RelationKind, RelationRef};
use crate::compare::schema;
use crate::compare::sql::compare_table_sql;
use crate::compare::table_form::{Request, Section, TableForm};
use crate::definition::Target;
use crate::dialect::{Family, family};
use crate::exec::ConnectionId;
use crate::grid::Row as GridRow;
use crate::navigator::{Row, RowKind};
use crate::sql::Dialect;
use crate::ui::text;

/// The open table form and the connection of its table.
pub(super) struct TableFormWindow {
    pub(super) connection: ConnectionId,
    pub(super) form: TableForm,
}

impl App {
    pub fn table_form(&self) -> Option<&TableForm> {
        self.modals.table_form.as_ref().map(|window| &window.form)
    }

    /// Returns the connection, the schema, and the table of the form of a row, or the
    /// reason that the row has no form. A schema or a connection gives a new table.
    fn table_form_source(
        &self,
        row: &Row,
    ) -> Result<(ConnectionId, Dialect, String, Option<String>), &'static str> {
        let connections = &self.workspace.connections;
        let item = &connections[row.connection];
        if family(item.dialect).is_none() || item.dialect.is_command_line() {
            return Err(text::TABLE_FORM_REFUSED);
        }
        let (schema, table) = match row.kind {
            // Without a saved schema, the schema of the session takes the new table. A
            // SQLite file always has `main`.
            RowKind::Connection => {
                let schema = item
                    .default_schema
                    .clone()
                    .or_else(|| item.catalog()?.current_schema.clone())
                    .or_else(|| {
                        (family(item.dialect) == Some(Family::Sqlite)).then(|| "main".to_owned())
                    });
                (Some(schema.ok_or(text::TABLE_FORM_NO_SCHEMA)?), None)
            }
            RowKind::Schema => (Some(row.name(connections).to_owned()), None),
            RowKind::Table | RowKind::Column => {
                let relation = row
                    .relation_ref(connections)
                    .ok_or(text::TABLE_FORM_REFUSED)?;
                (Some(relation.schema), Some(relation.relation))
            }
            RowKind::View => return Err(text::TABLE_FORM_VIEW),
            _ => return Err(text::TABLE_FORM_REFUSED),
        };
        let schema = schema.ok_or(text::TABLE_FORM_REFUSED)?;
        Ok((item.id, item.dialect, schema, table))
    }

    pub(super) fn can_open_table_form(&self) -> bool {
        self.workspace
            .navigator
            .current(&self.workspace.connections)
            .is_some_and(|row| self.table_form_source(&row).is_ok())
    }

    /// Opens the form of the table of a row, or the form of a new table of a schema or a
    /// connection.
    pub(super) fn open_table_form(&mut self, row: &Row) {
        let (connection, dialect, schema, table) = match self.table_form_source(row) {
            Ok(source) => source,
            Err(reason) => {
                self.status = Some(reason.to_owned());
                return;
            }
        };
        let Some(table) = table else {
            self.modals.table_form = Some(TableFormWindow {
                connection,
                form: TableForm::new_table(dialect, &schema),
            });
            return;
        };
        let Some(statements) = compare_table_sql(dialect, &schema, &table) else {
            return;
        };
        let relation = RelationRef {
            schema,
            relation: table,
        };
        let target = Target::relation(&relation, RelationKind::Table);
        self.start_catalog_read(
            connection,
            target,
            statements,
            super::definition::Purpose::Form,
        );
    }

    /// Opens the form with the rows of a finished read.
    pub(super) fn end_table_form_read(
        &mut self,
        connection: ConnectionId,
        target: Target,
        results: &[Vec<GridRow>],
    ) {
        let Some(dialect) = self.connection(connection).map(|item| item.dialect) else {
            return;
        };
        let model = schema::build(dialect, &target.schema, results);
        match TableForm::alter(model, &target.name) {
            Some(form) => self.modals.table_form = Some(TableFormWindow { connection, form }),
            None => self.status = Some(text::table_form_missing(&target.name)),
        }
    }

    pub(super) fn on_table_form_key(&mut self, key: KeyEvent) {
        let vim = self.vim();
        let Some(window) = &mut self.modals.table_form else {
            return;
        };
        let request = window.form.on_key(key, vim);
        self.after_table_form(request);
    }

    pub(super) fn on_table_form_mouse(&mut self, mouse: MouseEvent) {
        if mouse.kind != MouseEventKind::Down(MouseButton::Left) {
            return;
        }
        let Some(cell) = self.view.layout.table_form.cell_at(mouse.column, mouse.row) else {
            return;
        };
        let vim = self.vim();
        let Some(window) = &mut self.modals.table_form else {
            return;
        };
        let form = &mut window.form;
        let (section, row, place) = cell;
        // A click on a button or on the cell of the focus works as Enter.
        let press = section == Section::Buttons
            || (form.section, form.row, form.cell) == cell && form.edit.is_none();
        form.focus(section, row, place);
        if press {
            let request = form.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), vim);
            self.after_table_form(request);
        }
    }

    fn after_table_form(&mut self, request: Request) {
        match request {
            Request::Stay => {}
            Request::Close => self.modals.table_form = None,
            Request::Write(script) => {
                if let Some(window) = self.modals.table_form.take() {
                    let schema = window.form.schema;
                    self.open_text_console(window.connection, Some(schema), &script);
                }
            }
        }
    }
}
