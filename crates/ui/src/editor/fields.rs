//! The fields of an inserted snippet. `Tab` selects the next field, `Shift+Tab` the
//! previous one. An edit in the selected field moves the later fields. `Esc`, a move out
//! of the field, or `Tab` on the last field ends the fields.

use sqln_core::snippet_fields::{SnippetField, expand};

use super::*;

/// The fields of the last snippet insert, in character offsets of the text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct FieldSession {
    /// The start and the exclusive end of each field, in the order of `Tab`.
    fields: Vec<(usize, usize)>,
    current: usize,
    /// The character count of the text after the last check.
    length: usize,
}

/// Returns the character count of the text: each row and its line end.
fn char_len(lines: &Lines) -> usize {
    let rows = lines.len().max(1);
    (0..rows)
        .map(|index| buffer::row(lines, index).len())
        .sum::<usize>()
        + rows
        - 1
}

/// Returns the character offset of a position.
fn char_offset(lines: &Lines, position: Index2) -> usize {
    (0..position.row)
        .map(|index| buffer::row(lines, index).len() + 1)
        .sum::<usize>()
        + position.col.min(buffer::row(lines, position.row).len())
}

/// Returns the position of a character offset.
fn position_at(lines: &Lines, mut offset: usize) -> Index2 {
    let rows = lines.len().max(1);
    for index in 0..rows {
        let length = buffer::row(lines, index).len();
        if offset <= length || index + 1 == rows {
            return Index2::new(index, offset.min(length));
        }
        offset -= length + 1;
    }
    Index2::new(0, 0)
}

impl SqlEditor {
    /// Inserts a snippet at the cursor as one undo step and selects its first field. It
    /// returns true when the snippet has fields.
    pub fn insert_snippet(&mut self, text: &str) -> bool {
        let (expanded, fields) = expand(&normalize_newlines(text));
        let start = char_offset(&self.state.lines, self.replace_target().0);
        self.on_paste(&expanded);
        self.fields = None;
        if fields.is_empty() {
            return false;
        }
        let fields = fields
            .iter()
            .map(
                |SnippetField {
                     start: from, end, ..
                 }| (start + from, start + end),
            )
            .collect();
        self.fields = Some(FieldSession {
            fields,
            current: 0,
            length: char_len(&self.state.lines),
        });
        self.select_field();
        true
    }

    /// Handles a key of the fields. It returns true when the key changes the field, and
    /// false when the editor must handle the key.
    pub(super) fn on_field_key(&mut self, key: KeyEvent) -> bool {
        self.sync_fields();
        let Some(session) = &mut self.fields else {
            return false;
        };
        let forward = key.code == KeyCode::Tab && key.modifiers.is_empty();
        let back = key.code == KeyCode::BackTab
            || key.code == KeyCode::Tab && key.modifiers == KeyModifiers::SHIFT;
        if key.code == KeyCode::Esc {
            self.fields = None;
            return false;
        }
        if forward {
            if session.current + 1 >= session.fields.len() {
                // `Tab` on the last field puts the cursor at its end.
                let end = session.fields[session.current].1;
                self.fields = None;
                self.anchor = None;
                self.state.selection = None;
                self.leave_visual_mode();
                let position = position_at(&self.state.lines, end);
                self.set_cursor(position);
                return true;
            }
            session.current += 1;
            self.select_field();
            return true;
        }
        if back {
            session.current = session.current.saturating_sub(1);
            self.select_field();
            return true;
        }
        // In the Vim mode a plain character replaces the selected field text and starts
        // the insert, as a typed character does in the conventional mode.
        if self.keyboard == KeyboardMode::Vim
            && self.state.mode == EditorMode::Visual
            && let KeyCode::Char(c) = key.code
            && (key.modifiers - KeyModifiers::SHIFT).is_empty()
        {
            let (start, end) = session.fields[session.current];
            let from = position_at(&self.state.lines, start);
            let to = position_at(&self.state.lines, end);
            self.state.execute(SwitchMode(EditorMode::Normal));
            self.break_undo_group();
            self.edit(from, to, &c.to_string(), EditKind::Other);
            self.state.execute(SwitchMode(EditorMode::Insert));
            self.sync_vim_shadow();
            self.sync_fields();
            return true;
        }
        false
    }

    /// Moves the field limits after an edit, and ends the fields when the cursor leaves
    /// the selected field.
    pub(super) fn sync_fields(&mut self) {
        let length = char_len(&self.state.lines);
        let cursor = char_offset(&self.state.lines, self.state.cursor);
        let Some(session) = &mut self.fields else {
            return;
        };
        let (start, end) = session.fields[session.current];
        if length != session.length {
            let delta = length as isize - session.length as isize;
            let new_end = end as isize + delta;
            if new_end < start as isize {
                self.fields = None;
                return;
            }
            for field in &mut session.fields {
                if field.0 >= end && *field != (start, end) {
                    field.0 = (field.0 as isize + delta) as usize;
                    field.1 = (field.1 as isize + delta) as usize;
                }
            }
            session.fields[session.current].1 = new_end as usize;
            session.length = length;
        }
        let (start, end) = session.fields[session.current];
        // The Vim visual mode puts the cursor on the last character of the field.
        if cursor < start || cursor > end {
            self.fields = None;
        }
    }

    /// Ends the fields, such as after an undo or a command.
    pub(super) fn end_fields(&mut self) {
        self.fields = None;
    }

    /// Selects the text of the current field, or puts the cursor in an empty field.
    fn select_field(&mut self) {
        let Some(session) = &self.fields else {
            return;
        };
        let (start, end) = session.fields[session.current];
        let from = position_at(&self.state.lines, start);
        let to = position_at(&self.state.lines, end);
        match self.keyboard {
            KeyboardMode::Conventional => {
                self.anchor = (start != end).then_some(from);
                self.state.cursor = to;
                self.sync_selection();
            }
            KeyboardMode::Vim => {
                self.state.execute(SwitchMode(EditorMode::Normal));
                self.state.cursor = from;
                if start == end {
                    self.state.execute(SwitchMode(EditorMode::Insert));
                } else {
                    self.state.execute(SwitchMode(EditorMode::Visual));
                    let last = buffer::previous_position(&self.state.lines, to);
                    if let Some(selection) = &mut self.state.selection {
                        selection.start = from;
                        selection.end = last;
                    }
                    self.state.cursor = last;
                }
            }
        }
    }
}
