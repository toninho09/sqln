//! Draws the table form: the name of a new table, the columns, the indexes, the foreign
//! keys, the last refusal, and the buttons.

use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::kit::buttons::{self, RowOptions};
use super::kit::geometry::{LEFT, RIGHT, centered};
use super::kit::input::{FieldMode, FieldText, line};
use super::kit::measure::fit;
use super::kit::modal::open_modal;
use super::theme::Theme;
use crate::compare::table_form::{Section, TableForm};
use crate::text;

/// The widest window. A wider screen keeps the window in its middle.
const MAX_WIDTH: u16 = 110;

/// The places of the form that the mouse uses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableFormLayout {
    pub window: Rect,
    /// Each cell and each button, with its area.
    pub cells: Vec<(Section, usize, usize, Rect)>,
}

impl TableFormLayout {
    /// The section, the row, and the cell at a position.
    pub fn cell_at(&self, column: u16, row: u16) -> Option<(Section, usize, usize)> {
        let position = Position::new(column, row);
        self.cells
            .iter()
            .find(|(.., area)| area.contains(position))
            .map(|&(section, row, cell, _)| (section, row, cell))
    }
}

/// A line of the form, from the top.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Item {
    Name,
    Heading(&'static str),
    /// The titles of the cells of a section.
    Titles(Section),
    Row(Section, usize),
    /// The note of a section without rows.
    Empty(Section),
}

/// Draws the form over the screen and returns the places that the mouse uses.
pub fn draw_table_form(frame: &mut Frame, form: &TableForm, theme: &Theme) -> TableFormLayout {
    let items = items(form);
    let screen = frame.area();
    // The border, the items, the refusal, an empty row, and the buttons.
    let wanted = items.len() as u16 + 5;
    let area = centered(
        screen,
        MAX_WIDTH.min(screen.width),
        wanted.min(screen.height),
    );
    let title = match &form.table {
        Some(table) => text::title_alter_table(&crate::grid::printable(table)),
        None => text::TITLE_NEW_TABLE.to_owned(),
    };
    let inner = open_modal(frame, area, &title, theme);
    let mut layout = TableFormLayout {
        window: area,
        cells: Vec::new(),
    };
    if inner.height < 3 || inner.width < 12 {
        return layout;
    }
    let content = Rect {
        x: inner.x + LEFT,
        width: inner.width.saturating_sub(LEFT + RIGHT),
        ..inner
    };
    let room = usize::from(inner.height.saturating_sub(3));
    let focus = focus_item(form, &items);
    let start = (focus + 1).saturating_sub(room);
    for (offset, item) in items.iter().skip(start).take(room).enumerate() {
        let row = Rect {
            y: inner.y + offset as u16,
            height: 1,
            ..content
        };
        draw_item(frame, row, form, *item, theme, &mut layout);
    }
    if let Some(message) = &form.message {
        let (message, _) = fit(message, usize::from(content.width));
        let row = Rect {
            y: inner.bottom() - 3,
            height: 1,
            ..content
        };
        frame.render_widget(Paragraph::new(Span::styled(message, theme.mark_bad)), row);
    }
    let focus = if form.section == Section::Buttons {
        form.cell
    } else {
        usize::MAX
    };
    let shown = buttons::dialog_items(
        text::TABLE_FORM_BUTTONS.iter().copied().enumerate(),
        focus,
        theme,
    );
    let place = Rect {
        y: inner.bottom() - 1,
        height: 1,
        ..content
    };
    for (cell, area) in buttons::draw(frame, place, RowOptions::DIALOG, &shown, theme) {
        layout.cells.push((Section::Buttons, 0, cell, area));
    }
    layout
}

/// All the lines of the form, before they meet the height.
fn items(form: &TableForm) -> Vec<Item> {
    let mut items = Vec::new();
    if form.table.is_none() {
        items.push(Item::Name);
    }
    for (section, heading) in [
        (Section::Columns, text::TABLE_FORM_COLUMNS),
        (Section::Indexes, text::TABLE_FORM_INDEXES),
        (Section::Foreign, text::TABLE_FORM_FOREIGN),
    ] {
        items.push(Item::Heading(heading));
        let rows = form.rows(section);
        if rows == 0 {
            items.push(Item::Empty(section));
            continue;
        }
        items.push(Item::Titles(section));
        items.extend((0..rows).map(|row| Item::Row(section, row)));
    }
    items
}

/// The place of the line with the focus, so that the lines stay around it.
fn focus_item(form: &TableForm, items: &[Item]) -> usize {
    items
        .iter()
        .position(|item| match *item {
            Item::Name => form.section == Section::Name,
            Item::Row(section, row) => section == form.section && row == form.row,
            Item::Empty(section) => section == form.section,
            _ => false,
        })
        .unwrap_or(items.len().saturating_sub(1))
}

fn draw_item(
    frame: &mut Frame,
    row: Rect,
    form: &TableForm,
    item: Item,
    theme: &Theme,
    layout: &mut TableFormLayout,
) {
    match item {
        Item::Heading(heading) => {
            let style = theme.hint.add_modifier(Modifier::BOLD);
            frame.render_widget(Paragraph::new(Span::styled(heading, style)), row);
        }
        Item::Empty(section) => {
            let focused = form.section == section;
            let style = if focused {
                theme.dialog_focus
            } else {
                theme.hint
            };
            frame.render_widget(
                Paragraph::new(Span::styled(text::TABLE_FORM_NO_ROW, style)),
                row,
            );
        }
        Item::Titles(section) => {
            for (title, area) in titles(section).iter().zip(cell_areas(section, row)) {
                let (title, _) = fit(title, usize::from(area.width));
                frame.render_widget(Paragraph::new(Span::styled(title, theme.hint)), area);
            }
        }
        Item::Name => {
            let label = text::TABLE_FORM_NAME;
            let width = label.len() as u16 + 1;
            frame.render_widget(Paragraph::new(label), row);
            let area = Rect {
                x: row.x + width,
                width: row.width.saturating_sub(width),
                ..row
            };
            draw_cell(frame, area, form, (Section::Name, 0, 0), theme);
            layout.cells.push((Section::Name, 0, 0, area));
        }
        Item::Row(section, place) => {
            for (cell, area) in cell_areas(section, row).into_iter().enumerate() {
                draw_cell(frame, area, form, (section, place, cell), theme);
                layout.cells.push((section, place, cell, area));
            }
        }
    }
}

/// Draws one cell. The cell in edit shows its text with the cursor.
fn draw_cell(
    frame: &mut Frame,
    area: Rect,
    form: &TableForm,
    (section, row, cell): (Section, usize, usize),
    theme: &Theme,
) {
    let focused = form.section == section && form.row == row && form.cell == cell;
    if focused && let Some(edit) = &form.edit {
        let field = FieldText {
            text: edit.text(),
            cursor: edit.cursor(),
            width: usize::from(area.width.saturating_sub(1)),
            focused: true,
            mode: FieldMode::Text,
        };
        frame.render_widget(Paragraph::new(line(field, theme)), area);
        return;
    }
    let value = crate::grid::printable(&form.cell_text(section, row, cell));
    let (value, _) = fit(&value, usize::from(area.width));
    let style = if focused {
        theme.dialog_focus
    } else {
        theme.dialog
    };
    // The focus fills the cell, so that an empty cell shows it too.
    frame.buffer_mut().set_style(area, style);
    frame.render_widget(Paragraph::new(Line::from(Span::styled(value, style))), area);
}

fn titles(section: Section) -> &'static [&'static str] {
    match section {
        Section::Columns => &text::TABLE_FORM_COLUMN_HEADINGS,
        Section::Indexes => &text::TABLE_FORM_INDEX_HEADINGS,
        Section::Foreign => &text::TABLE_FORM_FOREIGN_HEADINGS,
        Section::Name | Section::Buttons => &[],
    }
}

/// The areas of the cells of a row, with one space between two cells.
fn cell_areas(section: Section, row: Rect) -> Vec<Rect> {
    let widths = cell_widths(section, row.width);
    let mut x = row.x;
    widths
        .into_iter()
        .map(|width| {
            let area = Rect { x, width, ..row };
            x = x.saturating_add(width + 1);
            area
        })
        .collect()
}

/// The widths of the cells. The marks and the rule of a foreign key have a fixed width;
/// the texts share the rest.
fn cell_widths(section: Section, width: u16) -> Vec<u16> {
    let share = |fixed: u16, cells: u16, parts: &[u16]| -> Vec<u16> {
        let gaps = cells - 1;
        let rest = width.saturating_sub(fixed + gaps);
        let mut used = 0;
        let mut widths: Vec<u16> = parts
            .iter()
            .map(|part| {
                let width = rest * part / 100;
                used += width;
                width
            })
            .collect();
        if let Some(last) = widths.last_mut() {
            *last += rest - used;
        }
        widths
    };
    match section {
        Section::Columns => {
            let texts = share(4 + 3, 5, &[35, 30, 35]);
            vec![texts[0], texts[1], 4, 3, texts[2]]
        }
        Section::Indexes => {
            let texts = share(6, 3, &[45, 55]);
            vec![texts[0], 6, texts[1]]
        }
        Section::Foreign => {
            let mut texts = share(11, 5, &[25, 20, 30, 25]);
            texts.push(11);
            texts
        }
        Section::Name | Section::Buttons => vec![width],
    }
}
