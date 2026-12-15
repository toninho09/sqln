//! Cell editing and the read-only review of pending updates.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use super::kit::buttons::{self, RowOptions};
use super::kit::modal::open_modal;
use super::theme::Theme;
use super::{draw_editor, text};
use crate::edit_form::{Body, EditForm};
use crate::grid::printable;

#[derive(Clone, Debug, Default)]
pub struct EditLayout {
    pub contents: Rect,
    pub controls: Rect,
    pub buttons: Vec<(usize, Rect)>,
}

pub fn draw_edit(frame: &mut Frame, form: &mut EditForm, theme: &Theme) -> EditLayout {
    let screen = frame.area();
    let width = screen.width.saturating_sub(4).min(100);
    let height = screen.height.saturating_sub(4).min(26);
    let area = Rect::new(
        screen.x + (screen.width - width) / 2,
        screen.y + (screen.height - height) / 2,
        width,
        height,
    );
    let inner = open_modal(frame, area, &printable(&form.title), theme);
    let validation = match &mut form.body {
        Body::Cell { editor, hex, .. } if *hex => {
            editor.hex_validation().cloned().map(|check| match check {
                Ok(bytes) => (text::edit_hex_valid(bytes), false),
                Err(error) => (text::edit_hex_error(error.index, error.reason), true),
            })
        }
        Body::Cell { editor, .. } => editor.json_validation().cloned().map(|validation| {
            use crate::grid::json::Validation;
            match validation {
                Validation::Valid => ("JSON valid".to_owned(), false),
                Validation::Invalid {
                    line,
                    column,
                    reason,
                } => (
                    format!(
                        "JSON error · line {line}, column {column}: {reason}. Correct the JSON."
                    ),
                    true,
                ),
                Validation::TooLarge => (
                    "JSON check skipped: value exceeds 1 MiB. Reduce the value to check it."
                        .to_owned(),
                    false,
                ),
            }
        }),
        _ => None,
    };
    let [contents, diagnostic, note, controls] = Layout::vertical([
        Constraint::Min(1),
        Constraint::Length(u16::from(validation.is_some())),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    let review = matches!(form.body, Body::Review { .. });
    match &mut form.body {
        Body::Cell { editor, .. } => draw_editor(frame, contents, editor, form.focus == 0, theme),
        Body::Review {
            contents: value,
            scroll,
        } => {
            value.set_width(usize::from(contents.width));
            *scroll = value.last_row_at(*scroll);
            let lines: Vec<Line> = (0..usize::from(contents.height))
                .filter_map(|offset| {
                    value
                        .row(*scroll + offset)
                        .map(|row| Line::from(printable(row)))
                })
                .collect();
            frame.render_widget(Paragraph::new(lines), contents);
        }
    }
    let hint = form.note.as_deref().unwrap_or(if review {
        text::EDIT_REVIEW_HINT
    } else {
        text::EDIT_CELL_HINT
    });
    let count = match &form.body {
        Body::Cell { editor, .. } => editor.selected_character_count(),
        _ => 0,
    };
    let hint = if count > 0 {
        format!("{} · {hint}", text::selected_characters(count))
    } else {
        hint.to_owned()
    };
    frame.render_widget(Paragraph::new(printable(&hint)).style(theme.hint), note);
    if let Some((message, error)) = validation {
        let style = if error { theme.error } else { theme.hint };
        frame.render_widget(Paragraph::new(printable(&message)).style(style), diagnostic);
    }
    let labels: Vec<&str> = if review {
        vec![text::EDIT_APPLY, text::OPTION_CANCEL]
    } else {
        vec![text::EDIT_KEEP, text::EDIT_SET_NULL, text::OPTION_CANCEL]
    };
    let mut items: Vec<(usize, String, bool)> = labels
        .into_iter()
        .enumerate()
        .map(|(index, label)| {
            let mark = if form.focus == index + 1 {
                format!("> {label} <")
            } else {
                label.to_owned()
            };
            (index + 1, theme.button(&mark), true)
        })
        .collect();
    if !review {
        let label = match &form.body {
            Body::Cell { hex: true, .. } => text::EDIT_USE_TEXT.to_owned(),
            Body::Cell {
                hex: false,
                hex_supported: true,
                ..
            } => text::EDIT_USE_HEX.to_owned(),
            _ => "Format JSON".to_owned(),
        };
        let label = form
            .format_key
            .as_ref()
            .map_or_else(|| label.clone(), |key| format!("{label} ({key})"));
        let label = if form.focus == 4 {
            format!("> {label} <")
        } else {
            label
        };
        items.push((4, theme.button(&label), true));
    }
    let items = buttons::toolbar_items(items);
    let buttons = buttons::draw(frame, controls, RowOptions::TOOLBAR, &items, theme);
    EditLayout {
        contents,
        controls,
        buttons,
    }
}
