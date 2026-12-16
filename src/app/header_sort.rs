//! A click on a header of the console grid orders the rows. The `headerSort` preference
//! chooses an order of the loaded rows or a new read with `ORDER BY`. The grid of a
//! compare or a transfer orders its loaded rows.

use crossterm::event::MouseEvent;

use super::App;
use super::run_sql::Written;
use crate::console::SortRun;
use crate::exec::ReadLimit;
use crate::store::config::HeaderSort;
use crate::table_sql::sorted_sql;
use crate::ui::header_column_at;
use crate::ui::text;

impl App {
    /// Orders the console grid by the column of a press on its header. It returns false
    /// when the press is not on a header.
    pub(super) fn press_console_header(&mut self, mouse: MouseEvent) -> bool {
        let Some(column) = self
            .active_grid()
            .and_then(|(result, area)| header_column_at(result, area, mouse.column, mouse.row))
        else {
            return false;
        };
        if self.is_double_click(mouse) {
            return true;
        }
        self.sort_console(column);
        true
    }

    /// Orders the grid of a finished compare or transfer by the column of a press on its
    /// header. These grids always order the loaded rows, because a new read of the
    /// database cannot make them again. It returns false when the press is not on a
    /// header.
    pub(super) fn press_result_header(&mut self, mouse: MouseEvent) -> bool {
        let column = {
            let Some((result, area)) = self.active_grid() else {
                return false;
            };
            let Some(column) = header_column_at(result, area, mouse.column, mouse.row) else {
                return false;
            };
            column
        };
        if self.is_double_click(mouse) {
            return true;
        }
        let Some((result, _)) = self.active_grid() else {
            return false;
        };
        if let Err(reason) = result.sort_by_header(column) {
            self.status = Some(reason.to_owned());
        }
        true
    }

    fn sort_console(&mut self, column: usize) {
        let index = self.tabs.active;
        let console = &self.tabs.consoles[index];
        if console.is_busy() {
            self.status = Some(text::EXECUTION_ACTIVE.to_owned());
            return;
        }
        let Some(result) = console.results.get(console.active) else {
            return;
        };
        if let Some(reason) = result.sort_refusal() {
            self.status = Some(reason.to_owned());
            return;
        }
        match self.config.preferences.header_sort {
            HeaderSort::Memory => {
                let console = &mut self.tabs.consoles[index];
                let Some(result) = console.results.get_mut(console.active) else {
                    return;
                };
                // The refusals were checked above.
                let _ = result.sort_by_header(column);
                // Rows that a limit or a stop kept out do not take part in the order.
                let cut = result.limit != ReadLimit::None || result.cut_short;
                if cut && result.sort().is_some() {
                    self.status = Some(text::SORT_CUT_ROWS.to_owned());
                }
            }
            HeaderSort::Database => self.sort_in_database(index, column),
        }
    }

    /// Runs the query of the result again with the order of the click. The third click
    /// runs the query without the order.
    fn sort_in_database(&mut self, index: usize, column: usize) {
        let console = &self.tabs.consoles[index];
        let Some(result) = console.results.get(console.active) else {
            return;
        };
        let Some(name) = result.table.columns.get(column) else {
            return;
        };
        // The new query orders by the name of the column, so the grid must have one
        // column of that name.
        if result
            .table
            .columns
            .iter()
            .filter(|other| *other == name)
            .count()
            > 1
        {
            self.status = Some(text::SORT_SAME_NAME.to_owned());
            return;
        }
        let Some(dialect) = console.connection.and_then(|id| self.dialect_of(id)) else {
            return;
        };
        let base = result
            .sort_base
            .clone()
            .unwrap_or_else(|| result.source.sql.clone());
        let sort = result.next_sort(column);
        let sql = match sort {
            Some(sort) => sorted_sql(&base, name, sort.descending, dialect),
            None => Some(base.clone()),
        };
        let Some(sql) = sql else {
            self.status = Some(text::SORT_DATABASE_REFUSED.to_owned());
            return;
        };
        let written = Written {
            statement: sql.clone(),
            ordinal: result.number.saturating_sub(1),
            parameters: result.source.parameters.clone(),
            question: text::sort_needs_question,
        };
        self.tabs.consoles[index].sort_run = Some(SortRun { sql, base, sort });
        if !self.run_written(index, written) {
            self.tabs.consoles[index].sort_run = None;
        }
    }
}
