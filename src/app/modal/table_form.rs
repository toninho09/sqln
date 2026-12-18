//! The table form: the columns, the keys, and the indexes of a table.

use ratatui::Frame;

use super::ModalView;
use crate::app::App;
use crate::ui::table_form::draw_table_form;

pub(super) const VIEW: ModalView = ModalView {
    name: "table form",
    is_open: |app| app.modals.table_form.is_some(),
    key: App::on_table_form_key,
    mouse: App::on_table_form_mouse,
    paste: |app, text| {
        if let Some(window) = &mut app.modals.table_form {
            window.form.paste(text);
        }
    },
    draw,
    hint: |app| {
        let window = app.modals.table_form.as_ref()?;
        Some(if window.form.edit.is_some() {
            crate::ui::text::HINT_TABLE_FORM_EDIT
        } else {
            crate::ui::text::HINT_TABLE_FORM
        })
    },
    ..ModalView::BASE
};

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(window) = &app.modals.table_form {
        app.view.layout.table_form = draw_table_form(frame, &window.form, &app.view.theme);
    }
}
