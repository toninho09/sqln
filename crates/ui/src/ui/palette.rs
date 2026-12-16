//! The window of the command palette.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthStr;

use super::kit::list::{ListPlace, ListWindow, draw_list_window};
use super::kit::style::{self, ListRow};
use super::text;
use super::theme::Theme;
use crate::palette::{Command, Palette};

const WIDTH: u16 = 64;

fn draw_command(frame: &mut Frame, row: Rect, command: &Command, selected: bool, theme: &Theme) {
    let style = style::list_row_style(
        if selected {
            ListRow::Selected
        } else {
            ListRow::Normal
        },
        theme,
    );
    frame.buffer_mut().set_style(row, style);
    let key_room = command.key.as_ref().map_or(0, |key| key.width() + 2);
    let label_area = Rect {
        width: row
            .width
            .saturating_sub(u16::try_from(key_room).unwrap_or(row.width)),
        ..row
    };
    frame.render_widget(Paragraph::new(format!(" {}", command.label)), label_area);
    if let Some(key) = &command.key {
        let key_width = u16::try_from(key.width() + 1)
            .unwrap_or(row.width)
            .min(row.width);
        let place = Rect {
            x: row.right() - key_width,
            width: key_width,
            ..row
        };
        let key_style = if selected {
            theme.list_selected
        } else {
            theme.key
        };
        frame.render_widget(Paragraph::new(Span::styled(key.as_str(), key_style)), place);
    }
}

/// Draws the window. It returns the area of the list and the index of its first row.
pub fn draw_palette(frame: &mut Frame, palette: &Palette, theme: &Theme) -> ListPlace {
    let (title, empty) = match (palette.is_search(), palette.indexing()) {
        (false, _) => (text::TITLE_PALETTE, text::NO_COMMANDS),
        (true, false) => (text::TITLE_SEARCH, text::NO_RESULTS),
        (true, true) => (text::TITLE_SEARCH_INDEXING, text::NO_RESULTS_INDEXING),
    };
    let window = ListWindow {
        title,
        empty,
        width: WIDTH,
    };
    let list = palette.list();
    draw_list_window(
        frame,
        &window,
        list,
        theme,
        |frame, row, command, selected| {
            draw_command(frame, row, command, selected, theme);
        },
    )
}
