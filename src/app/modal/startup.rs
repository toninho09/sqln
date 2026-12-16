//! The window that edits the startup SQL of the connection form on several lines.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent};
use ratatui::Frame;
use ratatui::layout::Position;

use super::ModalView;
use crate::app::App;
use crate::form::Field;

pub(super) const VIEW: ModalView = ModalView {
    name: "startup",
    is_open: |app| app.modals.startup.is_some(),
    key: on_key,
    mouse: on_mouse,
    paste: |app, text| {
        if let Some(editor) = &mut app.modals.startup {
            editor.on_paste(text);
        }
    },
    draw,
    hint: |_| None,
    ..ModalView::BASE
};

impl App {
    /// Opens the window of the startup SQL with the text of the field.
    pub(in crate::app) fn open_startup_window(&mut self) {
        let Some(form) = &self.modals.form else {
            return;
        };
        let text = form.text(Field::StartupSql).to_owned();
        let dialect = form.kind.startup_dialect();
        self.modals.startup = Some(Box::new(self.new_editor(&text, dialect)));
    }
}

fn on_key(app: &mut App, key: KeyEvent) {
    let Some(editor) = &mut app.modals.startup else {
        return;
    };
    let keep = key.modifiers == KeyModifiers::CONTROL && key.code == KeyCode::Char('s');
    if keep {
        let text = editor.text().trim().to_owned();
        app.modals.startup = None;
        if let Some(form) = &mut app.modals.form {
            form.set(Field::StartupSql, text);
            form.cursor = form.text(Field::StartupSql).chars().count();
        }
        return;
    }
    // Esc ends an insert of Vim mode or a search first.
    if key.code == KeyCode::Esc && !editor.is_inserting() && editor.search().is_none() {
        app.modals.startup = None;
        return;
    }
    editor.on_key(key, None);
}

fn on_mouse(app: &mut App, mouse: MouseEvent) {
    let area = app.view.layout.startup;
    if let Some(editor) = &mut app.modals.startup
        && (editor.dragging_scrollbar() || area.contains(Position::new(mouse.column, mouse.row)))
    {
        editor.on_mouse(mouse);
    }
}

fn draw(app: &mut App, frame: &mut Frame) {
    if let Some(editor) = &mut app.modals.startup {
        app.view.layout.startup = crate::ui::startup::draw_startup(frame, editor, &app.view.theme);
    }
}
