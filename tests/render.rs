mod frame;
mod highlight;
mod keys;
mod list;
mod scroll;

use std::cell::RefCell;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::rc::Rc;

use crate::common::sample_catalog;
use crate::common::{Fixture, ctrl, key, shift};
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use edtui::Index2;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier};
use sqln::app::{App, Options};
use sqln::catalog::{Catalog, Columns, Relation, RelationKind, Schema};
use sqln::clipboard::MemoryClipboard;
use sqln::editor::{KeyboardMode, SqlEditor};
use sqln::input::Keymap;
use sqln::ui::theme::Theme;
use sqln::ui::{draw_editor, list_area};

fn draw(editor: &mut SqlEditor, theme: &Theme, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| draw_editor(frame, frame.area(), editor, true, theme))
        .unwrap();
    terminal.backend().buffer().clone()
}

fn line(buffer: &Buffer, y: u16) -> String {
    (0..buffer.area.width)
        .map(|x| buffer[(x, y)].symbol())
        .collect()
}

fn screen(buffer: &Buffer) -> String {
    (0..buffer.area.height)
        .map(|y| line(buffer, y) + "\n")
        .collect()
}

fn find(buffer: &Buffer, text: &str) -> (u16, u16) {
    for y in 0..buffer.area.height {
        let row = line(buffer, y);
        if let Some(byte) = row.find(text) {
            return (row[..byte].chars().count() as u16, y);
        }
    }
    panic!("{text:?} is not on the screen:\n{}", screen(buffer));
}

/// The first text column of the application screen, with one digit in the line numbers.
const LEFT: u16 = 5;

/// The first editor row of the application screen.
const TOP: u16 = 3;

fn app(keyboard: KeyboardMode) -> App {
    let options = Options {
        keyboard,
        catalog: Some(sample_catalog()),
        ..Options::default()
    };
    let mut app = App::new(
        options,
        Rc::new(RefCell::new(MemoryClipboard::default())),
        Theme::ansi(),
    );
    // These tests count screen columns from the first column of the editor.
    send(&mut app, ctrl('w'));
    send(&mut app, key(KeyCode::Char('b')));
    app
}

fn draw_app(app: &mut App, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| app.draw(frame)).unwrap();
    terminal.backend().buffer().clone()
}

fn mouse(kind: MouseEventKind, column: u16, row: u16) -> Event {
    Event::Mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

fn send(app: &mut App, event: KeyEvent) {
    app.on_event(Event::Key(event));
}

fn is_ansi(color: Color) -> bool {
    !matches!(color, Color::Rgb(..) | Color::Indexed(..))
}
