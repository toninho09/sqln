//! The drawing of the short prompts of `crate::prompt`. A password shows masked
//! characters only.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthStr;

use super::kit::buttons::{self, ButtonState, RowOptions};
use super::kit::feedback::{HintItem, hint_line};
use super::kit::form::flag_mark;
use super::kit::geometry::{centered, short_modal_width};
use super::kit::input::{self, FieldMode, FieldText};
use super::kit::modal::open_modal;
use super::text;
use super::theme::Theme;
use crate::grid::printable;
use crate::prompt::{NamePrompt, NameTarget, PasswordPrompt, TextPrompt};

/// Draws a one-line prompt window: the label with the input, a note below it, and a
/// hint on the last row.
pub fn draw_text_prompt(
    frame: &mut Frame,
    prompt: &TextPrompt,
    title: &str,
    label: &str,
    note: &str,
    hint: &[text::HintPart],
    theme: &Theme,
) {
    let area = centered(frame.area(), short_modal_width(frame.area().width, 60), 6);
    let inner = open_modal(frame, area, title, theme);
    let columns = usize::from(inner.width)
        .saturating_sub(UnicodeWidthStr::width(label) + 4)
        .max(1);
    let mut spans = vec![Span::raw(format!("{label}: "))];
    spans.extend(
        input::view(
            FieldText {
                text: prompt.text(),
                cursor: prompt.cursor(),
                width: columns,
                focused: true,
                mode: FieldMode::Text,
            },
            theme,
        )
        .spans,
    );
    frame.render_widget(
        Paragraph::new(Line::from(spans)),
        Rect::new(inner.x, inner.y, inner.width, 1),
    );
    frame.render_widget(
        Paragraph::new(printable(note)).style(theme.status),
        Rect::new(inner.x, inner.y + 1, inner.width, 1),
    );
    frame.render_widget(
        Paragraph::new(hint_line(&HintItem::of(hint), theme)),
        Rect::new(inner.x, inner.y + 3, inner.width, 1),
    );
}

pub fn draw_request(frame: &mut Frame, prompt: &TextPrompt, theme: &Theme) {
    draw_text_prompt(
        frame,
        prompt,
        text::TITLE_AI_REQUEST,
        text::FIELD_AI_REQUEST,
        text::NOTE_AI_REQUEST,
        text::HINT_AI_REQUEST,
        theme,
    );
}

fn name_title(target: &NameTarget) -> &'static str {
    match target {
        NameTarget::Console(_) | NameTarget::Script(_) => text::TITLE_RENAME,
        NameTarget::NewFolder(_) => text::TITLE_NEW_FOLDER,
        NameTarget::Folder(_) => text::TITLE_RENAME_FOLDER,
    }
}

pub fn draw_name(frame: &mut Frame, prompt: &NamePrompt, theme: &Theme) {
    let note = prompt.note.as_deref().map_or_else(String::new, printable);
    draw_text_prompt(
        frame,
        &prompt.input,
        name_title(&prompt.target),
        text::FIELD_NAME,
        &note,
        text::HINT_NAME,
        theme,
    );
}

pub fn draw_password(
    frame: &mut Frame,
    prompt: &PasswordPrompt,
    theme: &Theme,
) -> Vec<(usize, Rect)> {
    let area = centered(frame.area(), short_modal_width(frame.area().width, 70), 9);
    let inner = open_modal(frame, area, &prompt.title, theme);
    frame.render_widget(
        Paragraph::new(printable(&prompt.destination)),
        Rect::new(inner.x, inner.y, inner.width, 1),
    );
    let field = Rect::new(inner.x, inner.y + 2, inner.width, 1);
    let mut spans = vec![Span::raw(format!("{}: ", text::FIELD_PASSWORD))];
    spans.extend(
        input::view(
            FieldText {
                text: prompt.input.text(),
                cursor: prompt.input.cursor(),
                width: usize::from(inner.width).saturating_sub(10),
                focused: prompt.focus == 0,
                mode: FieldMode::Masked {
                    mask: '•',
                    limit: None,
                },
            },
            theme,
        )
        .spans,
    );
    frame.render_widget(Paragraph::new(Line::from(spans)), field);
    let mut layout = vec![(0, field)];
    let style = |field| {
        if prompt.focus == field {
            theme.dialog_focus
        } else {
            theme.dialog_option
        }
    };
    if prompt.save_allowed {
        let row = Rect::new(inner.x, inner.y + 3, inner.width, 1);
        let mark = flag_mark(prompt.save);
        let label = if prompt.plain {
            text::SAVE_IN_PLAIN_TEXT
        } else {
            text::SAVE_IN_VAULT
        };
        frame.render_widget(
            Paragraph::new(format!("{mark} {label}")).style(style(1)),
            row,
        );
        layout.push((1, row));
    }
    let hint = if prompt.refused {
        text::AUTH_REFUSED_HINT
    } else {
        text::AUTH_PASSWORD_HINT
    };
    frame.render_widget(
        Paragraph::new(hint_line(&HintItem::of(hint), theme)),
        Rect::new(inner.x, inner.y + 4, inner.width, 1),
    );
    let items = [
        (
            2,
            theme.button(text::BUTTON_CONNECT),
            if prompt.focus == 2 {
                ButtonState::Focused
            } else {
                ButtonState::Idle
            },
        ),
        (
            3,
            theme.button(text::OPTION_CANCEL),
            if prompt.focus == 3 {
                ButtonState::Focused
            } else {
                ButtonState::Idle
            },
        ),
    ];
    let row = Rect::new(inner.x, inner.y + 6, inner.width, 1);
    layout.extend(buttons::draw(frame, row, RowOptions::DIALOG, &items, theme));
    layout
}
