//! The guide of the keys.

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::Frame;

use super::ModalView;
use crate::app::App;
use crate::ui::help::draw_help;
use crate::ui::text;

pub(super) const VIEW: ModalView = ModalView {
    name: "help",
    is_open: |app| app.modals.help.is_some(),
    key: App::on_help_key,
    mouse,
    paste: |app, text| {
        if let Some(window) = &mut app.modals.help {
            window.paste(text);
        }
    },
    draw,
    hint: |_| Some(text::HINT_HELP),
    ..ModalView::BASE
};

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(window) = &mut app.modals.help {
        draw_help(frame, window, &app.view.theme);
    }
}

fn mouse(app: &mut App, mouse: MouseEvent) {
    if let Some(help) = &mut app.modals.help {
        match mouse.kind {
            MouseEventKind::ScrollUp => help.scroll = help.scroll.saturating_sub(3),
            MouseEventKind::ScrollDown => help.scroll = help.scroll.saturating_add(3),
            MouseEventKind::Down(MouseButton::Left) => {
                help.click(mouse.column, mouse.row);
            }
            _ => {}
        }
    }
}
