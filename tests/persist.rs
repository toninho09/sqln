// The application with files: configuration, project, autosave, reopen, conflicts,
// and scripts without a connection.

mod autosave;
mod conflicts;
mod connections;
mod import_export;
mod keys;
mod layout;
mod orphans;
mod palette;
mod paths;
mod reopen;
mod settings;
mod shortcuts;
mod startup;
mod tabs;
mod themes;
mod tree;

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::common::{ctrl, key, shift, temp_dir};
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use edtui::Index2;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::style::Color;
use sqln::app::{App, Options};
use sqln::clipboard::MemoryClipboard;
use sqln::connection::{ConnectionKey, Source};
use sqln::editor::DEFAULT_UNDO_LIMIT;
use sqln::export::{Delimiter, ExportChoices, ExportFormat};
use sqln::form::{Field, FormNote};
use sqln::import::{Encoding, ImportChoices};
use sqln::input::SuggestionKeys;
use sqln::navigator::RowKind;
use sqln::script_file::Trouble;
use sqln::settings::shortcuts::Shortcuts;
use sqln::settings::{Field as SettingsField, SECTIONS, SettingsForm};
use sqln::store::config::{self, ConnectionIcon, Preferences, ThemeName};
use sqln::store::scripts::{self, ScriptMeta};
use sqln::store::{Root, Scope, Store, file};
use sqln::ui::icons::Icons;
use sqln::ui::theme::{ColorEnv, Theme};

struct Session {
    app: App,
    /// The simulated clock of the autosave.
    now: Instant,
}

fn sqlite_entry(id: &str, name: &str, file: &str) -> String {
    format!(r#"{{"id":"{id}","name":"{name}","kind":"sqlite","file":"{file}"}}"#)
}

fn write_config(root: &Root, preferences: &str, connections: &[String]) {
    fs::create_dir_all(&root.dir).unwrap();
    let text = format!(
        r#"{{"version":1,"preferences":{preferences},"connections":[{}]}}"#,
        connections.join(",")
    );
    fs::write(root.config_file(), text).unwrap();
}

/// A store with a global folder and a project folder.
fn store(name: &str) -> (Store, PathBuf) {
    let base = temp_dir!(name);
    let project = Root::project(&base.join("project"));
    fs::create_dir_all(&project.dir).unwrap();
    (
        Store {
            global: Root::global(base.join("global")),
            project: Some(project),
        },
        base,
    )
}

/// Writes a database below the current folder of the process. It returns the full path
/// and the path from the current folder.
fn local_database(name: &str, setup: &str) -> (PathBuf, String) {
    let relative = format!("target/tmp/{name}.db");
    let full = std::env::current_dir().unwrap().join(&relative);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    let _ = fs::remove_file(&full);
    rusqlite::Connection::open(&full)
        .unwrap()
        .execute_batch(setup)
        .unwrap();
    (full, relative)
}

/// Returns the file of the first SQLite connection of the saved configuration.
fn saved_file(store: &Store) -> PathBuf {
    let config = sqln::store::config::load(store).config.unwrap();
    match &config.connections[0].definition.source {
        Source::Sqlite(target) => target.path().to_path_buf(),
        Source::Duckdb(_) => panic!("this connection is not SQLite"),
        Source::Network(_) => panic!("this connection is not SQLite"),
    }
}

/// A store without a project.
fn global_only(name: &str) -> (Store, PathBuf) {
    let base = temp_dir!(name);
    (
        Store {
            global: Root::global(base.join("global")),
            project: None,
        },
        base,
    )
}

fn database(base: &Path, name: &str, setup: &str) -> PathBuf {
    let path = base.join(format!("{name}.db"));
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch(setup)
        .unwrap();
    path
}

impl Session {
    fn start(store: &Store) -> Self {
        Self::with(Options {
            store: Some(store.clone()),
            ..Options::default()
        })
    }

    fn with(options: Options) -> Self {
        let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
        let app = App::new(options, clipboard, Theme::plain());
        Self {
            app,
            now: Instant::now(),
        }
    }

    fn press(&mut self, event: crossterm::event::KeyEvent) {
        self.app.on_event(Event::Key(event));
        self.finish_saves();
    }

    fn code(&mut self, code: KeyCode) {
        self.press(key(code));
    }

    fn prefix(&mut self, c: char) {
        self.press(ctrl('w'));
        self.code(KeyCode::Char(c));
    }

    fn write(&mut self, text: &str) {
        self.app.on_event(Event::Paste(text.to_owned()));
    }

    /// Moves the autosave clock and runs one step of the main loop.
    fn wait(&mut self, millis: u64) {
        self.now += Duration::from_millis(millis);
        self.app.tick_at(self.now);
        self.finish_saves();
    }

    fn finish_saves(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.app.has_pending_saves() {
            assert!(Instant::now() < deadline, "script writes do not finish");
            self.app.tick_at(self.now);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Writes text and lets the autosave save it.
    fn type_and_save(&mut self, text: &str) {
        self.write(text);
        self.wait(0);
        self.wait(500);
    }

    fn screen(&mut self) -> String {
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        terminal.draw(|frame| self.app.draw(frame)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        (0..buffer.area.height)
            .map(|y| {
                let row: String = (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect();
                row.trim_end().to_owned() + "\n"
            })
            .collect()
    }

    fn assert_sees(&mut self, text: &str) {
        let screen = self.screen();
        assert!(
            screen.contains(text),
            "{text:?} is not on the screen:\n{screen}"
        );
    }

    fn assert_not_sees(&mut self, text: &str) {
        let screen = self.screen();
        assert!(
            !screen.contains(text),
            "{text:?} is on the screen:\n{screen}"
        );
    }

    /// Looks for a text of a modal. The line breaks depend on the length of a path, so
    /// the comparison ignores the spaces and the border.
    fn assert_sees_wrapped(&mut self, text: &str) {
        let flat = |text: &str| -> String {
            text.chars()
                .filter(|c| !c.is_whitespace() && *c != '│')
                .collect()
        };
        let screen = self.screen();
        assert!(
            flat(&screen).contains(&flat(text)),
            "{text:?} is not on the screen:\n{screen}"
        );
    }

    fn mouse(&mut self, kind: MouseEventKind, column: u16, row: u16) {
        self.app.on_event(Event::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }));
    }

    fn click(&mut self, column: u16, row: u16) {
        self.mouse(MouseEventKind::Down(MouseButton::Left), column, row);
    }

    /// Returns the column and the row of a text on the screen.
    fn locate(&mut self, text: &str) -> (u16, u16) {
        let screen = self.screen();
        for (y, row) in screen.lines().enumerate() {
            if let Some(byte) = row.find(text) {
                return (row[..byte].chars().count() as u16, y as u16);
            }
        }
        panic!("{text:?} is not on the screen:\n{screen}");
    }

    fn click_text(&mut self, text: &str) {
        let (column, row) = self.locate(text);
        self.click(column, row);
    }

    /// Opens the settings on the section of the results, with the focus on Page size.
    /// The store needs a project, because the focus goes past the scope.
    fn open_results_settings(&mut self) {
        self.prefix(',');
        self.code(KeyCode::Down);
        self.code(KeyCode::Down);
        self.code(KeyCode::Tab);
        self.code(KeyCode::Tab);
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
            let form = self.app.settings_form().expect("the settings are open");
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

    fn names(&self) -> Vec<String> {
        self.app
            .consoles()
            .iter()
            .map(|console| console.name.clone())
            .collect()
    }

    /// Reads the events of the application until `done` returns true. `failure` tells
    /// what did not occur before the deadline.
    fn pump_until(&mut self, failure: &str, mut done: impl FnMut(&mut Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !done(self) {
            self.app.drain_events();
            assert!(Instant::now() < deadline, "{failure}:\n{}", self.screen());
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn pump_sees(&mut self, text: &str) {
        let failure = format!("{text:?} did not appear");
        self.pump_until(&failure, |session| session.screen().contains(text));
    }

    /// Runs a statement that leaves a transaction open in the active console.
    fn open_transaction(&mut self, sql: &str) {
        self.prefix('m');
        self.write(sql);
        self.press(shift(KeyCode::F(5)));
        self.pump_until("the transaction did not start", |session| {
            session.app.console().in_transaction()
        });
    }

    /// Opens the form of a new connection and writes a SQLite name and file.
    fn fill_sqlite_form(&mut self, name: &str, file: &str) {
        self.prefix('h');
        self.code(KeyCode::Char('a'));
        crate::common::select_form_kind(&mut self.app, sqln::form::Kind::Sqlite);
        self.focus_form(Field::Name);
        for letter in name.chars() {
            self.code(KeyCode::Char(letter));
        }
        self.focus_form(Field::File);
        self.write(file);
    }

    fn focus_form(&mut self, field: Field) {
        crate::common::focus_form_field(&mut self.app, field);
    }

    fn press_form_button(&mut self, field: Field) {
        self.focus_form(field);
        self.code(KeyCode::Enter);
    }

    fn text(&self) -> String {
        self.app.console().editor.text()
    }

    /// Selects a row of the navigator by the name of its connection.
    fn go_to_connection(&mut self, name: &str) {
        self.press(ctrl('w'));
        self.code(KeyCode::Char('h'));
        for _ in 0..20 {
            self.code(KeyCode::Up);
        }
        for _ in 0..20 {
            let rows = self.app.navigator().rows(self.app.connections());
            let current = self.app.navigator().current(self.app.connections());
            let on = current
                .is_some_and(|row| rows.contains(&row) && row.name(self.app.connections()) == name);
            if on {
                return;
            }
            self.code(KeyCode::Down);
        }
        panic!("no connection named {name}");
    }

    fn quit(&mut self) {
        self.prefix('q');
        self.app.shutdown();
    }
}

fn consoles_in(root: &Root, scope: Scope) -> Vec<scripts::ScriptEntry> {
    scripts::list(root, scope)
}

fn text_of(root: &Root, id: &str) -> String {
    scripts::read_text(root, id).unwrap().0
}

fn script_path(root: &Root, id: &str) -> PathBuf {
    root.consoles_dir().join(format!("{id}.sql"))
}

fn session_with_saved_console(name: &str) -> (Session, Store, String) {
    session_with_preferences(name, "{}")
}

fn session_with_preferences(name: &str, preferences: &str) -> (Session, Store, String) {
    let (store, base) = global_only(name);
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        preferences,
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.type_and_save("SELECT 1;");
    let id = consoles_in(&store.global, Scope::Global)[0].meta.id.clone();
    (session, store, id)
}

/// Opens the question about one script that another program changed.
fn question_about_a_changed_script(name: &str, preferences: &str) -> (Session, Store, String) {
    let (mut session, store, id) = session_with_preferences(name, preferences);
    fs::write(script_path(&store.global, &id), "SELECT 'theirs';").unwrap();
    session.wait(1_000);
    session.assert_sees("Scripts changed outside SQLN");
    (session, store, id)
}

fn erase_name(session: &mut Session) {
    for _ in 0..40 {
        session.code(KeyCode::Backspace);
    }
}

fn two_connections(name: &str) -> (Store, PathBuf) {
    let (store, base) = store(name);
    let db = database(&base, "s", "CREATE TABLE t (v INTEGER);")
        .display()
        .to_string();
    let other = database(&base, "o", "").display().to_string();
    write_config(
        &store.global,
        "{}",
        &[
            sqlite_entry("g1", "first", &db),
            sqlite_entry("g2", "second", &other),
        ],
    );
    write_config(
        store.project.as_ref().unwrap(),
        "{}",
        &[sqlite_entry("p1", "third", &other)],
    );
    (store, base)
}

fn run_and_wait(session: &mut Session) {
    session.code(KeyCode::F(5));
    session.pump_until("the run did not end", |session| {
        !session.app.console().is_busy()
    });
}

// ---- the tabs of the last session ----

const ITEMS: &str = "CREATE TABLE items(id INTEGER); INSERT INTO items VALUES (4242);";

/// A global folder with one SQLite connection that has a table.
fn reopening_store(name: &str, preferences: &str) -> (Store, String) {
    let (store, base) = global_only(name);
    let db = database(&base, "s", ITEMS).display().to_string();
    write_config(&store.global, preferences, &[sqlite_entry("g1", "s", &db)]);
    (store, db)
}

impl Session {
    fn new_console(&mut self) {
        self.go_to_connection("s");
        self.code(KeyCode::Char('n'));
        self.code(KeyCode::Enter);
    }

    fn top_row(&mut self) -> String {
        self.screen().lines().next().unwrap().to_owned()
    }
}

/// Saves a theme file that copies the Gruvbox palette.
fn save_theme_file(store: &Store, id: &str, name: &str) {
    use sqln::store::themes;
    use sqln::ui::schemes;
    themes::save(&store.global, id, name, &schemes::GRUVBOX.to_colors(), None).unwrap();
}
