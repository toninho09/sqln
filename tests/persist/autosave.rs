//! Autosave.

use super::*;

#[test]
fn an_edit_creates_the_files_after_500_ms_and_an_empty_console_creates_none() {
    let (store, base) = global_only("p-autosave");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.wait(0);
    session.wait(2_000);
    assert!(
        consoles_in(&store.global, Scope::Global).is_empty(),
        "no edit, no file"
    );
    session.write("SELECT 1;");
    session.wait(0);
    session.wait(499);
    assert!(
        consoles_in(&store.global, Scope::Global).is_empty(),
        "before 500 ms"
    );
    session.wait(1);
    let saved = consoles_in(&store.global, Scope::Global);
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].meta.name, "console-1");
    assert_eq!(saved[0].meta.connection_id, "g1");
    assert_eq!(saved[0].meta.connection_scope, Scope::Global);
    assert_eq!(text_of(&store.global, &saved[0].meta.id), "SELECT 1;");
}

#[test]
fn each_edit_restarts_the_wait() {
    let (store, base) = global_only("p-restart");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.write("SELECT");
    session.wait(0);
    session.wait(400);
    session.write(" 1;");
    session.wait(0);
    session.wait(400);
    // 800 ms after the first edit, but 400 ms after the last one.
    assert!(consoles_in(&store.global, Scope::Global).is_empty());
    session.wait(100);
    assert_eq!(consoles_in(&store.global, Scope::Global).len(), 1);
}

#[test]
fn a_console_of_a_project_connection_saves_in_the_project() {
    let (store, base) = store("p-project-console");
    let db = database(&base, "s", "");
    write_config(
        store.project.as_ref().unwrap(),
        "{}",
        &[sqlite_entry("p1", "proj", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.type_and_save("SELECT 1;");
    assert_eq!(
        consoles_in(store.project.as_ref().unwrap(), Scope::Project).len(),
        1
    );
    assert!(consoles_in(&store.global, Scope::Global).is_empty());
}

#[test]
fn ctrl_s_writes_at_once() {
    let (store, base) = global_only("p-ctrl-s");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.write("SELECT 1;");
    session.press(ctrl('s'));
    session.assert_sees("Saved.");
    assert_eq!(consoles_in(&store.global, Scope::Global).len(), 1);
}

#[test]
fn ctrl_s_in_an_empty_console_has_nothing_to_save() {
    let (store, base) = global_only("p-ctrl-s-empty");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.press(ctrl('s'));
    session.assert_sees("no text to save");
    assert!(consoles_in(&store.global, Scope::Global).is_empty());
}

#[test]
fn closing_a_console_writes_the_pending_text() {
    let (store, base) = global_only("p-close-flush");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.write("SELECT 1;");
    session.prefix('c');
    // The close of the only console quits. The text is on disk before that.
    let saved = consoles_in(&store.global, Scope::Global);
    assert_eq!(saved.len(), 1);
    assert_eq!(text_of(&store.global, &saved[0].meta.id), "SELECT 1;");
}

#[test]
fn quitting_writes_the_pending_text_and_the_cursor() {
    let (store, base) = global_only("p-quit");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.write("SELECT 1;\nSELECT 2;");
    session.quit();
    let saved = consoles_in(&store.global, Scope::Global);
    assert_eq!(
        text_of(&store.global, &saved[0].meta.id),
        "SELECT 1;\nSELECT 2;"
    );
    let state = sqln::store::workspace::load(&store.global);
    let cursor = state.consoles[&saved[0].meta.id].cursor;
    assert_eq!((cursor.row, cursor.col), (1, 9));
}

#[test]
fn a_new_console_takes_the_lowest_free_name_after_a_restart() {
    let (store, base) = global_only("p-names");
    let db = database(&base, "s", "");
    let preferences = r#"{"reopenTabs":false}"#;
    write_config(
        &store.global,
        preferences,
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    let mut first = Session::start(&store);
    first.type_and_save("SELECT 1;");
    first.quit();
    drop(first);
    let mut second = Session::start(&store);
    assert_eq!(second.names(), ["console-2"], "console-1 is saved");
    second.type_and_save("SELECT 2;");
    let mut names: Vec<_> = consoles_in(&store.global, Scope::Global)
        .into_iter()
        .map(|entry| entry.meta.name)
        .collect();
    names.sort();
    assert_eq!(names, ["console-1", "console-2"]);
}

#[test]
fn the_alert_of_a_failed_write_stays_while_the_failure_lasts() {
    let (store, base) = global_only("p-failure-stays");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    fs::write(store.global.dir.join("consoles"), "x").unwrap();
    let mut session = Session::start(&store);
    session.type_and_save("SELECT 1;");
    // Each new attempt fails again, so 30 s do not end the alert.
    for _ in 0..15 {
        session.wait(2_000);
        session.assert_sees("Cannot save");
    }
    // The next attempt writes the text, and the alert has no new failure.
    fs::remove_file(store.global.dir.join("consoles")).unwrap();
    session.wait(5_000);
    session.wait(8_000);
    session.assert_not_sees("Cannot save");
}

#[test]
fn a_failed_write_keeps_the_text_shows_an_alert_and_blocks_the_close_until_confirmed() {
    let (store, base) = global_only("p-failure");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    // A file in the place of the folder makes the write fail.
    fs::write(store.global.dir.join("consoles"), "x").unwrap();
    let mut session = Session::start(&store);
    session.type_and_save("SELECT 1;");
    session.assert_sees("Cannot save");
    session.assert_sees("console-1 !");
    assert_eq!(session.text(), "SELECT 1;");
    // The close asks. Cancel keeps the console.
    session.prefix('c');
    session.assert_sees("Text not saved");
    session.code(KeyCode::Enter);
    assert_eq!(session.names(), ["console-1"]);
    // The problem goes away, and Ctrl+S saves.
    fs::remove_file(store.global.dir.join("consoles")).unwrap();
    session.press(ctrl('s'));
    session.assert_sees("Saved.");
    session.assert_not_sees("console-1 !");
    assert_eq!(consoles_in(&store.global, Scope::Global).len(), 1);
}

#[test]
fn closing_without_saving_after_a_failure_drops_only_the_unsaved_text() {
    let (store, base) = global_only("p-failure-discard");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    fs::write(store.global.dir.join("consoles"), "x").unwrap();
    let mut session = Session::start(&store);
    session.type_and_save("SELECT 1;");
    session.prefix('q');
    session.assert_sees("Text not saved");
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    assert!(session.app.should_quit());
}

#[test]
fn a_failed_write_never_blocks_a_run() {
    let (store, base) = global_only("p-failure-run");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    fs::write(store.global.dir.join("consoles"), "x").unwrap();
    let mut session = Session::start(&store);
    session.type_and_save("SELECT 41 + 1;");
    session.press(crate::common::shift(KeyCode::F(5)));
    session.pump_sees("42");
}

#[test]
fn an_unbound_console_with_text_asks_before_it_closes() {
    let (store, _) = global_only("p-unbound");
    let mut session = Session::start(&store);
    session.write("SELECT 1;");
    session.prefix('c');
    session.assert_sees("Text not saved");
    session.assert_sees("no connection");
    session.code(KeyCode::Enter);
    assert!(!session.app.should_quit());
}

#[test]
fn an_empty_unbound_console_closes_without_a_question() {
    let (store, _) = global_only("p-unbound-empty");
    let mut session = Session::start(&store);
    session.prefix('c');
    assert!(session.app.home());
}

#[test]
fn a_crlf_file_keeps_its_line_ending_after_an_edit() {
    let (store, base) = global_only("p-crlf");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    let root = &store.global;
    scripts::create(
        root,
        &ScriptMeta::new("s1".into(), "old".into(), "g1".into(), Scope::Global),
        "SELECT 1;\r\nSELECT 2;",
    )
    .unwrap();
    let mut session = Session::start(&store);
    session.go_to_connection("s");
    session.code(KeyCode::Char('n'));
    session.assert_sees("Consoles of s");
    session.code(KeyCode::Down);
    session.code(KeyCode::Enter);
    assert_eq!(session.text(), "SELECT 1;\nSELECT 2;");
    session.code(KeyCode::Down);
    session.code(KeyCode::End);
    session.write("\nSELECT 3;");
    session.wait(0);
    session.wait(500);
    assert_eq!(text_of(root, "s1"), "SELECT 1;\r\nSELECT 2;\r\nSELECT 3;");
}
