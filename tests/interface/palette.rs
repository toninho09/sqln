//! The command palette.

use super::*;

#[test]
fn the_palette_filters_and_runs_a_command() {
    let mut screen = Screen::new("palette-run", Theme::plain(), KeyboardMode::Conventional);
    screen.write("SELECT 7 AS seven;");
    screen.palette();
    assert!(screen.screen(100, 30).contains("Commands"));
    screen.type_text("run script");
    let shown = screen.screen(100, 30);
    assert!(shown.contains("Run script"), "{shown}");
    assert!(!shown.contains("Close the tab"), "{shown}");
    screen.code(KeyCode::Enter);
    assert!(
        !screen.screen(100, 30).contains("Commands"),
        "Enter closes the window"
    );
    screen.pump_until("seven");
}

#[test]
fn escape_closes_the_palette_and_its_text_does_not_reach_the_editor() {
    let mut screen = Screen::new("palette-esc", Theme::plain(), KeyboardMode::Conventional);
    screen.palette();
    screen.type_text("abc");
    screen.code(KeyCode::Esc);
    assert!(!screen.screen(100, 30).contains("Commands"));
    assert_eq!(screen.app.console_mut().editor.text(), "");
}

#[test]
fn the_second_key_of_the_palette_works() {
    let mut screen = Screen::new("palette-prefix", Theme::plain(), KeyboardMode::Vim);
    screen.prefix(':');
    assert!(screen.screen(100, 30).contains("Commands"));
}

#[test]
fn a_paste_goes_to_the_filter_of_the_palette() {
    let mut screen = Screen::new("palette-paste", Theme::plain(), KeyboardMode::Conventional);
    screen.palette();
    screen.write("settings");
    assert!(screen.screen(100, 30).contains("Open the settings"));
    assert_eq!(screen.app.console_mut().editor.text(), "");
}

#[test]
fn the_palette_works_with_the_mouse() {
    let mut screen = Screen::new("palette-mouse", Theme::plain(), KeyboardMode::Conventional);
    screen.palette();
    screen.type_text("settings");
    let (column, row) = screen.locate("Open the settings");
    screen.click(column, row);
    let shown = screen.screen(100, 30);
    assert!(!shown.contains("Commands"), "{shown}");
    assert!(
        shown.contains("no configuration files"),
        "the command ran:\n{shown}"
    );
}

#[test]
fn the_wheel_moves_the_cursor_of_the_palette() {
    let wheel = |kind| {
        Event::Mouse(MouseEvent {
            kind,
            column: 0,
            row: 0,
            modifiers: KeyModifiers::NONE,
        })
    };
    let mut screen = Screen::new("palette-wheel", Theme::plain(), KeyboardMode::Conventional);
    screen.palette();
    let first = screen.buffer(100, 30);

    screen.app.on_event(wheel(MouseEventKind::ScrollDown));
    let second = screen.buffer(100, 30);
    assert_ne!(first, second);
    screen.app.on_event(wheel(MouseEventKind::ScrollUp));
    assert_eq!(first, screen.buffer(100, 30));
    screen.code(KeyCode::Down);
    assert_eq!(
        second,
        screen.buffer(100, 30),
        "the wheel acts as the arrow"
    );
}

#[test]
fn the_palette_shows_only_commands_that_have_an_effect() {
    let mut screen = Screen::new("palette-state", Theme::plain(), KeyboardMode::Conventional);
    screen.palette();
    screen.write("rollback");
    assert!(!palette_offers_command(&screen.screen(100, 30)));
    screen.code(KeyCode::Esc);

    screen.write("BEGIN;");
    screen.code(KeyCode::F(5));
    // The state of the transaction arrives before the end of the run.
    screen.pump_until("Transaction open · Idle");
    screen.palette();
    screen.write("rollback");
    assert!(palette_offers_command(&screen.screen(100, 30)));
    screen.code(KeyCode::Enter);
    screen.pump_until("No transaction");
}

#[test]
fn the_palette_hides_the_console_commands_in_a_table() {
    let mut screen = Screen::new("palette-table", Theme::plain(), KeyboardMode::Conventional);
    screen.prefix('h');
    screen.code(KeyCode::Right);
    screen.pump_until("main");
    screen.code(KeyCode::Down);
    screen.code(KeyCode::Down);
    screen.code(KeyCode::Right);
    screen.pump_until("users");
    screen.code(KeyCode::Down);
    screen.code(KeyCode::Enter);
    screen.pump_until("users (table)");
    screen.palette();
    screen.write("run the");
    assert!(!palette_offers_command(&screen.screen(100, 30)));
}

#[test]
fn the_palette_shows_a_panel_key_only_in_its_panel() {
    let key_of_row = |screen: &mut Screen| {
        let (column, row) = screen.locate("Add a connection");
        let buffer = screen.buffer(100, 30);
        let line = &rows(&buffer)[usize::from(row)];
        let after: String = line
            .chars()
            .skip(usize::from(column) + "Add a connection".len())
            .collect();
        after.split_whitespace().next().unwrap_or("").to_owned()
    };
    let mut screen = Screen::new("palette-key", Theme::plain(), KeyboardMode::Conventional);
    screen.palette();
    screen.write("add a connection");
    assert_eq!(
        key_of_row(&mut screen),
        "│",
        "the key of a panel means nothing in the editor"
    );
    screen.code(KeyCode::Esc);
    screen.prefix('h');
    screen.palette();
    screen.write("add a connection");
    assert_eq!(key_of_row(&mut screen), "a");
}
