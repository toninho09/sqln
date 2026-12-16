//! The window that edits the startup SQL of the connection form on several lines.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::widgets::Paragraph;

use super::kit::modal::open_modal;
use super::theme::Theme;
use super::{draw_editor, text};
use crate::editor::SqlEditor;

/// Draws the window in the middle of the screen and returns its area.
pub fn draw_startup(frame: &mut Frame, editor: &mut SqlEditor, theme: &Theme) -> Rect {
    let screen = frame.area();
    let width = screen.width.saturating_sub(4).min(90);
    let height = screen.height.saturating_sub(4).min(18);
    let area = Rect::new(
        screen.x + (screen.width - width) / 2,
        screen.y + (screen.height - height) / 2,
        width,
        height,
    );
    let inner = open_modal(frame, area, text::FIELD_STARTUP_SQL, theme);
    let [contents, hint] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(inner);
    draw_editor(frame, contents, editor, true, theme);
    frame.render_widget(
        Paragraph::new(text::STARTUP_SQL_HINT).style(theme.hint),
        hint,
    );
    area
}
