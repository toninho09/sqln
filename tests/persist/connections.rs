//! The connection form and the files.

use super::*;

#[test]
fn a_new_connection_goes_to_the_project_file_by_default_without_a_password() {
    let (store, base) = store("p-form-save");
    let db = database(&base, "f", "");
    let mut session = Session::start(&store);
    session.press(ctrl('w'));
    session.code(KeyCode::Char('h'));
    session.code(KeyCode::Char('a'));
    session.assert_sees("Scope");
    session.assert_sees("Project");
    crate::common::select_form_kind(
        &mut session.app,
        sqln::connector::target::SourceKind::Sqlite,
    );
    session.focus_form(Field::Name);
    session.write("saved");
    session.focus_form(Field::File);
    session.write(&db.display().to_string());
    session.press_form_button(Field::Save);
    assert!(session.app.form().is_none(), "{}", session.screen());
    let text = fs::read_to_string(store.project.as_ref().unwrap().config_file()).unwrap();
    assert!(text.contains("\"name\": \"saved\""), "{text}");
    assert!(text.contains("\"kind\": \"sqlite\""), "{text}");
    assert!(!store.global.config_file().exists());
    assert!(!text.contains("password"));
}

#[test]
fn a_form_for_a_network_connection_saves_no_password_in_the_file() {
    let (store, _) = global_only("p-form-password");
    let mut session = Session::start(&store);
    session.press(ctrl('w'));
    session.code(KeyCode::Char('h'));
    session.code(KeyCode::Char('a'));
    session.focus_form(Field::Name);
    session.write("remote");
    session.focus_form(Field::Host);
    session.write("db.example.test");
    session.focus_form(Field::User);
    session.write("me");
    session.focus_form(Field::Password);
    session.write("hunter2");
    session.press_form_button(Field::Save);
    assert!(session.app.form().is_none(), "{}", session.screen());
    let text = fs::read_to_string(store.global.config_file()).unwrap();
    assert!(text.contains("\"host\": \"db.example.test\""), "{text}");
    assert!(text.contains("\"username\": \"me\""), "{text}");
    assert!(text.contains("\"credential\": \"session\""), "{text}");
    assert!(!text.contains("hunter2"), "{text}");
    // The password stays in memory for the session.
    let definition = session.app.connections()[0].definition.as_ref().unwrap();
    assert!(format!("{definition:?}").contains("Secret(***)"));
}

#[test]
fn two_scopes_can_use_the_same_name_and_one_scope_cannot() {
    let (store, base) = store("p-form-names");
    let db = database(&base, "n", "");
    let path = db.display().to_string();
    write_config(
        store.project.as_ref().unwrap(),
        "{}",
        &[sqlite_entry("p1", "same", &path)],
    );
    let mut session = Session::start(&store);
    let save_sqlite = |session: &mut Session, scope_to_global: bool| {
        session.press(ctrl('w'));
        session.code(KeyCode::Char('h'));
        session.code(KeyCode::Char('a'));
        crate::common::select_form_kind(
            &mut session.app,
            sqln::connector::target::SourceKind::Sqlite,
        );
        session.focus_form(Field::Name);
        session.write("SAME");
        session.focus_form(Field::Scope);
        if scope_to_global {
            session.code(KeyCode::Right);
        }
        session.focus_form(Field::File);
        session.write(&path);
        session.press_form_button(Field::Save);
    };
    // The name is the same in the project, ignoring the case. The scope refuses it.
    save_sqlite(&mut session, false);
    session.assert_sees("Another connection has this name.");
    session.code(KeyCode::Esc);
    // The global scope accepts it, and both names show their scope.
    save_sqlite(&mut session, true);
    assert!(session.app.form().is_none(), "{}", session.screen());
    let names: Vec<_> = session
        .app
        .connections()
        .iter()
        .map(|c| c.name.clone())
        .collect();
    // The global connections come first, as in the explorer.
    assert_eq!(names, ["SAME (global)", "same (local)"]);
}

#[test]
fn removing_a_connection_removes_its_entry_and_keeps_its_scripts() {
    let (store, base) = global_only("p-remove");
    let db = database(&base, "d", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "gone", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.type_and_save("SELECT 1;");
    assert_eq!(consoles_in(&store.global, Scope::Global).len(), 1);
    // Close the console, then remove the connection.
    session.prefix('c');
    session.press(ctrl('w'));
    session.code(KeyCode::Char('h'));
    session.code(KeyCode::Delete);
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    assert!(session.app.connections().is_empty());
    let text = fs::read_to_string(store.global.config_file()).unwrap();
    assert!(!text.contains("gone"), "{text}");
    assert_eq!(
        consoles_in(&store.global, Scope::Global).len(),
        1,
        "the script stays"
    );
}

fn erase_field(session: &mut Session, characters: usize) {
    for _ in 0..characters {
        session.code(KeyCode::Backspace);
    }
}

#[test]
fn editing_a_connection_replaces_its_entry_and_keeps_its_identity_and_scripts() {
    let (store, base) = global_only("p-edit");
    let db = database(&base, "e", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "before", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.type_and_save("SELECT 1;");
    session.go_to_connection("before");
    session.code(KeyCode::Char('e'));
    erase_field(&mut session, "before".len());
    session.write("after");
    session.press_form_button(Field::Save);
    assert!(session.app.form().is_none(), "{}", session.screen());
    let text = fs::read_to_string(store.global.config_file()).unwrap();
    assert!(text.contains("\"id\": \"g1\""), "{text}");
    assert!(text.contains("\"name\": \"after\""), "{text}");
    assert!(!text.contains("before"), "{text}");
    assert_eq!(session.app.connections()[0].name, "after");
    // The script keeps pointing to the same identity.
    assert_eq!(
        consoles_in(&store.global, Scope::Global)[0]
            .meta
            .connection_id,
        "g1"
    );
}

#[test]
fn the_sql_limit_of_a_connection_saves_and_zero_means_no_limit() {
    let (store, base) = global_only("p-sql-limit");
    let db = database(&base, "e", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "one", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.go_to_connection("one");
    session.code(KeyCode::Char('e'));
    session.focus_form(Field::SqlTimeout);
    session.assert_sees("Statement (s, 0 = none)");
    erase_field(&mut session, 2);
    session.write("0");
    session.press_form_button(Field::Save);
    let text = fs::read_to_string(store.global.config_file()).unwrap();
    assert!(text.contains("\"sqlTimeoutSeconds\": null"), "{text}");
    session.prefix('r');
    let definition = session.app.connections()[0].definition.as_ref().unwrap();
    assert_eq!(definition.sql_timeout, None);
}

#[test]
fn the_idle_limit_of_a_connection_starts_at_300_and_zero_keeps_the_sessions() {
    let (store, base) = global_only("p-idle-limit");
    let db = database(&base, "e", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "one", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.go_to_connection("one");
    session.code(KeyCode::Char('e'));
    session.focus_form(Field::IdleTimeout);
    session.assert_sees("Idle limit (s, 0 = none)");
    session.assert_sees("300");
    erase_field(&mut session, 3);
    session.write("0");
    session.press_form_button(Field::Save);
    let text = fs::read_to_string(store.global.config_file()).unwrap();
    assert!(text.contains("\"idleTimeoutSeconds\": null"), "{text}");
    session.prefix('r');
    let definition = session.app.connections()[0].definition.as_ref().unwrap();
    assert_eq!(definition.idle_timeout, None);
}

#[test]
fn a_bad_sql_limit_keeps_the_form_open() {
    let (store, base) = global_only("p-sql-limit-bad");
    let db = database(&base, "e", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "one", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.go_to_connection("one");
    session.code(KeyCode::Char('e'));
    session.focus_form(Field::SqlTimeout);
    erase_field(&mut session, 2);
    session.write("abc");
    session.press_form_button(Field::Save);
    // The error opens the section of the field and puts the focus on it.
    let form = session.app.form().expect("the form stays open");
    assert_eq!(form.focus, Field::SqlTimeout);
    session.assert_sees("Statement (s, 0 = none) needs a number.");
    // The file did not change.
    assert!(
        !fs::read_to_string(store.global.config_file())
            .unwrap()
            .contains("sqlTimeoutSeconds")
    );
}

#[test]
fn a_connected_connection_can_change_its_name_and_the_file_follows() {
    let (store, base) = global_only("p-rename");
    let db = database(&base, "e", "CREATE TABLE t (v INTEGER);");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "old", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.open_transaction("INSERT INTO t VALUES (1);");
    session.go_to_connection("old");
    session.code(KeyCode::Char('e'));
    erase_field(&mut session, "old".len());
    session.write("new");
    session.press_form_button(Field::Save);
    assert!(session.app.form().is_none());
    assert_eq!(session.app.connections()[0].name, "new");
    assert!(session.app.console().in_transaction());
    let text = fs::read_to_string(store.global.config_file()).unwrap();
    assert!(
        text.contains("\"name\": \"new\"") && !text.contains("\"old\""),
        "{text}"
    );
}

#[test]
fn a_save_after_a_reload_keeps_the_change_of_another_program() {
    let (store, base) = global_only("p-merge");
    let db = database(&base, "e", "CREATE TABLE t (v INTEGER);");
    let path = db.display().to_string();
    write_config(&store.global, "{}", &[sqlite_entry("g1", "old", &path)]);
    let mut session = Session::start(&store);
    session.open_transaction("INSERT INTO t VALUES (1);");
    // Another program changes the connection in use. The reload keeps the old values
    // in memory, because the connection has a session.
    let outside =
        format!(r#"{{"id":"g1","name":"old","kind":"sqlite","file":"{path}","readOnly":true}}"#);
    write_config(&store.global, "{}", &[outside]);
    session.prefix('r');
    session.go_to_connection("old");
    session.code(KeyCode::Char('e'));
    erase_field(&mut session, "old".len());
    session.write("new");
    session.press_form_button(Field::Save);
    assert!(session.app.form().is_none(), "{}", session.screen());
    let text = fs::read_to_string(store.global.config_file()).unwrap();
    assert!(text.contains("\"name\": \"new\""), "{text}");
    assert!(text.contains("\"readOnly\": true"), "{text}");
}

#[test]
fn a_merged_save_keeps_the_permission_to_create_the_file() {
    let (store, base) = global_only("p-merge-create");
    let db = database(&base, "e", "");
    let path = db.display().to_string();
    write_config(&store.global, "{}", &[sqlite_entry("g1", "old", &path)]);
    let mut session = Session::start(&store);
    session.go_to_connection("old");
    session.code(KeyCode::Char('e'));
    // Another program changes the connection while the form is open.
    let outside =
        format!(r#"{{"id":"g1","name":"old","kind":"sqlite","file":"{path}","readOnly":true}}"#);
    write_config(&store.global, "{}", &[outside]);
    let missing = base.join("new.db").display().to_string();
    session.focus_form(Field::File);
    erase_field(&mut session, path.chars().count());
    session.write(&missing);
    session.press_form_button(Field::Save);
    // The file does not exist, so the form asks. Create is the second option.
    session.code(KeyCode::Right);
    session.code(KeyCode::Enter);
    assert!(session.app.form().is_none(), "{}", session.screen());
    let text = fs::read_to_string(store.global.config_file()).unwrap();
    assert!(text.contains("\"readOnly\": true"), "{text}");
    let definition = session.app.connections()[0].definition.clone().unwrap();
    assert!(
        matches!(definition.source, Source::Sqlite(ref target) if target.allow_create),
        "{definition:?}"
    );
}

#[test]
fn a_failed_write_of_the_configuration_keeps_the_form_open_with_the_error() {
    let (store, base) = global_only("p-save-error");
    let db = database(&base, "x", "");
    let mut session = Session::start(&store);
    // A file where the folder must be makes the write of the configuration fail.
    fs::create_dir_all(store.global.dir.parent().unwrap()).unwrap();
    fs::write(&store.global.dir, "not a folder").unwrap();
    session.press(ctrl('w'));
    session.code(KeyCode::Char('h'));
    session.code(KeyCode::Char('a'));
    session.code(KeyCode::Right);
    session.code(KeyCode::Right);
    session.code(KeyCode::Tab);
    session.write("x");
    session.code(KeyCode::Tab);
    session.write(&db.display().to_string());
    for _ in 0..7 {
        session.code(KeyCode::Tab);
    }
    session.code(KeyCode::Enter);
    assert!(session.app.connections().is_empty());
    assert!(session.app.form().is_some(), "{}", session.screen());
}
