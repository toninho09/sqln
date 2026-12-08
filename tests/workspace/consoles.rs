//! Consoles, main tabs, and the exit.

use super::*;

#[test]
fn consoles_keep_their_own_text_and_results() {
    let mut f = Fixture::new("two-consoles", "");
    f.run("SELECT 'first console' AS a;");
    f.assert_sees("first console");

    f.navigator();
    f.code(KeyCode::Char('n'));
    assert_eq!(f.app.consoles().len(), 2);
    assert_eq!(f.app.console().editor.text(), "");
    f.assert_sees("console-2");
    f.assert_not_sees("first console");

    f.run("SELECT 'second console' AS a;");
    f.assert_sees("second console");
    f.prefix('p');
    f.assert_sees("first console");
    f.assert_not_sees("second console");
    assert_eq!(f.app.console().name, "console-1");
    f.prefix('n');
    f.assert_sees("second console");
    f.prefix('n');
    assert_eq!(f.app.console().name, "console-1", "the tabs wrap");
    let histories: Vec<String> = f
        .app
        .consoles()
        .iter()
        .map(|console| {
            console
                .messages
                .iter()
                .map(|message| message.text.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect();
    assert!(histories[0].contains("first console"));
    assert!(!histories[0].contains("second console"));
    assert!(histories[1].contains("second console"));
    assert!(!histories[1].contains("first console"));
}

#[test]
fn a_console_works_while_another_one_runs() {
    let mut f = Fixture::new("parallel", "");
    f.app.console_mut().editor.on_paste(LONG);
    f.code(KeyCode::F(5));
    f.pump_until(|f| f.app.console().phase == sqln::console::Phase::Running);

    f.navigator();
    f.code(KeyCode::Char('n'));
    f.run("SELECT 'free' AS a;");
    f.assert_sees("free");
    assert!(f.screen().contains("s  console-1"), "{}", f.screen());
    assert!(
        f.app.consoles()[0].is_busy(),
        "the first console still runs"
    );

    f.prefix('p');
    f.prefix('x');
    f.idle();
    f.assert_sees("console-2");
}

#[test]
fn a_second_execution_stays_refused_in_its_own_console() {
    let mut f = Fixture::new("one-per-console", "");
    f.app.console_mut().editor.on_paste(LONG);
    f.code(KeyCode::F(5));
    f.code(KeyCode::F(5));
    f.assert_sees("The console has an execution in progress.");
    f.prefix('x');
    f.idle();
}

#[test]
fn closing_a_console_frees_its_rows_and_the_last_tab_shows_the_home_screen() {
    let mut f = Fixture::new("close-tab", "");
    f.run("SELECT 'value in the first console' AS a;");
    f.navigator();
    f.code(KeyCode::Char('n'));
    f.prefix('p');
    f.prefix('c');
    assert_eq!(f.app.consoles().len(), 1);
    assert_eq!(f.app.console().name, "console-2");
    f.assert_sees("Data 0/256 MiB");
    assert!(!f.app.home());
    f.prefix('c');
    assert!(f.app.home());
    assert!(f.app.console().messages.is_empty());
    assert!(!f.app.should_quit());
}

#[test]
fn the_tab_after_a_closed_tab_keeps_the_selection() {
    let mut f = Fixture::new("close-left", "");
    f.navigator();
    f.code(KeyCode::Char('n'));
    f.navigator();
    f.code(KeyCode::Char('n'));
    f.prefix('p');
    assert_eq!(f.app.console().name, "console-2");
    f.prefix('p');
    f.prefix('c');
    assert_eq!(f.app.console().name, "console-2");
}

#[test]
fn a_close_in_the_background_keeps_the_selected_tab() {
    let mut f = Fixture::new("close-background", "");
    for _ in 0..2 {
        f.navigator();
        f.code(KeyCode::Char('n'));
    }
    f.prefix('n');
    assert_eq!(f.app.console().name, "console-1");
    f.app.console_mut().editor.on_paste(LONG);
    f.code(KeyCode::F(5));
    f.pump_until(|f| f.app.console().phase == sqln::console::Phase::Running);
    f.prefix('c');
    f.code(KeyCode::Tab);
    f.code(KeyCode::Enter);
    f.prefix('n');
    assert_eq!(f.app.console().name, "console-2");
    f.pump_until(|f| f.app.consoles().len() == 2);
    assert_eq!(f.app.console().name, "console-2");
}

#[test]
fn a_canceled_exit_leaves_the_close_of_a_tab_as_it_was() {
    let mut f = Fixture::new("exit-canceled", "CREATE TABLE t(a);");
    f.run("BEGIN; INSERT INTO t VALUES (1);");
    f.navigator();
    f.code(KeyCode::Char('n'));
    f.prefix('q');
    f.assert_sees("console-1: This console has an open transaction");
    f.code(KeyCode::Esc);
    f.prefix('n');
    f.prefix('c');
    assert_eq!(f.app.consoles().len(), 1, "{}", f.screen());
    assert!(!f.app.should_quit());
}

#[test]
fn a_click_on_a_main_tab_selects_it() {
    let mut f = Fixture::new("click-tab", "");
    f.navigator();
    f.code(KeyCode::Char('n'));
    f.click_text("console-1");
    assert_eq!(f.app.console().name, "console-1");
}

#[test]
fn the_active_tab_stays_visible_with_many_consoles() {
    let mut f = Fixture::new("many-tabs", "");
    for _ in 0..30 {
        f.navigator();
        f.code(KeyCode::Char('n'));
    }
    f.assert_sees("console-31");
    f.click_text("console-31");
    assert_eq!(f.app.console().name, "console-31");
}

#[test]
fn the_exit_asks_each_console_and_applies_each_answer_at_once() {
    let mut f = Fixture::new("exit", "CREATE TABLE t(a);");
    f.run("BEGIN; INSERT INTO t VALUES (1);");
    f.navigator();
    f.code(KeyCode::Char('n'));
    f.run("SELECT 1;");
    f.navigator();
    f.code(KeyCode::Char('n'));
    f.run("BEGIN;");
    f.pump_sees("Transaction open");

    f.prefix('q');
    f.assert_sees("console-1: This console has an open transaction");
    assert_eq!(f.app.console().name, "console-1");
    // The third option is the commit.
    f.code(KeyCode::Tab);
    f.code(KeyCode::Tab);
    f.code(KeyCode::Enter);
    f.pump_sees("console-3: This console has an open transaction");
    assert_eq!(
        f.query(0, "SELECT count(*) FROM t"),
        1,
        "the commit runs before the next question"
    );
    assert!(!f.app.should_quit());

    f.code(KeyCode::Esc);
    assert!(
        !f.app.should_quit(),
        "the cancel keeps the application open"
    );
    assert_eq!(f.app.consoles().len(), 3);
    f.assert_not_sees("This console has an open transaction");
    assert_eq!(
        f.query(0, "SELECT count(*) FROM t"),
        1,
        "the cancel does not undo the commit"
    );

    f.prefix('q');
    f.code(KeyCode::Tab);
    f.code(KeyCode::Enter);
    f.pump_until(|f| f.app.should_quit());
}

#[test]
fn the_exit_stops_a_running_console_first() {
    let mut f = Fixture::new("exit-busy", "");
    f.app.console_mut().editor.on_paste(LONG);
    f.code(KeyCode::F(5));
    f.navigator();
    f.code(KeyCode::Char('n'));
    f.prefix('q');
    f.assert_sees("console-1: Stop the execution and close?");
    assert_eq!(
        f.app.console().name,
        "console-1",
        "the question shows its console"
    );
    f.code(KeyCode::Tab);
    f.code(KeyCode::Enter);
    f.pump_until(|f| f.app.should_quit());
}

#[test]
fn the_exit_without_open_work_quits_at_once() {
    let mut f = Fixture::new("exit-clean", "");
    f.navigator();
    f.code(KeyCode::Char('n'));
    f.prefix('q');
    assert!(f.app.should_quit());
}

#[test]
fn closing_one_console_leaves_the_transaction_of_another_one() {
    let mut f = Fixture::new("close-other", "CREATE TABLE t(a);");
    f.run("BEGIN; INSERT INTO t VALUES (1);");
    f.navigator();
    f.code(KeyCode::Char('n'));
    f.prefix('c');
    assert_eq!(f.app.consoles().len(), 1);
    assert_eq!(f.app.console().transaction, TransactionState::Open);
}
