//! The prompt of a new console name.

use crossterm::event::{KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::Frame;

use super::ModalView;
use crate::app::App;
use crate::prompt::TextAction;
use crate::ui::prompt::draw_name;
use crate::ui::text;

pub(super) const VIEW: ModalView = ModalView {
    name: "rename",
    is_open: |app| app.modals.rename.is_some(),
    key: on_key,
    paste: |app, text| {
        if let Some(window) = &mut app.modals.rename {
            window.paste(text);
        }
    },
    mouse: on_mouse,
    draw,
    hint: |_| Some(text::HINT_NAME),
    ..ModalView::BASE
};

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(window) = &app.modals.rename {
        app.view.layout.text_prompt = draw_name(frame, window, &app.view.theme);
    }
}

/// A click on the input moves the cursor.
fn on_mouse(app: &mut App, mouse: MouseEvent) {
    if mouse.kind == MouseEventKind::Down(MouseButton::Left)
        && let Some(prompt) = &mut app.modals.rename
    {
        app.view
            .layout
            .text_prompt
            .click(prompt.text_input(), (mouse.column, mouse.row).into());
    }
}

fn on_key(app: &mut App, key: KeyEvent) {
    let Some(prompt) = &mut app.modals.rename else {
        return;
    };
    match prompt.on_key(key) {
        TextAction::None => {}
        TextAction::Cancel => app.modals.rename = None,
        TextAction::Accept(name) => app.accept_name(name),
    }
}
