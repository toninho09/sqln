//! Transfer of loaded rows between two SQLite connections through the interface.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crossterm::event::{Event, KeyCode};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use sqln::app::{App, Options};
use sqln::clipboard::MemoryClipboard;
use sqln::connection::Definition;
use sqln::connector::sqlite::SqliteTarget;
use sqln::editor::KeyboardMode;
use sqln::ui::theme::Theme;

use crate::common::{ctrl, key, open_table, temp_db};

struct Fixture {
    app: App,
    target: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        Self::with(name, "1, 'one'), (2, 'two'", false)
    }

    fn with(name: &str, rows: &str, page_one: bool) -> Self {
        let settings = if page_one {
            sqln::exec::Settings {
                page_size: 1,
                ..sqln::exec::Settings::default()
            }
        } else {
            sqln::exec::Settings::default()
        };
        Self::with_settings(name, rows, settings)
    }

    fn with_settings(name: &str, rows: &str, settings: sqln::exec::Settings) -> Self {
        let source = temp_db!(&format!("transfer-src-{name}"));
        let target = temp_db!(&format!("transfer-dst-{name}"));
        let init = format!(
            "CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT);
             INSERT INTO items VALUES ({rows});"
        );
        rusqlite::Connection::open(&source)
            .unwrap()
            .execute_batch(&init)
            .unwrap();
        rusqlite::Connection::open(&target)
            .unwrap()
            .execute_batch("CREATE TABLE dest (id INTEGER PRIMARY KEY, name TEXT);")
            .unwrap();
        let options = Options {
            keyboard: KeyboardMode::Conventional,
            settings,
            connections: vec![
                Definition::sqlite(SqliteTarget::new(&source)),
                Definition::sqlite(SqliteTarget::new(&target)),
            ],
            ..Options::default()
        };
        let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
        let app = App::new(options, clipboard, Theme::plain());
        Self { app, target }
    }

    fn send(&mut self, event: Event) {
        self.app.on_event(event);
    }

    fn press(&mut self, code: KeyCode) {
        self.send(Event::Key(key(code)));
    }

    fn screen(&mut self) -> String {
        let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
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

    fn pump_until(&mut self, condition: impl Fn(&mut Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            self.app.drain_events();
            if condition(self) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "the condition did not happen:\n{}",
                self.screen()
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn wait_transfer(&mut self) {
        self.pump_until(|f| {
            f.app
                .transfer()
                .is_some_and(|tab| tab.done && !tab.is_busy())
        });
    }

    fn target_count(&self) -> i64 {
        rusqlite::Connection::open(&self.target)
            .unwrap()
            .query_row("SELECT COUNT(*) FROM dest", [], |row| row.get(0))
            .unwrap()
    }
}

#[test]
fn transfer_runs_the_preview_script_in_one_transaction() {
    let mut f = Fixture::new("run");
    open_table(&mut f.app, 0, "items");
    f.pump_until(|f| {
        f.app
            .table()
            .is_some_and(|tab| !tab.is_busy() && !tab.pending)
    });
    assert_eq!(f.app.table().unwrap().result.table.rows.len(), 2);

    f.send(Event::Key(ctrl('p')));
    f.send(Event::Paste("transfer".to_owned()));
    let screen = f.screen();
    assert!(screen.contains("Transfer"), "{screen}");
    f.press(KeyCode::Enter);
    assert!(f.screen().contains(sqln::ui::text::TITLE_TRANSFER));

    f.press(KeyCode::Tab);
    f.press(KeyCode::Tab);
    f.send(Event::Paste("dest".to_owned()));
    f.press(KeyCode::Tab);
    f.press(KeyCode::Tab);
    f.press(KeyCode::Enter);
    f.wait_transfer();
    let tab = f.app.transfer().unwrap();
    assert_eq!(tab.rows, 2);
    assert!(tab.script.contains("BEGIN;"), "{}", tab.script);
    assert!(tab.script.contains("\"dest\""), "{}", tab.script);

    f.press(KeyCode::F(5));
    f.pump_until(|f| f.target_count() == 2 && !f.app.transfer().unwrap().is_busy());
    let names: Vec<String> = rusqlite::Connection::open(&f.target)
        .unwrap()
        .prepare("SELECT name FROM dest ORDER BY id")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(names, vec!["one", "two"]);
}

#[test]
fn keeping_the_script_writes_nothing() {
    let mut f = Fixture::new("keep");
    open_table(&mut f.app, 0, "items");
    f.pump_until(|f| {
        f.app
            .table()
            .is_some_and(|tab| !tab.is_busy() && !tab.pending)
    });

    f.send(Event::Key(ctrl('p')));
    f.send(Event::Paste("transfer".to_owned()));
    f.press(KeyCode::Enter);
    f.press(KeyCode::Tab);
    f.press(KeyCode::Tab);
    f.send(Event::Paste("dest".to_owned()));
    f.press(KeyCode::Tab);
    f.press(KeyCode::Tab);
    f.press(KeyCode::Enter);
    f.wait_transfer();
    assert!(f.app.transfer().unwrap().done);
    f.app.drain_events();
    assert_eq!(f.target_count(), 0);
}

#[test]
fn a_filtered_table_transfers_every_row_not_only_the_loaded_page() {
    let mut f = Fixture::with("filter", "1, 'one'), (2, 'two'), (3, 'three'", true);
    open_table(&mut f.app, 0, "items");
    f.pump_until(|f| {
        f.app
            .table()
            .is_some_and(|tab| !tab.is_busy() && !tab.pending)
    });
    assert_eq!(f.app.table().unwrap().result.table.rows.len(), 1);
    f.press(KeyCode::Char('f'));
    f.send(Event::Paste("id >= 2".to_owned()));
    f.press(KeyCode::Enter);
    f.pump_until(|f| {
        f.app
            .table()
            .is_some_and(|tab| !tab.is_busy() && !tab.pending)
    });
    assert_eq!(f.app.table().unwrap().result.table.rows.len(), 1);
    f.press(KeyCode::Esc);
    f.send(Event::Key(ctrl('p')));
    f.send(Event::Paste("transfer".to_owned()));
    f.press(KeyCode::Enter);
    f.press(KeyCode::Tab);
    f.press(KeyCode::Tab);
    f.send(Event::Paste("dest".to_owned()));
    f.press(KeyCode::Tab);
    f.press(KeyCode::Tab);
    f.press(KeyCode::Enter);
    f.wait_transfer();
    let tab = f.app.transfer().unwrap();
    assert_eq!(tab.rows, 2);
    assert!(tab.script.contains("id >= 2") || tab.rows == 2);
    f.press(KeyCode::F(5));
    f.pump_until(|f| f.target_count() == 2 && !f.app.transfer().unwrap().is_busy());
}

#[test]
fn an_upsert_updates_the_row_of_the_target_key() {
    let mut f = Fixture::new("upsert");
    rusqlite::Connection::open(&f.target)
        .unwrap()
        .execute_batch("INSERT INTO dest VALUES (1, 'old')")
        .unwrap();
    open_table(&mut f.app, 0, "items");
    f.pump_until(|f| {
        f.app
            .table()
            .is_some_and(|tab| !tab.is_busy() && !tab.pending)
    });
    f.send(Event::Key(ctrl('p')));
    f.send(Event::Paste("transfer".to_owned()));
    f.press(KeyCode::Enter);
    f.press(KeyCode::Tab);
    f.press(KeyCode::Tab);
    f.send(Event::Paste("dest".to_owned()));
    f.press(KeyCode::Tab);
    f.press(KeyCode::Right);
    f.press(KeyCode::Tab);
    f.press(KeyCode::Enter);
    f.wait_transfer();
    let tab = f.app.transfer().unwrap();
    assert_eq!(tab.mode, sqln::transfer::Mode::Upsert);
    assert!(
        tab.script.contains("ON CONFLICT (\"id\")"),
        "{}",
        tab.script
    );
    f.press(KeyCode::F(5));
    f.pump_until(|f| f.target_count() == 2 && !f.app.transfer().unwrap().is_busy());
    let name: String = rusqlite::Connection::open(&f.target)
        .unwrap()
        .query_row("SELECT name FROM dest WHERE id = 1", [], |row| row.get(0))
        .unwrap();
    assert_eq!(name, "one");
}

#[test]
fn a_console_result_cut_at_the_row_cap_refuses_the_transfer() {
    // Regression: the transfer copied only the loaded rows of a capped result and
    // reported success.
    let settings = sqln::exec::Settings {
        row_cap: 1,
        cap_in_sql: false,
        ..sqln::exec::Settings::default()
    };
    let mut f = Fixture::with_settings("capped", "1, 'one'), (2, 'two'", settings);
    f.send(Event::Paste("SELECT * FROM items;".to_owned()));
    f.press(KeyCode::F(5));
    f.pump_until(|f| !f.app.console().is_busy() && !f.app.console().results.is_empty());
    let result = &f.app.console().results[0];
    assert_eq!(result.table.rows.len(), 1);
    assert!(!result.is_complete());
    f.send(Event::Key(ctrl('w')));
    f.press(KeyCode::Char('j'));
    assert_eq!(f.app.console().focus, sqln::console::Focus::Results);

    f.send(Event::Key(ctrl('p')));
    f.send(Event::Paste("transfer".to_owned()));
    f.press(KeyCode::Enter);
    let screen = f.screen();
    assert!(!screen.contains(sqln::ui::text::TITLE_TRANSFER), "{screen}");
    assert!(f.app.transfer().is_none());
    assert_eq!(f.target_count(), 0);
}
