//! The import form.

use crossterm::event::KeyEvent;
use ratatui::Frame;

use super::ModalView;
use crate::app::App;
use crate::import_form::Field;
use crate::ui::import::draw_import;
use crate::ui::text;

pub(super) const VIEW: ModalView = ModalView {
    name: "import",
    is_open: |app| app.modals.import_form.is_some(),
    key: on_key,
    mouse: App::on_import_mouse,
    paste: |app, text| {
        if let Some(window) = &mut app.modals.import_form {
            window.paste(text);
        }
    },
    draw,
    hint,
    ..ModalView::BASE
};

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(window) = &app.modals.import_form {
        app.view.layout.import = draw_import(frame, window, &app.view.theme);
    }
}

fn on_key(app: &mut App, key: KeyEvent) {
    let vim = app.vim();
    if let Some(form) = &mut app.modals.import_form {
        let action = form.on_key(key, vim);
        app.on_import_action(action);
    }
}

fn hint(app: &App) -> Option<&'static [text::HintPart]> {
    app.modals
        .import_form
        .as_ref()
        .map(|form| match form.focus {
            Field::Sections => text::HINT_IMPORT_SECTIONS,
            field if field.is_path() => text::HINT_FORM_PATH,
            Field::Columns => text::HINT_IMPORT_COLUMNS,
            Field::Preview => text::HINT_IMPORT_PREVIEW,
            Field::Import | Field::Cancel => text::HINT_FORM_BUTTON,
            field if form.input(field).is_some() => text::HINT_FORM_TEXT,
            _ => text::HINT_FORM,
        })
}
