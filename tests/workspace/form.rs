//! The connection form.

use super::*;

#[test]
fn the_form_adds_a_connection_and_its_console_reads_the_file() {
    let mut f = Fixture::new("form-first", "");
    let path = database(
        "form-added",
        "CREATE TABLE t(a); INSERT INTO t VALUES (41);",
    );
    f.fill_sqlite("added", &path);
    f.save();
    assert!(f.app.form().is_none());
    f.assert_sees("▸ added");
    f.assert_sees("Pool 0/5");
    f.code(KeyCode::Char('n'));
    f.run("SELECT a + 1 AS b FROM t;");
    f.assert_sees("42");
}

#[test]
fn the_first_connection_of_an_empty_start_uses_the_empty_console() {
    let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
    let app = App::new(Options::default(), clipboard, Theme::plain());
    let mut f = Fixture {
        app,
        paths: Vec::new(),
    };
    f.assert_sees("No connections");
    f.code(KeyCode::F(5));
    f.assert_sees("No database.");

    let path = database("form-empty", "");
    f.fill_sqlite("first", &path);
    f.save();
    f.code(KeyCode::Enter);
    assert_eq!(f.app.consoles().len(), 1);
    f.run("SELECT 7 AS seven;");
    f.assert_sees("seven");
}

#[test]
fn the_form_refuses_a_missing_name_and_a_repeated_name() {
    let mut f = Fixture::new("Form-Names", "");
    let path = database("form-names-2", "");
    f.fill_sqlite("", &path);
    f.save();
    f.assert_sees("The connection needs a name.");
    f.focus_form(Field::Name);
    f.type_text("FORM-NAMES.DB");
    f.save();
    f.assert_sees("Another connection has this name.");
    assert_eq!(f.app.connections().len(), 1);
    f.code(KeyCode::Esc);
    assert!(f.app.form().is_none());
    assert_eq!(f.app.connections().len(), 1);
}

#[test]
fn a_new_file_needs_an_explicit_answer() {
    let mut f = Fixture::new("form-create", "");
    let path = temp_db!("form-created-file");
    f.fill_sqlite("created", &path);
    f.save();
    f.assert_sees("Create it?");
    f.code(KeyCode::Enter);
    assert!(f.app.form().is_some(), "the cancel keeps the form");
    assert_eq!(f.app.connections().len(), 1);
    assert!(!path.exists());

    f.save();
    f.code(KeyCode::Tab);
    f.code(KeyCode::Enter);
    assert_eq!(f.app.connections().len(), 2);
    f.code(KeyCode::Char('n'));
    f.run("CREATE TABLE t(a);");
    assert!(path.exists());
}

#[test]
fn the_memory_form_saves_one_in_memory_connection() {
    let mut f = Fixture::new("form-memory", "");
    f.fill_sqlite("memory", Path::new(":memory:"));
    f.save();
    f.assert_sees("memory");
    assert_eq!(f.app.connections().len(), 2);
}

#[test]
fn the_test_button_reports_the_answer_of_the_connection() {
    let mut f = Fixture::new("form-test", "");
    let path = database("form-tested", "");
    f.fill_sqlite("tested", &path);
    f.focus_form(Field::Test);
    f.code(KeyCode::Enter);
    f.pump_sees("The connection works.");

    let missing = temp_db!("form-missing-file");
    f.focus_form(Field::File);
    for _ in 0..path.to_str().unwrap().chars().count() {
        f.code(KeyCode::Backspace);
    }
    f.write(missing.to_str().unwrap());
    f.focus_form(Field::Test);
    f.code(KeyCode::Enter);
    f.assert_sees("The file does not exist.");
    assert!(!missing.exists(), "the test does not create the file");
}

#[test]
fn a_failed_network_test_keeps_the_password_out_of_the_screen() {
    let mut f = Fixture::new("form-network", "");
    f.navigator();
    f.code(KeyCode::Char('a'));
    f.code(KeyCode::Tab);
    f.type_text("remote");
    f.focus_form(Field::Host);
    f.type_text("127.0.0.1");
    f.focus_form(Field::Port);
    f.type_text("1");
    f.focus_form(Field::User);
    f.type_text("reader");
    f.focus_form(Field::Password);
    f.type_text("hunter2-secret");
    f.assert_sees("••••••••••••••");
    f.focus_form(Field::Test);
    f.code(KeyCode::Enter);
    f.pump_until(|f| f.app.form().unwrap().test.is_none());
    f.assert_not_sees("hunter2-secret");
    f.assert_not_sees("The connection works.");
}

#[test]
fn the_form_starts_with_automatic_tls_and_cycles_the_three_values() {
    use sqln::form::TlsChoice;
    let mut f = Fixture::new("form-tls", "");
    f.navigator();
    f.code(KeyCode::Char('a'));
    assert_eq!(f.app.form().unwrap().tls, TlsChoice::Auto);
    f.focus_form(Field::Host);
    f.type_text("db.example.test");
    assert_eq!(
        f.app.form().unwrap().tls,
        TlsChoice::Auto,
        "the address does not change the choice"
    );

    f.focus_form(Field::Tls);
    f.assert_sees("Automatic");
    f.code(KeyCode::Right);
    assert_eq!(f.app.form().unwrap().tls, TlsChoice::Verify);
    f.code(KeyCode::Right);
    assert_eq!(f.app.form().unwrap().tls, TlsChoice::Off);
    f.code(KeyCode::Right);
    assert_eq!(f.app.form().unwrap().tls, TlsChoice::Auto);
    f.code(KeyCode::Left);
    assert_eq!(f.app.form().unwrap().tls, TlsChoice::Off);
}

#[test]
fn automatic_tls_with_a_ca_file_names_the_verify_value() {
    let mut f = Fixture::new("form-tls-files", "");
    f.navigator();
    f.code(KeyCode::Char('a'));
    f.focus_form(Field::Name);
    f.type_text("files");
    f.focus_form(Field::Host);
    f.type_text("db.example.test");
    f.focus_form(Field::User);
    f.type_text("reader");
    f.focus_form(Field::CaFile);
    f.type_text("/c/ca.pem");
    let error = f.app.form().unwrap().definition().unwrap_err();
    assert_eq!(error.field, Field::Tls);
    assert!(
        error.message.contains("Verify the certificate"),
        "{}",
        error.message
    );
}

#[test]
fn a_connection_text_with_a_password_never_shows_it() {
    let mut f = Fixture::new("form-uri", "");
    f.navigator();
    f.code(KeyCode::Char('a'));
    f.code(KeyCode::Tab);
    f.type_text("by-uri");
    f.focus_form(Field::Entry);
    f.code(KeyCode::Right);
    f.focus_form(Field::Uri);
    f.write("postgres://reader:hunter2-secret@db.example.test:5439/sales?sslmode=nonsense");
    f.assert_not_sees("hunter2");
    f.code(KeyCode::Home);
    f.assert_sees("reader:••••••••••••••@db.ex");
    f.code(KeyCode::End);
    f.save();
    f.assert_sees("can fall back");
    f.assert_not_sees("hunter2");
    assert!(f.app.form().is_some());

    f.focus_form(Field::Uri);
    for _ in 0.."nonsense".len() {
        f.code(KeyCode::Backspace);
    }
    f.type_text("verify-full");
    f.save();
    assert!(f.app.form().is_none(), "{}", f.screen());
    f.assert_sees("by-uri");
    f.assert_not_sees("hunter2");
}

#[test]
fn a_password_stays_hidden_while_the_user_types_the_connection_text() {
    let mut f = Fixture::new("form-uri-typing", "");
    f.navigator();
    f.code(KeyCode::Char('a'));
    f.focus_form(Field::Entry);
    f.code(KeyCode::Right);
    f.focus_form(Field::Uri);
    f.type_text("postgres://reader:hunter2");
    f.assert_not_sees("hunter2");
    f.type_text("@db.example.test/sales");
    f.assert_not_sees("hunter2");
    f.assert_sees("reader:•••••••@db.example");
}

#[test]
fn edit_changes_a_closed_connection_and_the_next_run_uses_it() {
    let first = database(
        "edit-before",
        "CREATE TABLE t(a); INSERT INTO t VALUES (1);",
    );
    let second = database("edit-after", "CREATE TABLE t(a); INSERT INTO t VALUES (2);");
    let mut f = Fixture::open(vec![first.clone()], KeyboardMode::Conventional);
    f.navigator();
    f.code(KeyCode::Char('e'));
    assert_eq!(f.app.form().unwrap().focus, Field::Name);
    f.focus_form(Field::File);
    for _ in 0..first.to_str().unwrap().chars().count() {
        f.code(KeyCode::Backspace);
    }
    f.write(second.to_str().unwrap());
    f.save();
    assert!(f.app.form().is_none(), "{}", f.screen());
    f.prefix('l');
    f.run("SELECT a + 100 AS b FROM t;");
    f.assert_sees("102");
}

#[test]
fn the_form_works_with_the_mouse() {
    let mut f = Fixture::new("form-mouse", "");
    f.navigator();
    f.code(KeyCode::Char('a'));
    f.click_text("Name");
    assert_eq!(f.app.form().unwrap().focus, Field::Name);
    f.click_text("< PostgreSQL >");
    assert_eq!(f.app.form().unwrap().kind, SourceKind::MySql);
    f.click_text("[Cancel]");
    assert!(f.app.form().is_none());
}

#[test]
fn a_click_on_a_form_text_puts_the_cursor_under_the_pointer() {
    let mut f = Fixture::new("form-text-click", "");
    f.navigator();
    f.code(KeyCode::Char('a'));
    f.focus_form(Field::Name);
    f.paste("日本ab");
    // The screen text has one symbol per cell, so a wide character comes with a space.
    let (column, row) = f.locate("日 本 ab");
    f.focus_form(Field::Kind);
    // A click on the right half of `本` and on `b` of a field without the focus.
    f.click(column + 3, row);
    let form = f.app.form().unwrap();
    assert_eq!((form.focus, form.cursor), (Field::Name, 1));
    f.click(column + 5, row);
    assert_eq!(f.app.form().unwrap().cursor, 3);
    // Past the end, the cursor goes to the end.
    f.click(column + 20, row);
    assert_eq!(f.app.form().unwrap().cursor, 4);
    // A password shows one mark per character.
    f.focus_form(Field::Password);
    f.paste("秘密pw");
    let (column, row) = f.locate("••••");
    f.focus_form(Field::User);
    f.click(column + 2, row);
    let form = f.app.form().unwrap();
    assert_eq!((form.focus, form.cursor), (Field::Password, 2));
}

#[test]
fn a_click_on_the_connection_text_puts_the_cursor_around_the_hidden_password() {
    let mut f = Fixture::new("form-uri-click", "");
    f.navigator();
    f.code(KeyCode::Char('a'));
    f.focus_form(Field::Entry);
    f.code(KeyCode::Right);
    f.focus_form(Field::Uri);
    f.write("pg://ann:pw@db/x");
    f.code(KeyCode::Home);
    // Each hidden character keeps one mark, so a column still names one character.
    let (column, row) = f.locate("pg://ann:••@db/x");
    f.click(column + 6, row);
    assert_eq!(f.app.form().unwrap().cursor, 6);
    f.click(column + 13, row);
    assert_eq!(f.app.form().unwrap().cursor, 13);
    f.type_text("Z");
    assert_eq!(f.app.form().unwrap().text(Field::Uri), "pg://ann:pw@dZb/x");
}

#[test]
fn vim_keys_write_text_in_a_form_field_and_move_on_a_choice() {
    let path = database("form-vim", "");
    let mut f = Fixture::open(vec![path], KeyboardMode::Vim);
    f.navigator();
    f.code(KeyCode::Char('a'));
    f.code(KeyCode::Char('l'));
    assert_eq!(
        f.app.form().unwrap().kind,
        SourceKind::MySql,
        "l changes a choice"
    );
    f.code(KeyCode::Char('j'));
    assert_eq!(f.app.form().unwrap().focus, Field::Name);
    f.type_text("jkhl");
    assert_eq!(f.app.form().unwrap().text(Field::Name), "jkhl");
}
