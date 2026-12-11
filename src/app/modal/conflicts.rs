//! The window of the files that changed on the disk.

use ratatui::Frame;

use super::ModalView;
use crate::app::App;
use crate::ui::{ConflictRowView, draw_conflicts, text};

pub(super) const VIEW: ModalView = ModalView {
    name: "conflicts",
    is_open: |app| app.modals.conflicts.is_some(),
    key: App::on_conflicts_key,
    mouse: App::on_conflicts_mouse,
    draw,
    hint: |_| Some(text::HINT_CONFLICTS),
    ..ModalView::BASE
};

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(conflicts) = &app.modals.conflicts {
        let rows: Vec<ConflictRowView> = conflicts
            .rows
            .iter()
            .map(|row| ConflictRowView {
                name: &row.name,
                removed: row.removed,
                choice: row.choice.map(|choice| row.options()[choice]),
            })
            .collect();
        app.view.layout.conflicts = draw_conflicts(
            frame,
            &rows,
            conflicts.cursor,
            conflicts.note,
            &app.view.theme,
        );
    }
}
