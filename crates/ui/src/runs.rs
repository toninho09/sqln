//! The window of the recorded statement runs.

use crossterm::event::KeyEvent;

use crate::filter_list::FilterList;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatementRow {
    pub key: String,
    pub line: String,
    pub runs: usize,
    pub last: u64,
    pub best: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunRow {
    pub age: String,
    pub ms: u64,
    pub delta: String,
    pub note: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunsRequest {
    None,
    Cancel,
    Back,
    Choose(usize),
}

pub struct RunsWindow {
    pub statements: FilterList<StatementRow>,
    pub runs: Option<FilterList<RunRow>>,
}

impl RunsWindow {
    pub fn new(statements: Vec<StatementRow>) -> Self {
        Self {
            statements: FilterList::new(statements, |row| row.line.clone()),
            runs: None,
        }
    }

    /// The filter of the list on screen: the runs of a statement, or the statements.
    pub fn input(&self) -> &crate::line_input::LineInput {
        match &self.runs {
            Some(runs) => runs.input(),
            None => self.statements.input(),
        }
    }

    pub fn set_input_cursor(&mut self, chars: usize) {
        match &mut self.runs {
            Some(runs) => runs.set_input_cursor(chars),
            None => self.statements.set_input_cursor(chars),
        }
    }

    pub fn show_runs(&mut self, rows: Vec<RunRow>) {
        self.runs = Some(FilterList::new(rows, |row| {
            format!("{} {} {} {}", row.age, row.ms, row.delta, row.note)
        }));
    }

    pub fn on_key(&mut self, key: KeyEvent) -> RunsRequest {
        if let Some(list) = &mut self.runs {
            return match list.on_key(key) {
                crate::filter_list::ListRequest::None => RunsRequest::None,
                crate::filter_list::ListRequest::Cancel => {
                    self.runs = None;
                    RunsRequest::Back
                }
                crate::filter_list::ListRequest::Choose(index) => RunsRequest::Choose(index),
            };
        }
        match self.statements.on_key(key) {
            crate::filter_list::ListRequest::None => RunsRequest::None,
            crate::filter_list::ListRequest::Cancel => RunsRequest::Cancel,
            crate::filter_list::ListRequest::Choose(index) => RunsRequest::Choose(index),
        }
    }

    pub fn paste(&mut self, text: &str) {
        if let Some(list) = &mut self.runs {
            list.paste(text);
        } else {
            self.statements.paste(text);
        }
    }

    pub fn move_by(&mut self, rows: isize) {
        if let Some(list) = &mut self.runs {
            list.move_by(rows);
        } else {
            self.statements.move_by(rows);
        }
    }

    pub fn shown_len(&self) -> usize {
        match &self.runs {
            Some(list) => list.shown().len(),
            None => self.statements.shown().len(),
        }
    }
}
