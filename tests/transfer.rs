//! Transfer of loaded rows between two SQLite connections through the interface.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crossterm::event::{Event, KeyCode, MouseButton, MouseEventKind};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use sqln::app::{App, Options};
use sqln::clipboard::MemoryClipboard;
use sqln::connection::Definition;
use sqln::connector::sqlite::SqliteTarget;
use sqln::editor::KeyboardMode;
use sqln::ui::theme::Theme;

use crate::common::{cell_in_row, cell_of, ctrl, key, mouse, open_table, temp_db};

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
fn a_click_on_the_finished_transfer_moves_the_cursor_of_its_grid() {
    let mut f = Fixture::new("click");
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
    let grid = &f.app.transfer().unwrap().result;
    let rows = grid.table.rows.len();
    assert_eq!(rows, 2, "the grid has the two source rows");
    let last = "two";
    assert_eq!(grid.view.row, 0);
    let screen = f.screen();
    let (x, y) = cell_of(&screen, last);
    f.send(mouse(MouseEventKind::Down(MouseButton::Left), x, y));
    assert_eq!(
        f.app.transfer().unwrap().result.view.row,
        rows - 1,
        "{screen}"
    );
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
    // An upsert shows the key field; empty, it keeps the primary key.
    f.press(KeyCode::Tab);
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

/// Opens the transfer window of the loaded table and starts an upsert into `dest` by `key`.
fn upsert_by(f: &mut Fixture, key: &str) {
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
    f.send(Event::Paste(key.to_owned()));
    f.press(KeyCode::Tab);
    f.press(KeyCode::Enter);
    f.pump_until(|f| {
        f.app
            .transfer()
            .is_some_and(|tab| !tab.is_busy() && (tab.done || tab.message.is_some()))
    });
}

#[test]
fn an_upsert_key_without_a_unique_index_is_refused_before_the_run() {
    let mut f = Fixture::new("key-refused");
    upsert_by(&mut f, "name");
    let tab = f.app.transfer().unwrap();
    let message = tab.message.as_ref().map(|message| message.text.clone());
    assert_eq!(
        message,
        Some(sqln::ui::text::transfer_key_not_unique("name")),
        "{}",
        tab.script
    );
    assert!(tab.script.is_empty(), "{}", tab.script);
}

#[test]
fn an_upsert_by_a_unique_index_shows_its_form_and_writes_by_that_key() {
    let mut f = Fixture::new("key-unique");
    rusqlite::Connection::open(&f.target)
        .unwrap()
        .execute_batch(
            "CREATE UNIQUE INDEX dest_name ON dest(name); INSERT INTO dest VALUES (7, 'one');",
        )
        .unwrap();
    upsert_by(&mut f, "name");
    let tab = f.app.transfer().unwrap();
    assert!(
        tab.message.is_none(),
        "{:?}",
        tab.message.as_ref().map(|m| &m.text)
    );
    assert!(
        tab.result
            .summary
            .contains(&sqln::ui::text::transfer_form_on_conflict("name")),
        "{}",
        tab.result.summary
    );
    assert!(
        tab.script.contains("ON CONFLICT (\"name\")"),
        "{}",
        tab.script
    );
    f.press(KeyCode::F(5));
    f.pump_until(|f| f.target_count() == 2 && !f.app.transfer().unwrap().is_busy());
    // The row of the key stays one row, and its other columns take the source values.
    let id: i64 = rusqlite::Connection::open(&f.target)
        .unwrap()
        .query_row("SELECT id FROM dest WHERE name = 'one'", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(id, 1, "the id comes from the source row");
}

impl Fixture {
    /// Clicks the first place on the screen where `needle` follows `row` on the same line.
    fn click_after(&mut self, row: &str, needle: &str) {
        let (x, y) = cell_in_row(&self.screen(), row, needle);
        for kind in [
            MouseEventKind::Down(MouseButton::Left),
            MouseEventKind::Up(MouseButton::Left),
        ] {
            self.send(mouse(kind, x, y));
        }
    }
}

#[test]
fn a_click_on_the_text_of_a_field_puts_the_cursor_under_the_pointer() {
    let mut f = Fixture::new("text-click");
    open_table(&mut f.app, 0, "items");
    f.pump_until(|f| {
        f.app
            .table()
            .is_some_and(|tab| !tab.is_busy() && !tab.pending)
    });
    f.send(Event::Key(ctrl('p')));
    f.send(Event::Paste("transfer".to_owned()));
    f.press(KeyCode::Enter);
    f.click_after("Table:", "Table:");
    f.send(Event::Paste("dest".to_owned()));
    // The schema has the focus, so the click also moves the focus to the table.
    f.click_after("Schema:", "Schema:");
    f.click_after("Table:", "st");
    f.send(Event::Paste("X".to_owned()));
    assert!(f.screen().contains("Table: deXst"), "{}", f.screen());
}

#[test]
fn the_mouse_chooses_the_mode_the_key_columns_and_runs_the_transfer() {
    let mut f = Fixture::new("mouse");
    rusqlite::Connection::open(&f.target)
        .unwrap()
        .execute_batch("CREATE UNIQUE INDEX dest_name ON dest(name);")
        .unwrap();
    // The open of the target table loads its columns into the explorer.
    open_table(&mut f.app, 1, "dest");
    f.pump_until(|f| {
        f.app
            .table()
            .is_some_and(|tab| !tab.is_busy() && !tab.pending)
    });
    open_table(&mut f.app, 0, "items");
    f.pump_until(|f| {
        f.app
            .table()
            .is_some_and(|tab| !tab.is_busy() && !tab.pending)
    });
    f.send(Event::Key(ctrl('p')));
    f.send(Event::Paste("transfer".to_owned()));
    f.press(KeyCode::Enter);
    f.click_after("Table:", "Table:");
    f.send(Event::Paste("dest".to_owned()));
    // A click on the mode changes it, and an upsert shows the key with its button.
    f.click_after("Mode", "Insert");
    f.click_after("Key", sqln::ui::text::BUTTON_BROWSE);
    f.pump_until(|f| f.screen().contains("[ ] name"));
    f.click_after("[ ]", "name");
    assert!(f.screen().contains("[x] name"), "{}", f.screen());
    f.press(KeyCode::Enter);
    f.click_after("", sqln::ui::text::TRANSFER_RUN);
    f.wait_transfer();
    let tab = f.app.transfer().unwrap();
    assert_eq!(tab.mode, sqln::transfer::Mode::Upsert);
    assert!(
        tab.script.contains("ON CONFLICT (\"name\")"),
        "{}",
        tab.script
    );
}
