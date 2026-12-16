//! Opening the table, column, or object under the cursor of the editor.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::common::{ctrl, shift, temp_db, temp_dir};
use crossterm::event::{Event, KeyCode};
use edtui::Index2;
use sqln::app::{App, Options};
use sqln::catalog::{Catalog, Relation, RelationKind, Schema};
use sqln::clipboard::MemoryClipboard;
use sqln::connection::Definition;
use sqln::connector::sqlite::SqliteTarget;
use sqln::editor::KeyboardMode;
use sqln::store::{Root, Scope, Store};
use sqln::ui::text;
use sqln::ui::theme::Theme;

fn database(name: &str) -> std::path::PathBuf {
    let path = temp_db!(name);
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch(
            "CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT);
             CREATE VIEW v_customers AS SELECT * FROM customers;
             INSERT INTO customers VALUES (1, 'Ana');",
        )
        .unwrap();
    path
}

struct Fixture {
    app: App,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let path = database(name);
        let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
        let app = App::new(
            Options {
                database: Some(path),
                keyboard: KeyboardMode::Conventional,
                ..Options::default()
            },
            clipboard,
            Theme::plain(),
        );
        Self { app }
    }

    fn query(&mut self, sql: &str, on: &str) {
        self.app.console_mut().editor.on_paste(sql);
        let at = sql.find(on).unwrap_or_else(|| panic!("{on} in {sql}"));
        self.app.console_mut().editor.set_cursor(Index2::new(0, at));
    }

    fn open_object(&mut self) {
        self.app.on_event(Event::Key(ctrl('w')));
        self.app.on_event(Event::Key(shift(KeyCode::Char('O'))));
    }

    fn wait_table(&mut self) -> (String, String) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            self.app.drain_events();
            if let Some(tab) = self.app.table()
                && !tab.is_busy()
                && !tab.pending
            {
                return (tab.relation.schema.clone(), tab.relation.relation.clone());
            }
            assert!(
                Instant::now() < deadline,
                "{}",
                crate::common::screen_at(&mut self.app, 100, 30)
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

#[test]
fn the_table_under_the_cursor_opens_and_the_text_stays() {
    let mut f = Fixture::new("open-object-table");
    let sql = "SELECT * FROM customers";
    f.query(sql, "customers");
    f.open_object();
    assert_eq!(f.wait_table(), ("main".to_owned(), "customers".to_owned()));
    assert_eq!(
        f.app.console().editor.text(),
        "SELECT * FROM customers",
        "opening an object does not change the editor"
    );
}

#[test]
fn a_schema_qualified_name_and_a_qualified_column_open_the_table() {
    let mut f = Fixture::new("open-object-column");
    f.query("SELECT c.id FROM main.customers c", "customers");
    f.open_object();
    assert_eq!(f.wait_table(), ("main".to_owned(), "customers".to_owned()));
    f.query("SELECT c.id FROM main.customers c", "id");
    f.open_object();
    assert_eq!(f.wait_table(), ("main".to_owned(), "customers".to_owned()));
}

#[test]
fn a_view_under_the_cursor_opens_as_a_view() {
    let mut f = Fixture::new("open-object-view");
    f.query("SELECT * FROM v_customers", "v_customers");
    f.open_object();
    assert_eq!(
        f.wait_table(),
        ("main".to_owned(), "v_customers".to_owned())
    );
    assert!(f.app.table().is_some_and(|tab| tab.is_view));
}

#[test]
fn an_unknown_name_is_refused_with_a_reason() {
    let mut f = Fixture::new("open-object-missing");
    f.query("SELECT * FROM nowhere", "nowhere");
    f.open_object();
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        f.app.drain_events();
        let shown = crate::common::screen_at(&mut f.app, 100, 30);
        if shown.contains(text::OBJECT_NOT_FOUND) {
            break;
        }
        assert!(Instant::now() < deadline, "{shown}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn the_cursor_outside_a_name_is_refused() {
    let mut f = Fixture::new("open-object-punctuation");
    f.query("SELECT 1", "1");
    f.open_object();
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        f.app.drain_events();
        let shown = crate::common::screen_at(&mut f.app, 100, 30);
        if shown.contains(text::OBJECT_NOT_NAME) {
            break;
        }
        assert!(Instant::now() < deadline, "{shown}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_cached_catalog_opens_the_object_without_a_read() {
    let base = temp_dir!("open-object-cache");
    let global = Root::global(base.join("global"));
    std::fs::create_dir_all(&global.dir).unwrap();
    let path = database("open-object-cache");
    let config = format!(
        r#"{{"version":1,"preferences":{{}},"connections":[{{"id":"g1","name":"one","kind":"sqlite","file":"{}"}}]}}"#,
        path.display()
    );
    std::fs::write(global.config_file(), config).unwrap();
    let catalog = Catalog {
        schemas: vec![Schema {
            name: "main".into(),
            relations: vec![Relation {
                name: "customers".into(),
                kind: RelationKind::Table,
                ..Relation::default()
            }],
            ..Schema::default()
        }],
        current_schema: Some("main".into()),
    };
    let definition = Definition::sqlite(SqliteTarget::new(path));
    sqln::store::catalog::save(&global, Scope::Global, "g1", &definition, &catalog).unwrap();
    let app = App::new(
        Options {
            store: Some(Store {
                global,
                project: None,
            }),
            keyboard: KeyboardMode::Conventional,
            ..Options::default()
        },
        Rc::new(RefCell::new(MemoryClipboard::default())),
        Theme::plain(),
    );
    let mut f = Fixture { app };
    f.query("SELECT * FROM customers", "customers");
    f.open_object();
    assert_eq!(
        f.wait_table(),
        ("main".to_owned(), "customers".to_owned()),
        "the cached catalog opens the object as a read does"
    );
}
