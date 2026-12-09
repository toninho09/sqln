//! The Ctrl+W prefix, small terminals, clicks, drags, the wheel, and the hint bar.

use super::*;

#[test]
fn each_hint_fits_the_minimum_terminal_width() {
    use sqln::input::SuggestionKeys;
    use sqln::ui::kit::feedback::{HintItem, hint_text};
    use sqln::ui::text;
    for parts in [
        text::HINT_FILTER,
        text::HINT_GRID_SEARCH,
        text::HINT_SEARCH,
        text::HINT_PICKER,
        text::HINT_CHOOSE,
        text::HINT_NAME,
        text::HINT_SETTINGS_TEXT,
        text::HINT_CONFLICTS,
        text::HINT_CONFIG_ERROR,
        text::HINT_FORM,
        text::HINT_FORM_TEXT,
        text::HINT_FORM_BUTTON,
        text::HINT_DIALOG,
        text::HINT_OVERLAY,
        text::HINT_PREFIX,
        text::HINT_PALETTE,
        text::AUTH_PASSWORD_HINT,
        text::AUTH_REFUSED_HINT,
    ] {
        let hint = hint_text(&HintItem::of(parts));
        assert!(hint.chars().count() < 80, "{hint}");
    }
    for keys in [
        SuggestionKeys::Tab,
        SuggestionKeys::Enter,
        SuggestionKeys::Both,
    ] {
        for others in [text::LIST_EDITOR_KEYS, text::LIST_FILTER_KEYS] {
            let hint = hint_text(&HintItem::of(&text::hint_list(keys, others)));
            assert!(hint.chars().count() < 80, "{hint}");
        }
    }
    for message in [
        text::RESULT_READING,
        text::CLIPBOARD_UNAVAILABLE,
        text::COPY_SENT_TO_TERMINAL,
    ] {
        assert!(message.chars().count() < 80, "{message}");
    }
}

#[test]
fn the_prefix_closes_the_last_tab_and_shows_the_home_screen() {
    let mut app = app(KeyboardMode::Conventional);
    send(&mut app, ctrl('w'));
    assert!(screen(&draw_app(&mut app, 80, 24)).contains("Close the tab"));
    send(&mut app, key(KeyCode::Char('c')));
    assert!(app.home());
    assert!(!app.should_quit());
}

#[test]
fn escape_cancels_the_prefix_and_the_next_letter_is_text() {
    let mut app = app(KeyboardMode::Conventional);
    send(&mut app, ctrl('w'));
    send(&mut app, key(KeyCode::Esc));
    send(&mut app, key(KeyCode::Char('c')));
    assert!(!app.should_quit());
    assert_eq!(app.console_mut().editor.text(), "c");
}

#[test]
fn the_prefix_works_in_vim_normal_mode() {
    let mut app = app(KeyboardMode::Vim);
    send(&mut app, ctrl('w'));
    send(&mut app, key(KeyCode::Char('c')));
    assert!(app.home());
}

#[test]
fn the_list_has_priority_over_the_prefix_keys() {
    let mut app = app(KeyboardMode::Conventional);
    for c in "sel".chars() {
        send(&mut app, key(KeyCode::Char(c)));
    }
    assert!(screen(&draw_app(&mut app, 80, 24)).contains("Tab accept"));
    send(&mut app, key(KeyCode::Esc));
    assert!(!screen(&draw_app(&mut app, 80, 24)).contains("Tab accept"));
}

#[test]
fn a_small_terminal_shows_the_size_and_keeps_the_text() {
    let mut app = app(KeyboardMode::Conventional);
    send(&mut app, key(KeyCode::Char('x')));
    let small = screen(&draw_app(&mut app, 52, 14));
    assert!(
        small.contains("52 x 14") && small.contains("80 x 24"),
        "{small}"
    );
    assert!(screen(&draw_app(&mut app, 80, 24)).contains('x'));
    assert_eq!(app.console_mut().editor.text(), "x");
}

#[test]
fn a_key_release_has_no_effect() {
    let mut app = app(KeyboardMode::Conventional);
    let mut event = key(KeyCode::Char('x'));
    event.kind = crossterm::event::KeyEventKind::Release;
    send(&mut app, event);
    assert_eq!(app.console_mut().editor.text(), "");
}

#[test]
fn a_click_moves_the_cursor_and_past_the_end_uses_the_line_end() {
    let mut app = app(KeyboardMode::Conventional);
    app.on_event(Event::Paste("abc\nde".to_owned()));
    draw_app(&mut app, 80, 24);
    let gutter = LEFT;

    app.on_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        gutter + 1,
        TOP,
    ));
    assert_eq!(app.console_mut().editor.cursor(), Index2::new(0, 1));
    app.on_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        gutter + 30,
        TOP + 1,
    ));
    assert_eq!(app.console_mut().editor.cursor(), Index2::new(1, 2));
    app.on_event(mouse(MouseEventKind::Down(MouseButton::Left), gutter, 10));
    assert_eq!(
        app.console_mut().editor.cursor(),
        Index2::new(1, 2),
        "a click below the text uses its end"
    );
}

#[test]
fn a_click_on_wide_characters_keeps_the_column() {
    let mut app = app(KeyboardMode::Conventional);
    app.on_event(Event::Paste("日本語".to_owned()));
    draw_app(&mut app, 80, 24);
    app.on_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        LEFT + 2,
        TOP,
    ));
    assert_eq!(app.console_mut().editor.cursor(), Index2::new(0, 1));
}

#[test]
fn a_tab_character_counts_as_its_display_width() {
    let mut app = app(KeyboardMode::Conventional);
    app.on_event(Event::Paste("\tab".to_owned()));
    draw_app(&mut app, 80, 24);
    app.on_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        LEFT + 5,
        TOP,
    ));
    assert_eq!(app.console_mut().editor.cursor(), Index2::new(0, 2));
}

#[test]
fn a_click_on_the_hint_row_leaves_the_cursor_in_place() {
    let mut app = app(KeyboardMode::Conventional);
    app.on_event(Event::Paste("ab\ncd".to_owned()));
    draw_app(&mut app, 80, 24);
    app.on_event(mouse(MouseEventKind::Down(MouseButton::Left), 2, 23));
    assert_eq!(app.console_mut().editor.cursor(), Index2::new(1, 2));
}

#[test]
fn vim_click_stops_on_the_last_character_and_a_drag_selects() {
    let mut app = app(KeyboardMode::Vim);
    app.on_event(Event::Paste("abcdef".to_owned()));
    draw_app(&mut app, 80, 24);
    app.on_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        LEFT + 40,
        TOP,
    ));
    assert_eq!(app.console_mut().editor.cursor(), Index2::new(0, 5));
    app.on_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        LEFT + 1,
        TOP,
    ));
    app.on_event(mouse(
        MouseEventKind::Drag(MouseButton::Left),
        LEFT + 3,
        TOP,
    ));
    assert_eq!(
        app.console_mut().editor.selected_text().as_deref(),
        Some("bcd")
    );
}

#[test]
fn vim_insert_click_past_the_end_stops_after_the_last_character() {
    let mut app = app(KeyboardMode::Vim);
    app.on_event(Event::Paste("abcdef".to_owned()));
    app.on_event(Event::Key(key(KeyCode::Char('i'))));
    draw_app(&mut app, 80, 24);
    app.on_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        LEFT + 40,
        TOP,
    ));
    assert_eq!(app.console_mut().editor.cursor(), Index2::new(0, 6));
    app.on_event(Event::Key(key(KeyCode::Char('g'))));
    assert_eq!(app.console_mut().editor.text(), "abcdefg");
}

#[test]
fn a_drag_selects_with_the_exclusive_end() {
    let mut app = app(KeyboardMode::Conventional);
    app.on_event(Event::Paste("abcdef".to_owned()));
    draw_app(&mut app, 80, 24);
    app.on_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        LEFT + 1,
        TOP,
    ));
    app.on_event(mouse(
        MouseEventKind::Drag(MouseButton::Left),
        LEFT + 4,
        TOP,
    ));
    assert_eq!(
        app.console_mut().editor.selected_text().as_deref(),
        Some("bcd")
    );
    send(&mut app, key(KeyCode::Char('x')));
    assert_eq!(app.console_mut().editor.text(), "axef");
}

#[test]
fn the_wheel_scrolls_the_text() {
    let mut app = app(KeyboardMode::Conventional);
    app.on_event(Event::Paste("row\n".repeat(200)));
    draw_app(&mut app, 80, 24);
    let (_, before) = app.console_mut().editor.state.viewport_offset();
    app.on_event(mouse(MouseEventKind::ScrollUp, 10, 5));
    let (_, after) = app.console_mut().editor.state.viewport_offset();
    assert_eq!(after, before - 1);
}

fn hint_app(keyboard: KeyboardMode, keymap: Option<Keymap>) -> App {
    hint_app_on(keyboard, keymap, None)
}

fn hint_app_on(
    keyboard: KeyboardMode,
    keymap: Option<Keymap>,
    database: Option<std::path::PathBuf>,
) -> App {
    let options = Options {
        keyboard,
        keymap,
        database,
        ..Options::default()
    };
    App::new(
        options,
        Rc::new(RefCell::new(MemoryClipboard::default())),
        Theme::plain(),
    )
}

fn press_prefix(app: &mut App, c: char) {
    app.on_event(Event::Key(ctrl('w')));
    app.on_event(Event::Key(key(KeyCode::Char(c))));
}

#[test]
fn the_keys_of_the_hint_bar_fit_the_minimum_width() {
    for keyboard in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut app = hint_app(keyboard, None);
        let hint = |app: &mut App| {
            let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
            terminal.draw(|frame| app.draw(frame)).unwrap();
            line(terminal.backend().buffer(), 23).trim().to_owned()
        };
        let mut hints = vec![hint(&mut app)];
        app.on_event(Event::Key(ctrl('w')));
        hints.push(hint(&mut app));
        app.on_event(Event::Key(key(KeyCode::Esc)));
        press_prefix(&mut app, 'j');
        hints.push(hint(&mut app));
        press_prefix(&mut app, 'h');
        hints.push(hint(&mut app));
        for hint in hints {
            assert!(!hint.is_empty());
            assert!(hint.chars().count() <= 80, "{hint}");
        }
    }
}

#[test]
fn the_explorer_page_shows_the_keys_of_the_key_map() {
    let overrides = HashMap::from([("navigatorStructure".to_owned(), vec!["u".to_owned()])]);
    let keymap = Keymap::with_overrides(KeyboardMode::Conventional, &overrides).unwrap();
    let database = crate::common::temp_db!("explorer-key-map");
    rusqlite::Connection::open(&database)
        .unwrap()
        .execute_batch("CREATE TABLE t(a);")
        .unwrap();
    let app = hint_app_on(KeyboardMode::Conventional, Some(keymap), Some(database));
    let page = crate::common::explorer_page(&app);
    assert!(
        page.contains(&"u Show the structure".to_owned()),
        "{page:?}"
    );
}

#[test]
fn the_hint_bar_shows_the_keys_of_the_key_map() {
    let overrides = HashMap::from([
        ("run".to_owned(), vec!["f6".to_owned()]),
        ("help".to_owned(), Vec::new()),
        ("nextTab".to_owned(), vec!["ctrl+w u".to_owned()]),
    ]);
    let keymap = Keymap::with_overrides(KeyboardMode::Conventional, &overrides).unwrap();
    let database = crate::common::temp_db!("hint-key-map");
    rusqlite::Connection::open(&database)
        .unwrap()
        .execute_batch("CREATE TABLE t(a);")
        .unwrap();
    let mut app = hint_app_on(KeyboardMode::Conventional, Some(keymap), Some(database));
    let hint = app.hint();
    assert!(hint.contains("F6 run"), "{hint}");
    assert!(!hint.starts_with("F5"), "{hint}");
    assert!(!hint.contains("help"), "{hint}");
    // The menu names the next tab only with a second tab.
    press_prefix(&mut app, 'h');
    app.on_event(Event::Key(key(KeyCode::Char('n'))));
    let keys: Vec<String> = app
        .prefix_menu()
        .into_iter()
        .flat_map(|group| group.keys)
        .map(|(key, _)| key)
        .collect();
    assert!(keys.contains(&"u".to_owned()), "{keys:?}");
    assert!(keys.contains(&"N".to_owned()), "{keys:?}");
    assert!(!keys.contains(&"?".to_owned()), "{keys:?}");
}
