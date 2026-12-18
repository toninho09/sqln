//! The keys of a JSON column of a console result as columns of a new result tab.

use super::App;
use crate::grid::Value;
use crate::grid::json_columns::expand_json;
use crate::ui::text;

impl App {
    /// Returns true when the cursor column of a console result can expand.
    pub(super) fn json_expand_available(&self) -> bool {
        self.console_on_screen()
            && !self.console().is_busy()
            && self.active_result().is_some_and(|result| {
                !result.plan && result.chart.is_none() && !result.table.rows.is_empty()
            })
    }

    /// Adds a column for each first-level key of the JSON objects of the cursor column,
    /// in a new result tab after the grids of the statement.
    pub(super) fn expand_json_column(&mut self) {
        if self.table().is_some() || self.compare().is_some() {
            self.status = Some(text::JSON_TABLE_TAB.to_owned());
            return;
        }
        let Some(result) = self
            .active_result()
            .filter(|_| self.json_expand_available())
        else {
            self.status = Some(text::JSON_NO_CELL.to_owned());
            return;
        };
        let column = result.view.col;
        let masked = result.table.rows.iter().any(|row| {
            matches!(row.get(column), Some(Value::Text(value)) if value == sqln_core::mask::MASKED)
        });
        if masked {
            self.status = Some(text::JSON_MASKED.to_owned());
            return;
        }
        let Some(expanded) = expand_json(&result.table, column) else {
            self.status = Some(text::JSON_NO_OBJECT.to_owned());
            return;
        };
        if !self.runtime.budget.reserve_bytes(expanded.bytes) {
            self.status = Some(text::JSON_BUDGET.to_owned());
            return;
        }
        let number = result.number;
        let rows = expanded.rows.len();
        let status = text::json_expanded(expanded.keys, rows, expanded.cut);
        self.console_mut().show_json(
            number,
            expanded.columns,
            expanded.rows,
            expanded.bytes,
            status.clone(),
        );
        self.status = Some(status);
    }
}
