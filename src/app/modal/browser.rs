//! The file browser of a path field.

use ratatui::Frame;

use super::ModalView;
use crate::app::App;
use crate::ui::browser::draw_browser;
use crate::ui::text;

pub(super) const VIEW: ModalView = ModalView {
    name: "browser",
    is_open: |app| app.modals.browser.is_some(),
    key: App::on_browser_key,
    mouse: App::on_browser_mouse,
    paste: |app, text| {
        if let Some(window) = &mut app.modals.browser {
            window.paste(text);
        }
    },
    draw,
    hint: |_| Some(text::HINT_BROWSER),
    ..ModalView::BASE
};

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(window) = &app.modals.browser {
        app.view.layout.browser = draw_browser(frame, window, &app.view.theme);
    }
}
