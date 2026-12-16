//! The export form.

use crossterm::event::KeyEvent;
use ratatui::Frame;

use super::ModalView;
use crate::app::App;
use crate::export_form::Field;
use crate::ui::export::draw_export;
use crate::ui::text;

pub(super) const VIEW: ModalView = ModalView {
    name: "export",
    is_open: |app| app.modals.export_form.is_some(),
    key: on_key,
    mouse: App::on_export_mouse,
    paste: |app, text| {
        if let Some(window) = &mut app.modals.export_form {
            window.paste(text);
        }
    },
    draw,
    hint,
    ..ModalView::BASE
};

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(window) = &app.modals.export_form {
        app.view.layout.export = draw_export(frame, window, &app.view.theme);
    }
}

fn on_key(app: &mut App, key: KeyEvent) {
    let vim = app.vim();
    if let Some(form) = &mut app.modals.export_form {
        let request = form.on_key(key, vim);
        app.on_export_request(request);
    }
}

fn hint(app: &App) -> Option<&'static [text::HintPart]> {
    app.modals
        .export_form
        .as_ref()
        .map(|form| match form.focus {
            Field::Formats => text::HINT_EXPORT_FORMATS,
            Field::File => text::HINT_FORM_PATH,
            Field::Export | Field::Cancel => text::HINT_FORM_BUTTON,
            field if form.input(field).is_some() => text::HINT_FORM_TEXT,
            _ => text::HINT_FORM,
        })
}
