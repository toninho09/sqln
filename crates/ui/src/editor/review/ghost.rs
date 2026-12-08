//! Ghost text of the AI completion: its rows, its anchor, its view, and its decisions.

use super::*;

/// A pending AI insertion: ghost text at its anchor. The editor stays editable, and
/// each answer waits for the decision of the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ghost {
    /// The anchor of the insertion in the current text.
    pub at: Index2,
    /// The lines of the answer. The first line completes the anchor line.
    pub lines: Vec<String>,
    /// The text of the anchor line at the last sync.
    pub anchor: String,
    /// The count of editor lines at the last sync.
    pub line_count: usize,
    /// The revision of the editor at the last sync.
    pub revision: u64,
}

/// The view of the editor while ghost text shows: the scroll and the last cursor
/// position that moved it.
pub struct GhostView {
    pub top: usize,
    pub left: usize,
    pub seen: Index2,
}

impl SqlEditor {
    /// Sets the keys that the buttons of the ghosts show.
    pub fn set_ghost_keys(&mut self, keys: Keys) {
        self.ghost_keys = keys;
    }

    /// Returns the keys that the buttons of the ghosts show.
    pub fn ghost_keys(&self) -> &Keys {
        &self.ghost_keys
    }

    /// Returns the ghosts that wait for a decision.
    pub fn ghosts(&self) -> &[Ghost] {
        &self.ghosts
    }

    /// Returns true when a ghost answer waits in the editor.
    pub fn has_ghosts(&self) -> bool {
        !self.ghosts.is_empty()
    }

    /// Returns the view of the editor while ghost text shows.
    pub fn ghost_view(&self) -> Option<&GhostView> {
        self.ghost_view.as_ref()
    }

    /// Sets the scroll of the ghost view after a draw.
    pub fn set_ghost_view(&mut self, top: usize, left: usize) {
        if let Some(view) = &mut self.ghost_view {
            view.top = top;
            view.left = left;
        }
    }

    /// Sets the places of the buttons of the ghosts.
    pub fn set_ghost_targets(&mut self, targets: Vec<(Control, Rect)>) {
        self.ghost_targets = targets;
    }

    /// Returns the places of the buttons of the ghosts.
    pub fn ghost_targets(&self) -> &[(Control, Rect)] {
        &self.ghost_targets
    }

    /// Returns the place of the ghost `index` in shown rows: the blocks of the ghosts
    /// above add their rows.
    fn shown_row_of(&self, line: usize) -> usize {
        line + self
            .ghosts
            .iter()
            .filter(|ghost| ghost.at.row < line)
            .map(|ghost| ghost.lines.len())
            .sum::<usize>()
    }

    /// Opens a ghost answer at `at`. A ghost on the same line leaves first: the new
    /// answer replaces it.
    pub fn start_ghost(&mut self, at: Index2, text: &str) {
        self.ghosts.retain(|ghost| ghost.at.row != at.row);
        let anchor: String = buffer::row(&self.state.lines, at.row).iter().collect();
        if self.ghost_view.is_none() {
            let (left, top) = self.scroll();
            self.ghost_view = Some(GhostView {
                top,
                left,
                seen: self.state.cursor,
            });
        }
        self.ghosts.push(Ghost {
            at,
            lines: text.split('\n').map(str::to_owned).collect(),
            anchor,
            line_count: self.state.lines.len(),
            revision: self.revision,
        });
        let height = self.page_height;
        self.show_ghost(self.ghosts.len() - 1, height);
    }

    /// Scrolls the ghost view so the ghost `index` shows with its buttons.
    fn show_ghost(&mut self, index: usize, height: usize) {
        let Some(ghost) = self.ghosts.get(index) else {
            return;
        };
        let first = self.shown_row_of(ghost.at.row);
        let size = ghost.lines.len() + 1;
        let height = height.max(1);
        if let Some(view) = &mut self.ghost_view
            && (first < view.top || first + size.min(height) > view.top + height)
        {
            view.top = first.saturating_sub(CONTEXT_ROWS.min(height.saturating_sub(size)));
        }
    }

    /// Returns the count of shown rows of the editor with its ghosts.
    pub fn ghost_total_rows(&self) -> usize {
        self.state.lines.len()
            + self
                .ghosts
                .iter()
                .map(|ghost| ghost.lines.len())
                .sum::<usize>()
    }

    /// Returns `count` rows of the ghost view from row `top`. Each ghost replaces its
    /// anchor line with its answer and one row of buttons.
    pub fn ghost_rows(&self, top: usize, count: usize) -> Vec<Row> {
        let mut order: Vec<usize> = (0..self.ghosts.len()).collect();
        order.sort_by_key(|index| self.ghosts[*index].at.row);
        let total = self.state.lines.len();
        let mut rows = Vec::with_capacity(count.min(total + self.ghosts.len()));
        let (mut line, mut shown, mut next) = (0usize, 0usize, 0usize);
        while rows.len() < count {
            if let Some(&index) = order.get(next)
                && self.ghosts[index].at.row <= line
            {
                next += 1;
                let size = self.ghosts[index].lines.len() + 1;
                for offset in 0..size {
                    if shown >= top && rows.len() < count {
                        rows.push(if offset + 1 < size {
                            Row::Ghost {
                                ghost: index,
                                line: offset,
                            }
                        } else {
                            Row::GhostControls(index)
                        });
                    }
                    shown += 1;
                }
                line += 1;
                continue;
            }
            if line >= total {
                break;
            }
            if shown >= top {
                rows.push(Row::Text(line));
            }
            shown += 1;
            line += 1;
        }
        rows
    }

    /// Keeps the ghosts with the text after an edit. An edit of another line moves the
    /// anchors, and an edit of an anchor line closes only its ghost.
    pub fn sync_ghosts(&mut self) {
        let revision = self.revision;
        let total = self.state.lines.len();
        self.ghosts.retain_mut(|ghost| {
            let place = anchored_row(
                &self.state.lines,
                ghost.at.row,
                &ghost.anchor,
                ghost.line_count,
            );
            match place {
                Some(place) => {
                    ghost.at.row = place;
                    ghost.line_count = total;
                    ghost.revision = revision;
                    true
                }
                None => false,
            }
        });
        if self.ghosts.is_empty() {
            self.close_ghost_view();
        }
    }

    /// Removes all ghosts. Any undo takes them, as the user decided.
    pub fn take_ghosts(&mut self) {
        self.ghosts.clear();
        self.close_ghost_view();
    }

    /// Removes the ghosts anchored at `row`: a new answer on that line replaces them.
    pub fn close_ghosts_at_row(&mut self, row: usize) {
        self.ghosts.retain(|ghost| ghost.at.row != row);
        if self.ghosts.is_empty() {
            self.close_ghost_view();
        }
    }

    /// Ends the ghost view and gives the editor its scroll.
    fn close_ghost_view(&mut self) {
        if let Some(view) = self.ghost_view.take() {
            let total = self.state.lines.len();
            let top = view.top.min(total.saturating_sub(1));
            let line = match self.ghost_rows(top, 1).first() {
                Some(Row::Text(line)) => *line,
                _ => top,
            };
            self.set_scroll(view.left, line);
        }
    }

    /// Returns the ghost anchored at `row`, when one waits there.
    pub fn ghost_at(&self, row: usize) -> Option<usize> {
        self.ghosts.iter().position(|ghost| ghost.at.row == row)
    }

    /// Decides the ghost `index`: an acceptance inserts the answer at its anchor as
    /// one undo step. The cursor and the selection of the user stay in place.
    pub fn ghost_decide(&mut self, index: usize, accept: bool) -> Result<(), String> {
        let Some(ghost) = self.ghosts.get(index) else {
            return Ok(());
        };
        let (at, revision) = (ghost.at, ghost.revision);
        let text = ghost.lines.join("\n");
        if !accept {
            self.remove_ghost(index);
            return Ok(());
        }
        if revision != self.revision {
            return Err("The console changed. Request another completion.".into());
        }
        self.remove_ghost(index);
        self.apply_ghost(at, &text)
    }

    fn remove_ghost(&mut self, index: usize) {
        if self.ghosts.len() == 1 {
            self.take_ghosts();
        } else {
            self.ghosts.remove(index);
        }
    }

    /// Converts a screen cell to a text position while ghost text shows. The ghost
    /// rows and their button rows have no position.
    pub fn ghost_point(&self, column: u16, row: u16) -> Option<Index2> {
        let view = self.ghost_view.as_ref()?;
        let area = self.text_area?;
        if row < area.y || row >= area.bottom() || column >= area.right() {
            return None;
        }
        let shown = usize::from(row - area.y) + view.top;
        let line = match self.ghost_rows(shown, 1).first() {
            Some(Row::Text(line)) => *line,
            _ => return None,
        };
        let left = view.left;
        let chars = buffer::row(&self.state.lines, line);
        let wanted = usize::from(column.saturating_sub(area.x));
        let mut width = 0;
        for (col, c) in chars.iter().enumerate().skip(left) {
            width += if *c == '\t' {
                super::super::TAB_WIDTH
            } else {
                c.width().unwrap_or(0)
            };
            if width > wanted {
                return Some(Index2::new(line, col));
            }
        }
        Some(Index2::new(line, chars.len()))
    }

    /// Points the cursor at a screen cell of the ghost view, as a click or a drag.
    pub fn point_ghost(&mut self, mouse: MouseEvent) {
        let Some(position) = self.ghost_point(mouse.column, mouse.row) else {
            return;
        };
        if matches!(mouse.kind, MouseEventKind::Down(_)) {
            self.anchor = None;
        } else if self.anchor.is_none() {
            self.anchor = Some(self.state.cursor);
        }
        self.state.cursor = position;
        self.preferred_col = None;
        self.break_undo_group();
        self.sync_selection();
    }

    /// Scrolls the ghost view so the cursor stays visible when it moves. The wheel
    /// scrolls the view without moving the cursor, so it keeps its place.
    pub fn ghost_follow(&mut self, width: usize) {
        let Some(view) = &mut self.ghost_view else {
            return;
        };
        let cursor = self.state.cursor;
        if cursor == view.seen {
            return;
        }
        view.seen = cursor;
        let height = self.page_height.max(1);
        let row = cursor.row
            + self
                .ghosts
                .iter()
                .filter(|ghost| ghost.at.row < cursor.row)
                .map(|ghost| ghost.lines.len())
                .sum::<usize>();
        if row < view.top {
            view.top = row;
        } else if row >= view.top + height {
            view.top = row + 1 - height;
        }
        let left = view.left;
        let followed = self.follow_left(cursor, left, width);
        if let Some(view) = self.ghost_view.as_mut() {
            view.left = followed;
        }
    }

    /// Returns the first visible column that keeps the cursor inside `width` cells.
    fn follow_left(&self, cursor: Index2, left: usize, width: usize) -> usize {
        let line = buffer::row(&self.state.lines, cursor.row);
        let last = match self.state.mode {
            EditorMode::Normal => line.len().saturating_sub(1),
            _ => line.len(),
        };
        let cursor = cursor.col.min(last);
        if cursor < left {
            return cursor;
        }
        if cursor <= super::super::last_column(line, left, width) {
            return left;
        }
        let mut used = 0;
        let fitting = (0..=cursor).rev().take_while(|col| {
            used += line.get(*col).map_or(1, |c| super::super::cells(*c));
            used < width
        });
        cursor.saturating_sub(fitting.count())
    }
}

/// Returns the current row of an anchored line: the row that follows a change of
/// the line count, then the recorded row. None when the line no longer has its text.
pub fn anchored_row(lines: &Lines, row: usize, text: &str, old_total: usize) -> Option<usize> {
    let total = lines.len();
    let line = |index: usize| buffer::row(lines, index).iter().collect::<String>();
    let moved = row.saturating_add_signed(total as isize - old_total as isize);
    if moved < total && line(moved) == text {
        Some(moved)
    } else if row < total && line(row) == text {
        Some(row)
    } else {
        None
    }
}
