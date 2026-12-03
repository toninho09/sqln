//! Scripts without a connection.

use super::*;

fn session_with_orphan(name: &str) -> (Session, Store, PathBuf) {
    let (store, base) = store(name);
    let db = database(
        &base,
        "s",
        "CREATE TABLE t (v TEXT); INSERT INTO t VALUES ('hello');",
    );
    let path = db.display().to_string();
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "global-db", &path)],
    );
    write_config(
        store.project.as_ref().unwrap(),
        "{}",
        &[sqlite_entry("p1", "project-db", &path)],
    );
    // A script of a connection that does not exist anymore.
    scripts::create(
        &store.global,
        &ScriptMeta::new(
            "orphan".into(),
            "old-report".into(),
            "removed".into(),
            Scope::Global,
        ),
        "SELECT v FROM t;",
    )
    .unwrap();
    (Session::start(&store), store, base)
}

#[test]
fn the_list_of_scripts_without_a_connection_shows_only_those_scripts() {
    let (mut session, store, _) = session_with_orphan("p-orphans");
    scripts::create(
        &store.global,
        &ScriptMeta::new(
            "fine".into(),
            "has-connection".into(),
            "g1".into(),
            Scope::Global,
        ),
        "SELECT 1;",
    )
    .unwrap();
    session.press(ctrl('w'));
    session.code(KeyCode::Char('h'));
    session.code(KeyCode::Char('s'));
    session.assert_sees("Scripts without a connection");
    session.assert_sees("old-report");
    session.assert_not_sees("has-connection");
}

#[test]
fn the_list_is_empty_when_every_script_has_a_connection() {
    let (store, base) = global_only("p-no-orphans");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.press(ctrl('w'));
    session.code(KeyCode::Char('h'));
    session.code(KeyCode::Char('s'));
    session.assert_sees("No scripts without a connection");
}

#[test]
fn an_orphan_opens_for_edit_and_saves_but_the_run_asks_for_a_connection_first() {
    let (mut session, store, _) = session_with_orphan("p-orphan-edit");
    session.press(ctrl('w'));
    session.code(KeyCode::Char('h'));
    session.code(KeyCode::Char('s'));
    session.code(KeyCode::Enter);
    assert_eq!(session.text(), "SELECT v FROM t;");
    assert!(session.app.console().connection.is_none());
    // The editor works, and the autosave keeps the script in its place.
    session.code(KeyCode::End);
    session.write(" -- edit");
    session.wait(0);
    session.wait(500);
    assert_eq!(text_of(&store.global, "orphan"), "SELECT v FROM t; -- edit");
    // The run asks for a connection. It does not run anything.
    session.press(crate::common::shift(KeyCode::F(5)));
    session.assert_sees("Choose a connection");
    assert!(session.app.console().results.is_empty());
}

#[test]
fn associating_in_the_same_scope_confirms_links_and_does_not_run() {
    let (mut session, store, _) = session_with_orphan("p-associate-same");
    session.press(ctrl('w'));
    session.code(KeyCode::Char('h'));
    session.code(KeyCode::Char('s'));
    session.code(KeyCode::Enter);
    session.press(crate::common::shift(KeyCode::F(5)));
    session.assert_sees("global-db");
    session.assert_sees("project-db");
    session.code(KeyCode::Enter); // global-db is the first row
    session.assert_sees("Associate old-report with global-db?");
    session.assert_sees("The files stay in");
    // Cancel is the default and links nothing.
    session.code(KeyCode::Enter);
    assert!(session.app.console().connection.is_none());
    session.press(crate::common::shift(KeyCode::F(5)));
    session.code(KeyCode::Enter);
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    assert!(session.app.console().connection.is_some());
    assert!(
        session.app.console().results.is_empty(),
        "the association runs no SQL"
    );
    let entry = &consoles_in(&store.global, Scope::Global)[0];
    assert_eq!(entry.meta.connection_id, "g1");
    assert_eq!(entry.meta.connection_scope, Scope::Global);
    // Now the run works.
    session.press(crate::common::shift(KeyCode::F(5)));
    session.pump_sees("hello");
}

#[test]
fn associating_with_a_connection_of_another_scope_moves_the_files() {
    let (mut session, store, _) = session_with_orphan("p-associate-move");
    let project = store.project.as_ref().unwrap();
    session.press(ctrl('w'));
    session.code(KeyCode::Char('h'));
    session.code(KeyCode::Char('s'));
    session.code(KeyCode::Enter);
    session.code(KeyCode::End);
    session.write(" -- edited");
    session.press(crate::common::shift(KeyCode::F(5)));
    session.code(KeyCode::Down); // project-db
    session.code(KeyCode::Enter);
    session.assert_sees("moves the files");
    session.assert_sees("Project scope");
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    // The pending text moved with the script. The old place has nothing left.
    assert!(consoles_in(&store.global, Scope::Global).is_empty());
    let moved = consoles_in(project, Scope::Project);
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].meta.connection_id, "p1");
    assert_eq!(moved[0].meta.connection_scope, Scope::Project);
    assert_eq!(text_of(project, "orphan"), "SELECT v FROM t; -- edited");
    // The lock moved too: another instance cannot take the script.
    assert!(scripts::lock(project, "orphan").unwrap().is_none());
    assert!(session.app.console().connection.is_some());
}

#[test]
fn a_script_of_a_removed_connection_does_not_attach_to_a_connection_with_the_same_name() {
    let (store, base) = global_only("p-no-name-match");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry(
            "new-id",
            "same-name",
            &db.display().to_string(),
        )],
    );
    scripts::create(
        &store.global,
        &ScriptMeta::new(
            "old".into(),
            "script".into(),
            "old-id".into(),
            Scope::Global,
        ),
        "SELECT 1;",
    )
    .unwrap();
    let mut session = Session::start(&store);
    session.go_to_connection("same-name");
    session.code(KeyCode::Char('n'));
    // The connection has no saved console, so no list opens. The script stays an orphan.
    session.assert_not_sees("Consoles of");
    session.press(ctrl('w'));
    session.code(KeyCode::Char('h'));
    session.code(KeyCode::Char('s'));
    session.assert_sees("script");
}

#[test]
fn removing_a_script_from_the_list_asks_and_cancel_keeps_it() {
    let (mut session, store, _) = session_with_orphan("p-delete-script");
    session.press(ctrl('w'));
    session.code(KeyCode::Char('h'));
    session.code(KeyCode::Char('s'));
    session.code(KeyCode::Delete);
    session.assert_sees("Remove console");
    session.assert_sees("cannot be undone");
    session.code(KeyCode::Enter); // Cancel
    assert_eq!(consoles_in(&store.global, Scope::Global).len(), 1);
    session.press(ctrl('w'));
    session.code(KeyCode::Char('h'));
    session.code(KeyCode::Char('s'));
    session.code(KeyCode::Delete);
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    assert!(consoles_in(&store.global, Scope::Global).is_empty());
    assert!(!script_path(&store.global, "orphan").exists());
}

#[test]
fn a_script_that_is_open_cannot_be_removed() {
    let (mut session, store, _) = session_with_orphan("p-delete-open");
    session.press(ctrl('w'));
    session.code(KeyCode::Char('h'));
    session.code(KeyCode::Char('s'));
    session.code(KeyCode::Enter);
    session.press(ctrl('w'));
    session.code(KeyCode::Char('h'));
    session.code(KeyCode::Char('s'));
    session.code(KeyCode::Delete);
    session.assert_sees("Close the console before you remove its script.");
    assert_eq!(consoles_in(&store.global, Scope::Global).len(), 1);
}
