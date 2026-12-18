//! Help, size, search, and mouse.

use super::*;

#[test]
fn the_keys_of_the_script_do_nothing_in_a_table() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.code(KeyCode::F(5));
    f.press(KeyEvent::new(KeyCode::F(5), KeyModifiers::SHIFT));
    f.prefix('e');
    f.prefix('m');
    f.prefix('C');
    f.prefix('R');
    f.prefix('d');
    f.grid();
    f.code(KeyCode::Char('x'));
    f.code(KeyCode::Char(']'));
    assert_eq!(recorder.count(), 1);
    assert_eq!(f.app.tables().len(), 1, "x does not close the tab");
    assert!(
        !f.app.console().manual,
        "the mode of the console did not change"
    );
}

#[test]
fn the_help_of_a_table_lists_its_own_keys() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.grid();
    f.code(KeyCode::F(1));
    for _ in sqln::ui::text::GUIDE {
        f.code(KeyCode::Tab);
    }
    f.assert_sees("Help · Conventional · Table");
    f.down_through(|screen| {
        assert!(!screen.contains("Close the result"), "{screen}");
        assert!(!screen.contains("Load more rows"), "{screen}");
    });
    // Ctrl+U goes back to the top of the page.
    f.press(ctrl('u'));
    f.down_until_seen("Sort by the column");
    f.code(KeyCode::Esc);
    f.focus_filter();
    f.code(KeyCode::F(1));
    for _ in sqln::ui::text::GUIDE {
        f.code(KeyCode::Tab);
    }
    f.assert_sees("Help · Conventional · Filter");
    f.assert_sees("Apply the filters");
}

#[test]
fn the_help_of_a_console_hides_the_keys_of_a_table() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.prefix('j');
    f.code(KeyCode::F(1));
    for _ in sqln::ui::text::GUIDE {
        f.code(KeyCode::Tab);
    }
    f.assert_sees("Help · Conventional · Results");
    let mut close = false;
    f.down_through(|screen| {
        close |= screen.contains("Close the result");
        assert!(!screen.contains("Load more rows"), "{screen}");
    });
    assert!(close, "the help lists the close key of a result");
}

#[test]
fn the_hint_follows_the_part_of_the_table_in_focus() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.grid();
    f.assert_sees("Ctrl+C copy  Enter value  Ctrl+F find  f where");
    f.focus_filter();
    f.assert_sees("Enter apply");
}

#[test]
fn the_table_view_fits_the_minimum_terminal() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 300,
        ..Recorder::default()
    });
    f.open_table("users");
    f.type_filter("a very long filter that needs more room than the field has in a small terminal");
    let screen = f.screen_at(80, 24);
    for text in [
        "WHERE",
        "ORDER BY",
        "[Apply filters]",
        "[Clear filters]",
        "[Load more]",
        "[Stop]",
        "rows loaded",
        "No ORDER BY",
    ] {
        assert!(screen.contains(text), "{text}\n{screen}");
    }
    assert_eq!(screen.lines().count(), 24);
}

#[test]
fn a_database_name_cannot_send_terminal_sequences_through_a_table_tab() {
    let setup = "CREATE TABLE \"bad\x1b[31mname\"(\"co\x1b[31ml\", v); INSERT INTO \"bad\x1b[31mname\" VALUES ('x\x1b[2Jy', 1);";
    let mut f = Fixture::sqlite("table-escape", setup, Settings::default());
    f.prefix('h');
    f.code(KeyCode::Right);
    f.pump_until(|f| f.app.connections()[0].catalog().is_some());
    f.code(KeyCode::Down);
    f.code(KeyCode::Down);
    f.code(KeyCode::Right);
    f.code(KeyCode::Down);
    f.code(KeyCode::Enter);
    f.loaded();
    f.type_filter("1 = 1 \x1b[0m");
    assert!(!f.screen().contains('\x1b'));
    assert!(f.screen().contains("bad"));
}

#[test]
fn a_horizontal_wheel_moves_the_cursor_one_column_and_stops_at_each_edge() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 10,
        ..Recorder::default()
    });
    f.open_table("users");
    let (column, row) = f.locate_below("[Apply filters]", "name0");
    let col = |f: &Fixture| f.app.table().unwrap().result.view.col;
    f.app
        .on_event(mouse(MouseEventKind::ScrollRight, column, row));
    assert_eq!(col(&f), 1);
    f.app
        .on_event(mouse(MouseEventKind::ScrollRight, column, row));
    assert_eq!(col(&f), 1, "the last column stops the cursor");
    f.app
        .on_event(mouse(MouseEventKind::ScrollLeft, column, row));
    f.app
        .on_event(mouse(MouseEventKind::ScrollLeft, column, row));
    assert_eq!(col(&f), 0, "the first column stops the cursor");
    assert_eq!(f.app.table().unwrap().result.view.row, 0, "the row stays");
}

#[test]
fn clicking_a_table_row_number_selects_and_copies_the_whole_row() {
    for keyboard in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let (mut f, recorder) = Fixture::recorded_in(
            Recorder {
                rows: 100,
                ..Recorder::default()
            },
            Settings::default(),
            keyboard,
        );
        f.open_table("users");
        f.focus_filter();
        f.screen_at(80, 24);
        let (column, row) = f.locate_below("[Apply filters]", "name0");
        for _ in 0..8 {
            f.app
                .on_event(mouse(MouseEventKind::ScrollDown, column, row));
        }
        for (width, height) in [(80, 24), (100, 30)] {
            let screen = f.screen_at(width, height);
            let (row, line) = screen
                .lines()
                .enumerate()
                .find(|(_, line)| line.contains("name24"))
                .expect("row 25 is visible");
            let byte = line.find("25 │").expect("the row number is visible");
            let column = line[..byte].chars().count() as u16;
            let before = recorder.count();
            f.app.on_event(mouse(
                MouseEventKind::Down(MouseButton::Left),
                column,
                row as u16,
            ));
            let tab = f.app.table().unwrap();
            let range = tab
                .result
                .view
                .selection(&tab.result.table)
                .expect("the row is selected");
            assert_eq!(
                (range.top, range.bottom, range.left, range.right),
                (24, 24, 0, 1)
            );
            assert_eq!(tab.focus, TableFocus::Grid);
            assert!(tab.result.view.top > 0);
            f.screen_at(width, height);
            f.press(ctrl('c'));
            assert_eq!(f.clipboard.borrow().text, "24\tname24\n");
            assert_eq!(recorder.count(), before, "selection does not run SQL");
            f.code(KeyCode::Esc);
            assert!({
                let tab = f.app.table().unwrap();
                tab.result.view.selection(&tab.result.table).is_none()
            });
        }
    }
}

#[test]
fn the_mouse_scrolls_selects_and_resizes_in_the_grid_of_a_table() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 100,
        ..Recorder::default()
    });
    f.open_table("users");
    // The wheel moves the cursor by rows.
    let (column, row) = f.locate_below("[Apply filters]", "name0");
    f.app
        .on_event(mouse(MouseEventKind::ScrollDown, column, row));
    assert_eq!(f.app.table().unwrap().result.view.row, 3);
    // A drag selects a range of cells.
    f.click(column, row);
    f.app.on_event(mouse(
        MouseEventKind::Drag(MouseButton::Left),
        column + 2,
        row + 2,
    ));
    let result = &f.app.table().unwrap().result;
    let view = result.view;
    assert_eq!(
        view.selection(&result.table)
            .map(|range| (range.top, range.bottom)),
        Some((0, 2))
    );
    // A drag on the edge of a header changes the width of the column.
    let (edge, header) = f.locate_below("[Apply filters]", "id");
    let before = f.app.table().unwrap().result.table.width(0);
    let edge = edge + before as u16;
    f.click(edge, header);
    f.app.on_event(mouse(
        MouseEventKind::Drag(MouseButton::Left),
        edge + 4,
        header,
    ));
    f.app.on_event(mouse(
        MouseEventKind::Up(MouseButton::Left),
        edge + 4,
        header,
    ));
    assert_eq!(f.app.table().unwrap().result.table.width(0), before + 4);
    assert_eq!(f.app.tables().len(), 1);
    assert_eq!(
        f.app.table().unwrap().applied_order(),
        "",
        "a drag on an edge does not sort"
    );
}

#[test]
fn the_search_of_a_table_grid_finds_loaded_rows() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 30,
        ..Recorder::default()
    });
    f.open_table("users");
    f.grid();
    f.press(ctrl('f'));
    f.type_text("name2");
    f.pump_until(|f| f.sees_text("of 11"));
    f.assert_sees("Find:");
    f.code(KeyCode::Esc);
    f.assert_sees("30 rows loaded");
}

#[test]
fn a_click_on_the_text_of_a_field_puts_the_cursor_under_the_pointer() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.click_text("WHERE");
    f.app.on_event(Event::Paste("b = 1".to_owned()));
    f.grid();
    // A click on `=` of the field without the focus.
    f.click_text("= 1");
    assert_eq!(f.app.table().unwrap().focus, TableFocus::Filter);
    f.app.on_event(Event::Paste("X".to_owned()));
    assert_eq!(f.app.table().unwrap().filter.text(), "b X= 1");
}

#[test]
fn a_paste_goes_to_the_field_in_focus_and_not_to_the_hidden_search() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.grid();
    f.press(ctrl('f'));
    f.type_text("a");
    f.click_text("WHERE");
    f.app.on_event(Event::Paste("b = 1".to_owned()));
    assert_eq!(f.app.table().unwrap().filter.text(), "b = 1");
    assert_eq!(
        f.app
            .table()
            .unwrap()
            .result
            .search
            .as_ref()
            .unwrap()
            .query(),
        "a"
    );
}

#[test]
fn vim_keys_move_in_the_grid_of_a_table_and_stay_text_in_a_field() {
    let (mut f, _) = Fixture::recorded_in(
        Recorder {
            rows: 5,
            ..Recorder::default()
        },
        Settings::default(),
        KeyboardMode::Vim,
    );
    f.open_table("users");
    f.grid();
    f.code(KeyCode::Char('j'));
    f.code(KeyCode::Char('j'));
    assert_eq!(f.app.table().unwrap().result.view.row, 2);
    f.code(KeyCode::Char('f'));
    assert_eq!(f.app.table().unwrap().focus, TableFocus::Filter);
    f.type_text("jjhl");
    assert_eq!(f.app.table().unwrap().filter.text(), "jjhl");
    f.code(KeyCode::Esc);
    f.code(KeyCode::Char('m'));
    f.assert_sees("no more rows to load");
}
