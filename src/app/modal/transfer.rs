//! The dialog that chooses the target of a transfer.

use ratatui::Frame;

use super::ModalView;
use crate::app::App;
use crate::ui::transfer::draw_transfer;

pub(super) const VIEW: ModalView = ModalView {
    name: "transfer",
    is_open: |app| app.modals.transfer_form.is_some(),
    key: App::on_transfer_key,
    mouse: App::on_transfer_mouse,
    paste: |app, text| {
        if let Some(form) = &mut app.modals.transfer_form {
            form.paste(text);
        }
    },
    draw,
    hint: |app| {
        let form = app.modals.transfer_form.as_ref()?;
        if form.key_list.is_some() {
            Some(crate::ui::text::HINT_MARK_LIST)
        } else if form.focus == crate::transfer_form::Field::Key {
            Some(crate::ui::text::HINT_TRANSFER_KEY)
        } else {
            None
        }
    },
    ..ModalView::BASE
};

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(form) = &app.modals.transfer_form {
        app.view.layout.transfer_form = draw_transfer(frame, form, &app.view.theme);
    }
}
