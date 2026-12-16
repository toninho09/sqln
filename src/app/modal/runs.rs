//! The window of the recorded statement runs.

use ratatui::Frame;

use super::ModalView;
use crate::app::App;
use crate::ui::runs::draw_runs;
use crate::ui::text;

pub(super) const VIEW: ModalView = ModalView {
    name: "runs",
    is_open: |app| app.modals.runs.is_some(),
    key: App::on_runs_key,
    mouse: App::on_runs_mouse,
    paste: |app, text| {
        if let Some(window) = &mut app.modals.runs {
            window.paste(text);
        }
    },
    draw,
    hint: |_| Some(text::HINT_RUNS),
    ..ModalView::BASE
};

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(window) = &app.modals.runs {
        app.view.layout.runs = draw_runs(frame, window, &app.view.theme);
    }
}
