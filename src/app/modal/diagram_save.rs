//! The prompt of the file name of a diagram saved as SVG.

use crossterm::event::KeyEvent;
use ratatui::Frame;

use super::ModalView;
use crate::app::App;
use crate::exec::ConsoleId;
use crate::prompt::{TextAction, TextPrompt};
use crate::ui::prompt::draw_text_prompt;
use crate::ui::text;

/// The most characters of the path of the file.
const PATH_LIMIT: usize = 1024;

/// The name request of a diagram that waits for the user.
pub(in crate::app) struct DiagramSave {
    /// The tab whose picture the file holds.
    pub(in crate::app) tab: ConsoleId,
    pub(in crate::app) input: TextPrompt,
    /// The reason that the last name was refused.
    pub(in crate::app) note: Option<String>,
}

impl DiagramSave {
    pub(in crate::app) fn new(tab: ConsoleId, name: &str) -> Self {
        let mut input = TextPrompt::new(PATH_LIMIT);
        input.set(name);
        Self {
            tab,
            input,
            note: None,
        }
    }
}

pub(super) const VIEW: ModalView = ModalView {
    name: "diagram_save",
    is_open: |app| app.modals.diagram_save.is_some(),
    key: on_key,
    paste: |app, text| {
        if let Some(window) = &mut app.modals.diagram_save {
            window.input.paste(text);
            window.note = None;
        }
    },
    draw,
    hint: |_| Some(text::HINT_NAME),
    ..ModalView::BASE
};

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(window) = &app.modals.diagram_save {
        draw_text_prompt(
            frame,
            &window.input,
            text::DIAGRAM_SAVE_TITLE,
            text::DIAGRAM_SAVE_LABEL,
            window.note.as_deref().unwrap_or(text::DIAGRAM_SAVE_NOTE),
            text::HINT_NAME,
            &app.view.theme,
        );
    }
}

fn on_key(app: &mut App, key: KeyEvent) {
    let Some(window) = &mut app.modals.diagram_save else {
        return;
    };
    match window.input.on_key(key) {
        TextAction::None => window.note = None,
        TextAction::Cancel => app.modals.diagram_save = None,
        TextAction::Accept(name) => app.save_diagram(&name),
    }
}
