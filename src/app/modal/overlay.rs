//! The text viewer over the screen, such as a cell, a row, or a plan.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Frame;

use super::ModalView;
use crate::app::{App, Overlay, OverlayOpen};
use crate::input::{Action, Chord, Region};
use crate::ui::{draw_overlay, text};

pub(super) const VIEW: ModalView = ModalView {
    name: "overlay",
    is_open: |app| app.modals.overlay.is_some(),
    key: on_key,
    mouse: App::on_overlay_mouse,
    paste: |app, text| {
        if let Some(overlay) = &mut app.modals.overlay {
            overlay.contents.paste_search(text);
        }
    },
    draw,
    hint: |app| {
        app.modals.overlay.as_ref().map(|overlay| {
            if overlay.contents.search().is_some() {
                text::HINT_OVERLAY_SEARCH
            } else if overlay.open.is_some() {
                text::HINT_OVERLAY_OPEN
            } else if overlay.edit.is_some() && overlay.row.is_some() {
                text::HINT_OVERLAY_ROW_EDIT
            } else if overlay.edit.is_some() {
                text::HINT_OVERLAY_EDIT
            } else if overlay.other.is_some() {
                text::HINT_OVERLAY_JSON
            } else if overlay.row.is_some() {
                text::HINT_OVERLAY_ROW
            } else {
                text::HINT_OVERLAY
            }
        })
    },
    keeps_sequence: true,
    ..ModalView::BASE
};

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(overlay) = &mut app.modals.overlay {
        let Overlay {
            title,
            contents,
            footer,
            scroll,
            ..
        } = overlay;
        *scroll = draw_overlay(frame, title, contents, footer, *scroll, &app.view.theme);
        app.view.layout.overlay =
            crate::ui::console::overlay_text_area(frame.area(), contents.search().is_some());
    }
}

fn on_key(app: &mut App, key: KeyEvent) {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    if ctrl && key.code == KeyCode::Char('c') && app.pending_edit_guard() {
        return;
    }
    let mut find = ctrl && key.code == KeyCode::Char('f');
    let searching = app
        .modals
        .overlay
        .as_ref()
        .is_some_and(|overlay| overlay.contents.search().is_some());
    if !searching && !find {
        let mut keys = app
            .input
            .pending_key
            .take()
            .map_or_else(Vec::new, |(_, keys)| keys);
        if key.code == KeyCode::Esc && !keys.is_empty() {
            return;
        }
        keys.push(Chord::from_event(key));
        let mut partial = false;
        for binding in app.config.keymap.keys(Action::EditorFind) {
            let Ok(binding) = binding
                .split_whitespace()
                .map(Chord::parse)
                .collect::<Result<Vec<_>, _>>()
            else {
                continue;
            };
            if binding == keys {
                find = true;
                break;
            }
            partial |= binding.starts_with(&keys);
        }
        if partial && !find {
            app.input.pending_key = Some((Region::Editor, keys));
            return;
        }
    }
    let Some(overlay) = &mut app.modals.overlay else {
        return;
    };
    if find {
        app.input.pending_key = None;
        overlay.dragging = false;
        overlay.contents.open_search();
        return;
    }
    if overlay.contents.on_search_key(key) {
        return;
    }
    if key.code == KeyCode::F(2) && key.modifiers.is_empty() {
        let cell = app.modals.overlay.take().and_then(|overlay| overlay.edit);
        if let Some(cell) = cell {
            app.background.analysis = None;
            app.edit_overlay_cell(cell);
        }
        return;
    }
    if key.modifiers.contains(KeyModifiers::SHIFT) {
        let direction = match key.code {
            KeyCode::Left => Some((-1, 0)),
            KeyCode::Right => Some((1, 0)),
            KeyCode::Up => Some((0, -1)),
            KeyCode::Down => Some((0, 1)),
            _ => None,
        };
        if let Some((horizontal, vertical)) = direction {
            let row = overlay.contents.extend_selection(horizontal, vertical);
            let height = usize::from(app.view.layout.overlay.height).max(1);
            if row < overlay.scroll {
                overlay.scroll = row;
            } else if row >= overlay.scroll + height {
                overlay.scroll = row + 1 - height;
            }
            return;
        }
    }
    match key.code {
        KeyCode::Enter if overlay.open.is_some() => {
            let open = overlay.open.take();
            app.modals.overlay = None;
            match open {
                Some(OverlayOpen::Follow(connection, follow)) => {
                    app.go_follow(connection, follow);
                }
                Some(OverlayOpen::Relation(connection, relation, view)) => {
                    app.open_relation(connection, relation, view, None);
                }
                None => {}
            }
        }
        KeyCode::Esc | KeyCode::Enter => {
            app.modals.overlay = None;
            app.background.analysis = None;
        }
        KeyCode::Up | KeyCode::Char('k') => overlay.scroll = overlay.scroll.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') => overlay.scroll = overlay.scroll.saturating_add(1),
        KeyCode::PageUp => overlay.scroll = overlay.scroll.saturating_sub(10),
        KeyCode::PageDown => overlay.scroll = overlay.scroll.saturating_add(10),
        KeyCode::Char('f') if !ctrl => overlay.switch_form(),
        KeyCode::Left | KeyCode::Char('h') => app.step_row_window(false),
        KeyCode::Right | KeyCode::Char('l') => app.step_row_window(true),
        KeyCode::Char('c') if ctrl => {
            let contents = overlay.contents.copy_text();
            app.copy(&contents);
        }
        _ => {}
    }
}
