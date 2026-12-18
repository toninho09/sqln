// The auto-refresh of the tab on screen: a console repeats its last run, and a table
// tab reads its page again.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crossterm::event::{Event, KeyCode};
use sqln::app::{App, Options};
use sqln::clipboard::MemoryClipboard;
use sqln::connection::Definition;
use sqln::connector::sqlite::SqliteTarget;
use sqln::ui::text;
use sqln::ui::theme::Theme;

use crate::common::{ctrl, key, open_table, temp_db};

struct Fixture {
    app: App,
    path: std::path::PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        Self::with_read_only(name, false)
    }

    fn read_only(name: &str) -> Self {
        Self::with_read_only(name, true)
    }

    fn with_read_only(name: &str, read_only: bool) -> Self {
        let path = temp_db!(name);
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch(
                "CREATE TABLE demo (id INTEGER PRIMARY KEY, value TEXT);
                 INSERT INTO demo VALUES (1, 'first');",
            )
            .unwrap();
        let mut definition = Definition::sqlite(SqliteTarget::new(&path));
        definition.read_only = read_only;
        let app = App::new(
            Options {
                connections: vec![definition],
                ..Options::default()
            },
            Rc::new(RefCell::new(MemoryClipboard::default())),
            Theme::plain(),
        );
        Self { app, path }
    }

    fn press(&mut self, code: KeyCode) {
        self.app.on_event(Event::Key(key(code)));
    }

    /// Writes the text and runs the whole script.
    fn run_script(&mut self, sql: &str) {
        self.app.on_event(Event::Key(ctrl('a')));
        self.app.on_event(Event::Paste(sql.to_owned()));
        self.press(KeyCode::F(5));
        self.idle();
    }

    fn idle(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            self.app.drain_events();
            if !self.app.console().is_busy() && self.app.table().is_none_or(|tab| !tab.is_busy()) {
                break;
            }
            assert!(Instant::now() < deadline, "{}", self.screen(120, 30));
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Arms the auto-refresh through the palette and the dialog, choosing the interval
    /// at `index` of the intervals. The first choice of the dialog is Cancel.
    fn arm(&mut self, index: usize) {
        self.app.on_event(Event::Key(ctrl('p')));
        self.app.on_event(Event::Paste("autorefresh".to_owned()));
        self.press(KeyCode::Enter);
        let screen = self.screen(120, 30);
        assert!(
            screen.contains(text::AUTO_REFRESH_TITLE),
            "the dialog did not open:\n{screen}"
        );
        for _ in 0..=index {
            self.press(KeyCode::Right);
        }
        self.press(KeyCode::Enter);
        // A table tab reads its primary key in the background after the arm.
        self.idle();
    }

    /// Moves the clock past the interval and lets the tick fire.
    fn tick_past(&mut self, seconds: u64) {
        self.app
            .tick_at(Instant::now() + Duration::from_secs(seconds));
        self.idle();
    }

    fn screen(&mut self, width: u16, height: u16) -> String {
        crate::common::screen_at(&mut self.app, width, height)
    }

    fn insert(&self, id: i64, value: &str) {
        rusqlite::Connection::open(&self.path)
            .unwrap()
            .execute(
                "INSERT INTO demo (id, value) VALUES (?1, ?2)",
                rusqlite::params![id, value],
            )
            .unwrap();
    }
}

#[test]
fn a_console_repeats_its_last_run_and_shows_the_interval() {
    let mut f = Fixture::new("auto-console.db");
    f.run_script("SELECT value FROM demo ORDER BY id;");
    f.arm(1);
    let screen = f.screen(120, 30);
    assert!(screen.contains("auto 1s"), "{screen}");
    f.insert(2, "second");
    f.tick_past(2);
    let screen = f.screen(120, 30);
    assert!(screen.contains("second"), "{screen}");
}

#[test]
fn escape_on_the_dialog_keeps_the_interval() {
    let mut f = Fixture::new("auto-escape.db");
    f.run_script("SELECT value FROM demo;");
    f.arm(1);
    f.app.on_event(Event::Key(ctrl('p')));
    f.app.on_event(Event::Paste("autorefresh".to_owned()));
    f.press(KeyCode::Enter);
    assert!(f.screen(120, 30).contains(text::AUTO_REFRESH_TITLE));
    f.press(KeyCode::Esc);
    let screen = f.screen(120, 30);
    assert!(screen.contains("auto 1s"), "{screen}");
}

#[test]
fn a_run_that_can_change_data_refuses_the_auto_refresh() {
    let mut f = Fixture::new("auto-write.db");
    f.run_script("INSERT INTO demo (id, value) VALUES (9, 'made');");
    f.arm(1);
    let screen = f.screen(120, 30);
    assert!(screen.contains(text::AUTO_REFRESH_READ_ONLY), "{screen}");
    assert!(!screen.contains("auto 1s"));
}

#[test]
fn a_write_after_the_start_turns_the_auto_refresh_off_without_a_repetition() {
    let mut f = Fixture::new("auto-late-write.db");
    f.run_script("SELECT value FROM demo;");
    f.arm(1);
    f.run_script("INSERT INTO demo (value) VALUES ('made');");
    f.tick_past(2);
    f.tick_past(4);
    let screen = f.screen(120, 30);
    assert!(screen.contains(text::AUTO_REFRESH_READ_ONLY), "{screen}");
    assert!(!screen.contains("auto 1s"), "{screen}");
    let made: i64 = rusqlite::Connection::open(&f.path)
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM demo WHERE value = 'made'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(made, 1);
}

#[test]
fn a_change_of_connection_turns_the_auto_refresh_off() {
    let mut f = Fixture::new("auto-change.db");
    let other = temp_db!("auto-change-other.db");
    rusqlite::Connection::open(&other)
        .unwrap()
        .execute_batch("CREATE TABLE demo (value TEXT); INSERT INTO demo VALUES ('elsewhere');")
        .unwrap();
    f.app = App::new(
        Options {
            connections: vec![
                Definition::sqlite(SqliteTarget::new(&f.path)),
                Definition::sqlite(SqliteTarget::new(&other)),
            ],
            ..Options::default()
        },
        Rc::new(RefCell::new(MemoryClipboard::default())),
        Theme::plain(),
    );
    f.run_script("SELECT value FROM demo;");
    f.arm(1);
    assert!(f.app.console().auto_refresh.is_some());
    let first = f.app.console().connection;
    f.app.on_event(Event::Key(ctrl('w')));
    f.press(KeyCode::Char('a'));
    assert!(f.screen(120, 30).contains(text::TITLE_CHANGE_CONNECTION));
    f.press(KeyCode::Enter);
    // The dialog starts on Cancel.
    f.press(KeyCode::Tab);
    f.press(KeyCode::Enter);
    let screen = f.screen(120, 30);
    assert_ne!(f.app.console().connection, first, "{screen}");
    assert!(f.app.console().auto_refresh.is_none());
    f.tick_past(2);
    let screen = f.screen(120, 30);
    assert!(!screen.contains("elsewhere"), "{screen}");
}

#[test]
fn a_manual_mode_or_an_open_transaction_has_no_auto_refresh() {
    let mut f = Fixture::new("auto-manual.db");
    let manual = |f: &mut Fixture| {
        f.app.on_event(Event::Key(ctrl('w')));
        f.press(KeyCode::Char('m'));
    };
    f.run_script("SELECT value FROM demo;");
    manual(&mut f);
    assert!(f.app.console().manual);
    f.arm(1);
    assert!(f.app.console().auto_refresh.is_none());
    let screen = f.screen(80, 24);
    assert!(screen.contains(text::AUTO_REFRESH_TRANSACTION), "{screen}");

    // The manual mode starts after the refresh.
    manual(&mut f);
    f.arm(1);
    assert!(f.app.console().auto_refresh.is_some());
    manual(&mut f);
    f.tick_past(2);
    assert!(f.app.console().auto_refresh.is_none());
    assert!(!f.app.console().in_transaction());
    let screen = f.screen(80, 24);
    assert!(screen.contains(text::AUTO_REFRESH_TRANSACTION), "{screen}");

    // An open transaction in autocommit has the same rule.
    manual(&mut f);
    f.run_script("BEGIN;");
    assert!(f.app.console().in_transaction());
    f.run_script("SELECT value FROM demo;");
    f.arm(1);
    assert!(f.app.console().auto_refresh.is_none());
}

#[test]
fn a_moment_during_a_run_is_skipped() {
    let mut f = Fixture::new("auto-busy.db");
    f.run_script("SELECT value FROM demo;");
    f.arm(2);
    let next = |f: &Fixture| f.app.console().auto_refresh.unwrap().next;
    let due = next(&f);
    // The run starts, and the next moment comes before its end.
    f.press(KeyCode::F(5));
    assert!(f.app.console().is_busy());
    let now = due + Duration::from_millis(1);
    f.app.tick_at(now);
    assert_eq!(next(&f), now + Duration::from_secs(2));
    f.idle();
    let before = f.app.console().messages.iter().count();
    f.app.tick_at(now + Duration::from_secs(1));
    f.idle();
    assert_eq!(f.app.console().messages.iter().count(), before);
    assert_eq!(next(&f), now + Duration::from_secs(2));
}

#[test]
fn a_failed_repetition_turns_the_auto_refresh_off() {
    let mut f = Fixture::new("auto-fail.db");
    f.run_script("SELECT value FROM demo;");
    f.arm(1);
    assert!(f.screen(120, 30).contains("auto 1s"));
    rusqlite::Connection::open(&f.path)
        .unwrap()
        .execute("DROP TABLE demo", [])
        .unwrap();
    f.tick_past(2);
    let screen = f.screen(120, 30);
    assert!(screen.contains("Auto-refresh stopped"), "{screen}");
    assert!(!screen.contains("auto 1s"), "{screen}");
}

#[test]
fn a_table_tab_reads_its_page_again() {
    let mut f = Fixture::new("auto-table.db");
    open_table(&mut f.app, 0, "demo");
    f.idle();
    f.arm(1);
    let screen = f.screen(120, 30);
    assert!(screen.contains("auto 1s"), "{screen}");
    f.insert(2, "second");
    f.tick_past(2);
    let screen = f.screen(120, 30);
    assert!(screen.contains("second"), "{screen}");
}

#[test]
fn a_table_refresh_marks_the_changed_cells_by_the_primary_key() {
    let mut f = Fixture::new("auto-table-marks.db");
    f.insert(2, "second");
    open_table(&mut f.app, 0, "demo");
    f.idle();
    f.arm(1);
    assert!(f.app.table().is_some_and(|tab| tab.edit_metadata.is_some()));
    // A new first row moves the other rows down: the key still finds them.
    let db = rusqlite::Connection::open(&f.path).unwrap();
    db.execute_batch(
        "UPDATE demo SET value = 'changed' WHERE id = 2;
         INSERT INTO demo VALUES (0, 'zero');
         DELETE FROM demo WHERE id = 1;",
    )
    .unwrap();
    f.tick_past(2);
    let screen = f.screen(120, 30);
    assert!(screen.contains(&text::refresh_changes(1, 1, 1)), "{screen}");
    assert!(screen.contains("*change"), "{screen}");
}

#[test]
fn a_read_only_table_refresh_marks_the_changed_cells_by_the_primary_key() {
    let mut f = Fixture::read_only("auto-read-only-marks.db");
    rusqlite::Connection::open(&f.path)
        .unwrap()
        .execute("INSERT INTO demo (id, value) VALUES (2, 'second')", [])
        .unwrap();
    open_table(&mut f.app, 0, "demo");
    f.idle();
    f.arm(1);
    assert!(
        f.app.table().is_some_and(|tab| tab.edit_metadata.is_some()),
        "the read-only table reads its primary key"
    );
    rusqlite::Connection::open(&f.path)
        .unwrap()
        .execute_batch(
            "INSERT INTO demo (id, value) VALUES (0, 'zero');
             UPDATE demo SET value = 'changed' WHERE id = 2;",
        )
        .unwrap();
    f.tick_past(2);
    let screen = f.screen(120, 30);
    assert!(screen.contains(&text::refresh_changes(1, 1, 0)), "{screen}");
    assert!(screen.contains("*change"), "{screen}");
}

#[test]
fn a_console_refresh_marks_the_changed_cells_by_the_row_position() {
    let mut f = Fixture::new("auto-console-marks.db");
    f.run_script("SELECT id, value FROM demo ORDER BY id;");
    f.arm(1);
    rusqlite::Connection::open(&f.path)
        .unwrap()
        .execute("UPDATE demo SET value = 'changed' WHERE id = 1", [])
        .unwrap();
    f.insert(2, "second");
    f.tick_past(2);
    let screen = f.screen(120, 30);
    assert!(screen.contains(&text::refresh_changes(1, 1, 0)), "{screen}");
    assert!(screen.contains("*change"), "{screen}");
    // A manual run clears the marks.
    f.run_script("SELECT id, value FROM demo ORDER BY id;");
    let screen = f.screen(120, 30);
    assert!(!screen.contains("*change"), "{screen}");
}
