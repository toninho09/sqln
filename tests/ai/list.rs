//! The AI row of the suggestion list.

use super::*;

#[test]
fn ai_is_above_local_items_but_not_initially_selected() {
    let mut f = crate::common::Fixture::conventional("sel");
    f.editor.set_cursor(Index2::new(0, 3));
    f.editor.set_ai_available(true);
    f.press(ctrl(' '));
    // The list starts at the first local item, above the two AI rows.
    assert_eq!(f.editor.suggestions().unwrap().selected, 2);
    f.press(key(KeyCode::Up));
    assert_eq!(f.editor.suggestions().unwrap().selected, 1);
    f.press(key(KeyCode::Tab));
    assert_eq!(
        f.editor.take_ai_request(),
        Some(sqln::editor::ai::AiSelection::Plain)
    );
    assert_eq!(f.text(), "sel");
}

#[test]
fn the_request_row_sits_above_the_plain_ai_row() {
    let mut f = crate::common::Fixture::conventional("sel");
    f.editor.set_cursor(Index2::new(0, 3));
    f.editor.set_ai_available(true);
    f.press(ctrl(' '));
    f.press(key(KeyCode::Up));
    f.press(key(KeyCode::Up));
    assert_eq!(f.editor.suggestions().unwrap().selected, 0);
    f.press(key(KeyCode::Up));
    // The selection wraps to the last local item.
    let count = f.editor.suggestions().unwrap().completion.items.len();
    assert_eq!(f.editor.suggestions().unwrap().selected, count + 1);
    f.press(key(KeyCode::Down));
    assert_eq!(f.editor.suggestions().unwrap().selected, 0);
    f.press(key(KeyCode::Tab));
    assert_eq!(
        f.editor.take_ai_request(),
        Some(sqln::editor::ai::AiSelection::Request)
    );
}

#[test]
fn explicit_ai_only_list_handles_repeated_arrows_without_panics() {
    let mut f = crate::common::Fixture::conventional("-- describe a query");
    f.editor.set_cursor(Index2::new(0, 19));
    f.editor.set_ai_available(true);
    f.press(ctrl(' '));
    // The plain row stays the first selection of an AI-only list.
    assert_eq!(f.editor.suggestions().unwrap().selected, 1);
    for _ in 0..5 {
        f.press(key(KeyCode::Up));
        f.press(key(KeyCode::Down));
    }
    assert_eq!(f.editor.suggestions().unwrap().selected, 1);
    f.press(key(KeyCode::Tab));
    assert_eq!(
        f.editor.take_ai_request(),
        Some(sqln::editor::ai::AiSelection::Plain)
    );
}

#[test]
fn typing_no_local_match_does_not_open_an_ai_only_list() {
    let mut f = crate::common::Fixture::conventional("");
    f.editor.set_ai_available(true);
    f.write("zzzzzz");
    assert!(f.editor.suggestions().is_none());
}

#[test]
fn a_selection_refuses_ai_completion_and_keeps_the_selection() {
    let server = Server::new("42", Duration::ZERO);
    let mut app = app("ai-selection-refused", server.provider());
    app.on_event(Event::Paste("SELECT x".into()));
    app.console_mut().editor.set_cursor(Index2::new(0, 7));
    app.on_event(Event::Key(shift(KeyCode::Right)));
    let selected = app.console().editor.selected_text();
    // The palette command refuses: the completion works at the cursor only.
    app.on_event(Event::Key(ctrl('p')));
    for c in "complete with".chars() {
        app.on_event(Event::Key(key(KeyCode::Char(c))));
    }
    app.on_event(Event::Key(key(KeyCode::Enter)));
    let shown = screen(&mut app);
    assert!(
        shown.contains("AI completion works at the cursor"),
        "{shown}"
    );
    // The selection stays, and no answer starts.
    assert_eq!(app.console().editor.selected_text(), selected);
    assert!(!app.console().editor.has_ghosts());
}

#[test]
fn an_explicit_list_hides_the_ai_row_under_a_selection() {
    let mut f = crate::common::Fixture::conventional("SELECT name FROM users");
    f.editor.set_ai_available(true);
    // Without a selection, the explicit list carries the AI row.
    f.press(ctrl(' '));
    assert!(f.editor.suggestions().is_some_and(|l| l.ai));
    f.press(key(KeyCode::Esc));
    // With a selection, the local list shows and the AI row hides.
    f.editor.set_cursor(Index2::new(0, 20));
    f.press(shift(KeyCode::Right));
    f.press(ctrl(' '));
    assert!(f.editor.suggestions().is_some_and(|l| !l.ai));
}
