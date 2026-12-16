//! One line of a form value: the text, the cursor, a mask, or the end of a path.

use ratatui::layout::{Position, Rect};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::super::input_spans;
use super::super::theme::Theme;
use super::measure::last_chars;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldMode {
    Text,
    /// Hides the text with a mark. `limit` caps the count of marks.
    Masked {
        mask: char,
        limit: Option<usize>,
    },
    /// Shows the end of a long path when the field has no focus.
    Path,
}

#[derive(Clone, Copy, Debug)]
pub struct FieldText<'a> {
    /// The text to show. It must already be printable when the screen needs that.
    pub text: &'a str,
    /// The cursor position in characters.
    pub cursor: usize,
    pub width: usize,
    pub focused: bool,
    pub mode: FieldMode,
}

pub struct View {
    pub spans: Vec<Span<'static>>,
    /// The index of the first visible character.
    pub first: usize,
    /// The columns of the text, for a value between brackets.
    pub used: usize,
}

/// Writes the visible part of a field and keeps the cursor inside `width`.
pub fn view(field: FieldText<'_>, theme: &Theme) -> View {
    if field.mode == FieldMode::Path && !field.focused {
        let chars: Vec<char> = field.text.chars().collect();
        let shown = last_chars(&chars, field.width);
        return View {
            used: shown.width(),
            spans: vec![Span::raw(shown)],
            first: 0,
        };
    }
    let chars: Vec<char> = match field.mode {
        FieldMode::Masked { mask, limit } => {
            let count = field.text.chars().count();
            let count = limit.map_or(count, |limit| count.min(limit));
            std::iter::repeat_n(mask, count).collect()
        }
        FieldMode::Text | FieldMode::Path => field.text.chars().collect(),
    };
    let (spans, first) = input_spans(&chars, field.cursor, field.width, field.focused, theme);
    let used = spans.iter().map(Span::width).sum();
    View { spans, first, used }
}

pub fn line(field: FieldText<'_>, theme: &Theme) -> Line<'static> {
    Line::from(view(field, theme).spans)
}

/// Where a drawn field shows its characters, so a click can put the cursor under the
/// pointer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextSpot {
    /// The cells of the text, with the column after it that holds the cursor at the end.
    pub area: Rect,
    /// The index of the first visible character.
    first: usize,
    /// The characters as the screen draws them: a mask stays a mask.
    shown: String,
}

impl TextSpot {
    /// The spot of a field drawn from `start`. The end of a path without the focus has no
    /// spot, because its first characters are not on the screen.
    pub fn new(field: FieldText<'_>, first: usize, start: Position) -> Option<Self> {
        let shown = match field.mode {
            FieldMode::Path if !field.focused => return None,
            FieldMode::Masked { mask, limit } => {
                let count = field.text.chars().count();
                std::iter::repeat_n(mask, limit.map_or(count, |limit| count.min(limit))).collect()
            }
            FieldMode::Text | FieldMode::Path => field.text.to_owned(),
        };
        let width = u16::try_from(field.width.saturating_add(1)).unwrap_or(u16::MAX);
        Some(Self {
            area: Rect::new(start.x, start.y, width, 1),
            first,
            shown,
        })
    }

    /// The character under a click, or `None` outside the field.
    pub fn char_under(&self, position: Position) -> Option<usize> {
        self.area.contains(position).then(|| {
            char_at(
                &self.shown,
                self.first,
                usize::from(position.x - self.area.x),
            )
        })
    }
}

/// Draws a field as `line` does and gives its spot. `start` is the cell of its first
/// character.
pub fn line_spot(
    field: FieldText<'_>,
    start: Position,
    theme: &Theme,
) -> (Line<'static>, Option<TextSpot>) {
    let view = view(field, theme);
    (
        Line::from(view.spans),
        TextSpot::new(field, view.first, start),
    )
}

/// The cursor that a click puts in a field with spots, or `None` when the click is on
/// another place.
pub fn click_char<F: PartialEq>(
    spots: &[(F, TextSpot)],
    field: &F,
    position: Position,
) -> Option<usize> {
    spots
        .iter()
        .find(|(spot_field, _)| spot_field == field)
        .and_then(|(_, spot)| spot.char_under(position))
}

/// The character under `column` of a field that shows `text` from the character `first`,
/// counted by display width. A column past the end gives the end of the text.
pub fn char_at(text: &str, first: usize, column: usize) -> usize {
    let mut width = 0;
    let mut index = first;
    for c in text.chars().skip(first) {
        let next = width + unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
        if next > column {
            break;
        }
        width = next;
        index += 1;
    }
    index.min(text.chars().count())
}
