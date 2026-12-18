//! The command palette and the command pages of the panels.

use super::*;

#[test]
fn the_palette_offers_every_command_in_some_state() {
    let mut s = States::new("walk");
    let mut missing: Vec<Action> = [
        Region::Global,
        Region::Editor,
        Region::Navigator,
        Region::Grid,
        Region::Diagram,
        Region::Review,
    ]
    .iter()
    .flat_map(|region| Action::in_region(*region))
    .filter(|action| {
        action.is_command() && *action != Action::OpenPalette && !OTHER_FIXTURES.contains(action)
    })
    .collect();

    // The home screen.
    s.keep_offered(&mut missing);

    // A console with text, a selection, and an undo that leaves a redo.
    crate::common::select_row(&mut s.app, 0, &[RowKind::Connection], "source");
    s.code(KeyCode::Enter);
    s.wait(|app| !app.home());
    s.set_sql("SELECT id, label FROM items;");
    s.keep_offered(&mut missing);
    s.code(KeyCode::Home);
    s.app.on_event(Event::Key(shift(KeyCode::Right)));
    s.keep_offered(&mut missing);
    s.control('z');
    s.keep_offered(&mut missing);

    // Query parameters.
    s.set_sql("SELECT :min;");
    s.wait(|app| !app.console().parameters.fields.is_empty());
    s.keep_offered(&mut missing);

    // Local syntax warnings, without an execution.
    s.set_sql("SELECT (1 + );");
    s.wait(|app| {
        app.console()
            .editor
            .syntax_report()
            .is_some_and(|report| !report.diagnostics.is_empty())
    });
    s.keep_offered(&mut missing);

    // Results, with the focus on the grid and a selection in the grid.
    s.set_sql("SELECT id, label FROM items;");
    s.code(KeyCode::F(5));
    s.wait(|app| !app.console().is_busy() && !app.console().results.is_empty());
    s.keep_offered(&mut missing);
    s.prefix('j');
    s.keep_offered(&mut missing);

    // A selection in the grid, then a second tab with the same columns to compare.
    s.control('p');
    s.paste("start or end the selection");
    s.code(KeyCode::Enter);
    s.keep_offered(&mut missing);
    s.code(KeyCode::Esc);
    s.prefix('k');
    s.set_sql("SELECT id, label FROM items;\nSELECT id, label FROM items;");
    s.app.on_event(Event::Key(shift(KeyCode::F(5))));
    s.wait(|app| !app.console().is_busy() && app.console().results.len() == 2);
    s.prefix('j');
    s.keep_offered(&mut missing);
    // The chart view of the result.
    s.press('V');
    s.keep_offered(&mut missing);
    // A hidden series of the chart.
    // The count of the hidden series, once the chart has its data.
    let hidden = |app: &App| {
        let console = app.console();
        let chart = console.results[console.active].chart.as_ref()?;
        chart.data().map(|_| chart.hidden_count())
    };
    s.wait(|app| hidden(app).is_some());
    let console = s.app.console_mut();
    let active = console.active;
    if let Some(chart) = console.results[active].chart.as_mut() {
        chart.click_series(0);
    }
    assert_eq!(hidden(&s.app), Some(1));
    s.keep_offered(&mut missing);
    s.press('V');

    // A slow query that only Stop can end.
    s.prefix('k');
    s.set_sql(
        "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c LIMIT 400000000) \
         SELECT sum(x) AS n FROM c;",
    );
    s.code(KeyCode::F(5));
    s.wait(|app| app.console().is_busy());
    s.keep_offered(&mut missing);
    s.control('p');
    s.paste("stop the script");
    s.code(KeyCode::Enter);
    s.wait(|app| !app.console().is_busy());

    // A manual transaction.
    s.prefix('m');
    s.set_sql("SELECT 1;");
    s.code(KeyCode::F(5));
    s.wait(|app| !app.console().is_busy() && app.console().in_transaction());
    s.keep_offered(&mut missing);
    s.control('p');
    s.paste("rollback");
    s.code(KeyCode::Enter);
    s.wait(|app| !app.console().is_busy());

    // The explorer: a closed and an open connection, a table, and a filter.
    s.prefix('h');
    s.keep_offered(&mut missing);
    s.code(KeyCode::Right);
    s.keep_offered(&mut missing);
    crate::common::select_row(&mut s.app, 0, &[RowKind::Table], "items");
    s.keep_offered(&mut missing);
    s.press('/');
    s.paste("items");
    s.code(KeyCode::Tab);
    s.keep_offered(&mut missing);
    s.code(KeyCode::Esc);

    // A table tab with a next page, an edited cell, and an applied filter.
    crate::common::open_table(&mut s.app, 0, "big");
    s.wait(|app| app.table().is_some_and(|tab| !tab.is_busy()));
    s.keep_offered(&mut missing);
    s.code(KeyCode::Right);
    s.code(KeyCode::F(2));
    s.wait_screen(text::EDIT_TITLE);
    s.control('a');
    s.paste("changed");
    s.code(KeyCode::F(2));
    s.wait(|app| app.table().is_some_and(|tab| !tab.result.edits.is_empty()));
    s.keep_offered(&mut missing);
    s.control('p');
    s.paste("discard");
    s.code(KeyCode::Enter);
    s.wait_screen(text::EDIT_DISCARD_QUESTION);
    s.code(KeyCode::Right);
    s.code(KeyCode::Enter);
    s.wait(|app| {
        app.table()
            .is_some_and(|tab| !tab.is_busy() && tab.result.edits.is_empty())
    });
    s.code(KeyCode::Char('f'));
    s.paste("id > 0");
    s.control('p');
    s.paste("apply where");
    s.code(KeyCode::Enter);
    s.wait(|app| {
        app.table()
            .is_some_and(|tab| !tab.is_busy() && !tab.applied_filter().is_empty())
    });
    s.code(KeyCode::Esc);
    s.keep_offered(&mut missing);
    // A hidden column: "Show all columns" is a command only then.
    s.press('H');
    s.keep_offered(&mut missing);
    s.control('p');
    s.paste("clear filters");
    s.code(KeyCode::Enter);
    s.wait(|app| app.table().is_some_and(|tab| !tab.is_busy()));

    // A table with a foreign key, its diagram, and a compare tab.
    crate::common::open_table(&mut s.app, 0, "child");
    s.wait(|app| app.table().is_some_and(|tab| !tab.is_busy()));
    s.keep_offered(&mut missing);
    s.prefix('D');
    s.wait(|app| app.diagram().is_some_and(|tab| !tab.is_busy()));
    s.keep_offered(&mut missing);
    // The steps of a search are commands only while the diagram has a search with text.
    s.press('/');
    s.paste("c");
    s.keep_offered(&mut missing);
    s.code(KeyCode::Esc);
    s.compare();
    s.keep_offered(&mut missing);

    assert!(
        missing.is_empty(),
        "commands missing from the palette: {missing:?}"
    );
}

#[test]
fn space_after_ctrl_w_opens_the_panel_page_in_both_modes() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let map = Keymap::new(mode);
        assert_eq!(
            map.after(
                Region::Global,
                Chord::parse("ctrl+w").unwrap(),
                Chord::parse("space").unwrap()
            ),
            Some(Action::ContextCommands)
        );
        let mut s = Screen::new("editor-page", mode, &[]);
        s.paste("SELECT 1;");
        s.prefix(' ');
        let screen = s.draw(80, 24);
        assert!(screen.contains("Ctrl+W · Editor"), "{screen}");
        assert!(screen.contains("Save now"), "{screen}");
        s.control('f');
        assert!(s.app.console().editor.search().is_some());
        assert_eq!(s.app.console().editor.text(), "SELECT 1;");
    }
}

#[test]
fn escape_and_an_unknown_key_close_the_page_without_editing() {
    let mut s = Screen::new("page-cancel", KeyboardMode::Conventional, &[]);
    s.paste("SELECT 1;");
    for code in [KeyCode::Esc, KeyCode::Char('!')] {
        s.prefix(' ');
        s.code(code);
        assert!(!s.draw(80, 24).contains("Ctrl+W · Editor"));
        assert_eq!(s.app.console().editor.text(), "SELECT 1;");
    }
}

#[test]
fn the_grid_page_shows_each_bound_command_at_the_minimum_size() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut s = Screen::new("grid-page", mode, &[]);
        s.results("SELECT id, label FROM items;");
        let groups = s.app.context_menu();
        s.prefix(' ');
        let screen = s.draw(80, 24);
        for (_, label) in groups.iter().flat_map(|group| &group.keys) {
            assert!(screen.contains(label), "{label}: {screen}");
        }
        if mode == KeyboardMode::Vim {
            s.code(KeyCode::Char('y'));
        } else {
            s.control('c');
        }
        assert_eq!(s.clipboard.borrow().text, "1\n");
        assert!(!s.draw(80, 24).contains("Ctrl+W · Results"));
    }
}

#[test]
fn explorer_row_commands_stay_out_of_the_editor_palette() {
    let mut s = Screen::new("palette-scope", KeyboardMode::Conventional, &[]);
    for query in [
        "edit connection",
        "read catalog",
        "copy name",
        "new console",
        "generate ddl",
    ] {
        let screen = s.palette(query);
        assert!(!palette_offers_command(&screen), "{query}: {screen}");
        s.code(KeyCode::Esc);
    }
    for query in ["add connection", "scripts without"] {
        let screen = s.palette(query);
        assert!(palette_offers_command(&screen), "{screen}");
        s.code(KeyCode::Esc);
    }
    s.prefix('h');
    let target = s
        .app
        .navigator()
        .current(s.app.connections())
        .unwrap()
        .name(s.app.connections())
        .to_owned();
    let screen = s.palette("edit connection");
    assert!(palette_offers_command(&screen), "{screen}");
    assert!(screen.contains(&target), "{screen}");
}

#[test]
fn the_explicit_explorer_page_still_acts_from_the_editor() {
    let mut s = Screen::new("explorer-page", KeyboardMode::Conventional, &[]);
    s.control('w');
    s.code(KeyCode::Tab);
    let screen = s.draw(80, 24);
    assert!(screen.contains("Ctrl+W · Explorer"), "{screen}");
    s.code(KeyCode::Char('e'));
    assert!(s.app.form().is_some());
}

#[test]
fn the_palette_finds_grid_commands_and_technical_aliases() {
    let mut s = Screen::new("grid-palette", KeyboardMode::Conventional, &[]);
    s.results("SELECT id, label FROM items;");
    for query in [
        "copy cell",
        "open value",
        "find loaded",
        "automatic width",
        "close result",
        "previous result",
        "select all",
    ] {
        let screen = s.palette(query);
        assert!(palette_offers_command(&screen), "{query}: {screen}");
        s.code(KeyCode::Esc);
    }
    s.choose("copy cell");
    assert_eq!(s.clipboard.borrow().text, "1\n");
    s.prefix('k');
    let screen = s.palette("EXPLAIN");
    assert!(palette_offers_command(&screen), "{screen}");
    s.code(KeyCode::Esc);
    crate::common::select_row(&mut s.app, 0, &[RowKind::Table], "items");
    let screen = s.palette("DDL");
    assert!(palette_offers_command(&screen), "{screen}");
    assert!(screen.contains("items"), "{screen}");
}

#[test]
fn the_palette_finds_the_letters_of_a_command_in_order_and_shows_the_best_match_first() {
    let mut s = Screen::new("fuzzy-palette", KeyboardMode::Conventional, &[]);
    s.results("SELECT id, label FROM items;");
    s.choose("cpycell");
    assert_eq!(s.clipboard.borrow().text, "1\n");
}

#[test]
fn the_palette_hides_row_commands_for_an_empty_result() {
    let mut s = Screen::new("empty-result", KeyboardMode::Conventional, &[]);
    s.results("SELECT id FROM items WHERE 0;");
    for query in [
        "copy cell",
        "open value",
        "gridOpenRow",
        "find loaded",
        "select all",
    ] {
        let screen = s.palette(query);
        assert!(!palette_offers_command(&screen), "{query}: {screen}");
        s.code(KeyCode::Esc);
    }
}

#[test]
fn a_failed_transaction_offers_rollback_but_not_commit_in_each_access() {
    let mut s = Screen::new("failed-transaction", KeyboardMode::Conventional, &[]);
    s.app.console_mut().transaction = TransactionState::Failed;
    let screen = s.draw(80, 24);
    let hint = screen.lines().last().unwrap();
    assert!(hint.trim().starts_with("Ctrl+W R rollback"), "{hint}");
    assert!(!hint.contains("commit"), "{hint}");
    let screen = s.palette("commit");
    assert!(!screen.contains("Ctrl+W C"), "{screen}");
    s.code(KeyCode::Esc);
    assert!(palette_offers_command(&s.palette("rollback")));
}

#[test]
fn panel_pages_and_the_reserved_palette_hint_use_custom_keys() {
    let mut s = Screen::new(
        "custom-keys",
        KeyboardMode::Conventional,
        &[
            ("contextCommands", &["f8"]),
            ("openPalette", &["f9"]),
            ("gridCopy", &["alt+c"]),
        ],
    );
    s.results("SELECT 1;");
    let screen = s.draw(80, 24);
    assert!(
        screen.lines().last().unwrap().contains("F9 commands"),
        "{screen}"
    );
    s.code(KeyCode::F(8));
    let screen = s.draw(80, 24);
    assert!(screen.contains("Alt+C"), "{screen}");
    s.app
        .on_event(Event::Key(crate::common::alt(KeyCode::Char('c'))));
    assert_eq!(s.clipboard.borrow().text, "1\n");
}

#[test]
fn cell_selection_takes_priority_over_custom_background_shortcuts() {
    let mut s = Screen::new(
        "cell-selection-custom-keys",
        KeyboardMode::Conventional,
        &[("runScript", &["shift+right"]), ("gridCopy", &["alt+c"])],
    );
    s.results("SELECT 'text';");
    s.code(KeyCode::Enter);
    s.draw(80, 24);
    s.app.on_event(Event::Key(shift(KeyCode::Right)));
    s.control('c');
    assert_eq!(s.clipboard.borrow().text, "t");
    assert!(!s.app.console().is_busy());
    s.code(KeyCode::Esc);
    s.app
        .on_event(Event::Key(crate::common::alt(KeyCode::Char('c'))));
    assert_eq!(s.clipboard.borrow().text, "text\n");
}

#[test]
fn a_command_without_a_key_stays_in_the_palette_but_leaves_the_page() {
    let mut s = Screen::new(
        "removed-copy",
        KeyboardMode::Conventional,
        &[("gridCopy", &[])],
    );
    s.results("SELECT 1;");
    assert!(
        !s.app
            .context_menu()
            .iter()
            .flat_map(|group| &group.keys)
            .any(|(_, label)| *label == "Copy")
    );
    s.choose("copy cell");
    assert_eq!(s.clipboard.borrow().text, "1\n");
}

#[test]
fn resizing_the_same_terminal_adds_whole_commands_and_keeps_the_palette() {
    let mut s = Screen::new("resize", KeyboardMode::Conventional, &[]);
    s.prefix('h');
    let all = s.app.hint();
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    let mut counts = Vec::new();
    for width in [80, 100, 120, 160, 200, 80] {
        terminal.backend_mut().resize(width, 24);
        terminal.resize(Rect::new(0, 0, width, 24)).unwrap();
        terminal.draw(|frame| s.app.draw(frame)).unwrap();
        let buffer = terminal.backend().buffer();
        let hint = (0..width)
            .map(|x| buffer[(x, 23)].symbol())
            .collect::<String>();
        assert!(hint.contains("Ctrl+P commands"), "{hint}");
        let commands = hint.trim().split("  ").collect::<Vec<_>>();
        for command in &commands {
            assert!(
                all.split("  ").any(|item| item == *command),
                "{command}: {hint}"
            );
        }
        counts.push(commands.len());
    }
    assert!(
        counts[..5].windows(2).all(|pair| pair[0] <= pair[1]),
        "{counts:?}"
    );
    assert!(counts[4] > counts[0], "{counts:?}");
    assert_eq!(counts[0], counts[5]);
}
