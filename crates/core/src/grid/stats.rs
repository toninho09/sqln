//! The numbers of a selection of the grid: count, sum, average, lowest, and highest.

use super::highlight::number;
use super::{Range, ResultTable};

/// The numbers of the cells of a selection. A masked value is text, so it counts only
/// as a cell.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SelectionStats {
    /// The selected cells.
    pub cells: usize,
    /// The cells with a number.
    pub numbers: usize,
    pub sum: f64,
    pub min: f64,
    pub max: f64,
}

impl SelectionStats {
    /// Returns the average of the numbers, or `None` without numbers.
    pub fn average(&self) -> Option<f64> {
        (self.numbers > 0).then(|| self.sum / self.numbers as f64)
    }
}

/// Reads the numbers of the cells of a range. The columns of the range are view
/// positions.
pub fn selection_stats(table: &ResultTable, range: Range) -> SelectionStats {
    let columns = table.view_columns(range.left, range.right);
    let mut stats = SelectionStats {
        min: f64::INFINITY,
        max: f64::NEG_INFINITY,
        ..SelectionStats::default()
    };
    let bottom = range.bottom.min(table.rows.len().saturating_sub(1));
    for row in table.rows.iter().take(bottom + 1).skip(range.top) {
        let cells: Vec<_> = row.cells().collect();
        for column in &columns {
            stats.cells += 1;
            if let Some(value) = cells.get(*column).and_then(|value| number(*value)) {
                stats.numbers += 1;
                stats.sum += value;
                stats.min = stats.min.min(value);
                stats.max = stats.max.max(value);
            }
        }
    }
    if stats.numbers == 0 {
        stats.min = 0.0;
        stats.max = 0.0;
    }
    stats
}

/// Writes a number in a short form: an integer without decimals, other numbers with at
/// most four decimals and without zeros at the end.
pub fn short_number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        return format!("{value:.0}");
    }
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}
