//! Results, execution, the stop, and the read-only mode.

use super::*;

#[test]
fn a_result_without_rows_shows_columns_and_zero_rows() {
    let mut f = Fixture::new("zero");
    f.run_script("SELECT 1 AS first_column WHERE 0;");
    f.assert_sees("first_column");
    f.assert_sees("0 rows");
}

#[test]
fn the_row_cap_shows_its_message() {
    let settings = Settings {
        row_cap: 5,
        ..Settings::default()
    };
    let mut f = Fixture::with("cap", KeyboardMode::Conventional, settings, "");
    f.run_script("WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 100) SELECT x FROM c;");
    f.assert_sees("5 rows read. Row cap reached. The result can have more rows.");
    assert!(f.screen().contains("1 ⋯"), "{}", f.screen());
}

#[test]
fn changes_report_rows_in_messages() {
    let mut f = Fixture::new("changes");
    f.run_script("CREATE TABLE t(a);\nINSERT INTO t VALUES (1), (2);");
    f.assert_sees("Completed · 2 rows changed");
    assert_eq!(f.file_query("SELECT count(*) FROM t"), 2);
}

#[test]
fn a_second_run_during_an_execution_keeps_everything() {
    let mut f = Fixture::new("busy");
    f.write(LONG);
    f.press(key(KeyCode::F(5)));
    f.pump_until(|f| f.sees("Running"));
    f.press(key(KeyCode::F(5)));
    f.assert_sees("in progress");
    f.prefix('x');
    f.idle();
}

#[test]
fn the_editor_accepts_text_during_an_execution() {
    let mut f = Fixture::new("edit-running");
    f.write(LONG);
    f.press(key(KeyCode::F(5)));
    f.pump_until(|f| f.sees("Running"));
    f.press(ctrl('a'));
    f.type_text("x");
    assert_eq!(f.app.console_mut().editor.text(), "x");
    f.prefix('x');
    f.idle();
}

#[test]
fn a_stop_interrupts_and_shows_the_state() {
    let mut f = Fixture::new("stop");
    f.write(LONG);
    f.press(key(KeyCode::F(5)));
    f.pump_until(|f| f.sees(" 1 ●"));
    f.prefix('x');
    f.idle();
    f.assert_sees("Stopped");
    assert!(f.screen().contains("1 ■"), "{}", f.screen());
}

#[test]
fn the_time_limit_shows_its_state() {
    let settings = Settings {
        sql_timeout: Some(Duration::from_millis(50)),
        ..Settings::default()
    };
    let mut f = Fixture::with("timeout", KeyboardMode::Conventional, settings, "");
    f.run_script(LONG);
    f.assert_sees("the time limit ended");
    assert!(f.screen().contains("1 ◷"), "{}", f.screen());
}

#[test]
fn read_only_refuses_a_change() {
    let settings = Settings {
        read_only: true,
        ..Settings::default()
    };
    let mut f = Fixture::with(
        "read-only",
        KeyboardMode::Conventional,
        settings,
        "CREATE TABLE t(a);",
    );
    f.run_script("INSERT INTO t VALUES (1);");
    f.assert_sees("readonly");
    assert_eq!(f.file_query("SELECT count(*) FROM t"), 0);
}

#[test]
fn a_read_only_refusal_shows_its_fix_on_the_next_line() {
    for keyboard in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let settings = Settings {
            read_only: true,
            ..Settings::default()
        };
        let name = format!("read-only-hint-{keyboard:?}");
        let mut f = Fixture::with(&name, keyboard, settings, "CREATE TABLE t(a);");
        f.run_script("INSERT INTO t VALUES (1);");
        let screen = f.screen();
        let rows = rows_after(&screen, "readonly", 2);
        assert!(
            rows[1..]
                .iter()
                .any(|row| row.contains("Hint: this connection is read only.")),
            "{keyboard:?}:\n{screen}"
        );
    }
}

#[test]
fn the_time_limit_shows_its_fix() {
    let settings = Settings {
        sql_timeout: Some(Duration::from_millis(50)),
        ..Settings::default()
    };
    let mut f = Fixture::with("timeout-hint", KeyboardMode::Conventional, settings, "");
    f.run_script(LONG);
    let screen = f.screen();
    let rows = rows_after(&screen, "the time limit ended", 2);
    assert!(
        rows[1..].iter().any(|row| row.contains("Hint: increase")),
        "{screen}"
    );
}

#[test]
fn an_error_without_a_known_cause_shows_no_hint() {
    let mut f = Fixture::new("no-hint");
    f.run_script("SELECT * FROM missing;");
    f.assert_sees("no such table");
    assert!(!f.screen().contains("Hint:"), "{}", f.screen());
}
