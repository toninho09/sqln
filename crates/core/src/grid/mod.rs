//! Result data: values, widths, cursor, selection, budget, and TSV copy.

mod binary;
mod budget;
pub mod highlight;
pub mod json;
pub mod paste;
mod row;
mod search;
mod tsv;

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub use self::binary::{Binary, HexError, parse_hex};
pub use self::budget::{Budget, DEFAULT_LIMIT, Reservation, SavedRow, row_cost};
pub use self::row::{Row, RowWriter};
pub use self::search::RowSearch;
pub use self::tsv::{delimited_text, hex, push_cell};

/// The limit of a width that the application calculates.
const MAX_COLUMN_WIDTH: usize = 40;
/// The cells of the arrow of an order after a header name: a space and the arrow.
pub const SORT_ARROW_WIDTH: usize = 2;
const MIN_COLUMN_WIDTH: usize = 4;
/// The columns between two columns of a grid: a space, a rule, and a space.
pub const COLUMN_GAP: usize = 3;
/// The limit of a width that the user sets.
const MAX_MANUAL_WIDTH: usize = 200;
/// The largest power of ten that a number keeps in its decimal form. A larger exponent
/// stays in the exponent form, so a value cannot fill the memory with zeros.
pub const MAX_EXPONENT: i64 = 4096;

/// A value keeps the text of the database. The variant only guides the presentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value<'a> {
    Null,
    Text(&'a str),
    Number(&'a str),
    Binary(Binary<'a>),
}

pub fn printable_char(c: char) -> char {
    match c {
        '\n' => '↵',
        '\r' => '␍',
        '\t' => '→',
        c if c.is_control() => '�',
        c => c,
    }
}

/// Replaces characters that the terminal must not interpret.
pub fn printable(text: &str) -> String {
    text.chars().map(printable_char).collect()
}

/// Works as `printable`, and it stops at the characters that fill `width` columns.
pub fn printable_start(text: &str, width: usize) -> String {
    let mut used = 0;
    text.chars()
        .map(printable_char)
        .take_while(|c| {
            used += c.width().unwrap_or(0);
            used <= width
        })
        .collect()
}

impl<'a> Value<'a> {
    pub fn binary(bytes: &'a [u8]) -> Self {
        Self::Binary(Binary::new(bytes))
    }

    /// Returns the text of a grid cell. It stays on one line.
    pub fn display(self) -> String {
        match self {
            Value::Null => "NULL".to_owned(),
            Value::Text(text) | Value::Number(text) => printable(text),
            Value::Binary(bytes) => bytes.text().map_or_else(|| hex(&bytes), str::to_owned),
        }
    }

    /// Returns the start of `display`, so a large value does not cost each frame.
    pub fn preview(self, width: usize) -> String {
        match self {
            Value::Null => "NULL".to_owned(),
            Value::Text(text) | Value::Number(text) => printable_start(text, width),
            Value::Binary(bytes) => match bytes.text() {
                Some(text) => printable_start(text, width),
                None => hex(&bytes[..bytes.len().min(width / 2)]),
            },
        }
    }

    /// Returns one search character and the next offset without copying the cell.
    #[inline]
    fn search_char(self, offset: usize) -> Option<(char, usize)> {
        let text = match self {
            Self::Null => "NULL",
            Self::Text(text) | Self::Number(text) => text,
            Self::Binary(bytes) => match bytes.text() {
                Some(text) => text,
                None => {
                    let c = match offset {
                        0 => '0',
                        1 => 'x',
                        _ => tsv::hex_digit(&bytes, offset - 2)?,
                    };
                    return Some((c, offset + 1));
                }
            },
        };
        let c = text.get(offset..)?.chars().next()?;
        Some((c, offset + c.len_utf8()))
    }

    /// Returns the complete text of the detail window.
    pub fn full_text(self) -> String {
        match self {
            Value::Null => "NULL".to_owned(),
            Value::Text(text) | Value::Number(text) => text.to_owned(),
            Value::Binary(_) => self.display(),
        }
    }
}

#[derive(Debug, Default)]
pub struct ResultTable {
    /// Changes when loaded values change, including pending grid edits.
    pub generation: u64,
    pub columns: Vec<String>,
    pub rows: Vec<Row>,
    pub bytes: usize,
    /// The width of each column for the loaded data.
    natural: Vec<usize>,
    /// The widths that the user sets. New rows do not change them.
    manual: Vec<Option<usize>>,
    /// The column whose header shows the arrow of an order. It is two cells wider, so
    /// the arrow does not cut its name.
    sorted: Option<usize>,
    /// The columns whose cells show a mark before the value, such as the step of a
    /// scale. Each one is one cell wider, so the mark does not cut the value.
    lead: Vec<bool>,
}

static NEXT_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
fn next_generation() -> u64 {
    NEXT_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl ResultTable {
    /// Invalidates external result-page references after a value change.
    pub fn invalidate(&mut self) {
        self.generation = next_generation();
    }
    pub fn new(columns: Vec<String>) -> Self {
        let natural: Vec<usize> = columns
            .iter()
            .map(|name| {
                printable(name)
                    .width()
                    .clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH)
            })
            .collect();
        let manual = vec![None; columns.len()];
        Self {
            generation: next_generation(),
            columns,
            rows: Vec::new(),
            bytes: 0,
            natural,
            manual,
            sorted: None,
            lead: Vec::new(),
        }
    }

    pub fn append(&mut self, rows: Vec<Row>, bytes: usize) {
        self.invalidate();
        for row in &rows {
            for (width, value) in self.natural.iter_mut().zip(row) {
                *width = (*width).max(cell_width(value)).min(MAX_COLUMN_WIDTH);
            }
        }
        self.rows.extend(rows);
        self.bytes += bytes;
    }

    /// Removes the first `count` rows. It returns their bytes, and the caller releases
    /// them from the budget.
    pub fn drop_front(&mut self, count: usize) -> usize {
        let count = count.min(self.rows.len());
        if count == 0 {
            return 0;
        }
        self.invalidate();
        let bytes: usize = self.rows.drain(..count).map(|row| row_cost(&row)).sum();
        self.bytes = self.bytes.saturating_sub(bytes);
        bytes
    }

    pub fn refresh_row_width(&mut self, index: usize) {
        self.invalidate();
        if let Some(row) = self.rows.get(index) {
            for (width, value) in self.natural.iter_mut().zip(row) {
                *width = (*width).max(cell_width(value)).min(MAX_COLUMN_WIDTH);
            }
        }
    }

    /// Returns the cells of a row inside a range of columns. It returns `None` for a row
    /// that the table does not have, and for a row without its last values.
    pub fn cells_in<'a>(
        &'a self,
        row: usize,
        columns: &std::ops::Range<usize>,
    ) -> Option<impl Iterator<Item = Value<'a>> + use<'a>> {
        let row = self
            .rows
            .get(row)
            .filter(|row| row.columns() >= columns.end)?;
        Some(row.cells().skip(columns.start).take(columns.len()))
    }

    pub fn width(&self, column: usize) -> usize {
        let lead = usize::from(self.lead.get(column).copied().unwrap_or(false));
        if let Some(width) = self.manual[column] {
            return width + lead;
        }
        let natural = self.natural[column] + lead;
        if self.sorted != Some(column) {
            return natural;
        }
        let header = printable(&self.columns[column]).width() + SORT_ARROW_WIDTH;
        natural.max(header.min(MAX_COLUMN_WIDTH))
    }

    /// Sets the column whose header shows the arrow of an order.
    pub fn set_sorted(&mut self, column: Option<usize>) {
        self.sorted = column;
    }

    /// Sets a column whose cells show a mark before the value.
    pub fn set_lead(&mut self, column: usize, lead: bool) {
        if column >= self.lead.len() {
            if !lead || column >= self.columns.len() {
                return;
            }
            self.lead.resize(self.columns.len(), false);
        }
        self.lead[column] = lead;
    }

    pub fn set_width(&mut self, column: usize, width: usize) {
        if let Some(manual) = self.manual.get_mut(column) {
            *manual = Some(width.clamp(MIN_COLUMN_WIDTH, MAX_MANUAL_WIDTH));
        }
    }

    pub fn resize(&mut self, column: usize, change: isize) {
        if column < self.manual.len() {
            self.set_width(column, self.width(column).saturating_add_signed(change));
        }
    }

    /// Returns the column to the width of the loaded data.
    pub fn reset_width(&mut self, column: usize) {
        if let Some(manual) = self.manual.get_mut(column) {
            *manual = None;
        }
    }

    pub fn tsv(&self, top: usize, bottom: usize, left: usize, right: usize) -> String {
        let rows = &self.rows[top..=bottom];
        // The heads of the cells take the place of the separators, and the rest is for
        // the quotes. A short guess doubles the text, and the pages that stay free cost
        // nothing.
        let size = rows.iter().map(Row::bytes).sum::<usize>();
        let size = size + size / 8;
        tsv::encode(rows, left, right, size)
    }
}

/// Stops at the column limit, so a long value does not cost a full scan.
fn cell_width(value: Value<'_>) -> usize {
    let text = match value {
        Value::Null => return 4,
        Value::Text(text) | Value::Number(text) => text,
        Value::Binary(bytes) => return bytes.len().saturating_mul(2).saturating_add(2),
    };
    let mut width = 0;
    for c in text.chars() {
        width += c.width().unwrap_or(1);
        if width >= MAX_COLUMN_WIDTH {
            break;
        }
    }
    width
}

/// The cursor, the selection, and the scroll position of one result.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GridView {
    pub row: usize,
    pub col: usize,
    pub anchor: Option<(usize, usize)>,
    pub top: usize,
    pub left: usize,
}

/// A selected range. The limits are inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub top: usize,
    pub bottom: usize,
    pub left: usize,
    pub right: usize,
}

impl GridView {
    pub fn selection(&self) -> Option<Range> {
        let (row, col) = self.anchor?;
        Some(Range {
            top: row.min(self.row),
            bottom: row.max(self.row),
            left: col.min(self.col),
            right: col.max(self.col),
        })
    }

    /// Returns the selection or, without one, the cell at the cursor.
    pub fn target(&self) -> Range {
        self.selection().unwrap_or(Range {
            top: self.row,
            bottom: self.row,
            left: self.col,
            right: self.col,
        })
    }

    pub fn move_to(&mut self, row: usize, col: usize, table: &ResultTable, extend: bool) {
        // A table without rows keeps no cursor row and no selection.
        if table.rows.is_empty() {
            self.row = 0;
            self.anchor = None;
            return;
        }
        if extend {
            self.anchor.get_or_insert((self.row, self.col));
        } else {
            self.anchor = None;
        }
        self.row = row.min(table.rows.len() - 1);
        self.col = col.min(table.columns.len().saturating_sub(1));
    }

    pub fn move_by(&mut self, rows: isize, cols: isize, table: &ResultTable, extend: bool) {
        let row = self.row.saturating_add_signed(rows);
        let col = self.col.saturating_add_signed(cols);
        self.move_to(row, col, table, extend);
    }

    pub fn select_row(&mut self, row: usize, table: &ResultTable) {
        if row < table.rows.len() && !table.columns.is_empty() {
            self.move_to(row, 0, table, false);
            self.anchor = Some((row, table.columns.len() - 1));
        }
    }

    pub fn select_all(&mut self, table: &ResultTable) {
        if !table.rows.is_empty() {
            self.anchor = Some((0, 0));
            self.row = table.rows.len() - 1;
            self.col = table.columns.len().saturating_sub(1);
        }
    }

    pub fn toggle_selection(&mut self) {
        self.anchor = if self.anchor.is_some() {
            None
        } else {
            Some((self.row, self.col))
        };
    }

    pub fn copy(&self, table: &ResultTable) -> Option<String> {
        if table.rows.is_empty() {
            return None;
        }
        let range = self.target();
        let last = table.rows.len() - 1;
        Some(table.tsv(
            range.top.min(last),
            range.bottom.min(last),
            range.left,
            range.right,
        ))
    }

    /// Moves the scroll position so that the cursor stays visible.
    pub fn keep_visible(&mut self, rows: usize, table: &ResultTable, width: usize) {
        if self.row < self.top {
            self.top = self.row;
        } else if rows > 0 && self.row >= self.top + rows {
            self.top = self.row + 1 - rows;
        }
        if self.col < self.left {
            self.left = self.col;
        } else if self.left < self.col {
            // The window that fits ends at the cursor. One walk back from it finds its
            // start, instead of summing the range again for each column that leaves.
            let floor = self.left;
            let (mut left, mut used) = (self.col, table.width(self.col) + COLUMN_GAP);
            while left > floor {
                let with_previous = used + table.width(left - 1) + COLUMN_GAP;
                if with_previous > width {
                    break;
                }
                left -= 1;
                used = with_previous;
            }
            self.left = left;
        }
    }

    /// Returns the number of columns from `left` that fit whole in `width`, with the gap
    /// after each one, as `keep_visible` counts them. A column wider than `width` counts
    /// as one.
    pub fn fitting_columns(&self, table: &ResultTable, width: usize) -> usize {
        let mut used = 0;
        let count = (self.left..table.columns.len())
            .take_while(|column| {
                used += table.width(*column) + COLUMN_GAP;
                used <= width
            })
            .count();
        count
            .max(1)
            .min(table.columns.len().saturating_sub(self.left))
    }

    /// Returns the first column of the window that ends at the last column. The window
    /// stops there, so a horizontal scroll bar ends at this column. A grid where all the
    /// columns fit returns 0.
    pub fn last_window_start(&self, table: &ResultTable, width: usize) -> usize {
        let Some(last) = table.columns.len().checked_sub(1) else {
            return 0;
        };
        // One walk back from the last column finds the start of the window.
        let (mut floor, mut used) = (last, table.width(last) + COLUMN_GAP);
        while floor > 0 {
            used += table.width(floor - 1) + COLUMN_GAP;
            if used > width {
                break;
            }
            floor -= 1;
        }
        floor
    }

    /// Moves the first visible column to `left`, as a horizontal scroll bar does. The
    /// window stops where the last column fits. A cursor outside the window moves to its
    /// nearest column and the selection clears.
    pub fn scroll_columns_to(&mut self, left: usize, table: &ResultTable, width: usize) {
        if table.columns.is_empty() {
            return;
        }
        self.left = left.min(self.last_window_start(table, width));
        let end = self.left + self.fitting_columns(table, width) - 1;
        let col = self.col.clamp(self.left, end);
        if col != self.col {
            self.col = col;
            self.anchor = None;
        }
    }
}
