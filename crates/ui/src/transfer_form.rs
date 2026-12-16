//! The dialog that chooses the target of a transfer of loaded rows.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use sqln_core::cycle::next_choice;

use crate::catalog::RelationRef;
use crate::exec::ConnectionId;
use crate::line_input::LineInput;
use crate::mark_list::{MarkList, MarkRequest};
use crate::transfer::Mode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Connection,
    Schema,
    Table,
    Mode,
    /// The columns of the upsert key, separated by commas. Only an upsert shows it.
    Key,
    Transfer,
    Cancel,
}

pub enum Request {
    None,
    Cancel,
    Transfer,
    /// `Ctrl+O` on the key: the list of the columns of the target table.
    KeyList,
}

/// The list of the columns of the target table, opened from the key field. The names
/// of the field are marked; the columns arrive later when the catalog lacks them.
pub struct KeyList {
    pub connection: ConnectionId,
    pub relation: RelationRef,
    pub loading: bool,
    pub list: MarkList,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub id: ConnectionId,
    pub name: String,
    pub schema: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    pub columns: usize,
    pub rows: usize,
}

pub struct TransferForm {
    pub focus: Field,
    pub targets: Vec<Target>,
    pub target: usize,
    pub mode: Mode,
    pub note: Option<String>,
    schema: LineInput,
    table: LineInput,
    key: LineInput,
    pub source: Source,
    pub key_list: Option<KeyList>,
}

impl TransferForm {
    pub fn new(source: Source, targets: Vec<Target>) -> Self {
        let mut schema = LineInput::default();
        if let Some(target) = targets.first() {
            schema.set(&target.schema);
        }
        Self {
            focus: Field::Connection,
            targets,
            target: 0,
            mode: Mode::Insert,
            note: None,
            schema,
            table: LineInput::default(),
            key: LineInput::default(),
            source,
            key_list: None,
        }
    }

    pub fn current(&self) -> Option<&Target> {
        self.targets.get(self.target)
    }

    pub fn schema_text(&self) -> String {
        self.schema.text().trim().to_owned()
    }

    pub fn table_text(&self) -> String {
        self.table.text().trim().to_owned()
    }

    /// The columns of the upsert key, or an empty list for the primary key. An insert
    /// has no key.
    pub fn key_columns(&self) -> Vec<String> {
        if self.mode != Mode::Upsert {
            return Vec::new();
        }
        self.key
            .text()
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// Opens the list of the columns of `relation`. `columns` is `None` while they load.
    pub fn open_key_list(
        &mut self,
        connection: ConnectionId,
        relation: RelationRef,
        columns: Option<Vec<String>>,
    ) {
        let marked = self.key_columns();
        self.key_list = Some(KeyList {
            connection,
            relation,
            loading: columns.is_none(),
            list: MarkList::new(columns.unwrap_or_default(), marked),
        });
    }

    /// Shows the columns that arrived, when the open list waits for them.
    pub fn fill_key_list(
        &mut self,
        connection: ConnectionId,
        relation: &RelationRef,
        columns: Vec<String>,
    ) {
        if let Some(open) = self.key_list.as_mut().filter(|open| {
            open.loading && open.connection == connection && &open.relation == relation
        }) {
            open.list = MarkList::new(columns, open.list.marked().to_vec());
            open.loading = false;
        }
    }

    /// Closes the list that waits for the columns of `relation`, with the reason.
    pub fn fail_key_list(
        &mut self,
        connection: ConnectionId,
        relation: &RelationRef,
        reason: String,
    ) {
        if self.key_list.as_ref().is_some_and(|open| {
            open.loading && open.connection == connection && &open.relation == relation
        }) {
            self.key_list = None;
            self.note = Some(reason);
        }
    }

    fn on_key_list_key(&mut self, key: KeyEvent) {
        let Some(open) = &mut self.key_list else {
            return;
        };
        if open.loading {
            if key.code == KeyCode::Esc {
                self.key_list = None;
            }
            return;
        }
        match open.list.on_key(key) {
            MarkRequest::None => {}
            MarkRequest::Cancel => self.key_list = None,
            MarkRequest::Done(names) => {
                self.key.set(&names.join(", "));
                self.key_list = None;
            }
        }
    }

    /// Pastes in the open list of the columns, or in the focused field.
    pub fn paste_key_list(&mut self, text: &str) -> bool {
        match &mut self.key_list {
            Some(open) if !open.loading => {
                open.list.paste(text);
                true
            }
            Some(_) => true,
            None => false,
        }
    }

    pub fn input(&self, field: Field) -> Option<&LineInput> {
        match field {
            Field::Schema => Some(&self.schema),
            Field::Table => Some(&self.table),
            Field::Key => Some(&self.key),
            _ => None,
        }
    }

    fn input_mut(&mut self) -> Option<&mut LineInput> {
        match self.focus {
            Field::Schema => Some(&mut self.schema),
            Field::Table => Some(&mut self.table),
            Field::Key => Some(&mut self.key),
            _ => None,
        }
    }

    /// The fields in the order of the focus. The key shows only for an upsert.
    pub fn stops(&self) -> Vec<Field> {
        let mut stops = vec![Field::Connection, Field::Schema, Field::Table, Field::Mode];
        if self.mode == Mode::Upsert {
            stops.push(Field::Key);
        }
        stops.extend([Field::Transfer, Field::Cancel]);
        stops
    }

    fn move_focus(&mut self, forward: bool) {
        self.focus = next_choice(&self.stops(), self.focus, forward);
    }

    fn step(&mut self, forward: bool) {
        if self.focus == Field::Mode {
            self.mode = match (self.mode, forward) {
                (Mode::Insert, true) | (Mode::Upsert, false) => Mode::Upsert,
                _ => Mode::Insert,
            };
            return;
        }
        if self.focus == Field::Connection {
            if self.targets.is_empty() {
                return;
            }
            let options: Vec<usize> = (0..self.targets.len()).collect();
            if let Some(next) = options.iter().position(|index| *index == self.target) {
                let next = if forward {
                    (next + 1) % options.len()
                } else {
                    (next + options.len() - 1) % options.len()
                };
                self.target = next;
                if let Some(target) = self.targets.get(self.target) {
                    self.schema.set(&target.schema);
                }
            }
        } else {
            self.move_focus(forward);
        }
    }

    pub fn paste(&mut self, text: &str) {
        if self.paste_key_list(text) {
            return;
        }
        let line = text.lines().next().unwrap_or("");
        if let Some(input) = self.input_mut() {
            input.insert(line);
        }
    }

    /// Moves the cursor of the focused text to a character. The mouse uses this.
    pub fn set_cursor(&mut self, chars: usize) {
        if let Some(input) = self.input_mut() {
            input.set_cursor(chars);
        }
    }

    pub fn focus_on(&mut self, field: Field) {
        self.focus = field;
    }

    pub fn press(&mut self) -> Request {
        match self.focus {
            Field::Transfer => Request::Transfer,
            Field::Cancel => Request::Cancel,
            Field::Connection | Field::Mode => {
                self.step(true);
                Request::None
            }
            _ => Request::None,
        }
    }

    pub fn on_key(&mut self, key: KeyEvent) -> Request {
        self.note = None;
        if self.key_list.is_some() {
            self.on_key_list_key(key);
            return Request::None;
        }
        let text = self.input(self.focus).is_some();
        match key.code {
            KeyCode::Char('o')
                if key.modifiers == KeyModifiers::CONTROL && self.focus == Field::Key =>
            {
                Request::KeyList
            }
            KeyCode::Esc => Request::Cancel,
            KeyCode::Enter if self.focus == Field::Transfer => Request::Transfer,
            KeyCode::Enter if self.focus == Field::Cancel => Request::Cancel,
            KeyCode::Enter => {
                if matches!(self.focus, Field::Connection | Field::Mode) {
                    self.step(true);
                } else {
                    self.move_focus(true);
                }
                Request::None
            }
            KeyCode::Tab => {
                self.move_focus(true);
                Request::None
            }
            KeyCode::BackTab => {
                self.move_focus(false);
                Request::None
            }
            KeyCode::Down => {
                self.step(true);
                Request::None
            }
            KeyCode::Up => {
                self.step(false);
                Request::None
            }
            KeyCode::Left if !text => {
                self.step(false);
                Request::None
            }
            KeyCode::Right if !text => {
                self.step(true);
                Request::None
            }
            _ => {
                if let Some(input) = self.input_mut() {
                    input.on_key(key);
                }
                Request::None
            }
        }
    }
}
