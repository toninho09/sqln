//! The menu of the prefix and the explorer page.

use super::*;

#[test]
fn the_menu_of_the_prefix_replaces_the_compressed_hint() {
    let mut screen = Screen::new("menu", Theme::plain(), KeyboardMode::Conventional);
    screen.app.on_event(Event::Key(ctrl('w')));
    let shown = screen.screen(80, 24);
    for text in [
        "Panels",
        "Transaction",
        "Auto or manual",
        "Quit",
        "Ctrl+W …",
    ] {
        assert!(shown.contains(text), "{text}:\n{shown}");
    }
    screen.code(KeyCode::Esc);
    assert!(!screen.screen(80, 24).contains("Panels"));
}

#[test]
fn the_menu_omits_a_removed_key_and_fits_the_minimum_terminal() {
    let overrides = HashMap::from([("quit".to_owned(), Vec::new())]);
    let keymap = Keymap::with_overrides(KeyboardMode::Conventional, &overrides).unwrap();
    let options = Options {
        keymap: Some(keymap),
        ..Options::default()
    };
    let app = App::new(
        options,
        Rc::new(RefCell::new(MemoryClipboard::default())),
        Theme::plain(),
    );
    let groups = app.prefix_menu();
    let keys: Vec<&str> = groups
        .iter()
        .flat_map(|group| &group.keys)
        .map(|(key, _)| key.as_str())
        .collect();
    assert!(!keys.contains(&"q"), "{keys:?}");
    // The menu has three columns inside 76 columns, each with a space at its start.
    assert!(widest_row(&groups) <= 24, "{}", widest_row(&groups));
    let page = app.explorer_menu();
    assert!(widest_row(&page) <= 24, "{}", widest_row(&page));
}

#[test]
fn the_menu_names_the_explorer_page_at_the_minimum_terminal() {
    let mut screen = Screen::new("menu-new-rows", Theme::plain(), KeyboardMode::Conventional);
    screen.code_ctrl_w();
    let shown = screen.screen(80, 24);
    for text in ["Tab  Explorer commands", "Quit", "Tab explorer"] {
        assert!(shown.contains(text), "{text}:\n{shown}");
    }
}

#[test]
fn an_empty_group_does_not_change_the_menu() {
    let group = |title, rows| KeyGroup {
        title,
        keys: vec![("k".to_owned(), "Label"); rows],
    };
    let shown: Vec<KeyGroup> = ["A", "B", "C", "D", "E", "F"]
        .map(|title| group(title, 1))
        .to_vec();
    let mut with_empty = shown.clone();
    with_empty.extend(["G", "H", "I"].map(|title| group(title, 0)));
    let draw = |groups: &[KeyGroup]| {
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal
            .draw(|frame| {
                draw_which_key(frame, frame.area(), "Menu", groups, &Theme::plain());
            })
            .unwrap();
        terminal.backend().buffer().clone()
    };
    assert_eq!(draw(&shown), draw(&with_empty));
}

#[test]
fn the_explorer_page_fits_the_minimum_terminal_and_names_its_row() {
    let mut screen = Screen::new("menu-page", Theme::plain(), KeyboardMode::Conventional);
    screen.prefix('h');
    screen.code_ctrl_w();
    screen.code(KeyCode::Tab);
    let shown = screen.screen(80, 24);
    for text in [
        "Ctrl+W · Explorer · ",
        "n    New console",
        "/    Filter the tables",
    ] {
        assert!(shown.contains(text), "{text}:\n{shown}");
    }
    screen.code(KeyCode::Esc);
    assert!(!screen.screen(80, 24).contains("Ctrl+W · Explorer"));
}
