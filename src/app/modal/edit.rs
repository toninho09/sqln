//! The window that edits a cell or a row.

use ratatui::Frame;

use super::ModalView;
use crate::app::App;
use crate::edit_form::{Body, EditForm};

pub(super) const VIEW: ModalView = ModalView {
    name: "edit",
    is_open: |app| app.modals.edit_form.is_some(),
    key: App::on_edit_key,
    mouse: App::on_edit_mouse,
    paste: |app, text| {
        if let Some(EditForm {
            body: Body::Cell { editor, .. },
            ..
        }) = &mut app.modals.edit_form
        {
            editor.on_paste(text);
        }
    },
    draw,
    // The cell edit has its own commands in its window.
    hint: |_| None,
    ..ModalView::BASE
};

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(form) = &mut app.modals.edit_form {
        app.view.layout.edit = crate::ui::data_edit::draw_edit(frame, form, &app.view.theme);
    }
}
