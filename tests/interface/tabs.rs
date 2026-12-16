//! Main tabs, close marks, badges, and the hint bar.

use super::*;

#[test]
fn the_menu_and_quit_buttons_stand_at_the_right_end_and_the_tabs_stop_before_them() {
    let theme = Theme::plain();
    let views: Vec<TabView> = (0..9)
        .map(|index| TabView {
            label: format!("console-{index}"),
            badge: None,
            right: false,
        })
        .collect();
    let mut terminal = Terminal::new(TestBackend::new(80, 1)).unwrap();
    let mut drawn = (Vec::new(), sqln::ui::TabButtons::default());
    terminal
        .draw(|frame| drawn = draw_main_tabs(frame, frame.area(), views, 8, &theme))
        .unwrap();
    let (tabs, buttons) = drawn;
    let row = rows(terminal.backend().buffer()).remove(0);
    assert!(row.ends_with(" [Menu]  [Quit] "), "{row}");
    assert_eq!((buttons.quit.x, buttons.quit.width), (73, 6));
    assert_eq!((buttons.menu.x, buttons.menu.width), (65, 6));
    assert!(tabs.iter().all(|tab| tab.end <= 64), "{tabs:?}");
    // The active tab stays on the row.
    assert_eq!(tabs.last().unwrap().index, 8);
}

#[test]
fn the_close_mark_stands_at_the_end_of_each_tab_in_each_set() {
    for (theme, mark) in [
        (Theme::plain(), "X"),
        (Theme::ansi(), "×"),
        (Theme::astrodark(), "×"),
    ] {
        let (row, tabs) = main_tabs(40, &["one", "second"], 1, &theme);
        let cell = |column: u16| row.chars().nth(usize::from(column)).unwrap().to_string();
        assert_eq!(
            tabs[0],
            MainTab {
                start: 0,
                end: 7,
                close: Some(5),
                index: 0
            }
        );
        assert_eq!(
            tabs[1],
            MainTab {
                start: 7,
                end: 17,
                close: Some(15),
                index: 1
            }
        );
        assert_eq!(cell(5), mark, "{row}");
        assert_eq!(cell(15), mark, "{row}");
    }
}

#[test]
fn a_tab_that_the_row_cuts_has_no_close_mark() {
    let theme = Theme::plain();
    // The second tab needs ten columns, and the row keeps six of them.
    let (row, tabs) = main_tabs(13, &["one", "second"], 0, &theme);
    assert_eq!(
        tabs[1],
        MainTab {
            start: 7,
            end: 13,
            close: None,
            index: 1
        }
    );
    assert_eq!(row, " one X  secon");
    // With the column of the mark on the row, the tab keeps its mark.
    let (row, tabs) = main_tabs(16, &["one", "second"], 0, &theme);
    assert_eq!(tabs[1].close, Some(15));
    assert!(row.ends_with('X'), "{row}");
}

#[test]
fn the_hint_bar_gives_the_keys_and_their_effects_two_styles() {
    let theme = Theme::astrodark();
    let mut screen = Screen::new("hint-styles", theme, KeyboardMode::Conventional);
    screen.prefix('h');
    let buffer = screen.buffer(100, 30);
    for key in ["Enter", "n new", "Right", "Ctrl+P"] {
        assert_eq!(hint_cell(&buffer, key).fg, theme.key.fg.unwrap(), "{key}");
    }
    for effect in ["console", "new", "expand", "commands"] {
        assert_eq!(
            hint_cell(&buffer, effect).fg,
            theme.hint.fg.unwrap(),
            "{effect}"
        );
    }
}

#[test]
fn the_hint_bar_separates_the_keys_without_color() {
    let mut screen = Screen::new("hint-plain", Theme::plain(), KeyboardMode::Conventional);
    screen.prefix('h');
    let buffer = screen.buffer(100, 30);
    assert!(
        hint_cell(&buffer, "Enter")
            .modifier
            .contains(Modifier::BOLD)
    );
    assert!(
        hint_cell(&buffer, "console")
            .modifier
            .contains(Modifier::DIM)
    );
}

#[test]
fn a_note_in_the_hint_bar_has_no_key_style() {
    let theme = Theme::astrodark();
    let mut screen = Screen::new("hint-note", theme, KeyboardMode::Conventional);
    screen.palette();
    let buffer = screen.buffer(100, 30);
    let row = rows(&buffer).pop().unwrap();
    assert!(row.starts_with(" Write to filter  Up/Down move"), "{row}");
    assert_eq!(
        hint_cell(&buffer, "Write to filter").fg,
        theme.hint.fg.unwrap()
    );
    assert_eq!(hint_cell(&buffer, "Enter").fg, theme.key.fg.unwrap());
}

#[test]
fn the_explorer_shows_the_first_commands_of_a_connection_at_the_minimum_width() {
    for keyboard in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut screen = Screen::new("hint-width", Theme::plain(), keyboard);
        screen.prefix('h');
        let row = rows(&screen.buffer(80, 24)).pop().unwrap();
        assert_eq!(row.chars().count(), 80);
        assert!(
            row.contains(
                "Enter console  n new console  Right expand  r refresh  e edit  Ctrl+P commands"
            ),
            "{row}"
        );
    }
}

#[test]
fn a_badge_stands_at_the_start_of_the_tab_and_the_close_mark_stays_at_the_end() {
    let theme = Theme::plain();
    let badge = Some((" ok ".to_owned(), theme.run_done));
    let views = vec![
        TabView {
            label: "one".to_owned(),
            badge,
            right: false,
        },
        TabView {
            label: "two".to_owned(),
            badge: None,
            right: false,
        },
    ];
    let (row, tabs) = draw_views(40, views, 0, &theme);
    assert!(row.starts_with("  ok  one X  two X "), "{row}");
    assert_eq!(
        tabs[0],
        MainTab {
            start: 0,
            end: 12,
            close: Some(10),
            index: 0
        }
    );
    assert_eq!(tabs[1].start, 12);
}

#[test]
fn a_tab_with_a_badge_that_the_row_cuts_has_no_close_mark() {
    let theme = Theme::plain();
    let badge = Some((" | 1m 05s ".to_owned(), theme.run_active));
    let views = vec![
        TabView {
            label: "one".to_owned(),
            badge: None,
            right: false,
        },
        TabView {
            label: "two".to_owned(),
            badge,
            right: false,
        },
    ];
    let (_, tabs) = draw_views(20, views, 0, &theme);
    assert_eq!(tabs[1].close, None);
}
