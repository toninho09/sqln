//! Close marks of the main tabs.

use super::*;

#[test]
fn each_main_tab_has_a_close_mark() {
    let mut f = Fixture::new("close-marks", "");
    f.open_consoles(2);
    let screen = f.screen();
    let tabs = screen.lines().next().unwrap();
    assert!(tabs.starts_with(" console-1 X  console-2 X "), "{tabs}");
}

#[test]
fn the_close_mark_closes_a_tab_that_is_not_on_screen() {
    let mut f = Fixture::new("close-hidden", "");
    f.open_consoles(3);
    assert_eq!(f.app.console().name, "console-3");
    f.close_tab("console-1");
    assert_eq!(f.console_names(), ["console-2", "console-3"]);
    assert_eq!(f.app.console().name, "console-3");
}

#[test]
fn the_close_mark_closes_the_tab_on_screen() {
    let mut f = Fixture::new("close-active", "");
    f.open_consoles(3);
    f.close_tab("console-3");
    assert_eq!(f.console_names(), ["console-1", "console-2"]);
    assert_eq!(f.app.console().name, "console-2");
}

#[test]
fn a_click_on_the_label_of_a_tab_does_not_close_it() {
    let mut f = Fixture::new("close-label", "");
    f.open_consoles(2);
    let (start, row) = f.locate("console-1");
    // The last column of the label, and the column before the close mark.
    for column in [start + 8, start + 9] {
        f.click(column, row);
    }
    assert_eq!(f.console_names(), ["console-1", "console-2"]);
    assert_eq!(f.app.console().name, "console-1");
}

#[test]
fn the_close_mark_asks_the_same_question_as_the_key() {
    let mut f = Fixture::new("close-question", "CREATE TABLE t(a);");
    f.run("BEGIN; INSERT INTO t VALUES (1);");
    f.open_consoles(2);
    f.close_tab("console-1");
    f.assert_sees("console-1: This console has an open transaction");
    assert_eq!(f.app.console().name, "console-2");
    // `Esc` cancels the close, and the tab stays.
    f.code(KeyCode::Esc);
    assert_eq!(f.console_names(), ["console-1", "console-2"]);
}

#[test]
fn the_close_mark_of_the_last_tab_shows_the_home_screen() {
    let mut f = Fixture::new("close-last", "");
    f.close_tab("console-1");
    assert!(f.app.home());
    assert!(!f.app.should_quit());
}

#[test]
fn a_memory_target_round_trips_through_the_form_with_one_session() {
    let definition = Definition::new("scratch", Source::Sqlite(SqliteTarget::in_memory()));
    let form = ConnectionForm::editing(1, &definition, false);
    assert_eq!(form.definition().unwrap(), definition);
    let settings = definition.settings(&sqln::exec::Settings::default());
    assert_eq!(settings.max_connections, 1);
    assert_eq!(settings.idle_timeout, None);
}
