//! The list of the schemas of a connection: the names of the field and of the server.

use crossterm::event::{KeyCode, KeyEvent};

use super::*;
use crate::mark_list::{MarkList, MarkRequest};

impl ConnectionForm {
    /// Opens the list of the schemas. The names of the field are marked. The names of
    /// the server arrive later.
    pub fn open_schema_list(&mut self) {
        let marked = schema_names(self.text(Field::Schemas));
        self.schema_list = Some(SchemaList {
            loading: true,
            list: MarkList::new(Vec::new(), marked),
        });
    }

    /// Shows the names of the server in the open list.
    pub fn fill_schema_list(&mut self, names: Vec<String>) {
        if let Some(open) = &mut self.schema_list {
            open.list = MarkList::new(names, open.list.marked().to_vec());
            open.loading = false;
        }
    }

    pub fn close_schema_list(&mut self) {
        self.schema_list = None;
    }

    /// Writes the marked names in the field, and it closes the list.
    fn end_schema_list(&mut self, names: &[String]) {
        self.set(Field::Schemas, names.join(", "));
        self.focus_on(Field::Schemas);
        self.cursor = self.focused_len();
        self.close_schema_list();
    }

    pub(super) fn on_schema_list_key(&mut self, key: KeyEvent) {
        let Some(open) = &mut self.schema_list else {
            return;
        };
        if open.loading {
            if key.code == KeyCode::Esc {
                self.test = None;
                self.close_schema_list();
            }
            return;
        }
        match open.list.on_key(key) {
            MarkRequest::None => {}
            MarkRequest::Cancel => self.close_schema_list(),
            MarkRequest::Done(names) => self.end_schema_list(&names),
        }
    }
}
