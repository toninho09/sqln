//! Keys, mouse, and wheel in the grid.

use super::*;

#[test]
fn grid_keys_move_select_and_copy_tsv() {
    let mut f = Fixture::new("grid");
    f.run_script(
        "SELECT 1 AS a, 'x' AS b UNION ALL SELECT 2, NULL UNION ALL SELECT 3, 'tab\there';",
    );
    f.prefix('j');
    assert_eq!(f.app.console_mut().focus, Focus::Results);

    f.press(key(KeyCode::Down));
    f.press(ctrl('c'));
    assert_eq!(
        f.clipboard.borrow().text,
        "2\n",
        "the cursor cell counts as the target"
    );

    f.press(shift(KeyCode::Right));
    f.press(shift(KeyCode::Down));
    f.press(ctrl('c'));
    assert_eq!(f.clipboard.borrow().text, "2\t\n3\t\"tab\there\"\n");

    f.press(ctrl('a'));
    f.press(ctrl('c'));
    assert_eq!(f.clipboard.borrow().text, "1\tx\n2\t\n3\t\"tab\there\"\n");
    f.assert_sees("Copied.");
}

#[test]
fn alt_arrows_reach_the_limits_of_the_grid() {
    let mut f = Fixture::new("grid-limits");
    f.run_script("SELECT 1 AS a, 2 AS b UNION ALL SELECT 3, 4;");
    f.prefix('j');
    f.press(crate::common::alt(KeyCode::Down));
    f.press(crate::common::alt(KeyCode::Right));
    let view = f.app.console_mut().results[0].view;
    assert_eq!((view.row, view.col), (1, 1));
    f.press(crate::common::alt(KeyCode::Up));
    f.press(crate::common::alt(KeyCode::Left));
    let view = f.app.console_mut().results[0].view;
    assert_eq!((view.row, view.col), (0, 0));
}

#[test]
fn vim_keys_work_in_the_grid() {
    let mut f = Fixture::with("grid-vim", KeyboardMode::Vim, Settings::default(), "");
    f.write("SELECT 1 AS a, 2 AS b UNION ALL SELECT 3, 4 UNION ALL SELECT 5, 6;");
    f.press(KeyEvent::new(KeyCode::F(5), KeyModifiers::SHIFT));
    f.idle();
    f.prefix('j');
    f.type_text("Gl");
    let view = f.app.console_mut().results[0].view;
    assert_eq!((view.row, view.col), (2, 1));
    f.type_text("gg0");
    let view = f.app.console_mut().results[0].view;
    assert_eq!((view.row, view.col), (0, 0));
    f.type_text("vjy");
    assert_eq!(f.clipboard.borrow().text, "1\n3\n");
}

#[test]
fn brackets_switch_between_results_and_messages() {
    let mut f = Fixture::new("tabs");
    f.run_script("SELECT 'one' AS a; SELECT 'two' AS b;");
    f.assert_sees("two");
    f.prefix('j');
    f.press(key(KeyCode::Char('[')));
    f.assert_sees("one");
    f.press(key(KeyCode::Char('[')));
    assert!(f.app.console_mut().showing_messages());
    f.press(key(KeyCode::Char(']')));
    f.assert_sees("one");
}

#[test]
fn enter_opens_the_complete_value_and_esc_closes_it() {
    let long = "x".repeat(300);
    let mut f = Fixture::new("detail");
    f.run_script(&format!("SELECT 'line one\nline two {long}' AS bio;"));
    f.prefix('j');
    f.press(key(KeyCode::Enter));
    f.assert_sees("bio · row 1");
    f.assert_sees("line two");
    f.assert_sees("318 characters · text");
    f.press(ctrl('c'));
    assert!(f.clipboard.borrow().text.starts_with("line one\nline two"));
    f.press(key(KeyCode::Esc));
    assert!(!f.sees("characters"));
}

#[test]
fn data_cannot_send_terminal_sequences() {
    let mut f = Fixture::new("escape");
    f.run_script(
        "SELECT char(27) || '[31mred' || char(10) || 'next' || char(7) AS \"na\u{1b}me\";",
    );
    let buffer = f.buffer();
    for cell in buffer.content() {
        assert!(!cell.symbol().chars().any(char::is_control), "{cell:?}");
    }
    f.assert_sees("[31mred↵next");
    f.prefix('j');
    f.press(key(KeyCode::Enter));
    let buffer = f.buffer();
    for cell in buffer.content() {
        assert!(!cell.symbol().chars().any(char::is_control), "{cell:?}");
    }
}

#[test]
fn database_errors_cannot_send_terminal_sequences() {
    let mut f = Fixture::new("escape-error");
    f.run_script("SELECT * FROM \"a\u{1b}[31mb\";");
    let buffer = f.buffer();
    for cell in buffer.content() {
        assert!(!cell.symbol().chars().any(char::is_control), "{cell:?}");
    }
}

#[test]
fn a_click_selects_a_cell_and_a_tab() {
    let mut f = Fixture::new("mouse-grid");
    f.prefix('b');
    f.run_script("SELECT 1 AS a, 2 AS b UNION ALL SELECT 3, 4; SELECT 9 AS c;");
    f.buffer();
    let press = |column, row, kind| mouse(kind, column, row);
    let left = MouseEventKind::Down(MouseButton::Left);

    // The tabs row sits below the editor. "#1" starts after a rule and a space.
    let tabs_row = (0..30).find(|y| {
        let buffer = f.buffer();
        (2..4)
            .map(|x| buffer[(x, *y)].symbol().to_owned())
            .collect::<String>()
            == "#1"
    });
    let tabs_row = tabs_row.expect("the tab row is on the screen");
    f.app.on_event(press(1, tabs_row, left));
    assert_eq!(f.app.console_mut().active, 0);

    f.buffer();
    f.app.on_event(press(12, tabs_row + 3, left));
    assert_eq!(f.app.console_mut().focus, Focus::Results);
    let view = f.app.console_mut().results[0].view;
    assert_eq!((view.row, view.col), (1, 1));
}

#[test]
fn clicking_a_result_row_number_selects_and_copies_the_whole_row() {
    for keyboard in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut f = Fixture::with(
            &format!("result-row-number-{keyboard:?}"),
            keyboard,
            Settings::default(),
            "",
        );
        f.run_script(
            "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 40)
             SELECT x AS id, printf('%040d', x) AS wide, x * 10 AS amount FROM c;",
        );
        f.prefix('b');
        f.prefix('k');
        for (width, height) in [(80, 24), (100, 30)] {
            let result = &mut f.app.console_mut().results[0];
            result.table.set_width(1, 80);
            result.view.move_to(20, 1, &result.table, false);
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| f.app.draw(frame)).unwrap();
            let buffer = terminal.backend().buffer();
            let (column, row) = (0..height)
                .flat_map(|y| (0..width.saturating_sub(5)).map(move |x| (x, y)))
                .find(|(x, y)| {
                    (0..5)
                        .map(|offset| buffer[(*x + offset, *y)].symbol())
                        .collect::<String>()
                        == "21 │ "
                })
                .expect("row 21 is visible");
            assert!(f.app.console().results[0].view.top > 0);
            f.mouse(MouseEventKind::Down(MouseButton::Left), column, row);
            let result = &f.app.console().results[0];
            let range = result.view.selection().expect("the row is selected");
            assert_eq!(
                (range.top, range.bottom, range.left, range.right),
                (20, 20, 0, 2)
            );
            assert_eq!(f.app.console().focus, Focus::Results);
            terminal.draw(|frame| f.app.draw(frame)).unwrap();
            f.press(ctrl('c'));
            assert_eq!(f.clipboard.borrow().text, format!("21\t{:040}\t210\n", 21));
            f.press(key(KeyCode::Esc));
            assert!(f.app.console().results[0].view.selection().is_none());
        }
    }
}

#[test]
fn the_wheel_scrolls_messages_under_the_pointer_without_moving_the_editor() {
    let mut f = Fixture::message_history("messages-wheel");
    let before = f.app.console().messages_scroll;
    let editor_scroll = f.app.console().editor.scroll();
    assert!(before > 3);
    assert_eq!(f.app.console().focus, Focus::Editor);
    f.mouse(MouseEventKind::ScrollUp, 3, 25);
    f.buffer();
    assert_eq!(f.app.console().messages_scroll, before - 3);
    assert_eq!(f.app.console().editor.scroll(), editor_scroll);
    assert_eq!(f.app.console().focus, Focus::Editor);
    f.mouse(MouseEventKind::ScrollDown, 3, 25);
    f.buffer();
    assert_eq!(f.app.console().messages_scroll, before);
}

#[test]
fn message_wheel_bursts_stop_at_the_edges_without_delaying_the_reverse_direction() {
    let mut f = Fixture::message_history("messages-wheel-edges");
    let end = f.app.console().messages_scroll;
    for _ in 0..100 {
        f.mouse(MouseEventKind::ScrollDown, 3, 25);
    }
    f.mouse(MouseEventKind::ScrollUp, 3, 25);
    f.buffer();
    assert_eq!(f.app.console().messages_scroll, end - 3);
    for _ in 0..100 {
        f.mouse(MouseEventKind::ScrollUp, 3, 25);
    }
    f.buffer();
    assert_eq!(f.app.console().messages_scroll, 0);
    f.mouse(MouseEventKind::ScrollDown, 3, 25);
    f.buffer();
    assert_eq!(f.app.console().messages_scroll, 3);
}

#[test]
fn the_wheel_scrolls_the_editor_under_the_pointer_and_keeps_the_focus() {
    let mut f = Fixture::new("editor-wheel-unfocused");
    f.run_script(&"SELECT 1;\n".repeat(60));
    f.buffer();
    f.prefix('j');
    assert_eq!(f.app.console().focus, Focus::Results);
    let before = f.app.console().editor.scroll().1;
    assert!(before > 3, "the editor shows the end of the script");
    f.mouse(MouseEventKind::ScrollUp, 60, 5);
    f.buffer();
    assert!(f.app.console().editor.scroll().1 < before);
    assert_eq!(f.app.console().focus, Focus::Results);
}

#[test]
fn the_horizontal_wheel_moves_the_view_of_the_editor() {
    let mut f = Fixture::new("editor-wheel-side");
    f.prefix('b');
    f.write(&format!("-- {}", "0123456789".repeat(30)));
    f.press(key(KeyCode::Home));
    f.buffer();
    assert_eq!(f.app.console().editor.scroll().0, 0);
    f.mouse(MouseEventKind::ScrollRight, 10, 5);
    assert_eq!(f.app.console().editor.scroll().0, 1);
    // The view stops at the end of the row of the cursor.
    for _ in 0..400 {
        f.mouse(MouseEventKind::ScrollRight, 10, 5);
    }
    assert_eq!(f.app.console().editor.scroll().0, 303);
    f.mouse(MouseEventKind::ScrollLeft, 10, 5);
    assert_eq!(f.app.console().editor.scroll().0, 302);
}

#[test]
fn wheels_over_the_editor_or_outside_messages_do_not_scroll_the_message_history() {
    let mut f = Fixture::message_history("messages-wheel-regions");
    let before = f.app.console().messages_scroll;
    let editor_top = f.app.console().editor.scroll().1;
    assert!(editor_top > 0);
    f.mouse(MouseEventKind::ScrollUp, 10, 5);
    assert_eq!(f.app.console().editor.scroll().1, editor_top - 1);
    assert_eq!(f.app.console().messages_scroll, before);
    for kind in [MouseEventKind::ScrollLeft, MouseEventKind::ScrollRight] {
        f.mouse(kind, 3, 25);
    }
    f.mouse(MouseEventKind::ScrollUp, 3, 29);
    assert_eq!(f.app.console().messages_scroll, before);
}

#[test]
fn scrolling_messages_pauses_following_and_returning_to_the_end_resumes_it() {
    let mut f = Fixture::message_history("messages-wheel-follow");
    f.mouse(MouseEventKind::ScrollUp, 3, 25);
    f.buffer();
    let older = f.app.console().messages_scroll;
    f.run_script("CREATE TEMP TABLE next_command(a);");
    f.buffer();
    assert_eq!(f.app.console().messages_scroll, older);
    for _ in 0..100 {
        f.mouse(MouseEventKind::ScrollDown, 3, 25);
    }
    f.buffer();
    let end = f.app.console().messages_scroll;
    assert!(end > older);
    f.run_script("CREATE TEMP TABLE last_command(a);");
    f.buffer();
    assert!(f.app.console().messages_scroll > end);
}

#[test]
fn the_wheel_moves_the_grid() {
    let mut f = Fixture::new("mouse-wheel");
    f.prefix('b');
    f.run_script("WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 50) SELECT x FROM c;");
    f.buffer();
    let results_row = 25;
    let wheel = mouse(MouseEventKind::ScrollDown, 3, results_row);
    f.app.on_event(wheel);
    assert_eq!(f.app.console_mut().results[0].view.row, 3);
}
