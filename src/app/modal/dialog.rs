//! The question dialog. It is on top of every other window.

use crate::cycle::step;
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;

use super::ModalView;
use crate::app::App;
use crate::ui::{draw_dialog, text};

pub(super) const VIEW: ModalView = ModalView {
    name: "dialog",
    is_open: |app| !app.modals.dialogs.is_empty(),
    key: on_key,
    mouse: App::on_dialog_mouse,
    draw,
    hint: |_| Some(text::HINT_DIALOG),
    over_ai: true,
    ai_under: true,
    ..ModalView::BASE
};

fn on_key(app: &mut App, key: KeyEvent) {
    let vim = app.vim();
    let Some(dialog) = app.modals.dialogs.front_mut() else {
        return;
    };
    let count = dialog.options.len();
    match key.code {
        KeyCode::Tab | KeyCode::Right => dialog.focus = step(dialog.focus, count, true),
        KeyCode::BackTab | KeyCode::Left => dialog.focus = step(dialog.focus, count, false),
        KeyCode::Char('l') if vim => dialog.focus = step(dialog.focus, count, true),
        KeyCode::Char('h') if vim => dialog.focus = step(dialog.focus, count, false),
        KeyCode::Enter => {
            let action = dialog.options[dialog.focus].1.clone();
            app.modals.dialogs.pop_front();
            app.on_dialog_action(action);
        }
        KeyCode::Esc => {
            // The first option never changes the database or the disk.
            let action = dialog.options[0].1.clone();
            app.modals.dialogs.pop_front();
            app.on_dialog_action(action);
        }
        _ => {}
    }
}

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(dialog) = app.modals.dialogs.front() {
        let labels: Vec<&str> = dialog.options.iter().map(|(label, _)| *label).collect();
        let (options, row) = draw_dialog(
            frame,
            &dialog.title,
            &dialog.body,
            &labels,
            dialog.focus,
            &app.view.theme,
        );
        app.view.layout.dialog = (options, row, dialog.serial);
    }
}
