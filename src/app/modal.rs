//! The windows over the screen, and the one order that decides which window gets the
//! keys, the mouse, the paste, and the hint, and which window is drawn on top.
//!
//! Each window has one file in `modal/`. The file holds a `ModalView`: how the window
//! knows it is open, and how it takes keys, the mouse, a paste, its drawing, and its
//! hint. A new window is a new file and one line in `Modal::ALL`.

use std::collections::VecDeque;

use crossterm::event::{KeyEvent, MouseEvent};
use ratatui::Frame;

use super::{App, Dialog, Overlay, Picker};
use crate::browser::FileBrowser;
use crate::compare::form::CompareForm;
use crate::export_form::ExportForm;
use crate::form::ConnectionForm;
use crate::help::Help;
use crate::history::HistoryList;
use crate::import_form::ImportForm;
use crate::palette::Palette;
use crate::prompt::NamePrompt;
use crate::runs::RunsWindow;
use crate::settings::SettingsForm;
use crate::transfer_form::TransferForm;
use crate::ui::text::HintPart;

mod browser;
mod chart_panel;
mod compare;
mod conflicts;
mod diagram_save;
mod dialog;
pub(super) use self::diagram_save::{DiagramSave, ImageKind};
mod edit;
mod export;
mod form;
mod help;
mod history;
mod import;
mod overlay;
mod palette;
mod password;
mod picker;
mod rename;
mod runs;
mod settings;
mod startup;
mod table_form;
mod transfer;

/// How a window over the screen behaves. The AI prompts have their own routing and are
/// not here.
pub(super) struct ModalView {
    /// The name in debug output.
    pub(super) name: &'static str,
    pub(super) is_open: fn(&App) -> bool,
    pub(super) key: fn(&mut App, KeyEvent),
    pub(super) mouse: fn(&mut App, MouseEvent),
    pub(super) paste: fn(&mut App, &str),
    pub(super) draw: fn(&mut App, &mut Frame),
    pub(super) hint: fn(&App) -> Option<&'static [HintPart]>,
    /// The window stops the background work and the input of the screen under it.
    pub(super) blocks: bool,
    /// The window gets the keys before the AI prompts.
    pub(super) over_ai: bool,
    /// The AI prompts are drawn just under this window.
    pub(super) ai_under: bool,
    /// The window keeps a pending key sequence, for its own find shortcut.
    pub(super) keeps_sequence: bool,
}

impl ModalView {
    /// A window that blocks the screen, with no mouse, no paste, and no hint.
    pub(super) const BASE: ModalView = ModalView {
        name: "",
        is_open: |_| false,
        key: |_, _| {},
        mouse: |_, _| {},
        paste: |_, _| {},
        draw: |_, _| {},
        hint: |_| None,
        blocks: true,
        over_ai: false,
        ai_under: false,
        keeps_sequence: false,
    };
}

/// A window over the screen.
#[derive(Clone, Copy)]
pub(super) struct Modal(&'static ModalView);

impl std::fmt::Debug for Modal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0.name)
    }
}

impl std::ops::Deref for Modal {
    type Target = ModalView;

    fn deref(&self) -> &ModalView {
        self.0
    }
}

impl Modal {
    /// The windows from the top to the bottom. The first open window gets the input.
    pub(super) const ALL: [Modal; 22] = [
        Modal(&dialog::VIEW),
        Modal(&password::VIEW),
        Modal(&conflicts::VIEW),
        Modal(&palette::VIEW),
        Modal(&history::VIEW),
        Modal(&runs::VIEW),
        Modal(&rename::VIEW),
        Modal(&diagram_save::VIEW),
        Modal(&browser::VIEW),
        Modal(&settings::VIEW),
        Modal(&startup::VIEW),
        Modal(&export::VIEW),
        Modal(&edit::VIEW),
        Modal(&import::VIEW),
        Modal(&compare::VIEW),
        Modal(&transfer::VIEW),
        Modal(&table_form::VIEW),
        Modal(&picker::VIEW),
        Modal(&chart_panel::VIEW),
        Modal(&help::VIEW),
        Modal(&overlay::VIEW),
        Modal(&form::VIEW),
    ];
}

/// The state of the windows over the screen. Several windows can be open at once;
/// `Modal::ALL` decides which one is on top.
#[derive(Default)]
pub(super) struct Modals {
    /// The first dialog is open. Another console can add a question at any time.
    pub(super) dialogs: VecDeque<Dialog>,
    /// The serial of the last dialog that opened.
    pub(super) dialog_serial: u64,
    pub(super) conflicts: Option<super::conflicts::Conflicts>,
    pub(super) palette: Option<Palette>,
    pub(super) history: Option<HistoryList>,
    pub(super) runs: Option<RunsWindow>,
    /// The request for a new name of a console.
    pub(super) rename: Option<NamePrompt>,
    /// The request for the file name of a diagram saved as SVG.
    pub(super) diagram_save: Option<DiagramSave>,
    /// The file browser of the focused path field in a dialog or in the form.
    pub(super) browser: Option<FileBrowser>,
    pub(super) settings_form: Option<SettingsForm>,
    /// The hash of each settings file when the settings window opened.
    pub(super) settings_hashes: Vec<(crate::store::Scope, Option<u64>)>,
    pub(super) export_form: Option<ExportForm>,
    pub(super) edit_form: Option<crate::edit_form::EditForm>,
    pub(super) import_form: Option<ImportForm>,
    pub(super) compare_form: Option<CompareForm>,
    pub(super) transfer_form: Option<TransferForm>,
    pub(super) table_form: Option<super::table_form::TableFormWindow>,
    pub(super) picker: Option<Picker>,
    pub(super) help: Option<Help>,
    pub(super) overlay: Option<Overlay>,
    pub(super) form: Option<ConnectionForm>,
    /// The editor of the startup SQL of the connection form, over the form.
    pub(super) startup: Option<Box<crate::editor::SqlEditor>>,
}

impl App {
    /// Returns the open window on top.
    pub(super) fn top_modal(&self) -> Option<Modal> {
        Modal::ALL.into_iter().find(|modal| (modal.is_open)(self))
    }

    /// Gives a key to a window over the screen.
    pub(super) fn on_modal_key(&mut self, modal: Modal, key: KeyEvent) {
        (modal.key)(self, key);
    }

    /// Gives a mouse event to a window over the screen.
    pub(super) fn on_modal_mouse(&mut self, modal: Modal, mouse: MouseEvent) {
        (modal.mouse)(self, mouse);
    }

    /// Gives a paste to a window over the screen. A window without text ignores it.
    pub(super) fn on_modal_paste(&mut self, modal: Modal, text: &str) {
        (modal.paste)(self, text);
    }

    /// Draws a window over the screen when it is open.
    pub(super) fn draw_modal(&mut self, frame: &mut Frame, modal: Modal) {
        (modal.draw)(self, frame);
    }

    /// Returns the commands of a window over the screen.
    pub(super) fn modal_hint(&self, modal: Modal) -> Option<&'static [HintPart]> {
        (modal.hint)(self)
    }
}
