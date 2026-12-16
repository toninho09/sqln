//! The connection form. It does not block the background work: it takes the input
//! only when no AI prompt is open.

use crossterm::event::KeyEvent;
use ratatui::Frame;

use super::ModalView;
use crate::app::App;
use crate::form::{Field, FieldStyle, FormRequest};
use crate::ui::form::draw_form;
use crate::ui::text;

pub(super) const VIEW: ModalView = ModalView {
    name: "form",
    is_open: |app| app.modals.form.is_some(),
    key: on_key,
    mouse: App::on_form_mouse,
    paste: |app, text| {
        if let Some(form) = &mut app.modals.form {
            form.on_paste(text);
        }
    },
    draw,
    hint,
    blocks: false,
    ..ModalView::BASE
};

fn on_key(app: &mut App, key: KeyEvent) {
    let vim = app.vim();
    let Some(form) = &mut app.modals.form else {
        return;
    };
    match form.on_key(key, vim) {
        FormRequest::None => {}
        FormRequest::Cancel => app.modals.form = None,
        FormRequest::Test => app.test_form(),
        FormRequest::Save => app.save_form(),
        FormRequest::Disconnect => app.disconnect_form(),
        FormRequest::Browse => app.open_form_window(),
    }
}

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(form) = &app.modals.form {
        app.view.layout.form = draw_form(frame, form, &app.view.theme);
    }
}

fn hint(app: &App) -> Option<&'static [text::HintPart]> {
    app.modals
        .form
        .as_ref()
        .map(|form| match form.focus.style() {
            _ if form.schema_list.is_some() => text::HINT_MARK_LIST,
            _ if form.focus.is_path() => text::HINT_FORM_PATH,
            _ if form.focus == Field::Schemas => text::HINT_FORM_SCHEMAS,
            _ if form.focus == Field::StartupSql => text::HINT_FORM_STARTUP,
            FieldStyle::Text | FieldStyle::Secret => text::HINT_FORM_TEXT,
            FieldStyle::Button => text::HINT_FORM_BUTTON,
            FieldStyle::Choice | FieldStyle::Flag => text::HINT_FORM,
        })
}
