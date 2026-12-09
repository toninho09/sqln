//! Transactions, closing, and quitting.

use super::*;

#[test]
fn a_transaction_by_sql_shows_its_state_and_the_close_asks() {
    let mut f = Fixture::with(
        "tx-close",
        KeyboardMode::Conventional,
        Settings::default(),
        "CREATE TABLE t(a);",
    );
    f.run_script("BEGIN;\nINSERT INTO t VALUES (1);");
    f.assert_sees("Transaction open");
    f.assert_sees("The transaction is not committed.");
    assert_eq!(f.file_query("SELECT count(*) FROM t"), 0);

    f.prefix('c');
    f.assert_sees("[Commit and close]");
    f.assert_sees("[Rollback and close]");
    f.press(key(KeyCode::Enter));
    assert!(!f.app.home(), "the default option cancels the close");

    f.prefix('c');
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Enter));
    f.pump_until(|f| f.app.home());
    assert_eq!(f.file_query("SELECT count(*) FROM t"), 1);
}

#[test]
fn rollback_and_close_discards_the_change() {
    let mut f = Fixture::with(
        "tx-rollback",
        KeyboardMode::Conventional,
        Settings::default(),
        "CREATE TABLE t(a);",
    );
    f.run_script("BEGIN;\nINSERT INTO t VALUES (1);");
    f.prefix('c');
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Enter));
    f.pump_until(|f| f.app.home());
    assert_eq!(f.file_query("SELECT count(*) FROM t"), 0);
}

#[test]
fn a_failed_commit_at_the_close_keeps_the_console_open_and_offers_a_retry() {
    let setup = "CREATE TABLE p(id PRIMARY KEY); CREATE TABLE c(p REFERENCES p(id) DEFERRABLE INITIALLY DEFERRED);";
    let mut f = Fixture::with(
        "tx-fail",
        KeyboardMode::Conventional,
        Settings::default(),
        setup,
    );
    f.run_script("PRAGMA foreign_keys = ON;\nBEGIN;\nINSERT INTO c VALUES (1);");
    f.prefix('c');
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Enter));
    f.pump_until(|f| f.sees("[Try again]"));
    assert!(!f.app.home());
    f.assert_sees("FOREIGN KEY");
    f.assert_sees("Transaction open");

    f.press(key(KeyCode::Esc));
    assert!(!f.app.home());
    f.prefix('R');
    f.pump_until(|f| f.sees("No transaction"));
    f.prefix('c');
    assert!(f.app.home());
}

/// PostgreSQL ends the transaction when a `COMMIT` fails with a serialization failure
/// or a deferred constraint. The end of the transaction must not close the console as
/// a successful commit would.
#[test]
fn a_commit_that_fails_and_ends_the_transaction_keeps_the_console_and_its_error() {
    use crate::common::mock::{MockConnector, RunHandler};
    use sqln::connector::StatementEnd;
    use sqln::sql::Dialect;
    use std::sync::Arc;

    let run: RunHandler = Arc::new(|_, sink| {
        Box::pin(async move {
            sink.finish().await;
            Ok(StatementEnd::default())
        })
    });
    let connector = Arc::new(MockConnector::new(Dialect::Postgres, run));
    connector.fail_commit("could not serialize access");
    let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
    let options = Options {
        connector: Some(connector),
        label: Some("fake".to_owned()),
        ..Options::default()
    };
    let app = App::new(options, clipboard.clone(), Theme::plain());
    let mut f = Fixture {
        app,
        clipboard,
        path: PathBuf::new(),
    };
    f.prefix('m');
    f.run_script("INSERT INTO t VALUES (1);");
    f.assert_sees("Transaction open");

    f.prefix('c');
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Enter));
    f.pump_until(|f| f.sees("could not serialize access"));
    assert!(!f.app.home(), "a failed commit does not close the console");
    // The transaction ended, so the question offers no new commit.
    f.assert_sees("Transaction ended");
    f.assert_sees("The database ended the transaction.");
    assert!(!f.sees("[Try again]"));
    f.assert_sees("No transaction");

    f.press(key(KeyCode::Enter));
    f.prefix('c');
    assert!(f.app.home(), "the next close needs no question");
}

#[test]
fn the_close_during_an_execution_asks_and_stops_first() {
    let mut f = Fixture::new("close-busy");
    f.write(LONG);
    f.press(key(KeyCode::F(5)));
    f.pump_until(|f| f.sees("Running"));

    f.prefix('c');
    f.assert_sees("[Stop and close]");
    f.press(key(KeyCode::Esc));
    assert!(f.sees("Running"), "a canceled close requests no stop");

    f.prefix('c');
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Enter));
    f.pump_until(|f| f.app.home());
}

#[test]
fn manual_mode_needs_a_commit() {
    let mut f = Fixture::with(
        "manual",
        KeyboardMode::Conventional,
        Settings::default(),
        "CREATE TABLE t(a);",
    );
    f.prefix('m');
    f.assert_sees("Manual");
    f.run_script("INSERT INTO t VALUES (1);");
    f.assert_sees("Transaction open");
    assert_eq!(f.file_query("SELECT count(*) FROM t"), 0);

    f.prefix('C');
    f.pump_until(|f| f.sees("No transaction"));
    assert_eq!(f.file_query("SELECT count(*) FROM t"), 1);

    f.run_script("INSERT INTO t VALUES (2);");
    f.prefix('R');
    f.pump_until(|f| f.sees("No transaction"));
    assert_eq!(f.file_query("SELECT count(*) FROM t"), 1);
}

#[test]
fn the_quit_button_quits_as_ctrl_w_q() {
    let mut f = Fixture::new("quit-button");
    let column = quit_column(&mut f);
    assert!(f.screen().lines().next().unwrap().ends_with("[Quit]"));
    // The column before the button does nothing.
    click(&mut f, column - 1, 0);
    assert!(!f.app.should_quit());
    click(&mut f, column + 5, 0);
    assert!(f.app.should_quit());
}

#[test]
fn the_quit_button_asks_first_with_an_open_transaction() {
    let mut f = Fixture::with(
        "quit-button-transaction",
        KeyboardMode::Conventional,
        Settings::default(),
        "CREATE TABLE t(a);",
    );
    f.prefix('m');
    f.run_script("INSERT INTO t VALUES (1);");
    f.assert_sees("Transaction open");
    let column = quit_column(&mut f);
    click(&mut f, column, 0);
    assert!(!f.app.should_quit());
    f.assert_sees("Open transaction");
}

#[test]
fn the_change_to_autocommit_asks_with_an_open_transaction() {
    let mut f = Fixture::with(
        "mode-change",
        KeyboardMode::Conventional,
        Settings::default(),
        "CREATE TABLE t(a);",
    );
    f.prefix('m');
    f.run_script("INSERT INTO t VALUES (1);");

    f.prefix('m');
    f.assert_sees("[Commit and use autocommit]");
    f.press(key(KeyCode::Esc));
    f.assert_sees("Manual");
    f.assert_sees("Transaction open");

    f.prefix('m');
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Enter));
    f.pump_until(|f| f.sees("Auto ·"));
    f.assert_sees("No transaction");
    assert_eq!(f.file_query("SELECT count(*) FROM t"), 1);
}

#[test]
fn commit_and_mode_are_blocked_during_an_execution() {
    let mut f = Fixture::new("blocked");
    f.write(LONG);
    f.press(key(KeyCode::F(5)));
    f.pump_until(|f| f.sees("Running"));
    f.prefix('C');
    f.assert_sees("in progress");
    f.prefix('m');
    f.assert_sees("in progress");
    f.assert_sees("Auto");
    f.prefix('x');
    f.idle();
}

#[test]
fn commit_without_a_transaction_reports_it() {
    let mut f = Fixture::new("no-commit");
    f.prefix('C');
    f.assert_sees("No transaction is open.");
}
