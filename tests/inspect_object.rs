//! "Where used" and the column window of the table or the column under the cursor of the
//! editor, on SQLite.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::common::{ctrl, key, shift, temp_db};
use crossterm::event::{Event, KeyCode};
use edtui::Index2;
use sqln::app::{App, Options};
use sqln::clipboard::MemoryClipboard;
use sqln::editor::KeyboardMode;
use sqln::ui::text;
use sqln::ui::theme::Theme;

fn database(name: &str) -> std::path::PathBuf {
    let path = temp_db!(name);
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch(
            "CREATE TABLE orders (id INTEGER PRIMARY KEY, total INT);
             CREATE TABLE items (order_id INT REFERENCES orders (id), sku TEXT);
             CREATE TABLE lonely (id INT);
             CREATE VIEW v_orders AS SELECT id, total FROM orders;
             CREATE TRIGGER t_items AFTER INSERT ON items BEGIN
               UPDATE orders SET total = total + 1 WHERE id = NEW.order_id;
             END;
             CREATE TABLE gone (id INT);
             CREATE VIEW v_broken AS SELECT id FROM gone;
             DROP TABLE gone;",
        )
        .unwrap();
    path
}

struct Fixture {
    app: App,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let app = App::new(
            Options {
                database: Some(database(name)),
                keyboard: KeyboardMode::Conventional,
                ..Options::default()
            },
            Rc::new(RefCell::new(MemoryClipboard::default())),
            Theme::plain(),
        );
        Self { app }
    }

    fn query(&mut self, sql: &str, on: &str) {
        self.app.console_mut().editor.on_paste(sql);
        let at = sql.find(on).unwrap_or_else(|| panic!("{on} in {sql}"));
        self.app.console_mut().editor.set_cursor(Index2::new(0, at));
    }

    fn prefix(&mut self, event: crossterm::event::KeyEvent) {
        self.app.on_event(Event::Key(ctrl('w')));
        self.app.on_event(Event::Key(event));
    }

    fn screen(&mut self) -> String {
        crate::common::screen_at(&mut self.app, 120, 30)
    }

    /// Waits until the screen shows each text.
    fn sees(&mut self, texts: &[&str]) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            self.app.drain_events();
            let shown = self.screen();
            if texts.iter().all(|text| shown.contains(text)) {
                return;
            }
            assert!(Instant::now() < deadline, "{texts:?} not in:\n{shown}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

#[test]
fn where_used_lists_the_views_the_triggers_and_the_keys_of_a_table() {
    let mut f = Fixture::new("where-used-table");
    f.query("SELECT * FROM orders", "orders");
    f.prefix(key(KeyCode::Char('u')));
    f.sees(&[
        &text::usages_title("main.orders"),
        "view main.v_orders (text match)",
        "trigger main.t_items (text match)",
        "fk main.items(order_id) → orders(id)",
    ]);
    // Enter on the key row opens the table that holds the key.
    let rows = f.screen();
    let keys_first = rows.find("fk main.items").unwrap() < rows.find("view main.v_orders").unwrap();
    let downs = if keys_first { 0 } else { 2 };
    for _ in 0..downs {
        f.app.on_event(Event::Key(key(KeyCode::Down)));
    }
    f.app.on_event(Event::Key(key(KeyCode::Enter)));
    let deadline = Instant::now() + Duration::from_secs(20);
    while f
        .app
        .table()
        .is_none_or(|tab| tab.relation.relation != "items")
    {
        f.app.drain_events();
        assert!(Instant::now() < deadline, "{}", f.screen());
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_table_that_nothing_uses_says_so() {
    let mut f = Fixture::new("where-used-none");
    f.query("SELECT * FROM lonely", "lonely");
    f.prefix(key(KeyCode::Char('u')));
    f.sees(&[&text::usages_none("lonely")]);
}

#[test]
fn where_used_ends_when_the_columns_read_fails() {
    // Regression: a failed columns read asked for the same columns again without end.
    let mut f = Fixture::new("where-used-broken");
    f.query("SELECT * FROM v_broken", "v_broken");
    f.prefix(key(KeyCode::Char('u')));
    f.sees(&[&text::usages_none("v_broken")]);
}

#[test]
fn where_used_refuses_a_name_that_is_not_a_table() {
    let mut f = Fixture::new("where-used-refused");
    f.query("SELECT 1", "1");
    f.prefix(key(KeyCode::Char('u')));
    f.sees(&[text::OBJECT_NOT_NAME]);
}

#[test]
fn the_column_window_shows_the_key_marks_and_enter_opens_the_table() {
    let mut f = Fixture::new("peek-columns");
    f.query("SELECT * FROM orders", "orders");
    f.prefix(shift(KeyCode::Char('K')));
    // SQLite gives the declared type and the primary key mark.
    f.sees(&["id    : INTEGER · PK", "total : INT"]);
    let mut f = Fixture::new("peek-columns-key");
    f.query("SELECT * FROM items", "items");
    f.prefix(shift(KeyCode::Char('K')));
    f.sees(&[
        &text::peek_title("main.items"),
        "order_id",
        &text::peek_key("main.orders(id)"),
        "sku      : TEXT",
    ]);
    f.app.on_event(Event::Key(key(KeyCode::Enter)));
    let deadline = Instant::now() + Duration::from_secs(20);
    while f
        .app
        .table()
        .is_none_or(|tab| tab.relation.relation != "items")
    {
        f.app.drain_events();
        assert!(Instant::now() < deadline, "{}", f.screen());
        std::thread::sleep(Duration::from_millis(1));
    }
}
