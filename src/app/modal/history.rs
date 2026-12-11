//! The list of the statements that ran.

use ratatui::Frame;

use super::ModalView;
use crate::app::App;
use crate::ui::history::draw_history;
use crate::ui::text;

pub(super) const VIEW: ModalView = ModalView {
    name: "history",
    is_open: |app| app.modals.history.is_some(),
    key: App::on_history_key,
    mouse: App::on_history_mouse,
    paste: |app, text| {
        if let Some(window) = &mut app.modals.history {
            window.paste(text);
        }
    },
    draw,
    hint: |_| Some(text::HINT_HISTORY),
    ..ModalView::BASE
};

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(window) = &app.modals.history {
        app.view.layout.history = draw_history(frame, window, &app.view.theme);
    }
}
