//! The first screen.

use super::*;

#[test]
fn the_first_screen_shows_the_keys_and_the_first_character_ends_it() {
    let mut screen = Screen::new("welcome", Theme::plain(), KeyboardMode::Conventional);
    let shown = screen.screen(100, 30);
    for text in ["SQLN", "Write SQL here", "Ctrl+P", "Run script"] {
        assert!(shown.contains(text), "{text}:\n{shown}");
    }
    screen.code(KeyCode::Char('s'));
    let shown = screen.screen(100, 30);
    assert!(!shown.contains("Write SQL here"), "{shown}");
    assert_eq!(screen.app.console_mut().editor.text(), "s");
}

#[test]
fn the_first_screen_without_a_connection_gives_the_way_to_add_one() {
    let mut screen = Screen::empty(Theme::plain());
    let shown = screen.screen(100, 30);
    assert!(shown.contains("No connection yet"), "{shown}");
    assert!(shown.contains("Ctrl+W h a"), "{shown}");
    assert!(shown.contains("Add a connection"), "{shown}");
}

#[test]
fn the_first_screen_leaves_the_first_row_of_the_editor_free() {
    let mut screen = Screen::new("welcome-row", Theme::plain(), KeyboardMode::Conventional);
    let buffer = screen.buffer(80, 24);
    assert!(
        !rows(&buffer)[2].contains("SQLN"),
        "{}",
        rows(&buffer).join("\n")
    );
    assert!(rows(&buffer).iter().any(|row| row.contains("SQLN")));
}
