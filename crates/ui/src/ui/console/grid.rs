//! The results grid of the console view: its drawing and the cells under a position.

use super::*;
use sqln_core::grid::highlight::{CellMark, SCALE_MARKS, SCALE_STEPS};

/// Lists the visible columns as `(column, x, width)`: first the frozen columns, then the
/// columns from the view position `left`.
pub(super) fn visible_columns(
    table: &ResultTable,
    view: &GridView,
    area: Rect,
) -> Vec<(usize, u16, u16)> {
    let mut x = area.x;
    let mut columns = Vec::new();
    let frozen = table.layout.frozen();
    let positions = (0..frozen).chain(view.left.max(frozen)..table.view_len());
    for position in positions {
        if x >= area.right() {
            break;
        }
        let Some(index) = table.model_at(position) else {
            break;
        };
        let width = u16::try_from(table.width(index))
            .unwrap_or(u16::MAX)
            .min(area.right() - x);
        columns.push((index, x, width));
        x = x.saturating_add(width).saturating_add(GAP);
    }
    columns
}

pub(super) fn draw_cell(
    buffer: &mut Buffer,
    x: u16,
    y: u16,
    width: u16,
    value: Value<'_>,
    style: Style,
) {
    let (text, used) = fit(&value.preview(usize::from(width)), usize::from(width));
    let offset = if matches!(value, Value::Number(_)) {
        width.saturating_sub(u16::try_from(used).unwrap_or(width))
    } else {
        0
    };
    buffer.set_style(Rect::new(x, y, width, 1), style);
    buffer.set_stringn(x + offset, y, text, usize::from(width), style);
}

/// Returns the area of the columns: the grid without the row numbers and the scrollbar.
pub(super) fn grid_body(area: Rect, table: &ResultTable) -> Rect {
    let digits = u16::try_from(table.rows.len().max(1).to_string().len()).unwrap_or(u16::MAX);
    let numbers = digits.saturating_add(NUMBER_END).min(area.width);
    let width = area.width.saturating_sub(numbers).saturating_sub(1);
    Rect {
        x: area.x + numbers,
        width,
        ..area
    }
}

/// Writes a row number in the columns before `body`. A pending insert or delete
/// mark takes the first column, and the number keeps the rest.
pub(super) fn draw_row_number(
    buffer: &mut Buffer,
    area: Rect,
    body: Rect,
    y: u16,
    number: usize,
    mark: Option<char>,
    style: Style,
) {
    let digits = usize::from((body.x - area.x).saturating_sub(NUMBER_END));
    if let Some(mark) = mark {
        buffer.set_stringn(area.x, y, mark.to_string(), 1, style);
        let width = digits.saturating_sub(1);
        buffer.set_stringn(area.x + 1, y, format!("{number:>width$}"), width, style);
    } else {
        buffer.set_stringn(area.x, y, format!("{number:>digits$}"), digits, style);
    }
}

/// Writes the rule after the row numbers and the rule after each column. The rule after
/// the last of the `frozen` first columns is double, so it shows without colors.
pub(super) fn draw_rules(
    buffer: &mut Buffer,
    body: Rect,
    columns: &[(usize, u16, u16)],
    frozen: usize,
    y: u16,
    theme: &Theme,
) {
    let edges = columns.iter().enumerate().map(|(index, (_, x, width))| {
        (
            x.saturating_add(*width).saturating_add(1),
            index + 1 == frozen,
        )
    });
    for (x, double) in std::iter::once((body.x.saturating_sub(2), false)).chain(edges) {
        if x < body.right() {
            let rule = if double { "║" } else { "│" };
            buffer.set_stringn(x, y, rule, 1, theme.grid_rule);
        }
    }
}

pub fn draw_grid(
    buffer: &mut Buffer,
    area: Rect,
    result: &mut ResultTab,
    focused: bool,
    theme: &Theme,
) {
    if area.height == 0 || area.width == 0 {
        return;
    }
    let mut rows = usize::from(area.height - 1);
    result.formats.prepare(&result.table);
    let leads = result.lead_columns();
    for (column, lead) in leads.into_iter().enumerate() {
        result.table.set_lead(column, lead);
    }
    let table = &result.table;
    let body = grid_body(area, table);
    let width = usize::from(body.width);
    result.view.keep_visible(rows, table, width);
    let fitting = result.view.fitting_columns(table, width);
    // Columns out of view take the last row for the horizontal bar. A grid with only
    // one row keeps that row for data.
    let track = column_bar_track(result, area, rows);
    if track.is_some() {
        rows -= 1;
        result.view.keep_visible(rows, table, width);
    }
    let view = result.view;
    let columns = visible_columns(table, &view, body);
    let frozen = table.layout.frozen().min(columns.len());
    let positions: Vec<usize> = columns
        .iter()
        .map(|(column, _, _)| table.position_of(*column).unwrap_or(usize::MAX))
        .collect();
    let plain = table.layout.is_identity();

    buffer.set_style(Rect { height: 1, ..area }, theme.header);
    for (column, x, width) in &columns {
        let width = usize::from(*width);
        // The sorted column is wider by the arrow. A narrow width that the user sets
        // keeps the arrow visible, and the name takes the remaining width.
        let arrow = match result.sort() {
            Some(sort) if sort.column == *column && width > crate::grid::SORT_ARROW_WIDTH => {
                if sort.descending { " ↓" } else { " ↑" }
            }
            _ => "",
        };
        let (name, _) = fit(&printable(&table.columns[*column]), width - arrow.width());
        let name = format!("{name}{arrow}");
        buffer.set_stringn(*x, area.y, name, width, theme.header);
    }
    draw_rules(buffer, body, &columns, frozen, area.y, theme);

    let selection = view.selection(table);
    for (offset, row) in table.rows.iter().skip(view.top).take(rows).enumerate() {
        let y = area.y + 1 + offset as u16;
        let row_index = view.top + offset;
        let current = focused && row_index == view.row;
        if current {
            let line = Rect::new(area.x, y, area.width.saturating_sub(1), 1);
            buffer.set_style(line, theme.grid_line);
        }
        let number = if current {
            theme.gutter_current
        } else {
            theme.row_number
        };
        let mark = result
            .edits
            .row_mark(row_index)
            .map(|mark| match mark {
                crate::data_edit::RowMark::Insert => '+',
                crate::data_edit::RowMark::Delete => '-',
            })
            .or_else(|| result.refresh_added(row_index).then_some('+'));
        let marked_style = if mark.is_some() {
            number
                .patch(theme.hint)
                .add_modifier(ratatui::style::Modifier::UNDERLINED)
        } else {
            number
        };
        draw_row_number(buffer, area, body, y, row_index + 1, mark, marked_style);
        draw_rules(buffer, body, &columns, frozen, y, theme);
        // A layout picks the cells of the row; the plain order reads them in a row.
        let cells: Vec<Value<'_>> = if plain {
            row.cells().skip(view.left).take(columns.len()).collect()
        } else {
            let all: Vec<Value<'_>> = row.cells().collect();
            columns
                .iter()
                .map_while(|(column, _, _)| all.get(*column).copied())
                .collect()
        };
        for (((column, x, width), value), position) in columns.iter().zip(cells).zip(&positions) {
            let selected = selection.is_some_and(|range| {
                (range.top..=range.bottom).contains(&row_index)
                    && (range.left..=range.right).contains(position)
            });
            let found = |check: fn(&RowSearch, usize, usize) -> bool| {
                result
                    .search
                    .as_ref()
                    .is_some_and(|search| check(search, row_index, *column))
            };
            let format = result.formats.mark(*column, value);
            let style = if focused && row_index == view.row && *column == view.col {
                theme.cell_cursor
            } else if found(RowSearch::is_current) {
                theme.search_current
            } else if found(RowSearch::is_match) {
                theme.search_match
            } else if selected {
                theme.cell_selected
            } else if let Some(format) = format {
                format_style(format, theme)
            } else if matches!(value, Value::Null) {
                theme.null
            } else {
                Style::new()
            };
            let changed = result.edits.changed(row_index, *column)
                || result.diff_changed(row_index, *column)
                || result.refresh_changed(row_index, *column);
            let style = if changed {
                style
                    .patch(theme.hint)
                    .add_modifier(ratatui::style::Modifier::UNDERLINED)
            } else {
                style
            };
            // A changed cell shows `*` before its value; a cell of a scale shows its step.
            let lead = match format {
                _ if changed => Some('*'),
                Some(CellMark::Step(step)) => Some(SCALE_MARKS[step]),
                _ => None,
            };
            if let Some(lead) = lead
                && *width > 0
            {
                draw_cell(buffer, x + 1, y, width.saturating_sub(1), value, style);
                buffer.set_stringn(*x, y, lead.to_string(), 1, style);
            } else {
                draw_cell(buffer, *x, y, *width, value, style);
            }
        }
    }
    let rows_track = Rect {
        y: area.y + 1,
        height: rows as u16,
        ..area
    };
    draw_scrollbar(buffer, rows_track, table.rows.len(), rows, view.top, theme);
    result.column_bar = track.and_then(|track| {
        // The bar counts the positions from the first column after the frozen ones to
        // the start of the last window, which is where `scroll_columns_to` stops.
        let frozen = table.layout.frozen();
        let total = result.view.last_window_start(table, width) - frozen + fitting;
        crate::ui::draw_scrollbar_oriented(
            buffer,
            track,
            total,
            fitting,
            view.left.saturating_sub(frozen),
            ratatui::widgets::ScrollbarOrientation::HorizontalBottom,
            theme,
        )
    });
}

/// Returns the style of a cell with a conditional format. Each style has a modifier, so
/// the format shows also without colors: a scale also shows its step marks.
fn format_style(mark: CellMark, theme: &Theme) -> Style {
    use ratatui::style::Modifier;
    match mark {
        CellMark::Step(step) if step < 2 => theme.hint,
        CellMark::Step(step) if step + 1 == SCALE_STEPS => theme.key,
        CellMark::Step(_) => Style::new(),
        CellMark::Negative => theme.error.add_modifier(Modifier::BOLD),
        CellMark::Equal => theme.mark_good.add_modifier(Modifier::UNDERLINED),
    }
}

/// Returns the track of the horizontal bar of the columns, when the grid needs one:
/// columns stay out of view, and at least two rows stay for the data.
pub(super) fn column_bar_track(result: &ResultTab, area: Rect, rows: usize) -> Option<Rect> {
    let body = grid_body(area, &result.table);
    let last = result
        .view
        .last_window_start(&result.table, usize::from(body.width));
    (last > result.table.layout.frozen() && rows > 1 && !body.is_empty()).then(|| Rect {
        y: area.bottom() - 1,
        height: 1,
        ..body
    })
}

/// Moves the first visible column of the grid to `left`, as its horizontal bar does. The
/// bar counts from the first column after the frozen ones.
pub fn scroll_grid_columns(result: &mut ResultTab, area: Rect, left: usize) {
    let width = usize::from(grid_body(area, &result.table).width);
    let left = left.saturating_add(result.table.layout.frozen());
    result.view.scroll_columns_to(left, &result.table, width);
}

/// Returns the column that ends at a screen cell of the header row.
pub fn column_edge_at(result: &ResultTab, area: Rect, column: u16, row: u16) -> Option<usize> {
    if row != area.y {
        return None;
    }
    column_at(result, area, column, Reach::Gap)
}

/// Returns the column of a header cell at a screen cell.
pub fn header_column_at(result: &ResultTab, area: Rect, column: u16, row: u16) -> Option<usize> {
    if row != area.y {
        return None;
    }
    column_at(result, area, column, Reach::Text)
}

/// The cells of a visible column that a pointer reaches.
#[derive(Clone, Copy)]
pub(super) enum Reach {
    /// The text of the column.
    Text,
    /// The gap after the text, where the column edge is.
    Gap,
    /// The text and the first cell of the gap, so a click between two cells selects the
    /// cell on its left.
    Cell,
}

/// Returns the visible column whose reach holds a screen column. A cell stops at the
/// right edge of the grid, so the scroll bar column selects no cell. The edge of a column
/// wider than the grid stays on the scroll bar column, so a drag there narrows it.
pub(super) fn column_at(
    result: &ResultTab,
    area: Rect,
    column: u16,
    reach: Reach,
) -> Option<usize> {
    let body = grid_body(area, &result.table);
    visible_columns(&result.table, &result.view, body)
        .into_iter()
        .find(|(_, x, width)| {
            let end = x + width;
            match reach {
                Reach::Text => column >= *x && column < end.min(body.right()),
                Reach::Gap => column >= end && column < end + GAP,
                Reach::Cell => column >= *x && column < (end + 1).min(body.right()),
            }
        })
        .map(|(index, _, _)| index)
}

/// Returns the row at a screen row. The horizontal bar row holds no row.
pub(super) fn grid_row_at(result: &ResultTab, area: Rect, row: u16) -> Option<usize> {
    // The bar comes from the layout of this area, not from the last draw, which can
    // have another size.
    let rows = usize::from(area.height.saturating_sub(1));
    let bottom = area
        .bottom()
        .saturating_sub(u16::from(column_bar_track(result, area, rows).is_some()));
    if row <= area.y || row >= bottom {
        return None;
    }
    let index = result.view.top + usize::from(row - area.y - 1);
    (index < result.table.rows.len()).then_some(index)
}

/// Returns the row at a screen cell of a row number.
pub fn grid_row_number_at(result: &ResultTab, area: Rect, column: u16, row: u16) -> Option<usize> {
    let end = grid_body(area, &result.table).x.saturating_sub(NUMBER_END);
    if column < area.x || column >= end {
        return None;
    }
    grid_row_at(result, area, row)
}

/// Returns the row and the column at a screen cell.
pub fn grid_cell_at(
    result: &ResultTab,
    area: Rect,
    column: u16,
    row: u16,
) -> Option<(usize, usize)> {
    let row_index = grid_row_at(result, area, row)?;
    column_at(result, area, column, Reach::Cell).map(|index| (row_index, index))
}
