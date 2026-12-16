//! The tabs of the last session.

use super::*;

#[test]
fn the_tabs_of_the_last_session_reopen_in_order_with_the_same_active_tab() {
    let (store, _) = reopening_store("p-reopen", "{}");
    let mut first = Session::start(&store);
    first.type_and_save("SELECT 1;");
    first.new_console();
    first.type_and_save("SELECT 2;");
    first.new_console();
    first.type_and_save("SELECT 3;");
    first.prefix('p');
    assert_eq!(first.app.console().name, "console-2");
    first.quit();
    drop(first);

    let mut second = Session::start(&store);
    assert_eq!(second.names(), ["console-1", "console-2", "console-3"]);
    assert_eq!(second.app.console().name, "console-2");
    assert_eq!(second.text(), "SELECT 2;");
    assert!(
        second.top_row().find("console-1").unwrap() < second.top_row().find("console-3").unwrap()
    );
}

#[test]
fn a_reopened_console_runs_no_sql_and_shows_no_result() {
    let (store, _) = reopening_store("p-reopen-result", "{}");
    let mut first = Session::start(&store);
    first.type_and_save("SELECT 4242;");
    first.press(key(KeyCode::F(5)));
    first.pump_sees("1 row");
    first.quit();
    drop(first);

    let mut second = Session::start(&store);
    assert_eq!(second.text(), "SELECT 4242;");
    assert!(second.app.console().results.is_empty());
    second.assert_sees("No messages.");
}

#[test]
fn an_empty_console_does_not_reopen() {
    let (store, _) = reopening_store("p-reopen-empty", "{}");
    let mut first = Session::start(&store);
    first.type_and_save("SELECT 1;");
    first.new_console();
    assert_eq!(first.names(), ["console-1", "console-2"]);
    first.quit();
    drop(first);

    let second = Session::start(&store);
    assert_eq!(second.names(), ["console-1"]);
    assert_eq!(second.text(), "SELECT 1;");
}

#[test]
fn a_table_of_the_last_session_loads_at_its_selection() {
    let (store, _) = reopening_store("p-reopen-table", "{}");
    let mut first = Session::start(&store);
    first.type_and_save("SELECT 1;");
    crate::common::open_table(&mut first.app, 0, "items");
    first.pump_sees("4242");
    first.prefix('p');
    assert!(first.app.table().is_none());
    first.quit();
    drop(first);

    let mut second = Session::start(&store);
    assert!(
        second.top_row().contains("items (table)"),
        "{}",
        second.top_row()
    );
    assert!(second.app.table().is_none(), "the console stays on screen");
    assert_eq!(second.app.tables()[0].loaded(), 0);
    second.app.drain_events();
    second.assert_not_sees("4242");
    second.prefix('n');
    assert!(second.app.table().is_some());
    second.pump_sees("4242");
}

#[test]
fn a_followed_key_filters_a_table_of_the_last_session() {
    let (store, base) = global_only("p-reopen-follow");
    let db = database(
        &base,
        "s",
        "CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT);
         CREATE TABLE orders (id INTEGER PRIMARY KEY, customer_id INT REFERENCES customers);
         INSERT INTO customers VALUES (1, 'Ana'), (2, 'Bo');
         INSERT INTO orders VALUES (10, 1), (11, 2);",
    );
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    let mut first = Session::start(&store);
    first.type_and_save("SELECT 1;");
    crate::common::open_table(&mut first.app, 0, "orders");
    first.pump_sees("customer_id");
    first.quit();
    drop(first);

    let mut second = Session::start(&store);
    assert!(second.app.tables()[0].pending);
    crate::common::open_table(&mut second.app, 0, "customers");
    second.pump_sees("Ana");
    // One key reaches `customers`, so the follow command opens `orders` at once.
    second.press(shift(KeyCode::Char('F')));
    let deadline = Instant::now() + Duration::from_secs(20);
    while second.app.table().is_none_or(|tab| {
        tab.relation.relation != "orders" || tab.pending || tab.is_busy() || tab.loaded() == 0
    }) {
        second.app.drain_events();
        assert!(Instant::now() < deadline, "the orders did not arrive");
        std::thread::sleep(Duration::from_millis(1));
    }
    let tab = second.app.table().unwrap();
    assert_eq!(tab.applied_filter(), "\"customer_id\" = 1");
    assert_eq!(tab.loaded(), 1);
}

#[test]
fn the_list_of_consoles_offers_rename_and_remove_only_on_a_script() {
    let (store, _) = reopening_store("p-hint-picker", "{}");
    let mut session = Session::start(&store);
    session.type_and_save("SELECT 1;");
    session.go_to_connection("s");
    session.code(KeyCode::Char('n'));
    session.assert_sees("New console");
    let hint = session.app.hint();
    assert!(!hint.contains("rename"), "{hint}");
    assert!(!hint.contains("remove"), "{hint}");

    session.code(KeyCode::Down);
    let hint = session.app.hint();
    assert!(hint.contains("r rename"), "{hint}");
    assert!(hint.contains("Del remove a script"), "{hint}");
}

#[test]
fn a_structure_tab_does_not_reopen() {
    let (store, _) = reopening_store("p-reopen-structure", "{}");
    let mut first = Session::start(&store);
    first.type_and_save("SELECT 1;");
    crate::common::select_row(&mut first.app, 0, &[RowKind::Table], "items");
    first.code(KeyCode::Char('i'));
    first.pump_sees("items (structure)");
    first.quit();
    drop(first);

    let mut second = Session::start(&store);
    assert!(second.app.tables().is_empty());
    assert!(!second.top_row().contains("structure"));
}

#[test]
fn a_diagram_tab_does_not_reopen() {
    let (store, _) = reopening_store("p-reopen-diagram", "{}");
    let mut first = Session::start(&store);
    first.type_and_save("SELECT 1;");
    crate::common::select_row(&mut first.app, 0, &[RowKind::Table], "items");
    first.code(KeyCode::Char('d'));
    first.pump_sees("items (diagram)");
    first.quit();
    drop(first);

    let mut second = Session::start(&store);
    assert!(second.app.diagrams().is_empty());
    assert!(!second.top_row().contains("diagram"));
}

#[test]
fn an_export_of_all_rows_reads_the_whole_structure() {
    let (store, base) = global_only("p-export-structure");
    let db = database(&base, "s", "CREATE TABLE wide(a INT, b INT, c INT, d INT);");
    let entry = sqlite_entry("g1", "s", &db.display().to_string());
    write_config(&store.global, r#"{"pageSize":2}"#, &[entry]);
    let output = base.join("files").join("wide.csv");
    let mut session = Session::start(&store);
    crate::common::select_row(&mut session.app, 0, &[RowKind::Table], "wide");
    session.code(KeyCode::Char('i'));
    session.pump_sees("wide (structure)");
    session.pump_until("the structure did not load", |session| {
        session.app.table().is_some_and(|tab| !tab.is_busy())
    });
    assert_eq!(session.app.table().unwrap().loaded(), 2);

    session.code(KeyCode::Char('e'));
    session.assert_sees("All rows");
    session.code(KeyCode::Tab);
    session.code(KeyCode::Tab);
    for _ in 0..100 {
        session.code(KeyCode::Backspace);
    }
    session.write(&output.display().to_string());
    session.click_text("[Export]");
    session.pump_until("the export did not end", |_| output.exists());
    let contents = fs::read_to_string(&output).unwrap();
    let lines: Vec<&str> = contents.lines().collect();
    assert_eq!(lines.len(), 5, "{contents}");
    assert!(lines[0].starts_with("name"), "{contents}");
    assert!(lines[4].starts_with('d'), "{contents}");
}

#[test]
fn a_table_on_screen_at_the_start_waits_for_a_key_and_has_no_empty_console() {
    let (store, _) = reopening_store("p-reopen-active", "{}");
    let mut first = Session::start(&store);
    crate::common::open_table(&mut first.app, 0, "items");
    first.pump_sees("4242");
    first.quit();
    drop(first);

    let mut second = Session::start(&store);
    assert!(
        second.app.hint().starts_with("Enter load"),
        "{}",
        second.app.hint()
    );
    assert_eq!(
        second.app.table().map(|tab| tab.label()).as_deref(),
        Some("items (table)")
    );
    assert!(
        !second.top_row().contains("console-"),
        "{}",
        second.top_row()
    );
    second.assert_sees("Enter loads the rows.");
    second.assert_sees("Enter load  f where");
    for _ in 0..20 {
        second.app.drain_events();
    }
    assert_eq!(second.app.tables()[0].loaded(), 0);
    second.code(KeyCode::Enter);
    second.pump_sees("4242");
    second.assert_not_sees("Enter loads the rows.");
    second.assert_sees("Enter value");
}

#[test]
fn the_apply_button_also_loads_a_table_of_the_last_session() {
    let (store, _) = reopening_store("p-reopen-apply", "{}");
    let mut first = Session::start(&store);
    crate::common::open_table(&mut first.app, 0, "items");
    first.pump_sees("4242");
    first.quit();
    drop(first);

    let mut second = Session::start(&store);
    second.prefix('k');
    second.code(KeyCode::Enter);
    second.pump_sees("4242");
}

#[test]
fn the_setting_off_leaves_the_tabs_closed_and_the_list_stays_for_later() {
    let (store, db) = reopening_store("p-reopen-off", r#"{"reopenTabs":false}"#);
    let mut first = Session::start(&store);
    first.type_and_save("SELECT 1;");
    first.quit();
    drop(first);

    let second = Session::start(&store);
    assert_eq!(second.names(), ["console-2"]);
    assert_eq!(second.text(), "");
    drop(second);

    write_config(&store.global, "{}", &[sqlite_entry("g1", "s", &db)]);
    let third = Session::start(&store);
    assert_eq!(third.names(), ["console-1"]);
    assert_eq!(third.text(), "SELECT 1;");
}

#[test]
fn the_settings_choose_the_reopening_of_the_tabs() {
    let (store, _) = reopening_store("p-reopen-settings", "{}");
    let mut session = Session::start(&store);
    session.prefix(',');
    session.assert_sees("Reopen tabs");
    session.assert_sees("Default: On");
    session.code(KeyCode::Tab);
    session.code(KeyCode::Tab);
    session.code(KeyCode::Right);
    session.assert_sees("< On >");
    session.code(KeyCode::Right);
    session.assert_sees("< Off >");
    // Query history, Audit log, Bell seconds, Pin sessions, and Save.
    for _ in 0..5 {
        session.code(KeyCode::Tab);
    }
    session.code(KeyCode::Enter);
    session.assert_sees("settings are saved");
    let text = fs::read_to_string(store.global.config_file()).unwrap();
    assert!(text.contains("\"reopenTabs\": false"), "{text}");
}

#[test]
fn a_console_in_use_by_another_instance_stays_closed_and_keeps_its_place_in_the_list() {
    let (store, _) = reopening_store("p-reopen-lock", "{}");
    let mut first = Session::start(&store);
    first.type_and_save("SELECT 1;");
    first.quit();
    drop(first);

    let holder = Session::start(&store);
    assert_eq!(holder.text(), "SELECT 1;");
    let mut other = Session::start(&store);
    assert_eq!(other.text(), "");
    other.assert_sees("console-1");
    other.assert_sees("is open in another");
    other.quit();
    drop(other);
    drop(holder);

    let last = Session::start(&store);
    assert_eq!(last.text(), "SELECT 1;");
}

#[test]
fn the_tabs_of_a_removed_connection_do_not_reopen() {
    let (store, base) = global_only("p-reopen-removed");
    let db = database(&base, "s", ITEMS).display().to_string();
    let other = database(&base, "t", "").display().to_string();
    write_config(
        &store.global,
        "{}",
        &[
            sqlite_entry("g1", "s", &db),
            sqlite_entry("g2", "t", &other),
        ],
    );
    let mut first = Session::start(&store);
    first.type_and_save("SELECT 1;");
    crate::common::open_table(&mut first.app, 0, "items");
    first.pump_sees("4242");
    first.quit();
    drop(first);

    write_config(&store.global, "{}", &[sqlite_entry("g2", "t", &other)]);
    let second = Session::start(&store);
    assert_eq!(second.text(), "");
    assert!(second.app.tables().is_empty());
    assert_eq!(second.app.consoles().len(), 1);
}

#[test]
fn an_invalid_configuration_keeps_the_list_of_tabs_for_the_next_start() {
    let (store, db) = reopening_store("p-reopen-invalid", "{}");
    let mut first = Session::start(&store);
    first.type_and_save("SELECT 1;");
    first.quit();
    drop(first);

    let good = fs::read_to_string(store.global.config_file()).unwrap();
    fs::write(store.global.config_file(), "{ not json").unwrap();
    let mut broken = Session::start(&store);
    assert_eq!(broken.text(), "");
    broken.app.shutdown();
    drop(broken);

    fs::write(store.global.config_file(), good).unwrap();
    let last = Session::start(&store);
    assert_eq!(last.text(), "SELECT 1;");
    assert!(!db.is_empty());
}

#[test]
fn a_signal_or_a_panic_also_keeps_the_list_of_tabs() {
    let (store, _) = reopening_store("p-reopen-signal", "{}");
    let mut first = Session::start(&store);
    first.type_and_save("SELECT 1;");
    first.app.save_without_questions();
    drop(first);

    let second = Session::start(&store);
    assert_eq!(second.text(), "SELECT 1;");
}

#[test]
fn a_closed_last_tab_stays_closed_at_the_next_start() {
    let (store, _) = reopening_store("p-reopen-last", "{}");
    let mut first = Session::start(&store);
    first.type_and_save("SELECT 1;");
    first.prefix('c');
    assert!(first.app.home());
    first.quit();
    assert!(first.app.should_quit());
    drop(first);

    // The connection gives the start a new empty console.
    let second = Session::start(&store);
    assert_eq!(second.text(), "");
    assert_eq!(second.names(), ["console-2"]);
}

#[test]
fn a_workspace_file_without_a_list_of_tabs_starts_as_before() {
    let (store, _) = reopening_store("p-reopen-old", "{}");
    fs::write(
        store.global.workspace_file(),
        r#"{"version":1,"layout":{"navigatorCollapsed":true,"navigatorWidth":30,"editorRatio":0.5}}"#,
    )
    .unwrap();
    let mut session = Session::start(&store);
    session.assert_not_sees("cannot read workspace.json");
    assert_eq!(session.app.consoles().len(), 1);
    assert_eq!(session.text(), "");
    assert!(session.app.navigator().collapsed);
}
