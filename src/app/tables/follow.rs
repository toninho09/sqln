//! Following a foreign key from a table row to the rows that it references.

use crate::app::{App, Picker, PickerKind};
use crate::catalog::{Columns, Relation, RelationRef};
use crate::exec::ConnectionId;
use crate::table::{Follow, TableTab, follow_choices};
use crate::ui::text;

impl App {
    /// Returns true when the tab on screen shows the rows of a table, and its keys are not
    /// known to be absent.
    pub(in crate::app) fn can_follow_key(&self) -> bool {
        let Some(tab) = self.table() else {
            return false;
        };
        if !tab.filters
            || tab.filter_only
            || tab.is_view
            || tab.structure.is_some()
            || !tab.result.edits.is_empty()
            || tab.edit_uncertain
        {
            return false;
        }
        match self.tab_relation(tab) {
            Some(relation) => {
                relation.columns == Columns::NotLoaded
                    || !relation.foreign_keys.is_empty()
                    || !relation.referencing.is_empty()
            }
            None => false,
        }
    }

    pub(super) fn tab_relation(&self, tab: &TableTab) -> Option<&Relation> {
        let catalog = self.catalog(tab.connection)?;
        let relation = &tab.relation;
        let (_, found) = catalog.relation(Some(&relation.schema), &relation.relation)?;
        Some(found)
    }

    /// Follows a key of the row of the cursor. The keys of the table arrive with its
    /// columns, so a table without them reads them first.
    pub(in crate::app) fn follow_key(&mut self) {
        if !self.can_follow_key() {
            self.status = Some(text::FOLLOW_REFUSED.to_owned());
            return;
        }
        let Some(tab) = self.table() else { return };
        let (id, connection) = (tab.id, tab.connection);
        let Some(relation) = self.tab_relation(tab) else {
            return;
        };
        if relation.columns == Columns::NotLoaded {
            let relation = tab.relation.clone();
            self.pending.follow = Some(id);
            self.request_columns(connection, relation);
            return;
        }
        let Some(dialect) = self.dialect_of(connection) else {
            return;
        };
        let view = &tab.result.view;
        let table = &tab.result.table;
        let mut choices = match table.rows.get(view.row) {
            Some(row) => follow_choices(
                &tab.relation.schema,
                relation,
                &table.columns,
                row,
                view.col,
                dialect,
            ),
            None => Vec::new(),
        };
        match choices.len() {
            0 => self.status = Some(text::FOLLOW_NONE.to_owned()),
            1 => self.go_follow(connection, choices.remove(0)),
            _ => {
                self.modals.picker = Some(Picker {
                    items: choices.iter().map(|choice| choice.label.clone()).collect(),
                    kind: PickerKind::Follow {
                        connection,
                        choices,
                    },
                    title: text::TITLE_FOLLOW.to_owned(),
                    cursor: 0,
                    loading: false,
                });
            }
        }
    }

    /// Opens the tab of the target of a key with the filter of the row.
    pub(in crate::app) fn go_follow(&mut self, connection: ConnectionId, follow: Follow) {
        self.open_relation(connection, follow.target, false, Some(follow.filter));
    }

    /// Follows the key of a tab that waited for the keys of its table.
    pub(in crate::app) fn continue_follow(
        &mut self,
        connection: ConnectionId,
        relation: &RelationRef,
    ) {
        let Some(id) = self.pending.follow else {
            return;
        };
        let Some(tab) = self.tabs.tables.iter().find(|tab| tab.id == id) else {
            self.pending.follow = None;
            return;
        };
        if tab.connection != connection || tab.relation != *relation {
            return;
        }
        self.pending.follow = None;
        if self.table().is_some_and(|tab| tab.id == id) {
            self.follow_key();
        }
    }
}
