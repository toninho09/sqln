//! Result tabs, column widths, and large results.

use super::*;

#[test]
fn x_closes_a_result_and_frees_its_budget() {
    let mut f = Fixture::new("grid-close");
    grid_of(&mut f, "SELECT 'first'; SELECT 'second'; SELECT 'third';");
    f.app.console_mut().active = 0;
    let before = f.app.console_mut().results[0].table.bytes;
    assert!(before > 0);
    f.press(key(KeyCode::Char('x')));
    assert_eq!(f.app.console_mut().results.len(), 2);
    f.assert_sees(" #2 ");
    assert!(!f.sees(" #1 "));
    f.assert_sees("'second'");

    f.press(key(KeyCode::Delete));
    f.assert_sees(" #3 ");
    f.assert_sees("'third'");
    f.press(key(KeyCode::Char('x')));
    assert!(f.app.console_mut().results.is_empty());
    assert!(f.app.console_mut().showing_messages());
    f.press(key(KeyCode::Char('x')));
    f.assert_sees("Messages");
    assert!(!f.app.should_quit());
}

#[test]
fn a_new_execution_names_its_tab_by_the_statement_number() {
    let mut f = Fixture::new("grid-numbers");
    grid_of(&mut f, "SELECT 1; SELECT 2;");
    f.app.console_mut().active = 0;
    f.press(key(KeyCode::Char('x')));
    f.run_script("SELECT 3;");
    f.assert_sees(" #1 ");
    f.assert_sees(" #2 ");
    assert_eq!(f.app.console_mut().results.len(), 2);
}

#[test]
fn a_result_that_receives_rows_stays_open() {
    let settings = Settings {
        row_cap: usize::MAX,
        ..Settings::default()
    };
    let mut f = Fixture::with(
        "grid-close-reading",
        KeyboardMode::Conventional,
        settings,
        "",
    );
    f.write("WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 1000000000) SELECT x FROM c;");
    f.press(key(KeyCode::F(5)));
    f.pump_until(|f| {
        f.app
            .console_mut()
            .results
            .first()
            .is_some_and(|r| !r.table.rows.is_empty())
    });
    f.prefix('j');
    f.press(key(KeyCode::Char('x')));
    assert_eq!(f.app.console_mut().results.len(), 1);
    f.assert_sees("Ctrl+W x stops the script");
    f.prefix('x');
    f.idle();
    f.app.console_mut().active = 0;
    f.press(key(KeyCode::Char('x')));
    assert!(f.app.console_mut().results.is_empty());
}

#[test]
fn angle_keys_change_the_width_and_equals_resets_it() {
    let mut f = Fixture::new("grid-width");
    grid_of(&mut f, "SELECT 'a value' AS one, 'b' AS two;");
    assert_eq!(f.app.console_mut().results[0].table.width(0), 7);
    f.press(key(KeyCode::Char('<')));
    f.press(key(KeyCode::Char('<')));
    assert_eq!(f.app.console_mut().results[0].table.width(0), 5);
    f.assert_sees("a val │ b");
    f.press(key(KeyCode::Char('>')));
    assert_eq!(f.app.console_mut().results[0].table.width(0), 6);
    f.press(key(KeyCode::Char('=')));
    assert_eq!(f.app.console_mut().results[0].table.width(0), 7);
    f.assert_sees("a value │ b");
}

#[test]
fn a_drag_on_the_edge_of_a_header_changes_the_width() {
    let mut f = Fixture::new("grid-drag");
    f.prefix('b');
    grid_of(&mut f, "SELECT 'a value' AS one, 'b' AS two;");
    f.screen();
    let buffer = f.buffer();
    let header = (0..buffer.area.height)
        .find(|y| (4..7).map(|x| buffer[(x, *y)].symbol()).collect::<String>() == "one")
        .unwrap();
    // The first column starts after the row number. Its width is 7, so its edge is at 11.
    f.app
        .on_event(mouse(MouseEventKind::Down(MouseButton::Left), 11, header));
    f.app
        .on_event(mouse(MouseEventKind::Drag(MouseButton::Left), 16, header));
    f.app
        .on_event(mouse(MouseEventKind::Up(MouseButton::Left), 16, header));
    assert_eq!(f.app.console_mut().results[0].table.width(0), 12);
    assert_eq!(f.app.console_mut().results[0].view.anchor, None);
    f.screen();
    f.app
        .on_event(mouse(MouseEventKind::Drag(MouseButton::Left), 24, header));
    assert_eq!(f.app.console_mut().results[0].table.width(0), 12);
}

#[test]
fn a_frame_with_a_large_value_stays_fast() {
    let mut f = Fixture::new("grid-large");
    f.run_script("SELECT replace(hex(zeroblob(20000000)), '0', 'x') AS big;");
    f.prefix('j');
    assert!(f.app.console_mut().results[0].table.bytes >= 40_000_000);
    let started = Instant::now();
    for _ in 0..10 {
        f.screen();
    }
    let frame = started.elapsed() / 10;
    assert!(frame < Duration::from_millis(50), "{frame:?}");
}
