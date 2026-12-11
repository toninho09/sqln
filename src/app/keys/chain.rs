//! The key priority of `docs/KEYMAP.md`, as one ordered list of stages.
//!
//! Each stage takes the key or passes it to the next one. To change the priority, move
//! a line of `STAGES`; to add a receiver of keys, add a stage.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::App;
use crate::console::Focus;
use crate::input::{Action, Chord, Region};

/// What a stage did with a key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Flow {
    /// The stage used the key. The next stages do not see it.
    Taken,
    /// The stage left the key to the next stage.
    Pass,
}

impl From<bool> for Flow {
    fn from(taken: bool) -> Self {
        if taken { Flow::Taken } else { Flow::Pass }
    }
}

type Stage = fn(&mut App, KeyEvent) -> Flow;

/// The stages from the first to the last. The first stage that takes the key ends it.
const STAGES: [Stage; 10] = [
    // A question dialog or the password. The AI prompts get the keys under them.
    window_over_ai,
    // An AI prompt.
    |app, key| app.on_ai_key(key).into(),
    window,
    suggestion_list,
    command_page,
    key_sequence,
    // The review of an agent edit.
    |app, key| app.on_review_key(key).into(),
    parameters,
    range_bar,
    bindings,
];

impl App {
    /// Applies the key priority of `docs/KEYMAP.md`.
    pub(in crate::app) fn on_key(&mut self, key: KeyEvent) {
        // A window can open between two keys of a sequence, for example after a
        // background event. The keys in it must not complete that sequence later.
        // The text viewer keeps its own sequence for the find shortcut.
        if let Some(modal) = self.top_modal() {
            self.input.command_page = None;
            if !modal.keeps_sequence {
                self.input.pending_key = None;
            }
        }
        for stage in STAGES {
            if stage(self, key) == Flow::Taken {
                return;
            }
        }
    }
}

fn window_over_ai(app: &mut App, key: KeyEvent) -> Flow {
    let Some(modal) = app.top_modal().filter(|modal| modal.over_ai) else {
        return Flow::Pass;
    };
    app.on_modal_key(modal, key);
    Flow::Taken
}

fn window(app: &mut App, key: KeyEvent) -> Flow {
    let Some(modal) = app.top_modal() else {
        return Flow::Pass;
    };
    app.on_modal_key(modal, key);
    Flow::Taken
}

fn suggestion_list(app: &mut App, key: KeyEvent) -> Flow {
    let in_editor = !app.workspace.navigator_focused
        && app.console_on_screen()
        && !app.home()
        && app.console().focus == Focus::Editor;
    let keys = app.config.preferences.suggestion_keys;
    ((in_editor && app.console_mut().editor.on_list_key(key, keys)) || app.on_table_list_key(key))
        .into()
}

fn command_page(app: &mut App, key: KeyEvent) -> Flow {
    let Some(region) = app.input.command_page.take() else {
        return Flow::Pass;
    };
    app.on_command_page_key(region, Chord::from_event(key));
    Flow::Taken
}

fn key_sequence(app: &mut App, key: KeyEvent) -> Flow {
    let Some((region, mut keys)) = app.input.pending_key.take() else {
        return Flow::Pass;
    };
    keys.push(Chord::from_event(key));
    app.on_sequence(region, keys);
    Flow::Taken
}

fn parameters(app: &mut App, key: KeyEvent) -> Flow {
    if app.workspace.navigator_focused
        || !app.console_on_screen()
        || app.console().focus != Focus::Parameters
    {
        return Flow::Pass;
    }
    app.on_parameters_key(key, Chord::from_event(key));
    Flow::Taken
}

/// A field of the range bar of a Prometheus result takes the text keys. Other keys keep
/// their global bindings.
fn range_bar(app: &mut App, key: KeyEvent) -> Flow {
    if app.workspace.navigator_focused
        || !app.console_on_screen()
        || app.home()
        || !app.console().range_focused()
    {
        return Flow::Pass;
    }
    app.on_range_bar_key(key, Chord::from_event(key));
    Flow::Taken
}

/// The shortcuts of the editor, then of the focused panel, then the global ones. A key
/// without a shortcut goes to the text or the panel.
fn bindings(app: &mut App, key: KeyEvent) -> Flow {
    let chord = Chord::from_event(key);
    let panel = app.panel();
    let editor_chord = if !app.vim()
        && matches!(key.code, KeyCode::Char('z' | 'Z'))
        && key
            .modifiers
            .contains(KeyModifiers::CONTROL | KeyModifiers::SHIFT)
    {
        Chord::ctrl('y')
    } else {
        chord
    };
    let editor_key = app.editor_has_focus()
        && !app.is_text_key(key, panel)
        && app.console().editor.search().is_none();
    if editor_key && app.on_chord(Region::Editor, editor_chord) {
        return Flow::Taken;
    }
    if let Some(region) = panel
        && app.on_chord(region, chord)
    {
        return Flow::Taken;
    }
    if !app.is_text_key(key, panel) && app.on_chord(Region::Global, chord) {
        return Flow::Taken;
    }
    // Do not send a removed application binding to the editor's built-in key handler.
    if editor_key
        && Action::in_region(Region::Editor).any(|action| {
            action
                .default_keys(app.config.preferences.keyboard)
                .iter()
                .any(|key| Chord::parse(key).ok() == Some(editor_chord))
        })
    {
        return Flow::Taken;
    }
    app.on_unbound_key(key, chord, panel);
    Flow::Taken
}
