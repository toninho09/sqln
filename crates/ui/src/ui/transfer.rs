//! The transfer dialog.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthStr;

use super::console::draw_grid;
use super::kit::buttons::{self, RowOptions};
use super::kit::feedback::message_style;
use super::kit::form::{browse_width, draw_browse_button};
use super::kit::input::{self, FieldMode, FieldText, TextSpot};
use super::kit::list::{ListWindow, draw_list_window};
use super::kit::modal::open_modal;
use super::kit::panel::draw_panel_title;
use super::kit::style::{self, ListRow};
use super::searchbar::search_line;
use super::text;
use super::theme::Theme;
use crate::console::Phase;
use crate::filter_list::FilterList;
use crate::grid::printable;
use crate::transfer_form::{Field, KeyList, TransferForm};
use crate::transfer_tab::TransferTab;

#[derive(Clone, Debug, Default)]
pub struct TransferLayout {
    pub fields: Vec<(Field, Rect)>,
    pub buttons: Vec<(usize, Rect)>,
    /// The `...` button of the key field, which opens the column list.
    pub key_button: Option<Rect>,
    /// The rows of the open column list and the index of its first row.
    pub list: (Rect, usize),
    /// The text values on screen. A click puts the cursor under the pointer.
    pub texts: Vec<(Field, TextSpot)>,
}

pub fn draw_transfer(frame: &mut Frame, form: &TransferForm, theme: &Theme) -> TransferLayout {
    let screen = frame.area();
    let width = screen.width.saturating_sub(4).min(78);
    let height = screen.height.saturating_sub(4).min(13);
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
    let rows: Vec<Field> = form
        .stops()
        .into_iter()
        .filter(|field| !matches!(field, Field::Transfer | Field::Cancel))
        .collect();
    let field_width = usize::from(fields_area.width).saturating_sub(14);
    let key_width = field_width.saturating_sub(usize::from(browse_width(theme)));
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
                if field == Field::Key
                    && input.is_some_and(|input| input.text().is_empty())
                    && !focused
                {
                    spans.push(Span::styled(text::TRANSFER_KEY_HINT, theme.hint));
                } else if let Some(input) = input {
                    let prefix = format!("{}: ", label(field));
                    let offset = u16::try_from(prefix.width()).unwrap_or(u16::MAX);
                    let start = Position::new(fields_area.x.saturating_add(offset), row);
                    let (line, spot) = input::line_spot(
                        FieldText {
                            text: input.text(),
                            cursor: input.cursor(),
                            width: if field == Field::Key {
                                key_width
                            } else {
                                field_width
                            },
                            focused,
                            mode: FieldMode::Text,
                        },
                        start,
                        theme,
                    );
                    if row < fields_area.bottom() {
                        layout.texts.extend(spot.map(|spot| (field, spot)));
                    }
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
    if let Some((_, row)) = layout.fields.iter().find(|(field, _)| *field == Field::Key) {
        layout.key_button = Some(draw_browse_button(
            frame,
            *row,
            form.focus == Field::Key,
            theme,
        ));
    }
    let items = buttons::toolbar_items([
        (0usize, theme.button(text::TRANSFER_RUN), true),
        (1usize, theme.button(text::OPTION_CANCEL), true),
    ]);
    layout.buttons = buttons::draw(frame, buttons_area, RowOptions::TOOLBAR, &items, theme);
    if let Some(open) = &form.key_list {
        layout.list = draw_key_list(frame, open, theme);
    }
    layout
}

/// Draws the list of the target columns over the dialog; the marked names form the key.
fn draw_key_list(frame: &mut Frame, open: &KeyList, theme: &Theme) -> (Rect, usize) {
    let window = ListWindow {
        title: text::FIELD_TRANSFER_KEY,
        empty: if open.loading {
            text::TRANSFER_KEY_LIST_READING
        } else {
            text::TRANSFER_NO_COLUMN_MATCH
        },
        width: 50,
    };
    let waiting = FilterList::new(Vec::new(), String::clone);
    let list = if open.loading {
        &waiting
    } else {
        open.list.list()
    };
    draw_list_window(
        frame,
        &window,
        list,
        theme,
        |frame, area, name, selected| {
            let row = if selected {
                ListRow::Selected
            } else {
                ListRow::Normal
            };
            frame
                .buffer_mut()
                .set_style(area, style::list_row_style(row, theme));
            let mark = super::kit::form::flag_mark(open.list.is_marked(name));
            let line = format!(" {mark} {}", printable(name));
            frame.render_widget(Paragraph::new(line), area);
        },
    )
    .list()
}

fn label(field: Field) -> &'static str {
    match field {
        Field::Connection => text::TRANSFER_TARGET,
        Field::Schema => text::TRANSFER_SCHEMA,
        Field::Table => text::TRANSFER_TABLE,
        Field::Mode => text::TRANSFER_MODE,
        Field::Key => text::FIELD_TRANSFER_KEY,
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
