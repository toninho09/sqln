//! The editor commands, the hint row, and the commands of tables, diagrams, and sessions.

use super::*;

#[test]
fn editor_palette_operations_keep_undo_and_clipboard_in_both_modes() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut s = Screen::new("editor-operations", mode, &[]);
        s.paste("SELECT 1;\nSELECT 2;");
        let original = s.app.console().editor.text();
        s.choose("undo last edit");
        assert!(s.app.console().editor.text().is_empty());
        s.choose("redo last edit");
        assert_eq!(s.app.console().editor.text(), original);
        s.choose("select all the text");
        assert_eq!(
            s.app.console().editor.selected_text().as_deref(),
            Some(original.as_str())
        );
        s.choose("copy selected text");
        assert_eq!(s.clipboard.borrow().text, original);
        s.choose("cut selected text");
        assert!(s.app.console().editor.text().is_empty());
        s.choose("paste into editor");
        assert_eq!(s.app.console().editor.text(), original);
    }
}

#[test]
fn editor_control_keys_keep_their_native_mode_rules() {
    let mut s = Screen::new("editor-native-modes", KeyboardMode::Vim, &[]);
    s.control(' ');
    assert!(s.app.console().editor.suggestions().is_none());
    s.paste("SELECT 1;");
    s.choose("undo last edit");
    s.code(KeyCode::Char('i'));
    s.control('r');
    assert!(s.app.console().editor.text().is_empty());
    s.choose("redo last edit");
    assert_eq!(s.app.console().editor.text(), "SELECT 1;");
    assert!(s.app.console().editor.is_inserting());

    let mut s = Screen::new("editor-shift-redo", KeyboardMode::Conventional, &[]);
    s.paste("SELECT 1;");
    for c in ['z', 'Z'] {
        s.control('z');
        assert!(s.app.console().editor.text().is_empty());
        let mut redo = ctrl(c);
        redo.modifiers |= KeyModifiers::SHIFT;
        s.app.on_event(Event::Key(redo));
        assert_eq!(s.app.console().editor.text(), "SELECT 1;");
    }
}

#[test]
fn removed_editor_bindings_do_not_reach_the_builtin_key_handler() {
    let mut s = Screen::new(
        "removed-editor-key",
        KeyboardMode::Conventional,
        &[("editorFind", &[])],
    );
    s.paste("SELECT 1;");
    s.control('f');
    assert!(s.app.console().editor.search().is_none());
    s.choose("find in editor");
    assert!(s.app.console().editor.search().is_some());
}

#[test]
fn clearing_a_selection_gets_priority_in_the_hint_row() {
    let mut s = Screen::new("selection-priority", KeyboardMode::Conventional, &[]);
    s.results("SELECT id FROM items;");
    s.control('a');
    let screen = s.draw(80, 24);
    let hint = screen.lines().last().unwrap().trim();
    assert!(hint.starts_with("Esc clear selection"), "{hint}");
    assert!(hint.ends_with("Ctrl+P commands"), "{hint}");
}

#[test]
fn table_and_diagram_pages_fit_and_run_their_local_commands() {
    let mut s = Screen::new("table-diagram-pages", KeyboardMode::Conventional, &[]);
    crate::common::open_table(&mut s.app, 0, "items");
    s.wait(|app| app.table().is_some_and(|tab| !tab.is_busy()));
    let groups = s.app.context_menu();
    s.prefix(' ');
    let screen = s.draw(80, 24);
    for (_, label) in groups.iter().flat_map(|group| &group.keys) {
        assert!(screen.contains(label), "{label}: {screen}");
    }
    s.code(KeyCode::Char('f'));
    assert_eq!(
        s.app.table().unwrap().focus,
        sqln::table::TableFocus::Filter
    );
    s.code(KeyCode::Esc);
    s.prefix('D');
    s.wait(|app| app.diagram().is_some_and(|tab| !tab.is_busy()));
    let screen = s.palette("Mermaid");
    assert!(palette_offers_command(&screen), "{screen}");
    s.code(KeyCode::Esc);
    let groups = s.app.context_menu();
    s.prefix(' ');
    let screen = s.draw(80, 24);
    for (_, label) in groups.iter().flat_map(|group| &group.keys) {
        assert!(screen.contains(label), "{label}: {screen}");
    }
    s.code(KeyCode::Char('y'));
    assert!(s.clipboard.borrow().text.contains("erDiagram"));
}

#[test]
fn table_filters_and_order_are_available_in_the_palette() {
    let mut s = Screen::new("table-commands", KeyboardMode::Conventional, &[]);
    crate::common::open_table(&mut s.app, 0, "items");
    s.wait(|app| app.table().is_some_and(|tab| !tab.is_busy()));
    for query in ["WHERE filter", "ORDER BY", "sort column", "apply where"] {
        let screen = s.palette(query);
        assert!(palette_offers_command(&screen), "{query}: {screen}");
        s.code(KeyCode::Esc);
    }
    s.code(KeyCode::Char('f'));
    s.paste("id = 1");
    s.choose("apply where");
    s.wait(|app| app.table().is_some_and(|tab| !tab.is_busy()));
    assert_eq!(s.app.table().unwrap().applied_filter(), "id = 1");
    s.choose("clear filters reload");
    s.wait(|app| app.table().is_some_and(|tab| !tab.is_busy()));
    assert_eq!(s.app.table().unwrap().loaded(), 2);
    assert_eq!(s.app.table().unwrap().applied_filter(), "");
}

/// Draws the screen of the application at a size that fits the palette.
fn draw_screen(app: &mut App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
    terminal.draw(|frame| app.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer();
    (0..30)
        .map(|y| {
            (0..120)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Asks the open palette for the technical name of the action.
fn palette_offers(app: &mut App, action: Action) -> bool {
    app.on_event(Event::Key(ctrl('p')));
    app.on_event(Event::Paste(action.name().to_owned()));
    let screen = draw_screen(app);
    let found = palette_offers_command(&screen);
    app.on_event(Event::Key(key(KeyCode::Esc)));
    found
}

#[test]
fn the_palette_offers_the_commands_of_a_session_source() {
    let sessions = |sql: &str| sql.contains("pg_stat_activity");
    let run: crate::common::mock::RunHandler = Arc::new(move |sql, mut sink| {
        Box::pin(async move {
            let columns: Vec<String> = [
                "pid",
                "user",
                "database",
                "application",
                "client",
                "state",
                "wait",
                "transaction_age",
                "query_age",
                "query",
            ]
            .iter()
            .map(|name| (*name).to_owned())
            .collect();
            let has_columns = sessions(&sql);
            if has_columns {
                sink.set_columns(columns).await;
                sink.push(
                    [
                        Value::Number("42"),
                        Value::Text("postgres"),
                        Value::Text("db"),
                        Value::Text(""),
                        Value::Text("127.0.0.1"),
                        Value::Text("idle"),
                        Value::Null,
                        Value::Null,
                        Value::Null,
                        Value::Text("SELECT 1"),
                    ]
                    .into_iter()
                    .collect(),
                )
                .await;
            }
            let (rows, limit) = sink.finish().await;
            Ok(StatementEnd {
                rows,
                has_columns,
                limit,
                ..StatementEnd::default()
            })
        })
    });
    let connector = Arc::new(crate::common::mock::MockConnector::with_capabilities(
        sqln::sql::Dialect::Postgres,
        run,
        sqln::connector::Capabilities {
            namespace: sqln::connector::Namespace::Schema,
            ..sqln::connector::Capabilities::default()
        },
    ));
    let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
    let mut app = App::new(
        Options {
            connector: Some(connector),
            label: Some("fake".to_owned()),
            ..Options::default()
        },
        clipboard,
        Theme::plain(),
    );
    // The editor of a PostgreSQL console: the analyze plan and the sessions.
    app.on_event(Event::Key(ctrl('a')));
    app.on_event(Event::Paste("SELECT 1;".to_owned()));
    for action in [
        Action::ExplainAnalyze,
        Action::OpenSessions,
        Action::OpenLocks,
        Action::OpenQueries,
        Action::OpenTableSizes,
        Action::OpenUnusedIndexes,
        Action::OpenStatements,
        Action::ChooseSchema,
    ] {
        assert!(palette_offers(&mut app, action), "{action:?} missing");
    }
    // A session in the pool: the explorer offers to end it and to list the sessions.
    app.on_event(Event::Key(key(KeyCode::F(5))));
    let deadline = Instant::now() + Duration::from_secs(10);
    while app.console().is_busy() {
        app.drain_events();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    app.on_event(Event::Key(ctrl('w')));
    app.on_event(Event::Key(key(KeyCode::Char('h'))));
    for action in [
        Action::NavigatorDisconnect,
        Action::NavigatorSessions,
        Action::NavigatorLocks,
        Action::NavigatorQueries,
        Action::NavigatorTableSizes,
        Action::NavigatorUnusedIndexes,
        Action::NavigatorStatements,
    ] {
        assert!(palette_offers(&mut app, action), "{action:?} missing");
    }
    // The navigator commands replace the global equivalents so the palette shows no duplicates.
    for action in [
        Action::OpenSessions,
        Action::OpenLocks,
        Action::OpenQueries,
        Action::OpenTableSizes,
        Action::OpenUnusedIndexes,
        Action::OpenStatements,
    ] {
        assert!(!palette_offers(&mut app, action), "{action:?} duplicated");
    }
    // The sessions tab: the signals that act on the session of a row.
    app.on_event(Event::Key(ctrl('p')));
    app.on_event(Event::Paste("sessions of the server".to_owned()));
    app.on_event(Event::Key(key(KeyCode::Enter)));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !app
        .table()
        .is_some_and(|tab| tab.shows_sessions() && tab.loaded() > 0 && !tab.is_busy())
    {
        app.drain_events();
        assert!(Instant::now() < deadline, "{}", draw_screen(&mut app));
        std::thread::sleep(Duration::from_millis(1));
    }
    for action in [Action::GridCancelQuery, Action::GridEndSession] {
        assert!(palette_offers(&mut app, action), "{action:?} missing");
    }
}

#[test]
fn the_join_candidate_fits_the_list_at_the_smallest_size() {
    use sqln::connection::CatalogState;

    let path = crate::common::temp_db!("commands-join-candidate");
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch(
            "CREATE TABLE customers(id INTEGER PRIMARY KEY, name TEXT);
             CREATE TABLE a_table_with_a_long_name_for_the_list(
                 id INTEGER PRIMARY KEY,
                 customer_id INTEGER REFERENCES customers(id));",
        )
        .unwrap();
    let mut s = Screen {
        app: App::new(
            Options {
                database: Some(path),
                ..Options::default()
            },
            Rc::new(RefCell::new(MemoryClipboard::default())),
            Theme::plain(),
        ),
        clipboard: Rc::new(RefCell::new(MemoryClipboard::default())),
    };
    // The navigator reads the catalog when its rows open.
    crate::common::select_row(
        &mut s.app,
        0,
        &[sqln::navigator::RowKind::Table],
        "customers",
    );
    s.wait(|app| app.connections()[0].catalog_state() == CatalogState::Loaded);
    s.prefix('l');
    s.paste("SELECT * FROM a_table_with_a_long_name_for_the_list t JOIN ");
    s.control(' ');
    // The columns of the table arrive after the first list, with their keys.
    s.wait(|app| {
        app.console().editor.suggestions().is_some_and(|list| {
            list.completion
                .items
                .iter()
                .any(|item| item.detail.as_deref() == Some("fk"))
        })
    });
    let screen = s.draw(80, 24);
    let row = screen
        .lines()
        .find(|line| line.contains("customers") && line.contains("fk"))
        .unwrap_or_else(|| panic!("the candidate is not on the screen:\n{screen}"));
    assert!(row.chars().count() <= 80, "{row}");
}
