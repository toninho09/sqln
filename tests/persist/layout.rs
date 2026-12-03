//! Layout, names, and the connection of a console.

use super::*;

#[test]
fn the_layout_of_the_session_comes_back_at_the_next_start() {
    let (store, _) = global_only("p-layout");
    let mut first = Session::start(&store);
    first.prefix('b'); // collapse the navigator
    first.quit();
    drop(first);
    let second = Session::start(&store);
    assert!(second.app.navigator().collapsed);
}

#[test]
fn old_temporary_files_go_at_the_start() {
    let (store, _) = global_only("p-tmp");
    fs::create_dir_all(store.global.consoles_dir()).unwrap();
    let old = store.global.consoles_dir().join("x.sql.tmp");
    fs::write(&old, "x").unwrap();
    let past = std::time::SystemTime::now() - Duration::from_secs(3_600);
    fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(past)
        .unwrap();
    let _session = Session::start(&store);
    assert!(!old.exists());
}

#[test]
fn a_session_without_a_store_loads_and_saves_nothing() {
    let mut session = Session::with(Options::default());
    session.write("SELECT 1;");
    session.press(ctrl('s'));
    session.assert_sees("no text to save");
    session.wait(5_000);
    assert!(!session.app.tick_at(session.now));
    // The trouble of a file is a value of the console, not of the application.
    assert!(session.app.console().file.is_none());
    let _ = file::hash(b"");
    let _ = Trouble::Changed;
}

#[test]
fn a_new_name_keeps_the_identity_the_files_and_the_connection() {
    let (store, _) = two_connections("p-rename");
    let mut session = Session::start(&store);
    session.type_and_save("SELECT 1;");
    let id = consoles_in(&store.global, Scope::Global)[0].meta.id.clone();
    session.press(ctrl('w'));
    session.code(KeyCode::Char('N'));
    session.assert_sees("Rename console");
    erase_name(&mut session);
    session.write("report");
    session.code(KeyCode::Enter);
    assert_eq!(session.app.console().name, "report");
    let saved = consoles_in(&store.global, Scope::Global);
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].meta.id, id);
    assert_eq!(saved[0].meta.name, "report");
    assert_eq!(saved[0].meta.connection_id, "g1");
    assert_eq!(text_of(&store.global, &id), "SELECT 1;");
}

#[test]
fn a_name_must_not_be_empty_or_repeated_in_the_connection() {
    let (store, _) = two_connections("p-rename-refused");
    let root = store.global.clone();
    scripts::create(
        &root,
        &ScriptMeta::new("a".into(), "Taken".into(), "g1".into(), Scope::Global),
        "",
    )
    .unwrap();
    let mut session = Session::start(&store);
    let before = session.app.console().name.clone();
    session.press(ctrl('w'));
    session.code(KeyCode::Char('N'));
    erase_name(&mut session);
    session.code(KeyCode::Enter);
    session.assert_sees("needs a name");
    session.write("taken");
    session.code(KeyCode::Enter);
    session.assert_sees("has this name");
    assert_eq!(session.app.console().name, before);
    session.code(KeyCode::Esc);
    assert_eq!(session.app.console().name, before);
}

#[test]
fn the_list_renames_a_saved_console_that_no_tab_shows() {
    let (store, _) = two_connections("p-rename-list");
    let root = store.global.clone();
    scripts::create(
        &root,
        &ScriptMeta::new("a".into(), "old-name".into(), "g1".into(), Scope::Global),
        "SELECT 2;",
    )
    .unwrap();
    let mut session = Session::start(&store);
    session.go_to_connection("first");
    session.code(KeyCode::Char('n'));
    session.assert_sees("old-name");
    session.code(KeyCode::Down);
    session.code(KeyCode::Char('r'));
    erase_name(&mut session);
    session.write("new-name");
    session.code(KeyCode::Enter);
    let saved = consoles_in(&root, Scope::Global);
    assert_eq!(saved[0].meta.name, "new-name");
    assert_eq!(text_of(&root, "a"), "SELECT 2;");
}

#[test]
fn a_change_of_connection_keeps_the_text_name_and_history_and_ends_the_results() {
    let (store, _) = two_connections("p-change");
    let mut session = Session::start(&store);
    session.type_and_save("SELECT 1;");
    run_and_wait(&mut session);
    assert!(!session.app.console().results.is_empty());
    let name = session.app.console().name.clone();
    let old = session.app.console().connection;
    let history = session.app.console().messages.id;
    session.prefix('a');
    session.assert_sees("Change connection");
    session.code(KeyCode::Enter);
    session.assert_sees("from first to second");
    session.assert_sees("runs no SQL");
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    let console = session.app.console();
    assert_ne!(console.connection, old);
    assert_eq!(console.name, name);
    assert_eq!(console.editor.text(), "SELECT 1;");
    assert!(console.results.is_empty());
    assert_eq!(console.messages.id, history);
    assert!(
        console
            .messages
            .iter()
            .any(|message| message.text.contains("SELECT 1"))
    );
    let saved = consoles_in(&store.global, Scope::Global);
    assert_eq!(saved[0].meta.connection_id, "g2");
}

#[test]
fn a_change_to_another_scope_moves_the_files_and_says_so() {
    let (store, _) = two_connections("p-change-scope");
    let mut session = Session::start(&store);
    session.type_and_save("SELECT 1;");
    session.prefix('a');
    session.code(KeyCode::Down);
    session.code(KeyCode::Enter);
    session.assert_sees("The files move to");
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    let project = store.project.as_ref().unwrap();
    assert!(consoles_in(&store.global, Scope::Global).is_empty());
    let moved = consoles_in(project, Scope::Project);
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].meta.connection_id, "p1");
    assert_eq!(text_of(project, &moved[0].meta.id), "SELECT 1;");
}

#[test]
fn a_change_of_connection_waits_for_the_end_of_a_transaction() {
    let (store, _) = two_connections("p-change-busy");
    let mut session = Session::start(&store);
    session.write("BEGIN;");
    run_and_wait(&mut session);
    let old = session.app.console().connection;
    session.prefix('a');
    session.assert_sees("End the execution and the transaction");
    assert_eq!(session.app.console().connection, old);
}

#[test]
fn a_damaged_workspace_file_warns_without_a_block() {
    let (store, base) = global_only("p-workspace");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    fs::write(store.global.workspace_file(), "{ not json").unwrap();
    let mut session = Session::start(&store);
    session.assert_sees("cannot read workspace.json");
    session.write("SELECT 1;");
    assert_eq!(session.text(), "SELECT 1;");
}

#[test]
fn a_signal_saves_the_pending_text_and_asks_nothing() {
    let (store, _) = two_connections("p-signal");
    let mut session = Session::start(&store);
    session.write("SELECT 1;");
    session.app.save_without_questions();
    let saved = consoles_in(&store.global, Scope::Global);
    assert_eq!(text_of(&store.global, &saved[0].meta.id), "SELECT 1;");
    session.assert_not_sees("Close without saving");
}

#[test]
fn a_signal_leaves_a_file_that_another_program_changed() {
    let (mut session, store, id) = session_with_saved_console("p-signal-changed");
    let path = store.global.consoles_dir().join(format!("{id}.sql"));
    fs::write(&path, "SELECT 'other program';").unwrap();
    session.wait(1_000);
    session.code(KeyCode::Esc);
    session.write("more text");
    session.app.save_without_questions();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "SELECT 'other program';"
    );
}

#[test]
fn the_close_of_a_removed_script_names_the_loss_of_the_text() {
    let (mut session, store, id) = session_with_saved_console("p-close-removed");
    fs::remove_file(script_path(&store.global, &id)).unwrap();
    session.wait(1_000);
    session.code(KeyCode::Esc);
    session.prefix('c');
    session.assert_sees("Close and discard the text");
    session.assert_not_sees("Close without saving");
}
