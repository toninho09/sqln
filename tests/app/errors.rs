//! Error marks and error details.

use super::*;

#[test]
fn the_editor_marks_the_token_of_a_database_error() {
    let mut f = Fixture::new("error-spot");
    f.run_script("SELECT 1;\nSELECT * FROMM t;\nSELECT 3;");
    f.assert_sees("FROMM");
    assert!(underlined(&mut f, "FROMM"), "{}", f.screen());
    assert!(!underlined(&mut f, "SELECT"));
}

#[test]
fn an_edit_removes_the_mark_of_a_database_error() {
    let mut f = Fixture::new("error-spot-edit");
    f.run_script("SELECT * FROMM t;");
    assert!(underlined(&mut f, "FROMM"));
    f.app.console_mut().focus = Focus::Editor;
    f.press(key(KeyCode::Char('x')));
    assert!(!underlined(&mut f, "FROMM"));
}

#[test]
fn an_edit_during_the_execution_leaves_no_mark() {
    let mut f = Fixture::new("error-spot-running");
    f.write("SELECT * FROMM t;");
    f.press(key(KeyCode::F(5)));
    f.press(key(KeyCode::Char(' ')));
    f.idle();
    assert!(!underlined(&mut f, "FROMM"));
}

#[test]
fn a_new_execution_removes_the_mark_of_a_database_error() {
    let mut f = Fixture::new("error-spot-new");
    f.run_script("SELECT * FROMM t;");
    assert!(underlined(&mut f, "FROMM"));
    f.press(key(KeyCode::F(5)));
    f.idle();
    assert!(
        underlined(&mut f, "FROMM"),
        "the same error marks the token again"
    );
    f.run_script("SELECT 2;");
    assert!(!underlined(&mut f, "SELECT"));
}

#[test]
fn an_error_during_the_read_keeps_the_budget_exact() {
    let settings = Settings {
        row_cap: usize::MAX,
        ..Settings::default()
    };
    let mut f = Fixture::with(
        "read-error-budget",
        KeyboardMode::Conventional,
        settings,
        "",
    );
    f.run_script(
        "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 1000) \
         SELECT CASE WHEN x > 300 THEN abs(-9223372036854775807 - 1) ELSE x END FROM c;",
    );
    assert_eq!(f.app.console_mut().results[0].table.rows.len(), 300);
    f.prefix('j');
    f.app.console_mut().active = 0;
    f.assert_sees("300 rows");
    f.press(key(KeyCode::Char('x')));
    f.assert_sees("Data 0/256 MiB");
}

#[test]
fn the_detail_window_of_a_large_value_stays_fast() {
    let mut f = Fixture::new("detail-large");
    f.run_script("SELECT replace(hex(zeroblob(20000000)), '0', 'x') AS big;");
    f.prefix('j');
    f.press(key(KeyCode::Enter));
    f.assert_sees("40,000,000 characters");
    let started = Instant::now();
    for _ in 0..5 {
        f.press(key(KeyCode::Down));
        f.screen();
    }
    let frame = started.elapsed() / 5;
    println!("detail frame {frame:?}");
    assert!(frame < Duration::from_millis(50), "{frame:?}");
}

#[test]
fn the_detail_window_scrolls_to_the_end_and_keeps_the_text_complete() {
    let mut f = Fixture::new("detail-scroll");
    f.run_script("SELECT 'first row' || char(10) || 'second row' AS value;");
    f.prefix('j');
    f.press(key(KeyCode::Enter));
    // The editor behind the window also shows this text, so the test counts it.
    let shown = |f: &mut Fixture| f.screen().matches("first row").count();
    let at_the_top = shown(&mut f);
    f.assert_sees("second row");
    for _ in 0..5 {
        f.press(key(KeyCode::Down));
    }
    assert_eq!(shown(&mut f), at_the_top - 1);
    f.assert_sees("second row");
    f.press(key(KeyCode::Up));
    assert_eq!(shown(&mut f), at_the_top, "the view starts at the last row");
    f.screen();
    f.press(ctrl('c'));
    assert_eq!(f.clipboard.borrow().text, "first row\nsecond row");
}
