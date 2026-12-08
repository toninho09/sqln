//! Result tabs and their clicks.

use super::*;

#[test]
fn a_click_on_a_result_tab_and_on_the_explorer_title_moves_the_focus() {
    let mut screen = Screen::new("clicks", Theme::plain(), KeyboardMode::Conventional);
    screen.run("SELECT 1 AS a;");
    let (column, row) = screen.locate("Messages");
    screen.click(column, row);
    assert!(screen.app.console().showing_messages());
    let (column, row) = screen.locate(" #1 ");
    screen.click(column, row);
    assert!(!screen.app.console().showing_messages());
    let (column, row) = screen.locate("EXPLORER");
    screen.click(column, row);
    assert!(screen.app.navigator_focused());
}

#[test]
fn a_click_on_a_tab_works_with_more_results_than_columns() {
    let mut screen = Screen::new("many-tabs", Theme::plain(), KeyboardMode::Conventional);
    let script = "SELECT 1 AS a;\n".repeat(400);
    screen.app.on_event(Event::Paste(script));
    screen.app.on_event(Event::Key(shift(KeyCode::F(5))));
    let deadline = Instant::now() + Duration::from_secs(20);
    while screen.app.console().is_busy() {
        screen.app.drain_events();
        assert!(Instant::now() < deadline, "the run did not end");
    }
    assert_eq!(screen.app.console().results.len(), 400);
    let shown = screen.screen(80, 24);
    assert!(shown.contains(" #400 "), "{shown}");
    let (column, row) = screen.locate(" #399 ");
    screen.click(column, row);
    assert_eq!(screen.app.console().active, 398);
}

#[test]
fn result_tabs_follow_keys_and_resizing_in_both_modes_with_custom_shortcuts() {
    for keyboard in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        for custom in [false, true] {
            let mut screen = result_tab_screen(keyboard, custom);
            let previous = if custom {
                KeyCode::F(6)
            } else {
                KeyCode::Char('[')
            };
            let next = if custom {
                KeyCode::F(7)
            } else {
                KeyCode::Char(']')
            };
            let original = screen.app.console().editor.text();
            let cursor = screen.app.console().editor.cursor();
            let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
            for (key, active) in [
                (next, 400),
                (next, 0),
                (next, 1),
                (previous, 0),
                (previous, 400),
                (previous, 399),
            ] {
                screen.code(key);
                assert_eq!(screen.app.console().active, active);
                let label = if active == 400 {
                    "Messages".to_owned()
                } else {
                    format!(" #{} ", active + 1)
                };
                for width in [80, 120, 200, 80] {
                    terminal
                        .resize(ratatui::layout::Rect::new(0, 0, width, 24))
                        .unwrap();
                    screen.app.on_event(Event::Resize(width, 24));
                    terminal.draw(|frame| screen.app.draw(frame)).unwrap();
                    let shown = rows(terminal.backend().buffer()).join("\n");
                    assert!(shown.contains(&label), "{label}:\n{shown}");
                    assert_eq!(screen.app.console().active, active);
                }
            }
            for _ in 0..200 {
                screen.code(previous);
            }
            let shown = screen.screen(80, 24);
            assert!(shown.contains(" Plan #200 "), "{shown}");
            assert_eq!(screen.app.console().active, 199);
            screen.code(KeyCode::Char('x'));
            assert_eq!(screen.app.console().results.len(), 399);
            let shown = screen.screen(80, 24);
            assert!(shown.contains(" #201 "), "{shown}");
            assert_eq!(screen.app.console().editor.text(), original);
            assert_eq!(screen.app.console().editor.cursor(), cursor);
        }
    }
}

#[test]
fn result_tab_overflow_indicators_select_hidden_tabs_with_the_mouse() {
    let mut screen = result_tab_screen(KeyboardMode::Conventional, false);
    let buffer = screen.buffer(80, 24);
    let lines = rows(&buffer);
    let (row, line) = lines
        .iter()
        .enumerate()
        .find(|(_, line)| line.contains(" #400 "))
        .unwrap();
    let next = line[..line.rfind('>').unwrap()].width() as u16;
    screen.click(next, row as u16);
    assert!(screen.app.console().showing_messages());

    let buffer = screen.buffer(80, 24);
    let lines = rows(&buffer);
    let line = &lines[row];
    assert!(line.contains("Messages"), "{line}");
    assert!(!line.contains('>'), "{line}");
    let first_number = line
        .split(" #")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .parse::<usize>()
        .unwrap();
    let previous = line[..line.find('<').unwrap()].width() as u16;
    screen.click(previous, row as u16);
    assert_eq!(screen.app.console().active, first_number - 2);
    let shown = screen.screen(80, 24);
    assert!(
        shown.contains(&format!(" #{} ", first_number - 1)),
        "{shown}"
    );
}

#[test]
fn result_tab_hit_targets_stay_inside_narrow_rows() {
    let mut screen = result_tab_screen(KeyboardMode::Conventional, false);
    for active in [0, 199, 399, 400] {
        screen.app.console_mut().active = active;
        for width in 0..40 {
            let area = ratatui::layout::Rect::new(3, 0, width, 1);
            let hit = |column| sqln::ui::tab_at(screen.app.console(), area, column);
            assert_eq!(hit(area.x - 1), None);
            assert_eq!(hit(area.right()), None);
            let visible = (area.x..area.right()).filter_map(hit).collect::<Vec<_>>();
            assert_eq!(visible.contains(&active), width > 0, "{active}: {width}");
            assert!(visible.iter().all(|index| *index <= 400));
            let empty = ratatui::layout::Rect { height: 0, ..area };
            assert_eq!(sqln::ui::tab_at(screen.app.console(), empty, area.x), None);
        }
    }
    screen.app.console_mut().results.clear();
    screen.app.console_mut().active = 0;
    let shown = screen.screen(80, 24);
    assert!(shown.contains("Messages"), "{shown}");
    assert!(!shown.contains(" #1 "), "{shown}");
}

#[test]
fn the_edge_of_a_header_accepts_each_column_of_the_gap() {
    for offset in 0..3 {
        let mut screen = Screen::new("edge", Theme::plain(), KeyboardMode::Conventional);
        screen.prefix('b');
        screen.run("SELECT 'a value' AS one, 'b' AS two;");
        // The text "one" is also in the editor, so the search uses the rule before the header.
        let (rule, row) = screen.locate("│ one");
        let edge = rule + 2 + 7 + offset;
        let event = |kind, column| {
            Event::Mouse(MouseEvent {
                kind,
                column,
                row,
                modifiers: KeyModifiers::NONE,
            })
        };
        screen
            .app
            .on_event(event(MouseEventKind::Down(MouseButton::Left), edge));
        screen
            .app
            .on_event(event(MouseEventKind::Drag(MouseButton::Left), edge + 2));
        assert_eq!(
            screen.app.console().results[0].table.width(0),
            9,
            "offset {offset}"
        );
    }
}
