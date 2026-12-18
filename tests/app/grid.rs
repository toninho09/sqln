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
fn alt_arrows_home_and_end_reach_the_limits_of_the_grid() {
    let mut f = Fixture::new("grid-limits");
    f.run_script("SELECT 1 AS a, 2 AS b UNION ALL SELECT 3, 4;");
    f.prefix('j');
    f.press(crate::common::alt(KeyCode::Down));
    f.press(crate::common::key(KeyCode::End));
    let view = f.app.console_mut().results[0].view;
    assert_eq!((view.row, view.col), (1, 1));
    f.press(crate::common::alt(KeyCode::Up));
    f.press(crate::common::key(KeyCode::Home));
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
            let range = result
                .view
                .selection(&result.table)
                .expect("the row is selected");
            assert_eq!(
                (range.top, range.bottom, range.left, range.right),
                (20, 20, 0, 2)
            );
            assert_eq!(f.app.console().focus, Focus::Results);
            terminal.draw(|frame| f.app.draw(frame)).unwrap();
            f.press(ctrl('c'));
            assert_eq!(f.clipboard.borrow().text, format!("21\t{:040}\t210\n", 21));
            f.press(key(KeyCode::Esc));
            assert!({
                let result = &f.app.console().results[0];
                result.view.selection(&result.table).is_none()
            });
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

/// Finds the screen row of the horizontal bar of the grid and the columns of its thumb.
fn column_bar(buffer: &ratatui::buffer::Buffer) -> Option<(u16, u16, u16)> {
    let area = buffer.area;
    // The editor above can show its own bar, so the search starts at the bottom.
    (0..area.height).rev().find_map(|y| {
        let thumb: Vec<u16> = (0..area.width)
            .filter(|x| buffer[(*x, y)].symbol() == "▄")
            .collect();
        Some((y, *thumb.first()?, *thumb.last()?))
    })
}

#[test]
fn the_horizontal_bar_of_the_grid_moves_the_columns_with_a_click_and_a_drag() {
    let mut f = Fixture::new("grid-column-bar");
    f.prefix('b');
    let columns: Vec<String> = (0..30).map(|n| format!("{n} AS column_{n}")).collect();
    f.run_script(&format!("SELECT {};", columns.join(", ")));
    let buffer = f.buffer();
    let (row, _, end) = column_bar(&buffer).expect("the grid shows the horizontal bar");
    assert_eq!(f.app.console().results[0].view.left, 0);

    // A click on the track right of the thumb moves the window and the cursor with it.
    f.mouse(MouseEventKind::Down(MouseButton::Left), end + 10, row);
    f.mouse(MouseEventKind::Up(MouseButton::Left), end + 10, row);
    let view = f.app.console().results[0].view;
    assert!(view.left > 0, "{view:?}");
    assert!(view.col >= view.left, "{view:?}");
    assert_eq!(view.row, 0);
    assert_eq!(f.app.console().focus, Focus::Results);

    // A drag of the thumb to the start of the track goes back to the first column.
    let buffer = f.buffer();
    let (row, start, _) = column_bar(&buffer).expect("the bar stays");
    f.mouse(MouseEventKind::Down(MouseButton::Left), start, row);
    f.mouse(MouseEventKind::Drag(MouseButton::Left), 0, row);
    f.mouse(MouseEventKind::Up(MouseButton::Left), 0, row);
    assert_eq!(f.app.console().results[0].view.left, 0);

    // A drag of the thumb to the end of the track shows the last column, and the thumb
    // ends at the end of the track.
    let buffer = f.buffer();
    let (row, start, _) = column_bar(&buffer).expect("the bar stays");
    let end = buffer.area.width;
    f.mouse(MouseEventKind::Down(MouseButton::Left), start, row);
    f.mouse(MouseEventKind::Drag(MouseButton::Left), end, row);
    f.mouse(MouseEventKind::Up(MouseButton::Left), end, row);
    let view = f.app.console().results[0].view;
    let result = &f.app.console().results[0];
    let body_width = usize::from(result.column_bar.as_ref().unwrap().area().width);
    assert_eq!(view.left, view.last_window_start(&result.table, body_width));
    assert!(f.screen().contains("column_29"), "{view:?}");
    let track_right = f.app.console().results[0]
        .column_bar
        .as_ref()
        .unwrap()
        .area()
        .right();
    let buffer = f.buffer();
    let (_, _, thumb_end) = column_bar(&buffer).expect("the bar stays");
    assert_eq!(thumb_end + 1, track_right, "{}", f.screen());
}

#[test]
fn the_grid_shows_no_horizontal_bar_when_all_columns_fit() {
    let mut f = Fixture::new("grid-no-column-bar");
    f.prefix('b');
    f.run_script("SELECT 1 AS a, 2 AS b;");
    assert!(column_bar(&f.buffer()).is_none());
    assert!(f.app.console().results[0].column_bar.is_none());
}

/// Returns the values of the first column of the first console grid.
fn first_column(f: &Fixture) -> Vec<String> {
    f.app.console().results[0]
        .table
        .rows
        .iter()
        .map(|row| {
            row.get(0)
                .map(|value| value.full_text())
                .unwrap_or_default()
        })
        .collect()
}

/// Returns the screen cell of a header name. The editor above holds the same name, so
/// the search starts at the bottom.
fn header_cell(f: &mut Fixture, name: &str) -> (u16, u16) {
    let screen = f.screen();
    let header = format!("│ {name}");
    let (row, line) = screen
        .lines()
        .enumerate()
        .filter(|(_, line)| line.contains(&header))
        .last()
        .unwrap_or_else(|| panic!("{name:?} is not a header:\n{screen}"));
    let byte = line.find(&header).unwrap() + header.len() - name.len();
    let column = line[..byte].chars().count();
    (column as u16, row as u16)
}

const SORT_ROWS: &str =
    "SELECT 2 AS n UNION ALL SELECT 10 UNION ALL SELECT NULL UNION ALL SELECT 1;";

#[test]
fn a_click_on_a_header_orders_the_loaded_rows_up_then_down_then_as_read() {
    let mut f = Fixture::new("grid-sort-memory");
    f.prefix('b');
    f.run_script(SORT_ROWS);
    let (column, row) = header_cell(&mut f, "n");

    click(&mut f, column, row);
    assert_eq!(first_column(&f), ["1", "2", "10", "NULL"]);
    f.assert_sees("n ↑");
    click_header_again(&mut f, column, row);
    assert_eq!(first_column(&f), ["NULL", "10", "2", "1"]);
    f.assert_sees("n ↓");
    // The third press returns to the first cell of the header, which is a new click.
    click(&mut f, column, row);
    assert_eq!(first_column(&f), ["2", "10", "NULL", "1"]);
    assert!(!f.app.console().is_busy(), "the memory order runs no query");
}

#[test]
fn a_double_click_on_a_header_counts_as_one_click() {
    let mut f = Fixture::new("grid-sort-double-click");
    f.prefix('b');
    f.run_script(SORT_ROWS);
    let (column, row) = header_cell(&mut f, "n");

    click(&mut f, column, row);
    click(&mut f, column, row);
    assert_eq!(first_column(&f), ["1", "2", "10", "NULL"]);
    f.assert_sees("n ↑");

    // A press on another cell of the header is a new click, and the order goes down.
    click_header_again(&mut f, column, row);
    f.assert_sees("n ↓");
}

#[test]
fn a_memory_order_of_a_result_at_the_row_cap_tells_that_it_orders_the_loaded_rows() {
    let settings = Settings {
        row_cap: 3,
        ..Settings::default()
    };
    let mut f = Fixture::with("grid-sort-cap", KeyboardMode::Conventional, settings, "");
    f.run_script(SORT_ROWS);
    let (column, row) = header_cell(&mut f, "n");
    click(&mut f, column, row);
    assert_eq!(
        first_column(&f),
        ["2", "10", "NULL"],
        "the cap kept the 1 out"
    );
    f.assert_sees(sqln::ui::text::SORT_CUT_ROWS);
}

#[test]
fn the_database_mode_runs_the_query_again_with_an_order() {
    let path = temp_db!("grid-sort-database");
    rusqlite::Connection::open(&path).unwrap();
    let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
    let options = Options {
        database: Some(path.clone()),
        header_sort: HeaderSort::Database,
        ..Options::default()
    };
    let app = App::new(options, clipboard.clone(), Theme::plain());
    let mut f = Fixture {
        app,
        clipboard,
        path,
    };
    f.prefix('b');
    f.run_script(SORT_ROWS);
    let (column, row) = header_cell(&mut f, "n");

    click(&mut f, column, row);
    f.idle();
    let result = &f.app.console().results[0];
    assert!(
        result.source.sql.ends_with("ORDER BY n ASC"),
        "{}",
        result.source.sql
    );
    // SQLite puts NULL first in an ascending order.
    assert_eq!(first_column(&f), ["NULL", "1", "2", "10"]);
    f.assert_sees("n ↑");

    let (column, row) = header_cell(&mut f, "n");
    click_header_again(&mut f, column, row);
    f.idle();
    assert!(
        f.app.console().results[0]
            .source
            .sql
            .ends_with("ORDER BY n DESC")
    );
    assert_eq!(first_column(&f), ["10", "2", "1", "NULL"]);

    let (column, row) = header_cell(&mut f, "n");
    // The third press returns to the first cell of the header, which is a new click.
    click(&mut f, column, row);
    f.idle();
    let result = &f.app.console().results[0];
    assert_eq!(result.source.sql, SORT_ROWS.trim_end_matches(';'));
    assert_eq!(result.sort(), None);
    assert_eq!(first_column(&f), ["2", "10", "NULL", "1"]);
    assert!(f.app.console().sort_run.is_none(), "the run took its order");
}

#[test]
fn the_database_mode_refuses_a_column_whose_name_repeats() {
    let path = temp_db!("grid-sort-same-name");
    rusqlite::Connection::open(&path).unwrap();
    let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
    let options = Options {
        database: Some(path.clone()),
        header_sort: HeaderSort::Database,
        ..Options::default()
    };
    let app = App::new(options, clipboard.clone(), Theme::plain());
    let mut f = Fixture {
        app,
        clipboard,
        path,
    };
    f.prefix('b');
    f.run_script("SELECT 1 AS n, 2 AS n;");
    let (column, row) = header_cell(&mut f, "n");

    click(&mut f, column, row);
    assert!(!f.app.console().is_busy(), "no query runs");
    let console = f.app.console();
    assert_eq!(console.results.len(), 1, "the result stays");
    assert_eq!(console.results[0].source.sql, "SELECT 1 AS n, 2 AS n");
    assert!(console.results[0].sort().is_none());
    f.assert_sees("Two columns have the same name");
}

#[test]
fn alt_left_in_the_editor_moves_by_word_and_does_not_go_back() {
    let mut f = Fixture::new("editor-alt-left");
    f.write("SELECT abc");
    let before = f.app.console_mut().editor.cursor();
    f.press(crate::common::alt(KeyCode::Left));
    let after = f.app.console_mut().editor.cursor();
    assert!(after.col < before.col, "{before:?} {after:?}");
    assert!(!f.sees(sqln::ui::text::NAVIGATE_NOTHING_BACK));
}
