//! Reopen of saved consoles.

use super::*;

#[test]
fn the_list_offers_the_saved_consoles_of_the_connection_and_a_new_one() {
    let (store, base) = global_only("p-list");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[
            sqlite_entry("g1", "first", &db.display().to_string()),
            sqlite_entry("g2", "second", &db.display().to_string()),
        ],
    );
    let root = &store.global;
    scripts::create(
        root,
        &ScriptMeta::new("a".into(), "investigate".into(), "g1".into(), Scope::Global),
        "SELECT 1;",
    )
    .unwrap();
    scripts::create(
        root,
        &ScriptMeta::new("b".into(), "other-db".into(), "g2".into(), Scope::Global),
        "SELECT 2;",
    )
    .unwrap();
    let mut session = Session::start(&store);
    session.go_to_connection("first");
    session.code(KeyCode::Char('n'));
    session.assert_sees("Consoles of first");
    session.assert_sees("investigate");
    session.assert_sees("+ New console");
    // Only the consoles of the selected connection appear.
    session.assert_not_sees("other-db");
}

#[test]
fn choosing_a_saved_console_opens_it_without_running_it_and_restores_the_cursor() {
    let (store, base) = global_only("p-reopen");
    let db = database(&base, "s", "CREATE TABLE t (v INTEGER);");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    let mut first = Session::start(&store);
    first.write("INSERT INTO t VALUES (1);\nSELECT 2;");
    first.code(KeyCode::Up);
    first.code(KeyCode::End);
    first.quit();
    drop(first);
    let mut second = Session::start(&store);
    second.go_to_connection("s");
    second.code(KeyCode::Char('n'));
    second.code(KeyCode::Down);
    second.code(KeyCode::Enter);
    assert_eq!(second.text(), "INSERT INTO t VALUES (1);\nSELECT 2;");
    let cursor = second.app.console().editor.cursor();
    assert_eq!((cursor.row, cursor.col), (0, 25));
    // Nothing ran.
    second.app.drain_events();
    let count: i64 = rusqlite::Connection::open(&db)
        .unwrap()
        .query_row("SELECT count(*) FROM t", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn choosing_an_open_console_selects_its_tab() {
    let (store, base) = global_only("p-reopen-open");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.type_and_save("SELECT 1;");
    session.go_to_connection("s");
    session.code(KeyCode::Char('n'));
    session.assert_sees("(open)");
    session.code(KeyCode::Down);
    session.code(KeyCode::Enter);
    assert_eq!(session.names(), ["console-1"], "no second tab");
}

#[test]
fn the_new_console_row_creates_another_console() {
    let (store, base) = global_only("p-new-row");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.type_and_save("SELECT 1;");
    session.go_to_connection("s");
    session.code(KeyCode::Char('n'));
    session.code(KeyCode::Enter);
    assert_eq!(session.names(), ["console-1", "console-2"]);
}

#[test]
fn a_connection_without_saved_consoles_creates_a_console_without_the_list() {
    let (store, base) = global_only("p-no-list");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.write("x");
    session.go_to_connection("s");
    session.code(KeyCode::Char('n'));
    session.assert_not_sees("Consoles of");
    assert_eq!(session.names().len(), 2);
}

#[test]
fn a_second_instance_cannot_open_a_console_that_the_first_uses() {
    let (store, base) = global_only("p-lock");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    let mut first = Session::start(&store);
    first.type_and_save("SELECT 1;");
    let mut second = Session::start(&store);
    second.go_to_connection("s");
    second.code(KeyCode::Char('n'));
    second.code(KeyCode::Down);
    second.code(KeyCode::Enter);
    second.assert_sees("open in another SQLN instance");
    assert_eq!(second.names().len(), 1);
    // The close of the first console frees the lock.
    first.press(ctrl('w'));
    first.code(KeyCode::Char('c'));
    first.app.shutdown();
    drop(first);
    second.code(KeyCode::Char('n'));
    second.code(KeyCode::Down);
    second.code(KeyCode::Enter);
    assert_eq!(second.text(), "SELECT 1;");
}

#[test]
fn a_console_reopens_with_the_connection_of_its_scope_when_two_names_collide() {
    let (store, base) = store("p-collide");
    let db = database(&base, "c", "");
    let path = db.display().to_string();
    write_config(&store.global, "{}", &[sqlite_entry("g1", "app", &path)]);
    write_config(
        store.project.as_ref().unwrap(),
        "{}",
        &[sqlite_entry("p1", "app", &path)],
    );
    scripts::create(
        store.project.as_ref().unwrap(),
        &ScriptMeta::new(
            "pc".into(),
            "from-project".into(),
            "p1".into(),
            Scope::Project,
        ),
        "SELECT 'project';",
    )
    .unwrap();
    let mut session = Session::start(&store);
    session.go_to_connection("app (local)");
    session.code(KeyCode::Char('n'));
    session.assert_sees("Consoles of app (local) · Project");
    session.assert_sees("from-project");
    session.code(KeyCode::Down);
    session.code(KeyCode::Enter);
    let console = session.app.console();
    let connection = session
        .app
        .connections()
        .iter()
        .find(|c| Some(c.id) == console.connection)
        .unwrap();
    assert_eq!(connection.name, "app (local)");
    // The global connection with the same name has no saved console.
    session.go_to_connection("app (global)");
    session.code(KeyCode::Char('n'));
    session.assert_not_sees("Consoles of");
}

#[test]
fn the_question_about_a_removal_names_the_file_and_the_scripts_that_stay() {
    let (store, base) = global_only("p-remove-text");
    let db = database(&base, "d", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "gone", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.go_to_connection("gone");
    session.code(KeyCode::Delete);
    session.assert_sees("Remove the definition of gone from");
    session.assert_sees_wrapped("scripts of the connection stay");
    // Cancel removes nothing.
    session.code(KeyCode::Enter);
    assert_eq!(session.app.connections().len(), 1);
    assert!(
        fs::read_to_string(store.global.config_file())
            .unwrap()
            .contains("gone")
    );
}
