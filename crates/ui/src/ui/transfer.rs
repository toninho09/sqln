//! The transfer dialog.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::console::draw_grid;
use super::kit::buttons::{self, RowOptions};
use super::kit::feedback::message_style;
use super::kit::input::{self, FieldMode, FieldText};
use super::kit::modal::open_modal;
use super::kit::panel::draw_panel_title;
use super::searchbar::search_line;
use super::text;
use super::theme::Theme;
use crate::console::Phase;
use crate::grid::printable;
use crate::transfer_form::{Field, TransferForm};
use crate::transfer_tab::TransferTab;

#[derive(Clone, Debug, Default)]
pub struct TransferLayout {
    pub fields: Vec<(Field, Rect)>,
    pub buttons: Vec<(usize, Rect)>,
}

pub fn draw_transfer(frame: &mut Frame, form: &TransferForm, theme: &Theme) -> TransferLayout {
    let screen = frame.area();
    let width = screen.width.saturating_sub(4).min(78);
    let height = screen.height.saturating_sub(4).min(12);
    let area = Rect::new(
        screen.x + (screen.width - width) / 2,
        screen.y + (screen.height - height) / 2,
        width,
        height,
    );
    let inner = open_modal(frame, area, &printable(text::TITLE_TRANSFER), theme);
    let [fields_area, buttons_area] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(inner);
    let mut lines: Vec<Line<'static>> = Vec::new();
    let mut layout = TransferLayout::default();
    let mut row = fields_area.y;
    let rows = [Field::Connection, Field::Schema, Field::Table, Field::Mode];
    let field_width = usize::from(fields_area.width).saturating_sub(14);
    for field in rows {
        let focused = form.focus == field;
        let line = match field {
            Field::Connection => {
                let value = form
                    .current()
                    .map_or_else(|| "(none)".to_owned(), |target| target.name.clone());
                let style = if focused { theme.cursor } else { Style::new() };
                Line::from(vec![
                    Span::raw(format!("{}: ", label(field))),
                    Span::styled(printable(&value), style),
                ])
            }
            Field::Mode => {
                let style = if focused { theme.cursor } else { Style::new() };
                Line::from(vec![
                    Span::raw(format!("{}: ", label(field))),
                    Span::styled(form.mode.label(), style),
                ])
            }
            _ => {
                let input = form.input(field);
                let mut spans = vec![Span::raw(format!("{}: ", label(field)))];
                if let Some(input) = input {
                    let line = input::line(
                        FieldText {
                            text: input.text(),
                            cursor: input.cursor(),
                            width: field_width,
                            focused,
                            mode: FieldMode::Text,
                        },
                        theme,
                    );
                    spans.extend(line.spans);
                }
                Line::from(spans)
            }
        };
        if row < fields_area.bottom() {
            layout.fields.push((
                field,
                Rect {
                    x: fields_area.x,
                    y: row,
                    width: fields_area.width,
                    height: 1,
                },
            ));
            row += 1;
        }
        lines.push(line);
    }
    let summary = format!(
        "Source: {} · {} columns · {} loaded rows",
        printable(&form.source.name),
        form.source.columns,
        form.source.rows
    );
    lines.push(Line::from(""));
    lines.push(Line::styled(printable(&summary), theme.hint));
    if let Some(note) = &form.note {
        lines.push(Line::styled(printable(note), theme.error));
    }
    frame.render_widget(Paragraph::new(lines), fields_area);
    let items = buttons::toolbar_items([
        (0usize, theme.button(text::TRANSFER_RUN), true),
        (1usize, theme.button(text::OPTION_CANCEL), true),
    ]);
    layout.buttons = buttons::draw(frame, buttons_area, RowOptions::TOOLBAR, &items, theme);
    layout
}

fn label(field: Field) -> &'static str {
    match field {
        Field::Connection => text::TRANSFER_TARGET,
        Field::Schema => text::TRANSFER_SCHEMA,
        Field::Table => text::TRANSFER_TABLE,
        Field::Mode => text::TRANSFER_MODE,
        Field::Transfer | Field::Cancel => "",
    }
}

pub fn tab_label(tab: &TransferTab, theme: &Theme) -> String {
    super::main_tab_label(theme.icons.schema, &tab.label(), false)
}

/// Draws the transfer tab. It returns the area of the grid, for the mouse.
pub fn draw_transfer_tab(
    frame: &mut Frame,
    area: Rect,
    tab: &mut TransferTab,
    title: bool,
    focused: bool,
    theme: &Theme,
) -> Rect {
    let [heading, grid, summary, notice] = Layout::vertical([
        Constraint::Length(u16::from(title)),
        Constraint::Min(0),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);
    if title {
        draw_panel_title(frame, heading, &printable(&tab.title()), focused, theme);
    }
    if tab.done {
        draw_grid(frame.buffer_mut(), grid, &mut tab.result, focused, theme);
    } else if let Some(message) = &tab.message {
        let paragraph = Paragraph::new(Line::styled(
            format!(" {}", printable(&message.text)),
            message_style(message, theme),
        ))
        .wrap(ratatui::widgets::Wrap { trim: false });
        frame.render_widget(paragraph, grid);
    }
    let line = match &tab.result.search {
        Some(search) if tab.done => search_line(search, &tab.result.table, theme),
        _ => Line::styled(format!(" {}", summary_text(tab)), theme.hint),
    };
    frame.render_widget(Paragraph::new(line), summary);
    if let Some(message) = tab.message.as_ref().filter(|_| tab.done) {
        let line = Line::styled(
            format!(" {}", printable(&message.text)),
            message_style(message, theme),
        );
        frame.render_widget(Paragraph::new(line), notice);
    }
    grid
}

fn summary_text(tab: &TransferTab) -> String {
    let mut parts = Vec::new();
    if tab.done {
        parts.push(tab.result.summary.clone());
    }
    match tab.phase {
        Phase::Waiting => parts.push(text::TABLE_WAITING.to_owned()),
        Phase::Running => parts.push(text::TABLE_LOADING.to_owned()),
        Phase::Stopping => parts.push(text::TABLE_STOPPING.to_owned()),
        Phase::Idle => {}
    }
    parts.join(" · ")
}
