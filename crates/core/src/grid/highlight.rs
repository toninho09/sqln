//! Conditional formats of the columns of a grid: a scale of the numbers, the negative
//! numbers, and the values equal to one value. The formats are for the session only.

use super::{ResultTable, Value};

/// The steps of a scale.
pub const SCALE_STEPS: usize = 5;
/// The mark of each step of a scale, from the lowest value to the highest. The marks
/// show the scale also without colors.
pub const SCALE_MARKS: [char; SCALE_STEPS] = ['▁', '▂', '▃', '▅', '▇'];

/// The format of one column.
#[derive(Clone, Debug, PartialEq)]
pub enum CellFormat {
    /// Each number gets the step of its place between the lowest and the highest
    /// loaded number of the column.
    Scale,
    /// A number below zero.
    Negative,
    /// A value equal to this text. `None` is NULL.
    Equal(Option<String>),
}

/// The mark of one cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellMark {
    /// The step of the scale, from 0 (the lowest) to `SCALE_STEPS - 1`.
    Step(usize),
    Negative,
    Equal,
}

/// The formats of the columns of one grid, by column name. A new run with a column of
/// the same name keeps its format.
#[derive(Clone, Debug, Default)]
pub struct ColumnFormats {
    rules: Vec<(String, CellFormat)>,
    /// The table generation, and for each column of the table its format and the
    /// lowest and highest numbers of a scale.
    prepared: Option<(u64, Vec<Option<Prepared>>)>,
}

#[derive(Clone, Debug)]
struct Prepared {
    format: CellFormat,
    range: Option<(f64, f64)>,
}

impl ColumnFormats {
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Returns the format of a column.
    pub fn of(&self, column: &str) -> Option<&CellFormat> {
        self.rules
            .iter()
            .find(|(name, _)| name == column)
            .map(|(_, format)| format)
    }

    /// Sets the format of a column. It replaces the earlier format of the column.
    pub fn set(&mut self, column: &str, format: CellFormat) {
        self.prepared = None;
        match self.rules.iter_mut().find(|(name, _)| name == column) {
            Some(rule) => rule.1 = format,
            None => self.rules.push((column.to_owned(), format)),
        }
    }

    /// Removes the format of a column. Returns false when the column had no format.
    pub fn clear(&mut self, column: &str) -> bool {
        self.prepared = None;
        let count = self.rules.len();
        self.rules.retain(|(name, _)| name != column);
        self.rules.len() != count
    }

    /// Keeps only the formats of the columns of `columns`. A new run calls it, so a
    /// column that left drops its format.
    pub fn keep_columns(&mut self, columns: &[String]) {
        self.prepared = None;
        self.rules.retain(|(name, _)| columns.contains(name));
    }

    /// Returns which columns have a scale, so each cell reserves the step mark.
    pub fn scales(&self, columns: &[String]) -> Vec<bool> {
        columns
            .iter()
            .map(|name| matches!(self.of(name), Some(CellFormat::Scale)))
            .collect()
    }

    /// Reads the places of the columns and the range of each scale again when the
    /// values of the table changed. Call it before `mark`.
    pub fn prepare(&mut self, table: &ResultTable) {
        if self.rules.is_empty()
            || self
                .prepared
                .as_ref()
                .is_some_and(|(generation, _)| *generation == table.generation)
        {
            return;
        }
        let places = table
            .columns
            .iter()
            .enumerate()
            .map(|(index, name)| {
                let format = self.of(name)?.clone();
                let range = (format == CellFormat::Scale)
                    .then(|| number_range(table, index))
                    .flatten();
                Some(Prepared { format, range })
            })
            .collect();
        self.prepared = Some((table.generation, places));
    }

    /// Returns the mark of a cell, or `None` when the cell has no mark.
    pub fn mark(&self, column: usize, value: Value) -> Option<CellMark> {
        let (_, places) = self.prepared.as_ref()?;
        let place = places.get(column)?.as_ref()?;
        match &place.format {
            CellFormat::Scale => {
                let (low, high) = place.range?;
                Some(CellMark::Step(step(number(value)?, low, high)))
            }
            CellFormat::Negative => (number(value)? < 0.0).then_some(CellMark::Negative),
            CellFormat::Equal(wanted) => {
                let equal = match (wanted, value) {
                    (None, Value::Null) => true,
                    (Some(wanted), Value::Text(text) | Value::Number(text)) => wanted == text,
                    (Some(wanted), Value::Binary(_)) => *wanted == value.full_text(),
                    _ => false,
                };
                equal.then_some(CellMark::Equal)
            }
        }
    }
}

/// Returns the number of a value: a number, or a text that holds only a number.
pub fn number(value: Value) -> Option<f64> {
    let text = match value {
        Value::Number(text) | Value::Text(text) => text,
        Value::Null | Value::Binary(_) => return None,
    };
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
}

/// Returns true when each loaded value of a column that is not NULL is a number, and at
/// least one value is a number.
pub fn is_number_column(table: &ResultTable, column: usize) -> bool {
    let mut found = false;
    for row in &table.rows {
        match row.get(column) {
            None | Some(Value::Null) => {}
            Some(value) if number(value).is_some() => found = true,
            Some(_) => return false,
        }
    }
    found
}

fn number_range(table: &ResultTable, column: usize) -> Option<(f64, f64)> {
    table
        .rows
        .iter()
        .filter_map(|row| number(row.get(column)?))
        .fold(None, |range, value| match range {
            None => Some((value, value)),
            Some((low, high)) => Some((value.min(low), value.max(high))),
        })
}

/// Returns the step of a number. All numbers are in the highest step when the lowest
/// and the highest number are equal.
fn step(value: f64, low: f64, high: f64) -> usize {
    if high <= low {
        return SCALE_STEPS - 1;
    }
    let place = (value - low) / (high - low);
    ((place * SCALE_STEPS as f64) as usize).min(SCALE_STEPS - 1)
}
