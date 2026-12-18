//! The settings window.

use crossterm::event::KeyEvent;
use ratatui::Frame;

use super::ModalView;
use crate::app::App;
use crate::settings::{self, SettingsForm, SettingsRequest};
use crate::ui::settings::draw_settings;
use crate::ui::text;

pub(super) const VIEW: ModalView = ModalView {
    name: "settings",
    is_open: |app| app.modals.settings_form.is_some(),
    key: on_key,
    mouse: App::on_settings_mouse,
    paste: |app, text| {
        if let Some(window) = &mut app.modals.settings_form {
            window.paste(text);
        }
    },
    draw,
    hint: |app| app.modals.settings_form.as_ref().map(hint),
    ..ModalView::BASE
};

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(window) = &app.modals.settings_form {
        app.view.layout.settings = draw_settings(frame, window, &app.view.theme);
    }
}

fn on_key(app: &mut App, key: KeyEvent) {
    let vim = app.vim();
    let Some(form) = &mut app.modals.settings_form else {
        return;
    };
    match form.on_key(key, vim) {
        SettingsRequest::None => {}
        SettingsRequest::Cancel => app.close_settings(),
        SettingsRequest::AiTest => app.test_ai_connection(),
        SettingsRequest::Save => app.save_settings(),
    }
}

/// Returns the commands of the settings window.
fn hint(form: &SettingsForm) -> &'static [text::HintPart] {
    if form.shortcuts.is_recording() {
        return if form.shortcuts.mouse_confirm {
            text::HINT_RECORD_MOUSE
        } else {
            text::HINT_RECORD_KEYS
        };
    }
    if form.shortcuts.is_editing()
        && settings::SECTIONS[form.section]
            .fields
            .contains(&settings::Field::ShortcutCommands)
    {
        return text::HINT_SHORTCUT_EDIT;
    }
    match form.focus {
        settings::Field::ShortcutCommands => text::HINT_SHORTCUT_COMMANDS,
        settings::Field::Themes => text::HINT_THEME_LIST,
        settings::Field::ThemeColors => text::HINT_THEME_COLORS,
        settings::Field::Sections => text::HINT_SETTINGS_SECTIONS,
        settings::Field::Save | settings::Field::Cancel => text::HINT_FORM_BUTTON,
        field if form.input(field).is_some() => text::HINT_SETTINGS_TEXT,
        _ => text::HINT_SETTINGS_CHOICE,
    }
}
