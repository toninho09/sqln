//! The list that chooses one item, such as a console or a saved script.

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;

use super::ModalView;
use crate::app::App;
use crate::app::PickerKind;
use crate::ui::console::{MenuRow, draw_command_menu};
use crate::ui::{draw_picker, text};

pub(super) const VIEW: ModalView = ModalView {
    name: "picker",
    is_open: |app| app.modals.picker.is_some(),
    key: on_key,
    mouse: App::on_picker_mouse,
    draw,
    hint: |app| {
        Some(if app.picker_script().is_some() {
            text::HINT_PICKER
        } else {
            text::HINT_CHOOSE
        })
    },
    ..ModalView::BASE
};

fn on_key(app: &mut App, key: KeyEvent) {
    let vim = app.vim();
    let Some(picker) = &mut app.modals.picker else {
        return;
    };
    let last = picker.items.len().saturating_sub(1);
    match key.code {
        KeyCode::Esc => app.modals.picker = None,
        KeyCode::Enter => app.accept_picker(),
        KeyCode::Up => picker.cursor = picker.cursor.saturating_sub(1),
        KeyCode::Down => picker.cursor = (picker.cursor + 1).min(last),
        KeyCode::Char('k') if vim => picker.cursor = picker.cursor.saturating_sub(1),
        KeyCode::Char('j') if vim => picker.cursor = (picker.cursor + 1).min(last),
        KeyCode::Delete => app.picker_delete(),
        KeyCode::Char('x') if vim => app.picker_delete(),
        KeyCode::Char('r') => app.picker_rename(),
        _ => {}
    }
}

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(picker) = &app.modals.picker {
        if let PickerKind::Commands { keys, at, .. } = &picker.kind {
            let rows: Vec<MenuRow> = picker
                .items
                .iter()
                .zip(keys)
                .map(|(label, key)| MenuRow { label, key })
                .collect();
            app.view.layout.picker = draw_command_menu(
                frame,
                &picker.title,
                &rows,
                picker.cursor,
                *at,
                &app.view.theme,
            );
            return;
        }
        let items: Vec<&str> = picker.items.iter().map(String::as_str).collect();
        app.view.layout.picker = draw_picker(
            frame,
            &picker.title,
            &items,
            picker.cursor,
            picker.loading,
            &app.view.theme,
        );
    }
}
