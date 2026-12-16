//! The command palette.

use ratatui::Frame;

use super::ModalView;
use crate::app::App;
use crate::ui::palette::draw_palette;
use crate::ui::text;

pub(super) const VIEW: ModalView = ModalView {
    name: "palette",
    is_open: |app| app.modals.palette.is_some(),
    key: App::on_palette_key,
    mouse: App::on_palette_mouse,
    paste: |app, text| {
        if let Some(window) = &mut app.modals.palette {
            window.paste(text);
        }
    },
    draw,
    hint: |app| {
        let search = app
            .modals
            .palette
            .as_ref()
            .is_some_and(|window| window.is_search());
        Some(if search {
            text::HINT_GLOBAL_SEARCH
        } else {
            text::HINT_PALETTE
        })
    },
    ..ModalView::BASE
};

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(window) = &app.modals.palette {
        app.view.layout.palette = draw_palette(frame, window, &app.view.theme);
    }
}
