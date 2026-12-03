//! The paths of database files.

use super::*;

#[test]
fn the_form_saves_the_full_path_that_its_test_used() {
    let (store, _) = global_only("p-form-path");
    let (full, relative) = local_database(
        "form-full-path",
        "CREATE TABLE t (v TEXT); INSERT INTO t VALUES ('from-current');",
    );
    let mut session = Session::start(&store);
    session.fill_sqlite_form("checked", &relative);

    session.press_form_button(Field::Test);
    session.pump_sees("The connection works.");
    session.press_form_button(Field::Save);
    assert!(session.app.form().is_none(), "{}", session.screen());
    assert_eq!(saved_file(&store), full);
    assert!(!store.global.base.join(&relative).exists());

    // The saved connection opens the file of the test, and not a file of the global folder.
    session.code(KeyCode::Char('n'));
    session.write("SELECT v FROM t;");
    session.code(KeyCode::F(5));
    session.pump_sees("from-current");
}

#[test]
fn a_project_connection_also_saves_the_full_path() {
    let (store, _) = store("p-form-project-path");
    let (full, relative) = local_database("form-project-path", "CREATE TABLE t (v TEXT);");
    let mut session = Session::start(&store);
    session.fill_sqlite_form("checked", &relative);
    session.press_form_button(Field::Save);
    assert!(session.app.form().is_none(), "{}", session.screen());
    assert_eq!(saved_file(&store), full);
}

#[test]
fn a_new_file_goes_to_the_current_folder_with_its_full_path() {
    let (store, _) = global_only("p-form-new-file");
    let (full, relative) = local_database("form-new-file", "");
    fs::remove_file(&full).unwrap();
    let mut session = Session::start(&store);
    session.fill_sqlite_form("created", &relative);

    session.press_form_button(Field::Test);
    let Some(FormNote::Error(note)) = &session.app.form().unwrap().note else {
        panic!("the test must report the missing file");
    };
    assert!(note.message.contains(&full.display().to_string()), "{note}");

    session.press_form_button(Field::Save);
    session.assert_sees("Create it?");
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    assert!(session.app.form().is_none(), "{}", session.screen());
    assert_eq!(saved_file(&store), full);
}

#[test]
fn an_edit_keeps_a_relative_path_of_the_configuration() {
    let (store, _) = global_only("p-form-keep-relative");
    write_config(&store.global, "{}", &[sqlite_entry("a", "kept", "kept.db")]);
    database(&store.global.base, "kept", "CREATE TABLE t (v TEXT);");
    let mut session = Session::start(&store);
    session.go_to_connection("kept");
    session.code(KeyCode::Char('e'));
    assert_eq!(session.app.form().unwrap().text(Field::File), "kept.db");

    // The file is in the folder of the scope, and the current folder has no such file.
    session.press_form_button(Field::Test);
    session.pump_sees("The connection works.");
    session.focus_form(Field::Pool);
    session.code(KeyCode::Backspace);
    session.code(KeyCode::Char('2'));
    session.press_form_button(Field::Save);
    assert!(session.app.form().is_none(), "{}", session.screen());
    assert_eq!(saved_file(&store), PathBuf::from("kept.db"));
}

#[test]
fn a_changed_path_in_an_edit_starts_at_the_current_folder() {
    let (store, _) = global_only("p-form-change-path");
    write_config(&store.global, "{}", &[sqlite_entry("a", "moved", "old.db")]);
    database(&store.global.base, "old", "CREATE TABLE t (v TEXT);");
    let (full, relative) = local_database("form-changed-path", "CREATE TABLE t (v TEXT);");
    let mut session = Session::start(&store);
    session.go_to_connection("moved");
    session.code(KeyCode::Char('e'));
    session.focus_form(Field::File);
    for _ in "old.db".chars() {
        session.code(KeyCode::Backspace);
    }
    session.write(&relative);
    session.press_form_button(Field::Test);
    session.pump_sees("The connection works.");
    session.press_form_button(Field::Save);
    assert!(session.app.form().is_none(), "{}", session.screen());
    assert_eq!(saved_file(&store), full);
}
