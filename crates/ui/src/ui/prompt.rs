//! The drawing of the short prompts of `crate::prompt`. A password shows masked
//! characters only.

use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthStr;

use super::kit::buttons::{self, ButtonState, RowOptions};
use super::kit::feedback::{HintItem, hint_line};
use super::kit::form::flag_mark;
use super::kit::geometry::{centered, short_modal_width};
use super::kit::input::{self, FieldMode, FieldText, TextSpot};
use super::kit::modal::open_modal;
use super::text;
use super::theme::Theme;
use crate::grid::printable;
use crate::prompt::{NamePrompt, NameTarget, PasswordPrompt, TextPrompt};

/// Where a text prompt drew its input, for a click on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextPromptLayout {
    /// The columns of the visible text.
    pub input: Rect,
    /// The index of the first visible character.
    pub first: usize,
}

impl TextPromptLayout {
    /// A left click on the input moves the cursor of `prompt` under the pointer.
    /// Returns false for a position outside the input.
    pub fn click(&self, prompt: &mut TextPrompt, position: Position) -> bool {
        // The column after the text is part of the input: it holds the cursor at the end.
        if !self.input.contains(position) {
            return false;
        }
        let column = usize::from(position.x - self.input.x);
        prompt.set_cursor(input::char_at(prompt.text(), self.first, column));
        true
    }
}

/// Draws a one-line prompt window: the label with the input, a note below it, and a
/// hint on the last row. Returns where the input is.
pub fn draw_text_prompt(
    frame: &mut Frame,
    prompt: &TextPrompt,
    title: &str,
    label: &str,
    note: &str,
    hint: &[text::HintPart],
    theme: &Theme,
) -> TextPromptLayout {
    let area = centered(frame.area(), short_modal_width(frame.area().width, 60), 6);
    let inner = open_modal(frame, area, title, theme);
    let columns = usize::from(inner.width)
        .saturating_sub(UnicodeWidthStr::width(label) + 4)
        .max(1);
    let prefix = format!("{label}: ");
    let view = input::view(
        FieldText {
            text: prompt.text(),
            cursor: prompt.cursor(),
            width: columns,
            focused: true,
            mode: FieldMode::Text,
        },
        theme,
    );
    let start = inner
        .x
        .saturating_add(u16::try_from(prefix.width()).unwrap_or(u16::MAX))
        .min(inner.right());
    let layout = TextPromptLayout {
        input: Rect::new(
            start,
            inner.y,
            u16::try_from(columns + 1)
                .unwrap_or(u16::MAX)
                .min(inner.right() - start),
            1,
        ),
        first: view.first,
    };
    let mut spans = vec![Span::raw(prefix)];
    spans.extend(view.spans);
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
    layout
}

pub fn draw_request(frame: &mut Frame, prompt: &TextPrompt, theme: &Theme) -> TextPromptLayout {
    draw_text_prompt(
        frame,
        prompt,
        text::TITLE_AI_REQUEST,
        text::FIELD_AI_REQUEST,
        text::NOTE_AI_REQUEST,
        text::HINT_AI_REQUEST,
        theme,
    )
}

fn name_title(target: &NameTarget) -> &'static str {
    match target {
        NameTarget::Console(_) | NameTarget::Script(_) => text::TITLE_RENAME,
        NameTarget::NewFolder(_) => text::TITLE_NEW_FOLDER,
        NameTarget::Folder(_) => text::TITLE_RENAME_FOLDER,
        NameTarget::Snippet(_) => text::TITLE_SAVE_SNIPPET,
    }
}

pub fn draw_name(frame: &mut Frame, prompt: &NamePrompt, theme: &Theme) -> TextPromptLayout {
    let note = prompt.note.as_deref().map_or_else(String::new, printable);
    draw_text_prompt(
        frame,
        &prompt.input,
        name_title(&prompt.target),
        text::FIELD_NAME,
        &note,
        text::HINT_NAME,
        theme,
    )
}

/// The areas of the password dialog. The mouse uses them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PasswordLayout {
    /// The field, the save option, and the buttons, by their focus index.
    pub fields: Vec<(usize, Rect)>,
    /// The masked text of the password.
    pub text: Option<TextSpot>,
}

impl PasswordLayout {
    /// The focus index under a click, with the character under it in the password.
    pub fn hit(&self, position: Position) -> Option<(usize, Option<usize>)> {
        let (field, _) = self
            .fields
            .iter()
            .find(|(_, area)| area.contains(position))?;
        let cursor = self
            .text
            .as_ref()
            .and_then(|spot| spot.char_under(position));
        Some((*field, cursor.filter(|_| *field == 0)))
    }
}

pub fn draw_password(frame: &mut Frame, prompt: &PasswordPrompt, theme: &Theme) -> PasswordLayout {
    let area = centered(frame.area(), short_modal_width(frame.area().width, 70), 9);
    let inner = open_modal(frame, area, &prompt.title, theme);
    frame.render_widget(
        Paragraph::new(printable(&prompt.destination)),
        Rect::new(inner.x, inner.y, inner.width, 1),
    );
    let field = Rect::new(inner.x, inner.y + 2, inner.width, 1);
    let label = format!("{}: ", text::FIELD_PASSWORD);
    let start = Position::new(
        field.x + u16::try_from(label.width()).unwrap_or(u16::MAX),
        field.y,
    );
    let mut spans = vec![Span::raw(label)];
    let (line, spot) = input::line_spot(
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
        start,
        theme,
    );
    spans.extend(line.spans);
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
    PasswordLayout {
        fields: layout,
        text: spot,
    }
}
