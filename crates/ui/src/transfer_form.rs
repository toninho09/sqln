//! The dialog that chooses the target of a transfer of loaded rows.

use crossterm::event::{KeyCode, KeyEvent};
use sqln_core::cycle::next_choice;

use crate::exec::ConnectionId;
use crate::line_input::LineInput;
use crate::transfer::Mode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Connection,
    Schema,
    Table,
    Mode,
    Transfer,
    Cancel,
}

pub enum Request {
    None,
    Cancel,
    Transfer,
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
    pub source: Source,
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
            source,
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

    pub fn input(&self, field: Field) -> Option<&LineInput> {
        match field {
            Field::Schema => Some(&self.schema),
            Field::Table => Some(&self.table),
            _ => None,
        }
    }

    fn input_mut(&mut self) -> Option<&mut LineInput> {
        match self.focus {
            Field::Schema => Some(&mut self.schema),
            Field::Table => Some(&mut self.table),
            _ => None,
        }
    }

    fn stops(&self) -> Vec<Field> {
        vec![
            Field::Connection,
            Field::Schema,
            Field::Table,
            Field::Mode,
            Field::Transfer,
            Field::Cancel,
        ]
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
        let line = text.lines().next().unwrap_or("");
        if let Some(input) = self.input_mut() {
            input.insert(line);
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
        let text = self.input(self.focus).is_some();
        match key.code {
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
