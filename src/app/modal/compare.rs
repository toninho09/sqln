//! The form that chooses two tables to compare.

use ratatui::Frame;

use super::ModalView;
use crate::app::App;
use crate::compare::form::Field;
use crate::ui::compare::draw_compare_form;
use crate::ui::text;

pub(super) const VIEW: ModalView = ModalView {
    name: "compare",
    is_open: |app| app.modals.compare_form.is_some(),
    key: App::on_compare_key,
    mouse: App::on_compare_mouse,
    paste: |app, text| {
        if let Some(window) = &mut app.modals.compare_form {
            window.paste(text);
        }
    },
    draw,
    hint,
    ..ModalView::BASE
};

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(window) = &app.modals.compare_form {
        app.view.layout.compare_form = draw_compare_form(frame, window, &app.view.theme);
    }
}

fn hint(app: &App) -> Option<&'static [text::HintPart]> {
    app.modals
        .compare_form
        .as_ref()
        .map(|form| match form.focus {
            _ if form.list_shown() => text::HINT_FORM_LIST,
            Field::Compare | Field::Cancel => text::HINT_FORM_BUTTON,
            Field::SourceTable | Field::TargetTable => text::HINT_FORM_TEXT,
            _ => text::HINT_FORM,
        })
}
