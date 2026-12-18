//! Start and configuration.

use super::*;

#[test]
fn the_connections_of_both_scopes_show_and_the_first_console_uses_the_first() {
    let (store, base) = store("p-scopes");
    let db = database(&base, "a", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "app", &db.display().to_string())],
    );
    write_config(
        store.project.as_ref().unwrap(),
        "{}",
        &[
            sqlite_entry("p1", "app", &db.display().to_string()),
            sqlite_entry("p2", "other", &db.display().to_string()),
        ],
    );
    let mut session = Session::start(&store);
    let names: Vec<_> = session
        .app
        .connections()
        .iter()
        .map(|c| c.name.clone())
        .collect();
    // A name that two scopes use shows its scope. The other name stays plain.
    assert_eq!(names, ["app (global)", "app (local)", "other"]);
    assert!(session.app.console().connection.is_some());
    session.assert_sees("app (global)");
    session.assert_sees("app (local)");
}

#[test]
fn a_connection_with_a_relative_path_uses_the_folder_of_its_scope() {
    let (store, base) = store("p-relative");
    let project_root = base.join("project");
    fs::create_dir_all(project_root.join("db")).unwrap();
    database(
        &project_root,
        "db/app",
        "CREATE TABLE t (v TEXT); INSERT INTO t VALUES ('from-project');",
    );
    write_config(
        store.project.as_ref().unwrap(),
        "{}",
        &[sqlite_entry("p1", "app", "db/app.db")],
    );
    let mut session = Session::start(&store);
    session.write("SELECT v FROM t;");
    session.press(crate::common::shift(KeyCode::F(5)));
    session.pump_sees("from-project");
}

#[test]
fn the_preferences_of_the_project_replace_only_the_values_that_it_declares() {
    let (store, _) = store("p-preferences");
    write_config(
        &store.global,
        r#"{"keyboardMode":"conventional","rowCap":3}"#,
        &[],
    );
    write_config(
        store.project.as_ref().unwrap(),
        r#"{"keyboardMode":"vim"}"#,
        &[],
    );
    let session = Session::start(&store);
    assert_eq!(
        session.app.console().editor.keyboard(),
        sqln::editor::KeyboardMode::Vim
    );
}

#[test]
fn a_row_cap_of_the_file_limits_the_result() {
    let (store, base) = global_only("p-rowcap");
    let db = database(
        &base,
        "r",
        "CREATE TABLE t (v INTEGER); INSERT INTO t VALUES (1),(2),(3),(4),(5);",
    );
    write_config(
        &store.global,
        r#"{"rowCap":2}"#,
        &[sqlite_entry("g1", "r", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.write("SELECT v FROM t;");
    session.press(crate::common::shift(KeyCode::F(5)));
    session.pump_until("the cap did not apply", |session| {
        let screen = session.screen();
        screen.contains("row cap") || screen.contains("2 rows")
    });
}

#[test]
fn a_keymap_of_the_file_changes_a_key() {
    let (store, base) = global_only("p-keymap");
    let db = database(&base, "k", "");
    write_config(
        &store.global,
        r#"{"keymap":{"conventional":{"run":["f9"]}}}"#,
        &[sqlite_entry("g1", "k", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.write("SELECT 1;");
    session.code(KeyCode::F(9));
    session.pump_until("F9 did not run", |session| {
        !session.app.console().results.is_empty()
    });
}

#[test]
fn an_invalid_file_blocks_the_databases_until_it_is_fixed_and_reloaded() {
    let (store, base) = global_only("p-invalid");
    let db = database(&base, "i", "");
    fs::create_dir_all(&store.global.dir).unwrap();
    fs::write(
        store.global.config_file(),
        "{\n  \"version\": 1,\n  \"connections\": [,]\n}",
    )
    .unwrap();
    let mut session = Session::start(&store);
    session.assert_sees("Invalid configuration");
    session.assert_sees("line 3, column 19");
    session.assert_sees("File: ");
    assert!(session.app.connections().is_empty());
    // The dialog closes. The hint tells how to recover.
    session.code(KeyCode::Esc);
    session.assert_sees("Ctrl+W r");
    // A connection cannot start while the error stays.
    session.press(ctrl('w'));
    session.code(KeyCode::Char('h'));
    session.code(KeyCode::Char('a'));
    assert!(session.app.form().is_none());
    session.assert_sees("configuration has an error");
    // Reload with the same error asks again.
    session.prefix('r');
    session.assert_sees("Invalid configuration");
    session.code(KeyCode::Esc);
    // The user fixes the file outside the application, then reloads.
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "fixed", &db.display().to_string())],
    );
    session.prefix('r');
    session.assert_sees("loaded again");
    let names: Vec<_> = session
        .app
        .connections()
        .iter()
        .map(|c| c.name.clone())
        .collect();
    assert_eq!(names, ["fixed"]);
    session.assert_not_sees("Ctrl+W r loads");
}

#[test]
fn after_a_failed_reload_the_open_connections_cannot_run_until_the_file_is_fixed() {
    let (store, base) = global_only("p-blocked-run");
    let db = database(&base, "b", "");
    let entry = sqlite_entry("g1", "b", &db.display().to_string());
    write_config(&store.global, "{}", std::slice::from_ref(&entry));
    let mut session = Session::start(&store);
    session.write("SELECT 7 * 6;");
    fs::write(store.global.config_file(), "{").unwrap();
    session.prefix('r');
    session.code(KeyCode::Esc);
    // The connection stays in the list, but nothing runs.
    assert_eq!(session.app.connections().len(), 1);
    session.press(crate::common::shift(KeyCode::F(5)));
    session.assert_sees("configuration has an error");
    for _ in 0..40 {
        session.app.drain_events();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(session.app.console().results.is_empty());
    assert!(!session.app.console().is_busy());
    // The table view and the catalog read stay closed too.
    session.go_to_connection("b");
    session.code(KeyCode::Char('r'));
    session.assert_sees("configuration has an error");
    // The fix opens the connection again.
    write_config(&store.global, "{}", &[entry]);
    session.prefix('r');
    session.press(crate::common::shift(KeyCode::F(5)));
    session.pump_sees("42");
}

#[test]
fn the_error_of_a_keymap_conflict_names_the_file() {
    let (store, _) = global_only("p-keymap-error");
    write_config(
        &store.global,
        r#"{"keymap":{"conventional":{"run":["f6"],"stop":["f6"]}}}"#,
        &[],
    );
    let mut session = Session::start(&store);
    session.assert_sees("Invalid configuration");
    session.assert_sees("f6");
}

#[test]
fn a_change_of_the_file_by_another_program_asks_before_it_reloads() {
    let (store, base) = global_only("p-external-config");
    let db = database(&base, "e", "");
    let path = db.display().to_string();
    write_config(&store.global, "{}", &[sqlite_entry("g1", "one", &path)]);
    let mut session = Session::start(&store);
    session.wait(1_000);
    assert!(session.app.connections().len() == 1);
    write_config(
        &store.global,
        "{}",
        &[
            sqlite_entry("g1", "one", &path),
            sqlite_entry("g2", "two", &path),
        ],
    );
    session.wait(1_000);
    session.assert_sees("Configuration changed");
    // The default answer changes nothing.
    session.code(KeyCode::Enter);
    assert_eq!(session.app.connections().len(), 1);
    // The same content does not ask again.
    session.wait(1_000);
    session.assert_not_sees("Configuration changed");
    // A new change asks again, and Reload applies it.
    write_config(
        &store.global,
        "{}",
        &[
            sqlite_entry("g1", "one", &path),
            sqlite_entry("g3", "three", &path),
        ],
    );
    session.wait(1_000);
    session.assert_sees("Configuration changed");
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    let names: Vec<_> = session
        .app
        .connections()
        .iter()
        .map(|c| c.name.clone())
        .collect();
    assert_eq!(names, ["one", "three"]);
}

#[test]
fn a_change_that_keeps_the_size_of_the_file_still_asks() {
    let (store, base) = global_only("p-external-same-size");
    let db = database(&base, "e", "");
    let path = db.display().to_string();
    write_config(&store.global, "{}", &[sqlite_entry("g1", "one", &path)]);
    let mut session = Session::start(&store);
    session.wait(1_000);
    session.wait(1_000);
    session.assert_not_sees("Configuration changed");
    let before = fs::metadata(store.global.config_file()).unwrap().len();
    write_config(&store.global, "{}", &[sqlite_entry("g1", "two", &path)]);
    assert_eq!(
        fs::metadata(store.global.config_file()).unwrap().len(),
        before
    );
    session.wait(1_000);
    session.assert_sees("Configuration changed");
}

#[test]
fn a_theme_file_written_by_another_program_asks_before_it_reloads() {
    let (store, base) = global_only("p-external-theme");
    let db = database(&base, "e", "");
    let path = db.display().to_string();
    write_config(&store.global, "{}", &[sqlite_entry("g1", "one", &path)]);
    let mut session = Session::start(&store);
    session.wait(1_000);
    session.wait(1_000);
    session.assert_not_sees("Configuration changed");
    save_theme_file(&store, "other", "Other");
    session.wait(1_000);
    session.assert_sees("Configuration changed");
}

#[test]
fn a_reload_does_not_change_a_connection_with_an_open_transaction() {
    let (store, base) = global_only("p-reload-active");
    let db = database(&base, "a", "CREATE TABLE t (v INTEGER);");
    let path = db.display().to_string();
    write_config(&store.global, "{}", &[sqlite_entry("g1", "one", &path)]);
    let mut session = Session::start(&store);
    // A manual transaction keeps the session open.
    session.open_transaction("INSERT INTO t VALUES (1);");
    // The file now has no connection, and the reload leaves the active one.
    write_config(&store.global, "{}", &[]);
    session.prefix('r');
    assert_eq!(
        session.app.connections().len(),
        1,
        "an active connection stays"
    );
    assert!(session.app.console().in_transaction());
}

#[test]
fn a_connection_that_leaves_the_file_leaves_the_application_when_it_is_idle() {
    let (store, base) = global_only("p-reload-remove");
    let db = database(&base, "a", "");
    let path = db.display().to_string();
    write_config(
        &store.global,
        "{}",
        &[
            sqlite_entry("g1", "one", &path),
            sqlite_entry("g2", "two", &path),
        ],
    );
    let mut session = Session::start(&store);
    write_config(&store.global, "{}", &[sqlite_entry("g1", "one", &path)]);
    session.prefix('r');
    let names: Vec<_> = session
        .app
        .connections()
        .iter()
        .map(|c| c.name.clone())
        .collect();
    assert_eq!(names, ["one"]);
}

#[test]
fn a_project_is_offered_and_created_on_request() {
    let (store, base) = global_only("p-offer");
    let folder = base.join("work");
    fs::create_dir_all(&folder).unwrap();
    let options = Options {
        store: Some(store.clone()),
        offer_project: Some(folder.clone()),
        ..Options::default()
    };
    let mut session = Session::with(options);
    session.assert_sees("Create project");
    // The first option never creates a folder.
    assert!(!folder.join(".sqln").exists());
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    assert!(folder.join(".sqln").is_dir());
    assert_eq!(
        fs::read_to_string(folder.join(".sqln/.gitignore")).unwrap(),
        "workspace.json\nlocks/\n*.tmp\n"
    );
    assert!(!folder.join(".git").exists());
}

#[test]
fn declining_the_project_keeps_the_global_scope_only() {
    let (store, base) = global_only("p-decline");
    let folder = base.join("work");
    fs::create_dir_all(&folder).unwrap();
    let options = Options {
        store: Some(store),
        offer_project: Some(folder.clone()),
        ..Options::default()
    };
    let mut session = Session::with(options);
    session.code(KeyCode::Enter);
    assert!(!folder.join(".sqln").exists());
    // The form offers no project scope.
    session.press(ctrl('w'));
    session.code(KeyCode::Char('h'));
    session.code(KeyCode::Char('a'));
    session.assert_not_sees("Scope");
}

fn two_connections(name: &str) -> (Store, PathBuf) {
    let (store, base) = global_only(name);
    let db = database(&base, "a", "");
    let file = db.display().to_string();
    write_config(
        &store.global,
        "{}",
        &[
            sqlite_entry("g1", "first", &file),
            sqlite_entry("g2", "second", &file),
        ],
    );
    (store, base)
}

fn named(store: &Store, id: &str) -> Options {
    Options {
        store: Some(store.clone()),
        start_connection: Some(ConnectionKey {
            scope: Scope::Global,
            id: id.to_owned(),
        }),
        ..Options::default()
    }
}

#[test]
fn a_named_connection_gets_the_focus_after_the_tabs_come_back() {
    let (store, _) = two_connections("p-named");
    let mut session = Session::with(named(&store, "g2"));
    let second = session.app.connections()[1].id;
    assert_eq!(session.app.console().connection, Some(second));
    assert_eq!(session.app.consoles().len(), 1);
    session.write("SELECT 'kept';");
    session.quit();
    drop(session);
    // The tab of the second connection comes back, and the first connection gets a
    // new console.
    let session = Session::with(named(&store, "g1"));
    let first = session.app.connections()[0].id;
    assert_eq!(session.app.console().connection, Some(first));
    assert_eq!(session.app.consoles().len(), 2);
}

#[test]
fn a_named_connection_gives_its_dialect_to_the_first_console() {
    let (store, base) = global_only("p-named-dialect");
    let db = database(&base, "a", "");
    write_config(
        &store.global,
        "{}",
        &[
            sqlite_entry("g1", "local", &db.display().to_string()),
            r#"{"id":"g2","name":"prod","kind":"postgres","host":"h","database":"d","username":"u"}"#
                .to_owned(),
        ],
    );
    let session = Session::with(named(&store, "g2"));
    let prod = session.app.connections()[1].id;
    assert_eq!(session.app.console().connection, Some(prod));
    // The splitter of the editor must keep a `$$` body whole.
    assert_eq!(
        session.app.console().editor.dialect(),
        sqln::sql::Dialect::Postgres
    );
}

#[test]
fn a_script_with_a_named_connection_asks_no_connection() {
    let (store, base) = two_connections("p-named-script");
    let script = base.join("report.sql");
    fs::write(&script, "SELECT 1;").unwrap();
    let mut options = named(&store, "g2");
    options.script = Some(script);
    let mut session = Session::with(options);
    session.assert_sees(sqln::ui::text::OPTION_SQL_FILE_COPY);
}

#[test]
fn a_start_with_read_only_protects_the_connection_and_saves_nothing_of_it() {
    let (store, base) = global_only("p-start-read-only");
    let db = database(
        &base,
        "r",
        "CREATE TABLE items(id INTEGER PRIMARY KEY, name TEXT); INSERT INTO items VALUES (1, 'a');",
    );
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "shop", &db.display().to_string())],
    );
    let mut options = named(&store, "g1");
    options.start_read_only = true;
    let mut session = Session::with(options);
    session.assert_sees_wrapped(&sqln::ui::text::session_read_only("shop"));
    // A save of the form and a reload write no `readOnly`, and the rule stays.
    session.go_to_connection("shop");
    session.code(KeyCode::Char('e'));
    erase_name(&mut session);
    session.write("store");
    session.press_form_button(Field::Save);
    assert!(session.app.form().is_none(), "{}", session.screen());
    session.prefix('r');
    let saved = config::load(&store).config.unwrap();
    assert_eq!(saved.connections[0].definition.name, "store");
    assert!(!saved.connections[0].definition.read_only);

    crate::common::open_table(&mut session.app, 0, "items");
    session.pump_sees("1 row loaded");
    // F2 during the count shows the busy text, not the refusal.
    session.pump_until("the table load did not end", |session| {
        session.app.table().is_some_and(|tab| !tab.is_busy())
    });
    session.code(KeyCode::Right);
    session.code(KeyCode::F(2));
    session.assert_sees_wrapped(sqln::ui::text::EDIT_UNAVAILABLE);
    session.prefix('p');
    session.write("DELETE FROM items");
    session.code(KeyCode::F(5));
    session.pump_sees("attempt to write a readonly database");
    let rows: i64 = rusqlite::Connection::open(&db)
        .unwrap()
        .query_row("SELECT count(*) FROM items", [], |row| row.get(0))
        .unwrap();
    assert_eq!(rows, 1);
}

#[test]
fn the_demo_opens_the_shop_database_with_a_guide_and_saves_no_connection() {
    let (store, _) = global_only("p-demo");
    let path = store.global.dir.join("demo.db");
    sqln::app::demo::create(&path).unwrap();
    let mut session = Session::with(Options {
        store: Some(store.clone()),
        database: Some(path.clone()),
        session_target: true,
        demo: true,
        ..Options::default()
    });

    let guide = session.app.console().editor.text();
    assert!(guide.contains("press F5 to run it"), "{guide}");
    assert!(guide.contains("press F to open the customer"), "{guide}");
    assert!(session.app.console().results.is_empty(), "nothing runs");
    session.assert_sees("demo");

    session.press(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL));
    session.pump_sees("revenue");
    session.wait(500);
    let saved = sqln::store::config::load(&store).config.unwrap();
    assert!(
        saved.connections.is_empty(),
        "the demo connection lasts for the session"
    );

    // A second start reuses the file and its changes.
    let rows = rusqlite::Connection::open(&path)
        .unwrap()
        .query_row("SELECT count(*) FROM orders", [], |row| {
            row.get::<_, i64>(0)
        })
        .unwrap();
    assert_eq!(rows, 2000);
    sqln::app::demo::create(&path).unwrap();
}
