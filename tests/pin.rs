// The `pinSessions` preference: a console pins its session when it receives a connection,
// and the pool keeps one place free.

use std::fs;

use crate::common::{Drive, TestApp, screen_at, select_row, shift, temp_dir};
use crossterm::event::KeyCode;
use sqln::app::Options;
use sqln::navigator::RowKind;
use sqln::store::{Root, Store};
use sqln::ui::text;

/// Opens a saved SQLite connection `db` with a pool of `limit` and the preference.
fn session(name: &str, limit: usize, pin: bool) -> TestApp {
    let base = temp_dir!(name);
    let global = Root::global(base.join("global"));
    fs::create_dir_all(&global.dir).unwrap();
    let path = base.join("db.db");
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch("CREATE TABLE t(id INTEGER)")
        .unwrap();
    let config = format!(
        r#"{{"version":1,"preferences":{{"pinSessions":{pin}}},"connections":[{{"id":"db","name":"db","kind":"sqlite","file":"{}","pool":{{"maxConnections":{limit}}}}}]}}"#,
        path.display()
    );
    fs::write(global.config_file(), config).unwrap();
    TestApp::new(Options {
        store: Some(Store {
            global,
            project: None,
        }),
        ..Options::default()
    })
}

/// Opens a new console of the connection.
fn open_console(s: &mut TestApp) {
    select_row(&mut s.app, 0, &[RowKind::Connection], "db");
    s.code(KeyCode::Char('n'));
    s.code(KeyCode::Enter);
}

/// Runs `sql` in the console on screen.
fn run(s: &mut TestApp, sql: &str) {
    s.prefix('k');
    s.paste(sql);
    s.press(shift(KeyCode::F(5)));
    s.pump_until(|s| !s.app.console().is_busy() && !s.app.console().results.is_empty());
}

#[test]
fn the_preference_pins_new_consoles_and_keeps_one_place_of_the_pool_free() {
    let mut s = session("pin-default", 3, true);
    for _ in 0..3 {
        open_console(&mut s);
    }
    let pinned: Vec<bool> = s
        .app
        .consoles()
        .iter()
        .filter(|console| console.connection.is_some())
        .map(|console| console.pinned)
        .collect();
    assert!(pinned.len() >= 3, "{pinned:?}");
    assert_eq!(pinned[..2], [true, true]);
    assert!(pinned[2..].iter().all(|pinned| !pinned), "{pinned:?}");
    assert!(s.app.console().pin_missed);
    run(&mut s, "SELECT 1");
    let screen = screen_at(&mut s.app, 200, 24);
    assert!(screen.contains(text::PIN_DEFAULT_FULL), "{screen}");
    // The message comes once.
    assert!(!s.app.console().pin_missed);
}

#[test]
fn a_pool_of_one_never_pins_and_says_nothing() {
    let mut s = session("pin-default-one", 1, true);
    open_console(&mut s);
    assert!(!s.app.console().pinned);
    assert!(!s.app.console().pin_missed);
    run(&mut s, "SELECT 1");
    let screen = screen_at(&mut s.app, 200, 24);
    assert!(!screen.contains(text::PIN_DEFAULT_FULL), "{screen}");
}

#[test]
fn without_the_preference_a_console_does_not_pin() {
    let mut s = session("pin-default-off", 3, false);
    open_console(&mut s);
    assert!(!s.app.console().pinned);
}

#[test]
fn a_temporary_table_without_a_pin_says_once_that_the_session_does_not_stay() {
    let mut s = session("session-hint", 3, false);
    open_console(&mut s);
    run(&mut s, "CREATE TEMP TABLE scratch(a INTEGER);\nSELECT 1;");
    let screen = screen_at(&mut s.app, 200, 24);
    assert!(screen.contains(text::SESSION_STATE_HINT), "{screen}");
    // The message comes once.
    assert!(s.app.console().session_hinted);
}

#[test]
fn the_missed_pin_note_comes_first_and_the_session_note_waits_for_a_later_run() {
    let mut s = session("pin-default-both", 3, true);
    for _ in 0..3 {
        open_console(&mut s);
    }
    assert!(s.app.console().pin_missed);
    run(&mut s, "CREATE TEMP TABLE scratch(a INTEGER);\nSELECT 1;");
    let screen = screen_at(&mut s.app, 200, 24);
    assert!(screen.contains(text::PIN_DEFAULT_FULL), "{screen}");
    assert!(!s.app.console().session_hinted);
    run(&mut s, "CREATE TEMP TABLE other(a INTEGER);\nSELECT 1;");
    let screen = screen_at(&mut s.app, 200, 24);
    assert!(screen.contains(text::SESSION_STATE_HINT), "{screen}");
    assert!(s.app.console().session_hinted);
}

#[test]
fn a_pinned_console_keeps_its_session_and_gets_no_hint() {
    let mut s = session("session-hint-pinned", 3, true);
    open_console(&mut s);
    assert!(s.app.console().pinned);
    run(&mut s, "CREATE TEMP TABLE scratch(a INTEGER);\nSELECT 1;");
    let screen = screen_at(&mut s.app, 200, 24);
    assert!(!screen.contains(text::SESSION_STATE_HINT), "{screen}");
}
