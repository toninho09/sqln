use std::collections::HashMap;

use std::sync::Arc;

use super::{DiffTable, MEMORY_ERROR, Output};
use crate::compare::data::{key_hash, same};
use crate::grid::{Budget, Reservation, ResultTable, Row, RowWriter, Value};

/// The label of the first column for each kind of row.
const ADDED: &str = "+ added";
const REMOVED: &str = "- removed";
const BEFORE: &str = "~ before";
const AFTER: &str = "~ after";

pub(super) struct Diff {
    columns: Vec<String>,
    names: String,
    key: Vec<usize>,
    previous_index: HashMap<u64, Vec<usize>>,
    current_index: HashMap<u64, Vec<usize>>,
    matched: Vec<bool>,
    phase: u8,
    row: usize,
    added: usize,
    removed: usize,
    changed: usize,
    budget: Arc<Budget>,
    writer: RowWriter,
    rows: Vec<Row>,
    /// The bytes that the rows hold in the budget. The tab that shows them takes them.
    row_bytes: usize,
}

impl Diff {
    pub fn new(key: Vec<usize>, budget: &Arc<Budget>, columns: &[String], names: String) -> Self {
        let mut all = vec![crate::text::DIFF_CHANGE.to_owned()];
        all.extend(columns.iter().cloned());
        Self {
            columns: all,
            names,
            key,
            previous_index: HashMap::new(),
            current_index: HashMap::new(),
            matched: Vec::new(),
            phase: 0,
            row: 0,
            added: 0,
            removed: 0,
            changed: 0,
            budget: budget.clone(),
            writer: RowWriter::default(),
            rows: Vec::new(),
            row_bytes: 0,
        }
    }

    /// Adds a row of the grid: the label of the change, then the cells of `row`.
    fn emit(&mut self, label: &str, row: &Row) -> Result<(), &'static str> {
        self.writer.push(Value::Text(label));
        for value in row.cells() {
            self.writer.push(value);
        }
        let row = self.writer.finish();
        match self.budget.reserve(&row) {
            Reservation::Accepted(cost) => {
                self.row_bytes += cost;
                self.rows.push(row);
                Ok(())
            }
            Reservation::BudgetReached | Reservation::ValueTooLarge => Err(MEMORY_ERROR),
        }
    }

    /// Gives the rows and their reserved bytes to the tab that shows them.
    pub fn finish(&mut self) -> DiffTable {
        DiffTable {
            columns: std::mem::take(&mut self.columns),
            rows: std::mem::take(&mut self.rows),
            bytes: std::mem::take(&mut self.row_bytes),
            summary: format!(
                "{}: {} added, {} removed, {} changed",
                self.names, self.added, self.removed, self.changed
            ),
        }
    }

    fn keys_equal(&self, a: &Row, b: &Row) -> bool {
        self.key
            .iter()
            .all(|&column| same(cell(a, column), cell(b, column)))
    }

    pub fn step(
        &mut self,
        current: &ResultTable,
        previous: &ResultTable,
        output: &mut Output,
    ) -> Result<bool, &'static str> {
        if self.phase == 0 {
            if let Some(row) = previous.rows.get(self.row) {
                let hash = key_hash(row, self.key.iter().copied());
                if self.previous_index.get(&hash).is_some_and(|places| {
                    places
                        .iter()
                        .any(|&place| self.keys_equal(&previous.rows[place], row))
                }) {
                    return Err(
                        "Comparison canceled: duplicate key in Previous. Select more key columns.",
                    );
                }
                output.memory.reserve(128)?;
                self.previous_index.entry(hash).or_default().push(self.row);
                self.matched.push(false);
                self.row += 1;
                return Ok(false);
            }
            self.phase = 1;
            self.row = 0;
        }
        if self.phase == 1 {
            if let Some(row) = current.rows.get(self.row) {
                let hash = key_hash(row, self.key.iter().copied());
                if self.current_index.get(&hash).is_some_and(|places| {
                    places
                        .iter()
                        .any(|&place| self.keys_equal(&current.rows[place], row))
                }) {
                    return Err(
                        "Comparison canceled: duplicate key in Current. Select more key columns.",
                    );
                }
                output.memory.reserve(128)?;
                self.current_index.entry(hash).or_default().push(self.row);
                let found = self.previous_index.get(&hash).and_then(|places| {
                    places
                        .iter()
                        .copied()
                        .find(|&place| self.keys_equal(&previous.rows[place], row))
                });
                match found {
                    None => {
                        self.added += 1;
                        self.emit(ADDED, row)?;
                    }
                    Some(place) => {
                        self.matched[place] = true;
                        let old = &previous.rows[place];
                        if old.cells().zip(row.cells()).any(|(a, b)| !same(a, b)) {
                            self.changed += 1;
                            self.emit(BEFORE, old)?;
                            self.emit(AFTER, row)?;
                        }
                    }
                }
                self.row += 1;
                return Ok(false);
            }
            self.phase = 2;
            self.row = 0;
        }
        if self.row < previous.rows.len() {
            if !self.matched[self.row] {
                self.removed += 1;
                self.emit(REMOVED, &previous.rows[self.row])?;
            }
            self.row += 1;
            return Ok(false);
        }
        Ok(true)
    }
}

/// Returns true when a cell of a changed row differs from the same cell of its pair: the
/// row after a `~ before` row, or the row before a `~ after` row. The label column and the
/// rows of an added or removed key have no pair.
pub fn changed_cell(table: &ResultTable, row: usize, column: usize) -> bool {
    if column == 0 {
        return false;
    }
    let partner = match table.rows.get(row).map(|row| cell(row, 0)) {
        Some(Value::Text(label)) if label == BEFORE => row + 1,
        Some(Value::Text(label)) if label == AFTER => match row.checked_sub(1) {
            Some(partner) => partner,
            None => return false,
        },
        _ => return false,
    };
    match (table.rows.get(row), table.rows.get(partner)) {
        (Some(this), Some(other)) => !same(cell(this, column), cell(other, column)),
        _ => false,
    }
}

/// Returns which columns hold a changed cell in a difference table.
pub fn changed_columns(table: &ResultTable) -> Vec<bool> {
    let columns = table.columns.len();
    let mut changed = vec![false; columns];
    for (row, current) in table.rows.iter().enumerate() {
        if !matches!(cell(current, 0), Value::Text(label) if label == BEFORE) {
            continue;
        }
        let Some(partner) = table.rows.get(row + 1) else {
            continue;
        };
        for (column, flag) in changed.iter_mut().enumerate().skip(1) {
            if !same(cell(current, column), cell(partner, column)) {
                *flag = true;
            }
        }
    }
    changed
}

fn cell(row: &Row, column: usize) -> Value<'_> {
    row.get(column).unwrap_or(Value::Null)
}

impl Drop for Diff {
    fn drop(&mut self) {
        self.budget.release(self.row_bytes);
    }
}
