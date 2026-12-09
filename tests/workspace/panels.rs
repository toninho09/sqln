//! Panels, buttons, help, and small terminals.

use super::*;

#[test]
fn a_collapsed_navigator_keeps_the_editor_and_the_results() {
    let mut f = Fixture::new("collapse", "");
    f.run("SELECT 'a value' AS shown;");
    f.navigator();
    f.prefix('b');
    assert!(
        !f.app.navigator_focused(),
        "the focus leaves the hidden panel"
    );
    f.assert_not_sees("● collapse.db");
    f.assert_sees("a value");
    f.assert_sees("SELECT 'a value'");
    f.prefix('h');
    assert!(!f.app.navigator_focused(), "a hidden panel takes no focus");
    f.prefix('b');
    f.assert_sees("▸ collapse.db");
}

#[test]
fn a_drag_on_the_dividers_changes_the_panels() {
    let mut f = Fixture::new("dividers", "");
    f.run("SELECT 'a value' AS shown;");
    f.buffer();
    let left = MouseEventKind::Down(MouseButton::Left);
    let drag = MouseEventKind::Drag(MouseButton::Left);
    let up = MouseEventKind::Up(MouseButton::Left);

    f.app.on_event(mouse(left, 24, 5));
    f.app.on_event(mouse(drag, 40, 5));
    f.app.on_event(mouse(up, 40, 5));
    assert_eq!(f.app.navigator().width, 40);
    let buffer = f.buffer();
    assert_eq!(buffer[(40, 5)].symbol(), "│");

    f.app.on_event(mouse(left, 24, 5));
    f.app.on_event(mouse(drag, 99, 5));
    f.app.on_event(mouse(up, 99, 5));
    assert_eq!(
        f.app.navigator().width,
        40,
        "a press away from the divider moves nothing"
    );

    f.app.on_event(mouse(left, 40, 5));
    f.app.on_event(mouse(drag, 99, 5));
    f.app.on_event(mouse(up, 99, 5));
    assert_eq!(
        f.app.navigator().width,
        60,
        "the console keeps its minimum width"
    );

    let (column, row) = f.locate("Messages");
    let free = column + 20;
    f.click(free, row);
    f.app.on_event(mouse(drag, free, 8));
    f.app.on_event(mouse(up, free, 8));
    let (_, moved) = f.locate("Messages");
    assert!(moved < row, "{moved} {row}");
    f.assert_sees("a value");
}

#[test]
fn the_explorer_on_the_right_moves_its_panel_focus_keys_and_divider() {
    let path = database("right-side", "");
    let options = Options {
        database: Some(path.clone()),
        explorer_side: ExplorerSide::Right,
        ..Options::default()
    };
    let mut f = Fixture::with_options(vec![path], options);
    f.run("SELECT 'a value' AS shown;");
    // The explorer takes the last 24 columns, after the divider. Its title starts
    // after one space.
    let (column, _) = f.locate("EXPLORER");
    assert_eq!(column, WIDTH - 23);
    assert_eq!(f.buffer()[(WIDTH - 25, 5)].symbol(), "│");
    f.assert_sees("a value");

    // The focus keys follow the screen: right goes to the explorer, left leaves it.
    f.prefix('h');
    assert!(!f.app.navigator_focused());
    f.prefix('l');
    assert!(f.app.navigator_focused());
    f.prefix('l');
    assert!(f.app.navigator_focused());
    f.prefix('h');
    assert!(!f.app.navigator_focused());

    let left = MouseEventKind::Down(MouseButton::Left);
    let drag = MouseEventKind::Drag(MouseButton::Left);
    let up = MouseEventKind::Up(MouseButton::Left);
    f.app.on_event(mouse(left, WIDTH - 25, 5));
    f.app.on_event(mouse(drag, WIDTH - 41, 5));
    f.app.on_event(mouse(up, WIDTH - 41, 5));
    assert_eq!(f.app.navigator().width, 40);
    assert_eq!(f.buffer()[(WIDTH - 41, 5)].symbol(), "│");

    f.app.on_event(mouse(left, WIDTH - 41, 5));
    f.app.on_event(mouse(drag, 0, 5));
    f.app.on_event(mouse(up, 0, 5));
    assert_eq!(
        f.app.navigator().width,
        60,
        "the console keeps its minimum width"
    );
}

#[test]
fn the_buttons_run_and_follow_the_state_of_the_console() {
    let mut f = Fixture::new("buttons", "CREATE TABLE t(a);");
    f.write("INSERT INTO t VALUES (1);");
    f.click_text("[Run statement]");
    f.idle();
    assert_eq!(f.query(0, "SELECT count(*) FROM t"), 1);

    f.click_text("[Auto]");
    assert!(f.app.console().manual);
    f.assert_sees("[Manual]");
    f.prefix('k');
    f.click_text("[Run statement]");
    f.idle();
    f.pump_sees("Transaction open");
    assert_eq!(f.query(0, "SELECT count(*) FROM t"), 1);
    f.click_text("[Commit]");
    f.pump_sees("No transaction");
    assert_eq!(f.query(0, "SELECT count(*) FROM t"), 2);
    f.click_text("[Rollback]");
    f.assert_sees("No transaction is open.");
}

#[test]
fn the_stop_button_ends_a_script() {
    let mut f = Fixture::new("button-stop", "");
    f.app.console_mut().editor.on_paste(LONG);
    f.click_text("[Run script]");
    f.pump_sees(" 1 ●");
    f.click_text("[Stop]");
    f.idle();
    f.assert_sees("■");
}

#[test]
fn sqlite_has_no_schema_choice() {
    let mut f = Fixture::new("no-schema", "");
    f.assert_not_sees("Schema:");
    f.prefix('d');
    f.assert_sees("no schema or database choice");
}

#[test]
fn the_help_screen_follows_the_panel_and_the_mode() {
    let path = database("help", "");
    let mut f = Fixture::open(vec![path], KeyboardMode::Vim);
    f.code(KeyCode::F(1));
    for _ in sqln::ui::text::GUIDE {
        f.code(KeyCode::Tab);
    }
    f.assert_sees("Help · Vim · Editor");
    f.assert_sees("Open the suggestions");
    f.code(KeyCode::Esc);
    f.navigator();
    f.code(KeyCode::F(1));
    for _ in sqln::ui::text::GUIDE {
        f.code(KeyCode::Tab);
    }
    f.assert_sees("Help · Vim · Navigator");
    f.assert_sees("Add a connection");
    f.assert_not_sees("Open the suggestions");
    f.code(KeyCode::Esc);
    f.prefix('j');
    f.prefix('?');
    for _ in sqln::ui::text::GUIDE {
        f.code(KeyCode::Tab);
    }
    f.assert_sees("Help · Vim · Results");
    f.assert_sees("Copy as TSV");
    f.assert_sees("ctrl+c, y");
}

#[test]
fn a_small_terminal_keeps_the_consoles_and_the_navigator() {
    let mut f = Fixture::new("small", "");
    f.run("SELECT 'kept' AS a;");
    f.navigator();
    f.code(KeyCode::Char('n'));
    f.prefix('p');
    let small = f.buffer_at(70, 20);
    assert!(rows(&small).join("\n").contains("Small terminal"));
    assert_eq!(f.app.consoles().len(), 2);
    f.assert_sees("kept");
}

#[test]
fn every_screen_fits_the_minimum_terminal() {
    let mut f = Fixture::new("minimum", "");
    f.run("SELECT 1 AS a;");
    let screen = rows(&f.buffer_at(80, 24)).join("\n");
    assert!(screen.contains("[Rollback]"), "{screen}");
    f.navigator();
    f.code(KeyCode::Char('a'));
    let screen = rows(&f.buffer_at(80, 24)).join("\n");
    for text in ["Type", "[Test connection]", "[Save]", "[Cancel]"] {
        assert!(screen.contains(text), "{text}\n{screen}");
    }
    // The largest section also fits.
    f.focus_form(Field::Icon);
    let screen = rows(&f.buffer_at(80, 24)).join("\n");
    for text in ["Connect limit", "Idle limit", "Icon", "[Save]"] {
        assert!(screen.contains(text), "{text}\n{screen}");
    }
}
