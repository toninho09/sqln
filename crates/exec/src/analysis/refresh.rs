//! The cells that an auto-refresh changed. A print keeps one hash for each cell of the
//! old rows, so the old rows can leave the budget before the new rows arrive.

use std::collections::{HashMap, HashSet};

use crate::compare::data::key_hash;
use crate::grid::ResultTable;

/// The most cells that a print or a compare reads. The work runs on the interface thread
/// at the start and at the end of a refresh, so it stays short.
pub const PRINT_CELLS: usize = 200_000;

/// The hashes of the old rows of a result.
#[derive(Debug, Clone)]
pub struct RefreshPrint {
    columns: Vec<String>,
    /// The names of the key columns. An empty list compares row N with row N.
    key: Vec<String>,
    /// The cell hashes of each row, by the hash of its key or by its position.
    rows: HashMap<u64, Vec<u64>>,
    /// The count of old rows.
    count: usize,
    /// True when the print holds every old row.
    complete: bool,
}

/// The changes that an auto-refresh found. The marks apply only to the table of
/// `generation`: a sort, an edit, or new rows change the generation and hide them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RefreshMarks {
    pub generation: u64,
    /// The cells (row, column) whose value changed.
    pub cells: HashSet<(usize, usize)>,
    /// The rows that the old result did not have.
    pub added: HashSet<usize>,
    /// The columns that hold at least one changed cell.
    columns: HashSet<usize>,
    /// The count of rows with a changed cell.
    pub changed: usize,
    /// The count of old rows that the new result does not have.
    pub removed: usize,
}

/// The count of rows that a print or a compare reads for this many columns.
fn row_limit(columns: usize) -> usize {
    PRINT_CELLS / columns.max(1)
}

/// The places of the key columns, or `None` when a name is not in `columns`.
fn key_places(columns: &[String], key: &[String]) -> Option<Vec<usize>> {
    key.iter()
        .map(|name| columns.iter().position(|column| column == name))
        .collect()
}

fn cell_hashes(row: &crate::grid::Row, columns: usize) -> Vec<u64> {
    (0..columns)
        .map(|column| key_hash(row, std::iter::once(column)))
        .collect()
}

impl RefreshPrint {
    /// Reads the hashes of `table`. A key name that the table does not have makes a
    /// print by position.
    pub fn of(table: &ResultTable, key: &[String]) -> Self {
        let places = key_places(&table.columns, key).unwrap_or_default();
        let key = if places.is_empty() {
            Vec::new()
        } else {
            key.to_vec()
        };
        let width = table.columns.len();
        let limit = row_limit(width);
        let mut rows = HashMap::new();
        for (index, row) in table.rows.iter().take(limit).enumerate() {
            let id = if places.is_empty() {
                index as u64
            } else {
                key_hash(row, places.iter().copied())
            };
            // A key that repeats keeps its first row.
            rows.entry(id).or_insert_with(|| cell_hashes(row, width));
        }
        Self {
            columns: table.columns.clone(),
            key,
            rows,
            count: table.rows.len(),
            complete: table.rows.len() <= limit,
        }
    }

    /// Compares the new rows of `table` with the print. It returns `None` when the
    /// columns changed, because the cells do not match then.
    pub fn marks(&self, table: &ResultTable) -> Option<RefreshMarks> {
        if table.columns != self.columns {
            return None;
        }
        let places = key_places(&table.columns, &self.key)?;
        let width = table.columns.len();
        let limit = row_limit(width);
        let mut marks = RefreshMarks {
            generation: table.generation,
            ..RefreshMarks::default()
        };
        let mut seen = 0;
        for (index, row) in table.rows.iter().take(limit).enumerate() {
            let id = if places.is_empty() {
                index as u64
            } else {
                key_hash(row, places.iter().copied())
            };
            let Some(old) = self.rows.get(&id) else {
                // A row out of the print is unknown, not new.
                if self.complete {
                    marks.added.insert(index);
                }
                continue;
            };
            seen += 1;
            let before = marks.cells.len();
            for (column, hash) in cell_hashes(row, width).into_iter().enumerate() {
                if old.get(column) != Some(&hash) {
                    marks.cells.insert((index, column));
                    marks.columns.insert(column);
                }
            }
            if marks.cells.len() > before {
                marks.changed += 1;
            }
        }
        // A part that a limit did not read can still hold the old rows.
        if self.complete && table.rows.len() <= limit {
            marks.removed = self.count.saturating_sub(seen);
        }
        Some(marks)
    }
}

impl RefreshMarks {
    /// True when the refresh changed nothing.
    pub fn is_empty(&self) -> bool {
        self.changed == 0 && self.added.is_empty() && self.removed == 0
    }

    /// True when the cell changed in the table of this generation.
    pub fn changed_cell(&self, generation: u64, row: usize, column: usize) -> bool {
        self.generation == generation && self.cells.contains(&(row, column))
    }

    /// True when the row is new in the table of this generation.
    pub fn added_row(&self, generation: u64, row: usize) -> bool {
        self.generation == generation && self.added.contains(&row)
    }

    /// Returns which columns hold a changed cell in the table of this generation.
    pub fn changed_columns(&self, generation: u64, columns: usize) -> Vec<bool> {
        let mut changed = vec![false; columns];
        if self.generation == generation {
            for &column in &self.columns {
                if let Some(flag) = changed.get_mut(column) {
                    *flag = true;
                }
            }
        }
        changed
    }
}
