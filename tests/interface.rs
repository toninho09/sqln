// The look of the application: themes, symbols, the status line, the menu of `Ctrl+W`,
// the command palette, and the first screen.

mod config;
mod file_browser;
mod first_screen;
mod form;
mod form_notes;
mod menu;
mod palette;
mod result_tabs;
mod status;
mod symbols;
mod tabs;
mod themes;

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::common::{ctrl, key, palette_offers_command, shift, temp_db, temp_dir};
use crossterm::event::{Event, KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier, Style};
use sqln::app::{App, Options};
use sqln::clipboard::MemoryClipboard;
use sqln::console::Focus;
use sqln::editor::KeyboardMode;
use sqln::form::{ConnectionForm, Field, FormNote, Group};
use sqln::input::Keymap;
use sqln::store::config::{ConnectionIcon, IconName, ThemeName};
use sqln::store::{Root, Store};
use sqln::ui::icons::{Icons, connection_symbol};
use sqln::ui::schemes;
use sqln::ui::theme::{ColorEnv, Theme};
use sqln::ui::which_key::{KeyGroup, draw_which_key, widest_row};
use sqln::ui::{MainTab, TabView, draw_main_tabs, text};
use unicode_width::UnicodeWidthStr;

const SETUP: &str =
    "CREATE TABLE users(id INTEGER, name TEXT); INSERT INTO users VALUES (1, 'Ana');";

struct Screen {
    app: App,
}

impl Screen {
    fn new(name: &str, theme: Theme, keyboard: KeyboardMode) -> Self {
        let path = temp_db!(&format!("interface-{name}"));
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch(SETUP)
            .unwrap();
        let options = Options {
            database: Some(path),
            keyboard,
            ..Options::default()
        };
        Self {
            app: App::new(
                options,
                Rc::new(RefCell::new(MemoryClipboard::default())),
                theme,
            ),
        }
    }

    fn empty(theme: Theme) -> Self {
        Self {
            app: App::new(
                Options::default(),
                Rc::new(RefCell::new(MemoryClipboard::default())),
                theme,
            ),
        }
    }

    fn buffer(&mut self, width: u16, height: u16) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| self.app.draw(frame)).unwrap();
        terminal.backend().buffer().clone()
    }

    fn screen(&mut self, width: u16, height: u16) -> String {
        let buffer = self.buffer(width, height);
        rows(&buffer).join("\n")
    }

    fn code(&mut self, code: KeyCode) {
        self.app.on_event(Event::Key(key(code)));
    }

    fn write(&mut self, text: &str) {
        self.app.on_event(Event::Paste(text.to_owned()));
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.code(KeyCode::Char(c));
        }
    }

    /// Opens the `Ctrl+W` menu and leaves it open.
    fn code_ctrl_w(&mut self) {
        self.app.on_event(Event::Key(ctrl('w')));
    }

    fn prefix(&mut self, letter: char) {
        self.app.on_event(Event::Key(ctrl('w')));
        self.code(KeyCode::Char(letter));
    }

    fn palette(&mut self) {
        self.app.on_event(Event::Key(ctrl('p')));
    }

    fn click(&mut self, column: u16, row: u16) {
        let kind = MouseEventKind::Down(MouseButton::Left);
        self.app.on_event(Event::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }));
    }

    fn locate(&mut self, text: &str) -> (u16, u16) {
        let buffer = self.buffer(100, 30);
        for (y, row) in rows(&buffer).iter().enumerate() {
            if let Some(byte) = row.find(text) {
                return (row[..byte].chars().count() as u16, y as u16);
            }
        }
        panic!("{text:?} is not on the screen:\n{}", self.screen(100, 30));
    }

    fn pump_until(&mut self, text: &str) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !self.screen(100, 30).contains(text) {
            self.app.drain_events();
            assert!(
                Instant::now() < deadline,
                "{text:?} did not appear:\n{}",
                self.screen(100, 30)
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn run(&mut self, sql: &str) {
        self.write(sql);
        self.code(KeyCode::F(5));
        self.pump_until(" row");
    }

    /// Opens each kind of screen, and calls `check` with each one.
    fn visit_all(&mut self, mut check: impl FnMut(&Buffer)) {
        let (width, height) = (100, 30);
        check(&self.buffer(width, height));
        self.run("SELECT id, name FROM users;");
        check(&self.buffer(width, height));
        self.prefix('j');
        check(&self.buffer(width, height));
        self.app.on_event(Event::Key(ctrl('w')));
        check(&self.buffer(width, height));
        self.code(KeyCode::Esc);
        self.palette();
        check(&self.buffer(width, height));
        self.code(KeyCode::Esc);
        self.code(KeyCode::F(1));
        check(&self.buffer(width, height));
        self.code(KeyCode::Esc);
        self.prefix(',');
        check(&self.buffer(width, height));
        self.code(KeyCode::Esc);
        self.prefix('h');
        self.code(KeyCode::Char('a'));
        check(&self.buffer(width, height));
        self.code(KeyCode::Esc);
        check(&self.buffer(80, 24));
    }
}

fn rows(buffer: &Buffer) -> Vec<String> {
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect()
        })
        .collect()
}

fn is_rgb(color: Color) -> bool {
    matches!(color, Color::Rgb(..))
}

/// Returns the contrast of two RGB colors, with the formula of WCAG.
fn contrast(first: Color, second: Color) -> f64 {
    let luminance = |color: Color| {
        let Color::Rgb(red, green, blue) = color else {
            panic!("{color:?}");
        };
        let channel = |value: u8| {
            let value = f64::from(value) / 255.0;
            if value <= 0.03928 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(red) + 0.7152 * channel(green) + 0.0722 * channel(blue)
    };
    let (first, second) = (luminance(first), luminance(second));
    (first.max(second) + 0.05) / (first.min(second) + 0.05)
}

/// Draws one SQLite connection with a short name, and returns the screen.
fn screen_with_connection(name: &str, theme: Theme) -> String {
    let path = temp_db!(&format!("interface-{name}"));
    let connector = Arc::new(sqln::connector::sqlite::SqliteConnector::new(
        sqln::connector::sqlite::SqliteTarget::new(path),
    ));
    let options = Options {
        connector: Some(connector),
        label: Some("orders".to_owned()),
        ..Options::default()
    };
    let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
    let mut screen = Screen {
        app: App::new(options, clipboard, theme),
    };
    screen.screen(100, 30)
}

/// The columns of the **Quit** button at the right end of the row: one column before it,
/// the label, and one column after it.
const QUIT: u16 = 8;

/// Draws the main tabs on one row, and returns the part of the row with the tabs and the
/// places of the tabs. `width` is the part of the tabs, without the button.
fn main_tabs(width: u16, labels: &[&str], active: usize, theme: &Theme) -> (String, Vec<MainTab>) {
    let views = labels
        .iter()
        .map(|label| TabView {
            label: (*label).to_owned(),
            badge: None,
            right: false,
        })
        .collect();
    draw_views(width, views, active, theme)
}

fn draw_views(
    width: u16,
    views: Vec<TabView>,
    active: usize,
    theme: &Theme,
) -> (String, Vec<MainTab>) {
    let mut terminal = Terminal::new(TestBackend::new(width + QUIT, 1)).unwrap();
    let mut tabs = Vec::new();
    terminal
        .draw(|frame| (tabs, _) = draw_main_tabs(frame, frame.area(), views, active, theme))
        .unwrap();
    let buffer = terminal.backend().buffer();
    let row: String = rows(buffer)
        .remove(0)
        .chars()
        .take(usize::from(width))
        .collect();
    (row, tabs)
}

/// Returns the cell at the start of a text in the last row.
fn hint_cell(buffer: &Buffer, text: &str) -> ratatui::buffer::Cell {
    let last = buffer.area.height - 1;
    let row = rows(buffer).pop().unwrap();
    let byte = row
        .find(text)
        .unwrap_or_else(|| panic!("{text:?} is not in {row:?}"));
    buffer[(row[..byte].chars().count() as u16, last)].clone()
}

fn result_tab_screen(keyboard: KeyboardMode, custom: bool) -> Screen {
    let overrides = if custom {
        HashMap::from([
            ("gridPreviousResult".to_owned(), vec!["f6".to_owned()]),
            ("gridNextResult".to_owned(), vec!["f7".to_owned()]),
        ])
    } else {
        HashMap::new()
    };
    let keymap = Keymap::with_overrides(keyboard, &overrides).unwrap();
    let mut screen = Screen {
        app: App::new(
            Options {
                keyboard,
                keymap: Some(keymap),
                ..Options::default()
            },
            Rc::new(RefCell::new(MemoryClipboard::default())),
            Theme::plain(),
        ),
    };
    screen.write("SELECT 1;");
    let console = screen.app.console_mut();
    console.results = (1..=400)
        .map(|number| sqln::console::ResultTab::new(number, Vec::new()))
        .collect();
    console.results[199].plan = true;
    console.active = 399;
    screen.prefix('j');
    screen
}

/// Opens the connection form. The focus starts on the first field.
fn form_screen(name: &str, theme: Theme) -> Screen {
    let mut screen = Screen::new(name, theme, KeyboardMode::Conventional);
    screen.prefix('h');
    screen.code(KeyCode::Char('a'));
    screen
}

const FORM_LABELS: [&str; 20] = [
    "Type",
    "Name",
    "Theme",
    "Icon",
    "Entry",
    "Host or socket",
    "Port",
    "Database",
    "User",
    "Password",
    "Credential",
    "TLS",
    "CA file",
    "Client certificate",
    "Client key",
    "Pool limit",
    "Read only",
    "Production",
    "Connect limit",
    "Statement (s, 0 = none)",
];

/// Opens the form of a new SQLite connection, with the focus on its file.
fn sqlite_form_screen(name: &str) -> Screen {
    let mut screen = form_screen(name, Theme::plain());
    crate::common::select_form_kind(&mut screen.app, sqln::form::Kind::Sqlite);
    focus_field(&mut screen, Field::File);
    screen
}

fn focus_field(screen: &mut Screen, field: Field) {
    crate::common::focus_form_field(&mut screen.app, field);
}

/// Clicks a section of the sidebar of the form.
fn open_section(screen: &mut Screen, (width, height): (u16, u16), title: &str) {
    let lines = rows(&screen.buffer(width, height));
    let row = lines.iter().position(|line| line.contains(title)).unwrap();
    let byte = lines[row].find(title).unwrap();
    screen.click(lines[row][..byte].chars().count() as u16, row as u16);
}

/// Returns the columns of the top border of a window.
fn window_width(screen: &str, title: &str) -> usize {
    let row = screen.lines().find(|row| row.contains(title)).unwrap();
    let first = row.chars().position(|c| c == '╭').unwrap();
    let last = row.chars().position(|c| c == '╮').unwrap();
    last - first + 1
}

/// Draws the form with a note. It returns the screen and the rows of the note and the buttons.
fn form_with_note(note: FormNote, theme: &Theme) -> (Buffer, Vec<String>, usize) {
    form_with_note_at(note, theme, 100, 40)
}

fn form_with_note_at(
    note: FormNote,
    theme: &Theme,
    width: u16,
    height: u16,
) -> (Buffer, Vec<String>, usize) {
    let mut form = ConnectionForm::new_in(false);
    form.note = Some(note);
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| {
            sqln::ui::form::draw_form(frame, &form, theme);
        })
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    let lines = rows(&buffer);
    let buttons = lines
        .iter()
        .position(|line| line.contains("Test connection"))
        .unwrap();
    (buffer, lines, buttons)
}

fn themed_store(name: &str, preferences: &str) -> (Store, Root) {
    let base = temp_dir!(name);
    let global = Root::global(base.join("global"));
    fs::create_dir_all(&global.dir).unwrap();
    let text = format!(r#"{{"version":1,"preferences":{preferences},"connections":[]}}"#);
    fs::write(global.config_file(), text).unwrap();
    (
        Store {
            global: global.clone(),
            project: None,
        },
        global,
    )
}
