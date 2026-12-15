//! The dialog that chooses the target of a transfer.

use ratatui::Frame;

use super::ModalView;
use crate::app::App;
use crate::ui::transfer::draw_transfer;

pub(super) const VIEW: ModalView = ModalView {
    name: "transfer",
    is_open: |app| app.modals.transfer_form.is_some(),
    key: App::on_transfer_key,
    mouse: |_, _| {},
    paste: |app, text| {
        if let Some(form) = &mut app.modals.transfer_form {
            form.paste(text);
        }
    },
    draw,
    hint: |_| None,
    ..ModalView::BASE
};

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(form) = &app.modals.transfer_form {
        let _ = draw_transfer(frame, form, &app.view.theme);
    }
}
