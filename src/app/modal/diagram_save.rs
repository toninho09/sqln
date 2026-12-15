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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum ImageKind {
    Diagram,
    Chart,
}

/// The name request of a diagram or chart that waits for the user.
pub(in crate::app) struct DiagramSave {
    pub(in crate::app) kind: ImageKind,
    /// The tab whose picture the file holds.
    pub(in crate::app) tab: ConsoleId,
    pub(in crate::app) input: TextPrompt,
    /// The reason that the last name was refused.
    pub(in crate::app) note: Option<String>,
    pub(in crate::app) scale: u32,
}

impl DiagramSave {
    pub(in crate::app) fn new(tab: ConsoleId, name: &str) -> Self {
        Self::with_kind(ImageKind::Diagram, tab, name)
    }

    pub(in crate::app) fn chart(tab: ConsoleId, name: &str) -> Self {
        Self::with_kind(ImageKind::Chart, tab, name)
    }

    fn with_kind(kind: ImageKind, tab: ConsoleId, name: &str) -> Self {
        let mut input = TextPrompt::new(PATH_LIMIT);
        input.set(name);
        Self {
            kind,
            tab,
            input,
            note: None,
            scale: 1,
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
        let title = match window.kind {
            ImageKind::Diagram => text::DIAGRAM_SAVE_TITLE,
            ImageKind::Chart => text::CHART_SAVE_TITLE,
        };
        let note = window.note.clone().unwrap_or_else(|| {
            format!(
                "{}  Scale: {}x (Up/Down).",
                text::DIAGRAM_SAVE_NOTE,
                window.scale
            )
        });
        draw_text_prompt(
            frame,
            &window.input,
            title,
            text::DIAGRAM_SAVE_LABEL,
            &note,
            text::HINT_NAME,
            &app.view.theme,
        );
    }
}

fn on_key(app: &mut App, key: KeyEvent) {
    let Some(window) = &mut app.modals.diagram_save else {
        return;
    };
    if matches!(
        key.code,
        crossterm::event::KeyCode::Up | crossterm::event::KeyCode::Down
    ) {
        let delta: i32 = if key.code == crossterm::event::KeyCode::Up {
            -1
        } else {
            1
        };
        window.scale = (window.scale as i32 + delta).clamp(1, 8) as u32;
        window.note = None;
        return;
    }
    match window.input.on_key(key) {
        TextAction::None => window.note = None,
        TextAction::Cancel => app.modals.diagram_save = None,
        TextAction::Accept(name) => app.save_diagram(&name),
    }
}
