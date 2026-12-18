//! Helpers that drive the whole application. The helpers of the lower crates come
//! from `sqln-testkit`.

#![allow(dead_code, unused_imports)]

pub use sqln_testkit::*;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use sqln::app::{App, Options};
use sqln::clipboard::MemoryClipboard;
use sqln::ui::text;
use sqln::ui::theme::Theme;
use sqln::ui::which_key::KeyGroup;

/// Returns true when the palette window of a drawn screen shows a command row.
/// A help page row and a field row are not commands.
pub fn palette_offers_command(screen: &str) -> bool {
    let top = format!("╭ {} ", text::TITLE_PALETTE);
    let help = text::help_command("");
    screen
        .lines()
        .skip_while(|line| !line.contains(&top))
        .skip(1)
        .take_while(|line| !line.contains('╰'))
        .filter_map(|line| line.split('│').nth(1))
        .map(str::trim)
        .any(|row| {
            !row.is_empty()
                && !row.starts_with('>')
                && !row.starts_with(text::NO_COMMANDS)
                && !row.starts_with(&help)
                && !row.starts_with(text::CONNECTION_FIELD_ROW)
                && !row.starts_with(text::SETTING_ROW)
        })
}

/// Lists the rows of a page of the `Ctrl+W` menu, as `key label`.
fn menu_rows(groups: Vec<KeyGroup>) -> Vec<String> {
    let groups = groups.into_iter();
    groups
        .flat_map(|group| group.keys)
        .map(|(key, label)| format!("{key} {label}"))
        .collect()
}

/// Lists the rows of the explorer page of the `Ctrl+W` menu, as `key label`.
pub fn explorer_page(app: &App) -> Vec<String> {
    menu_rows(app.explorer_menu())
}

/// Lists the rows of the first page of the `Ctrl+W` menu, as `key label`.
pub fn prefix_page(app: &App) -> Vec<String> {
    menu_rows(app.prefix_menu())
}

/// Opens a table with the keys of the navigator. `Enter` on its row does it.
/// The call waits for the catalog, and it does not wait for the first page.
pub fn open_table(app: &mut App, connection: usize, name: &str) {
    use sqln::navigator::RowKind;

    select_row(app, connection, &[RowKind::Table, RowKind::View], name);
    app.on_event(Event::Key(key(KeyCode::Enter)));
}

/// Moves the cursor of the navigator to a row, with the keys of the navigator. It opens
/// the rows above the target and waits for the catalog.
pub fn select_row(
    app: &mut App,
    connection: usize,
    kinds: &[sqln::navigator::RowKind],
    name: &str,
) {
    use sqln::navigator::RowKind;

    use sqln::connection::CatalogState;

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    // A catalog in a new read has no new table yet.
    while app.connections()[connection].catalog_state() == CatalogState::Loading {
        app.drain_events();
        assert!(
            std::time::Instant::now() < deadline,
            "the catalog did not arrive"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let press = |app: &mut App, code| app.on_event(Event::Key(key(code)));
    app.on_event(Event::Key(ctrl('w')));
    press(app, KeyCode::Char('h'));
    assert!(app.navigator_focused());
    // The search goes down from the first row.
    for _ in 0..50 {
        press(app, KeyCode::Up);
    }
    for _ in 0..500 {
        let row = app.navigator().current(app.connections()).unwrap();
        let is_target = row.connection == connection
            && kinds.contains(&row.kind)
            && row.name(app.connections()) == name;
        if is_target {
            return;
        }
        let branch = matches!(row.kind, RowKind::Connection | RowKind::Schema);
        let closed = !app.navigator().is_open(&row, app.connections());
        if row.connection == connection && branch && closed {
            press(app, KeyCode::Right);
            // A connection waits for its catalog, and a schema opens at once.
            while row.kind == RowKind::Connection
                && app.connections()[connection].catalog().is_none()
            {
                app.drain_events();
                assert!(
                    std::time::Instant::now() < deadline,
                    "the catalog did not arrive"
                );
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        } else {
            press(app, KeyCode::Down);
        }
    }
    panic!("{name} is not in the navigator");
}

/// Chooses a type in the connection form with the keys of a user. `Right` goes through
/// the types until it reaches `kind`, so a new type does not change the test.
pub fn select_form_kind(app: &mut App, kind: sqln::connector::target::SourceKind) {
    focus_form_field(app, sqln::form::Field::Kind);
    for _ in 0..40 {
        if app.form().expect("the form is open").kind == kind {
            return;
        }
        app.on_event(Event::Key(key(KeyCode::Right)));
    }
    panic!("the form has no type {kind:?}");
}

/// Moves the focus of the connection form to a field with the keys of a user. A field of
/// another section first opens that section from the sidebar.
pub fn focus_form_field(app: &mut App, field: sqln::form::Field) {
    use sqln::form::{Field, FieldStyle};
    let press = |app: &mut App, code| {
        app.on_event(Event::Key(key(code)));
    };
    let form = |app: &App| {
        let form = app.form().expect("the form is open");
        (form.focus, form.shown_section())
    };
    if field.style() != FieldStyle::Button && form(app).1 != field.group() {
        for _ in 0..40 {
            if form(app).0 == Field::Sections {
                break;
            }
            press(app, KeyCode::BackTab);
        }
        for _ in 0..8 {
            if form(app).1 == field.group() {
                break;
            }
            press(app, KeyCode::Down);
        }
    }
    for _ in 0..40 {
        if form(app).0 == field {
            return;
        }
        press(app, KeyCode::Tab);
    }
    panic!("{field:?} is not in the form");
}

/// The size of the screen of most interface tests.
pub const SCREEN_WIDTH: u16 = 100;
pub const SCREEN_HEIGHT: u16 = 30;

/// Draws the application on a test terminal and returns its rows, each without its
/// trailing spaces, one per line.
pub fn screen_at(app: &mut App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| app.draw(frame)).unwrap();
    buffer_text(terminal.backend().buffer())
}

/// Draws the application at the default size of the tests, 100×30.
pub fn screen(app: &mut App) -> String {
    screen_at(app, SCREEN_WIDTH, SCREEN_HEIGHT)
}

/// The key, draw, and wait helpers of an interface test. A harness gives its
/// application, and the other methods come with the trait.
pub trait Drive: Sized {
    fn app_mut(&mut self) -> &mut App;

    fn press(&mut self, event: KeyEvent) {
        self.app_mut().on_event(Event::Key(event));
    }

    fn code(&mut self, code: KeyCode) {
        self.press(key(code));
    }

    /// Presses the window prefix, `Ctrl+W`, then a key.
    fn prefix(&mut self, c: char) {
        self.press(ctrl('w'));
        self.code(KeyCode::Char(c));
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.code(KeyCode::Char(c));
        }
    }

    fn paste(&mut self, text: &str) {
        self.app_mut().on_event(Event::Paste(text.to_owned()));
    }

    /// Sends a mouse event without modifiers at a terminal cell.
    fn mouse(&mut self, kind: crossterm::event::MouseEventKind, column: u16, row: u16) {
        self.app_mut().on_event(mouse(kind, column, row));
    }

    /// Draws the application at the default size of the tests, 100×30.
    fn screen(&mut self) -> String {
        screen(self.app_mut())
    }

    fn screen_at(&mut self, width: u16, height: u16) -> String {
        screen_at(self.app_mut(), width, height)
    }

    /// Presses `Down` until the screen shows the text. The count of the rows between does
    /// not matter. Fails after 100 presses.
    fn down_until_seen(&mut self, text: &str) {
        for _ in 0..100 {
            if self.screen().contains(text) {
                return;
            }
            self.code(KeyCode::Down);
        }
        panic!("{text:?} does not come:\n{}", self.screen());
    }

    /// Presses `Down` until the screen stops changing, and gives each screen to the check.
    fn down_through(&mut self, mut check: impl FnMut(&str)) {
        let mut last = self.screen();
        check(&last);
        for _ in 0..500 {
            self.code(KeyCode::Down);
            let screen = self.screen();
            if screen == last {
                return;
            }
            check(&screen);
            last = screen;
        }
        panic!("the screen does not stop:\n{last}");
    }

    /// Moves the focus of the settings with `Tab` to a field of the open section, or to
    /// a button. The count of the fields between does not matter.
    fn tab_to_setting(&mut self, field: sqln::settings::Field) {
        self.move_to_setting(KeyCode::Tab, field);
    }

    /// Moves the focus of the settings back with `Shift+Tab` to a field or a button.
    fn back_tab_to_setting(&mut self, field: sqln::settings::Field) {
        self.move_to_setting(KeyCode::BackTab, field);
    }

    fn move_to_setting(&mut self, key: KeyCode, field: sqln::settings::Field) {
        for _ in 0..40 {
            let form = self
                .app_mut()
                .settings_form()
                .expect("the settings are open");
            if form.focus == field {
                return;
            }
            self.code(key);
        }
        panic!("{field:?} takes no focus:\n{}", self.screen());
    }

    /// Moves the focus of the settings to Save, and presses `Enter`.
    fn save_settings(&mut self) {
        self.tab_to_setting(sqln::settings::Field::Save);
        self.code(KeyCode::Enter);
    }

    /// Reads the events of the application until the condition holds. Fails after 20
    /// seconds.
    fn pump_until(&mut self, condition: impl Fn(&mut Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            self.app_mut().drain_events();
            if condition(self) {
                return;
            }
            assert!(Instant::now() < deadline, "the condition did not happen");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// The application of an interface test with a memory clipboard and the plain theme.
pub struct TestApp {
    pub app: App,
    pub clipboard: Rc<RefCell<MemoryClipboard>>,
}

impl TestApp {
    pub fn new(options: Options) -> Self {
        let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
        let app = App::new(options, clipboard.clone(), Theme::plain());
        Self { app, clipboard }
    }
}

impl Drive for TestApp {
    fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }
}
