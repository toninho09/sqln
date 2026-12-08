//! Opening a file.

use super::*;

#[test]
fn a_missing_file_asks_first_and_cancel_is_the_default() {
    let path = temp_db!("create-cancel");
    let mut f = Fixture::at(&path, KeyboardMode::Conventional, Settings::default());
    f.assert_sees("Create it?");
    f.press(key(KeyCode::Enter));
    assert!(!path.exists());
    f.write("SELECT 1;");
    f.press(key(KeyCode::F(5)));
    f.assert_sees("No database");
}

#[test]
fn escape_also_keeps_the_file_absent() {
    let path = temp_db!("create-escape");
    let mut f = Fixture::at(&path, KeyboardMode::Conventional, Settings::default());
    f.press(key(KeyCode::Esc));
    assert!(!path.exists());
}

#[test]
fn an_explicit_choice_creates_the_file() {
    let path = temp_db!("create-yes");
    let mut f = Fixture::at(&path, KeyboardMode::Conventional, Settings::default());
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Enter));
    f.run_script("CREATE TABLE t(a);");
    assert!(path.exists());
    assert_eq!(f.file_query("SELECT count(*) FROM sqlite_schema"), 1);
}

#[test]
fn a_memory_path_opens_one_in_memory_database() {
    let mut f = Fixture::at(
        Path::new(":memory:"),
        KeyboardMode::Conventional,
        Settings::default(),
    );
    f.assert_sees(":memory:");
    // The pool holds exactly one place, because a second session starts empty.
    f.assert_sees("Pool 0/1");
    f.run_script("CREATE TABLE demo (id INTEGER PRIMARY KEY, value TEXT);");
    f.run_script("INSERT INTO demo VALUES (1, 'kept');");
    f.run_script("SELECT value FROM demo;");
    f.assert_sees("kept");
}

#[test]
fn the_start_opens_no_connection() {
    let mut f = Fixture::new("no-connection");
    f.assert_sees("Pool 0/5");
}

#[test]
fn a_long_file_name_leaves_the_state_visible() {
    let name =
        "a-very-long-database-file-name-that-does-not-fit-on-the-top-row-of-the-screen-at-all";
    let mut f = Fixture::new(name);
    let screen = f.screen();
    let status = screen.lines().rev().nth(1).unwrap();
    assert!(status.contains('…'), "{status}");
    assert!(status.contains("Auto · No transaction · Idle"), "{status}");
    assert!(status.contains("Pool 0/5"), "{status}");
}
