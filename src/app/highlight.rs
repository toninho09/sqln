//! The conditional formats of the columns of the grid on screen.

use super::{App, Picker, PickerKind};
use crate::console::ResultTab;
use crate::grid::Value;
use crate::grid::highlight::{CellFormat, is_number_column};
use crate::ui::text;

/// The places of the choices in `text::COLUMN_FORMATS`.
const SCALE: usize = 0;
const NEGATIVE: usize = 1;
const EQUAL: usize = 2;

impl App {
    /// Opens the formats of the column at the cursor of the grid on screen.
    pub(super) fn open_column_format(&mut self) {
        let Some(result) = self.active_result() else {
            self.status = Some(text::FORMAT_NO_CELL.to_owned());
            return;
        };
        let view = result.view;
        let Some(column) = result.table.columns.get(view.col).cloned() else {
            self.status = Some(text::FORMAT_NO_CELL.to_owned());
            return;
        };
        let value = match result
            .table
            .rows
            .get(view.row)
            .and_then(|row| row.get(view.col))
        {
            None => {
                self.status = Some(text::FORMAT_NO_CELL.to_owned());
                return;
            }
            Some(Value::Null) => None,
            Some(value) => Some(value.full_text()),
        };
        self.modals.picker = Some(Picker {
            items: text::COLUMN_FORMATS.map(str::to_owned).to_vec(),
            title: text::title_column_format(&column),
            kind: PickerKind::ColumnFormat { column, value },
            cursor: 0,
            loading: false,
        });
    }

    /// Applies the format at place `choice` of the list to `column`. A scale and the
    /// negative values need a column of numbers.
    pub(super) fn choose_column_format(
        &mut self,
        column: &str,
        value: Option<String>,
        choice: usize,
    ) {
        let Some(result) = self.active_result_mut() else {
            return;
        };
        let format = match choice {
            SCALE => CellFormat::Scale,
            NEGATIVE => CellFormat::Negative,
            EQUAL => CellFormat::Equal(value),
            _ => {
                result.formats.clear(column);
                return;
            }
        };
        let numbers = result
            .table
            .columns
            .iter()
            .position(|name| name == column)
            .is_some_and(|index| is_number_column(&result.table, index));
        if matches!(format, CellFormat::Scale | CellFormat::Negative) && !numbers {
            self.status = Some(text::FORMAT_NOT_NUMBERS.to_owned());
            return;
        }
        result.formats.set(column, format);
    }

    /// Returns the result on screen that `active_result` returns, for a change.
    fn active_result_mut(&mut self) -> Option<&mut ResultTab> {
        self.active_result()?;
        if self.compare().is_some() {
            return self.compare_mut().map(|tab| &mut tab.result);
        }
        if self.table().is_some() {
            return self.table_mut().map(|tab| &mut tab.result);
        }
        let console = self.console_mut();
        console.results.get_mut(console.active)
    }
}
