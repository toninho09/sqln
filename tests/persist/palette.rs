//! The settings rows of the palette.

use super::*;

/// Opens the palette and writes a filter.
fn palette_filter(session: &mut Session, filter: &str) {
    session.press(ctrl('p'));
    session.write(filter);
}

fn postgres_entry(id: &str, name: &str) -> String {
    format!(
        r#"{{"id":"{id}","name":"{name}","kind":"postgres","host":"h","database":"d","username":"u"}}"#
    )
}

#[test]
fn the_palette_opens_a_field_of_the_current_connection_with_its_value() {
    let (store, base) = global_only("p-palette-field");
    let db = database(&base, "one", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "one", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    palette_filter(&mut session, "pool limit");
    session.assert_sees("Connection: Pool limit = 5 — one");
    session.code(KeyCode::Enter);
    let form = session.app.form().expect("the form is open");
    assert_eq!(form.focus, Field::Pool);
    assert_eq!(form.shown_section(), sqln::form::Group::Options);
    assert_eq!(form.editing, Some(session.app.connections()[0].id));
    session.assert_sees("Pool limit");
}

#[test]
fn the_palette_lists_only_the_fields_of_the_kind_and_hides_the_password() {
    let (store, base) = global_only("p-palette-kind");
    let db = database(&base, "lite", "");
    write_config(
        &store.global,
        "{}",
        &[
            sqlite_entry("g1", "lite", &db.display().to_string()),
            postgres_entry("g2", "pg"),
        ],
    );
    let mut session = Session::start(&store);
    palette_filter(&mut session, "lock limit");
    session.assert_sees("Connection: Lock limit (seconds) = 5 — lite");
    session.code(KeyCode::Esc);
    palette_filter(&mut session, "connection: port");
    session.assert_sees(text_no_commands());
    session.code(KeyCode::Esc);

    // The explorer row is the current connection while the explorer has the focus.
    session.go_to_connection("pg");
    palette_filter(&mut session, "connection: password");
    session.assert_sees("Connection: Password — pg");
    session.assert_not_sees("Password =");
    session.code(KeyCode::Esc);
    palette_filter(&mut session, "connection: port");
    session.assert_sees("Connection: Port = 5432 — pg");
    session.code(KeyCode::Esc);
    palette_filter(&mut session, "lock limit");
    session.assert_not_sees("Connection: Lock limit");
}

fn text_no_commands() -> &'static str {
    sqln::ui::text::NO_COMMANDS
}

#[test]
fn a_connected_connection_opens_the_restricted_form_with_a_note() {
    let (store, base) = global_only("p-palette-connected");
    let db = database(&base, "e", "CREATE TABLE t (v INTEGER);");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "busy", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.open_transaction("INSERT INTO t VALUES (1);");
    palette_filter(&mut session, "pool limit");
    session.code(KeyCode::Enter);
    let form = session.app.form().expect("the form is open");
    assert!(form.display_only);
    assert_eq!(form.focus, Field::Disconnect);
    assert_eq!(
        form.note,
        Some(FormNote::Info(
            "Disconnect to change Pool limit.".to_owned()
        ))
    );
    session.assert_sees("Disconnect to change Pool limit.");
    session.code(KeyCode::Esc);
    assert!(session.app.form().is_none());

    palette_filter(&mut session, "connection: theme");
    session.code(KeyCode::Enter);
    let form = session.app.form().expect("the form is open");
    assert_eq!(form.focus, Field::Theme);
    assert!(
        session.app.console().in_transaction(),
        "nothing disconnects"
    );
}

#[test]
fn the_palette_opens_a_setting_on_its_section() {
    let (store, _) = reopening_store("p-palette-setting", "{}");
    let mut session = Session::start(&store);
    palette_filter(&mut session, "setting undo");
    session.assert_sees("Setting: Undo (MiB) = Default: 64 — Editor");
    session.code(KeyCode::Enter);
    let form = session.app.settings_form().expect("the settings are open");
    assert_eq!(form.focus, SettingsField::UndoLimit);
    assert_eq!(SECTIONS[form.section].title, "Editor");
    session.assert_sees("Undo (MiB)");

    // The key of the provider has no value in the palette.
    session.code(KeyCode::Esc);
    palette_filter(&mut session, "setting: key");
    session.assert_not_sees("Key =");
}

#[test]
fn without_a_store_or_a_definition_the_palette_has_no_field_rows() {
    let mut session = Session::with(Options::default());
    palette_filter(&mut session, "setting");
    session.assert_not_sees("Setting: ");
    session.code(KeyCode::Esc);
    palette_filter(&mut session, "connection:");
    session.assert_not_sees("Connection: ");
}

#[test]
fn a_long_value_keeps_the_row_on_one_line_at_the_minimum_size() {
    let (store, base) = global_only("p-palette-small");
    let folder = base.join("a-folder-with-a-long-name-for-the-palette-row");
    fs::create_dir_all(&folder).unwrap();
    let db = database(&folder, "small", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "small", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    palette_filter(&mut session, "connection: file");
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|frame| session.app.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    let rows: Vec<String> = (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect()
        })
        .collect();
    let row = rows
        .iter()
        .find(|row| row.contains("Connection: File = "))
        .unwrap_or_else(|| panic!("no file row:\n{}", rows.join("\n")));
    assert!(row.contains("— small"), "{row}");
}

#[test]
fn vim_mode_and_a_custom_palette_key_offer_the_same_rows() {
    let (store, base) = global_only("p-palette-vim");
    let db = database(&base, "one", "");
    write_config(
        &store.global,
        r#"{"keyboardMode":"vim","keymap":{"vim":{"openPalette":["alt+p"]}}}"#,
        &[sqlite_entry("g1", "one", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.press(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::ALT));
    session.write("pool limit");
    session.assert_sees("Connection: Pool limit = 5 — one");
    session.code(KeyCode::Enter);
    assert_eq!(session.app.form().map(|form| form.focus), Some(Field::Pool));
}

#[test]
fn the_palette_goes_to_a_table_of_a_catalog_in_memory_and_to_a_saved_console() {
    let (store, base) = global_only("p-palette-go");
    let one = database(&base, "one", "CREATE TABLE fruits (v INTEGER);");
    let two = database(&base, "two", "CREATE TABLE stones (v INTEGER);");
    write_config(
        &store.global,
        "{}",
        &[
            sqlite_entry("g1", "one", &one.display().to_string()),
            sqlite_entry("g2", "two", &two.display().to_string()),
        ],
    );
    let mut session = Session::start(&store);
    session.type_and_save("SELECT 'kept';");
    // The explorer reads the catalog of the first connection only.
    crate::common::select_row(&mut session.app, 0, &[RowKind::Table], "fruits");
    session.prefix('l');
    // The palette lists only the catalogs in memory, and it connects nothing.
    palette_filter(&mut session, "table: main.");
    session.assert_sees("Table: main.fruits — one");
    session.assert_not_sees("stones");
    assert!(session.app.connections()[1].catalog().is_none());
    session.code(KeyCode::Enter);
    session.pump_until("the table did not load", |session| {
        session.app.table().is_some_and(|tab| !tab.is_busy())
    });
    palette_filter(&mut session, "table: main.fruits");
    session.code(KeyCode::Enter);
    assert_eq!(session.app.tables().len(), 1, "the open tab gets the focus");

    palette_filter(&mut session, "console: ");
    session.code(KeyCode::Enter);
    assert!(session.app.table().is_none(), "the console is on screen");
    session.prefix('c');
    palette_filter(&mut session, "console: ");
    session.assert_sees("— one");
    session.code(KeyCode::Enter);
    assert_eq!(session.app.console().editor.text(), "SELECT 'kept';");
}

#[test]
fn the_global_search_finds_columns_console_text_and_history_of_every_connection() {
    let (store, base) = global_only("p-search");
    let one = database(&base, "one", "CREATE TABLE fruits (weight INTEGER);");
    let two = database(&base, "two", "");
    write_config(
        &store.global,
        "{}",
        &[
            sqlite_entry("g1", "one", &one.display().to_string()),
            sqlite_entry("g2", "two", &two.display().to_string()),
        ],
    );
    let mut lines = Vec::new();
    for (connection, sql) in [
        ("g2", "SELECT zebra_total FROM stripes;"),
        ("g1", "SELECT 1;"),
    ] {
        sqln::store::history::push_line(
            &mut lines,
            &sqln::store::history::Entry {
                at: 1,
                connection: connection.to_owned(),
                ok: true,
                sql: sql.to_owned(),
            },
        );
    }
    sqln::store::history::append(&store.global, &lines).unwrap();
    let mut session = Session::start(&store);
    session.type_and_save("SELECT 'kept_marker';");
    crate::common::select_row(&mut session.app, 0, &[RowKind::Table], "fruits");
    // The columns arrive when the explorer opens the table node.
    session.code(KeyCode::Right);
    session.pump_until("the columns did not load", |session| {
        crate::common::screen(&mut session.app).contains("weight")
    });

    session.prefix('G');
    session.write("@column weight");
    session.assert_sees("Column: main.fruits.weight");
    session.code(KeyCode::Esc);

    session.prefix('G');
    session.write("@history zebra");
    session.pump_until("the history did not arrive", |session| {
        crate::common::screen(&mut session.app).contains("History: SELECT zebra_total")
    });
    session.assert_not_sees("SELECT 1;");
    session.code(KeyCode::Enter);
    assert_eq!(
        session.app.console().editor.text(),
        "SELECT zebra_total FROM stripes;",
        "the text opens without running"
    );
    assert!(session.app.console().results.is_empty());

    session.prefix('G');
    session.write("kept_marker");
    session.pump_until("the console did not arrive", |session| {
        crate::common::screen(&mut session.app).contains("Console: ")
    });
    session.code(KeyCode::Esc);
    session.prefix('G');
    session.write("nothing-like-this");
    session.pump_until("the search did not end", |session| {
        crate::common::screen(&mut session.app).contains("Nothing matches. Open a connection")
    });
}

#[test]
fn a_search_that_reads_the_files_rings_the_main_loop_for_its_slices() {
    // Regression: a slice of the files reached the screen only at the next key or at the
    // end of the idle limit of the main loop.
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let (store, base) = global_only("p-search-wake");
    let one = database(&base, "one", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "one", &one.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.type_and_save("SELECT 'kept_wake';");
    let rings = Arc::new(AtomicUsize::new(0));
    let count = rings.clone();
    session.app.wake().install(move || {
        count.fetch_add(1, Ordering::Relaxed);
    });
    session.prefix('G');
    let deadline = Instant::now() + Duration::from_secs(10);
    while rings.load(Ordering::Relaxed) == 0 {
        assert!(
            Instant::now() < deadline,
            "the reads did not ring the main loop"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    session.write("kept_wake");
    session.pump_until("the console did not arrive", |session| {
        crate::common::screen(&mut session.app).contains("Console: ")
    });
}

#[test]
fn a_snippet_inserts_at_the_cursor_and_a_selection_saves_as_a_new_snippet() {
    let (store, base) = global_only("p-snippets");
    let db = database(&base, "one", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "one", &db.display().to_string())],
    );
    let folder = store.global.snippets_dir();
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("by-id.sql"), "-- One row\nWHERE id = :id\n").unwrap();
    let mut session = Session::start(&store);
    session.write("SELECT 1 ");

    palette_filter(&mut session, "insert a snippet");
    session.code(KeyCode::Enter);
    session.pump_until("the snippet did not arrive", |session| {
        crate::common::screen(&mut session.app).contains("Snippet: by-id — One row")
    });
    session.code(KeyCode::Enter);
    assert_eq!(
        session.app.console().editor.text(),
        "SELECT 1 WHERE id = :id",
        "the text goes to the cursor and nothing runs"
    );
    assert!(session.app.console().results.is_empty());
    session.assert_sees("Snippet inserted: by-id");

    session.press(ctrl('a'));
    palette_filter(&mut session, "save the selection as a snippet");
    session.code(KeyCode::Enter);
    session.assert_sees("Save as snippet");
    session.write("by-id");
    session.code(KeyCode::Enter);
    session.assert_sees("A snippet named by-id exists");
    for _ in 0..5 {
        session.code(KeyCode::Backspace);
    }
    session.write("first");
    session.code(KeyCode::Enter);
    session.assert_sees("Snippet saved:");
    assert_eq!(
        std::fs::read_to_string(folder.join("first.sql")).unwrap(),
        "--\nSELECT 1 WHERE id = :id\n"
    );
    assert_eq!(
        std::fs::read_to_string(folder.join("by-id.sql")).unwrap(),
        "-- One row\nWHERE id = :id\n",
        "a save never replaces a snippet"
    );
}
