//! The password prompt. Its state lives in `auth`.

use ratatui::Frame;

use super::ModalView;
use crate::app::App;
use crate::ui::text;

pub(super) const VIEW: ModalView = ModalView {
    name: "password",
    is_open: |app| app.auth.prompt.is_some(),
    key: App::on_password_key,
    mouse: App::on_password_mouse,
    paste: |app, text| {
        if let Some(prompt) = &mut app.auth.prompt {
            prompt.paste(text);
        }
    },
    draw,
    hint: |_| Some(text::AUTH_PASSWORD_HINT),
    over_ai: true,
    ..ModalView::BASE
};

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(prompt) = &app.auth.prompt {
        app.view.layout.password = crate::ui::prompt::draw_password(frame, prompt, &app.view.theme);
    }
}
