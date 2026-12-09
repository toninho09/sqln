//! Files, transactions, read-only connections, and the sessions of DuckDB.

use super::*;

#[test]
fn a_missing_file_without_permission_to_create_it_fails() {
    let path = temp_duckdb("missing");
    let target = DuckdbTarget::new(&path);
    let connector = DuckdbConnector::new(target);
    let error = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(connector.connect())
        .err()
        .expect("the connection must fail");
    assert!(error.message.contains("does not exist"), "{error:?}");
}

#[test]
fn an_in_memory_database_keeps_its_tables_in_one_session() {
    let mut h = Harness::memory();
    h.run(&["CREATE TABLE t(a INTEGER)", "INSERT INTO t VALUES (7)"]);
    let run = h.run(&["SELECT a FROM t"]);
    assert_eq!(run.rows[0].get(0).unwrap(), number("7"));
}

#[test]
fn an_error_inside_a_transaction_aborts_it() {
    let mut h = Harness::open("transaction", Settings::default());
    h.run(&["CREATE TABLE t(a INTEGER)"]);
    // DuckDB aborts the transaction, as PostgreSQL does: it stays open and refuses every
    // statement except `ROLLBACK`.
    let run = h.run(&["BEGIN", "INSERT INTO t VALUES (1)", "SELECT * FROM missing"]);
    assert_eq!(run.end, Some(ExecutionEnd::Failed));
    assert_eq!(run.transaction, Some(TransactionState::Failed));

    let run = h.run(&["INSERT INTO t VALUES (2)"]);
    assert!(
        matches!(run.statuses[0], StatementStatus::Error(_)),
        "an aborted transaction refuses a statement"
    );

    h.run(&["ROLLBACK"]);
    assert_eq!(
        h.cell("SELECT count(*) FROM t").get(0).unwrap(),
        number("0"),
        "the rollback discards the insert of the aborted transaction"
    );
}

#[test]
fn manual_mode_opens_a_transaction_and_commit_confirms_it() {
    let mut h = Harness::open("manual", Settings::default());
    h.run(&["CREATE TABLE t(a INTEGER)"]);
    let run = h.run_on(h.console, &["INSERT INTO t VALUES (1)"], true);
    assert_eq!(run.transaction, Some(TransactionState::Open));

    let console = h.console;
    h.manager.transaction(console, TransactionCommand::Rollback);
    assert!(matches!(
        h.next(),
        ExecEvent::TransactionChanged {
            state: TransactionState::None,
            ..
        }
    ));
    assert_eq!(
        h.cell("SELECT count(*) FROM t").get(0).unwrap(),
        number("0")
    );

    h.run_on(console, &["INSERT INTO t VALUES (2)"], true);
    h.manager.transaction(console, TransactionCommand::Commit);
    assert!(matches!(
        h.next(),
        ExecEvent::TransactionChanged {
            state: TransactionState::None,
            ..
        }
    ));
    assert_eq!(
        h.cell("SELECT count(*) FROM t").get(0).unwrap(),
        number("1")
    );
}

#[test]
fn two_consoles_keep_separate_transactions() {
    let mut h = Harness::open("two", Settings::default());
    h.run(&["CREATE TABLE t(a INTEGER)"]);
    let second = h.second_console();
    let first = h.run_on(h.console, &["INSERT INTO t VALUES (1)"], true);
    assert_eq!(first.transaction, Some(TransactionState::Open));
    let other = h.run_on(second, &["SELECT count(*) AS count FROM t"], false);
    assert_eq!(
        other.transaction, None,
        "another session has no transaction"
    );
    // The row of the open transaction is not visible to the other session.
    assert_eq!(other.rows[0].get(0).unwrap(), number("0"));
    h.manager
        .transaction(h.console, TransactionCommand::Rollback);
    assert!(matches!(
        h.next(),
        ExecEvent::TransactionChanged {
            state: TransactionState::None,
            ..
        }
    ));
}

#[test]
fn a_read_only_connection_refuses_a_write() {
    let path = temp_duckdb("read-only");
    // Seed the file with the driver itself: a session of the manager keeps the write mode
    // on its own thread, and a read-only open must not wait for that thread.
    {
        let conn = duckdb::Connection::open(&path).expect("a writable file");
        conn.execute_batch("CREATE TABLE t(a INTEGER)")
            .expect("the table");
    }
    let mut h = Harness::with_target(
        DuckdbTarget {
            source: DuckdbSource::File(path),
            allow_create: false,
            read_only: true,
            storage: None,
        },
        Settings::default(),
    );
    let run = h.run(&["INSERT INTO t VALUES (1)"]);
    assert!(
        matches!(run.statuses[0], StatementStatus::Error(_)),
        "{:?}",
        run.statuses
    );
    let run = h.run(&["SELECT count(*) AS count FROM t"]);
    assert_eq!(run.statuses, success(1));
    assert_eq!(run.rows[0].get(0).unwrap(), number("0"));
}

#[test]
fn a_file_session_is_discarded_after_a_run_and_memory_stays() {
    let mut h = Harness::open("reuse", Settings::default());
    h.run(&["CREATE TEMPORARY TABLE temp_only(a INTEGER)"]);
    let run = h.run(&["SELECT count(*) AS count FROM temp_only"]);
    assert!(
        matches!(run.statuses[0], StatementStatus::Error(_)),
        "a new session must not keep the temporary table"
    );

    let mut memory = Harness::memory();
    memory.run(&["CREATE TEMPORARY TABLE temp_only(a INTEGER)"]);
    let run = memory.run(&["SELECT count(*) AS count FROM temp_only"]);
    assert_eq!(run.statuses, success(1));
}

#[test]
fn a_write_of_one_session_reaches_another_one() {
    let mut h = Harness::open("shared-instance", Settings::default());
    h.run(&["CREATE TABLE t(a INTEGER)"]);
    let second = h.second_console();

    h.run(&["INSERT INTO t VALUES (1)"]);
    let run = h.run_on(second, &["SELECT count(*) AS count FROM t"], false);
    assert_eq!(
        run.rows[0].get(0).unwrap(),
        number("1"),
        "the other session sees the row"
    );

    h.run_on(second, &["INSERT INTO t VALUES (2)"], false);
    let run = h.run(&["SELECT count(*) AS count FROM t"]);
    assert_eq!(run.rows[0].get(0).unwrap(), number("2"));

    // A table that one session creates is visible to the other, and it stays after a
    // session ends, because the database lives in the connector.
    h.run(&["CREATE TABLE made_later(a INTEGER)"]);
    let run = h.run_on(second, &["SELECT count(*) AS count FROM made_later"], false);
    assert_eq!(run.statuses, success(1));
}

#[test]
fn concurrent_first_connects_share_one_owner() {
    let mut target = DuckdbTarget::new(temp_duckdb("concurrent-owner"));
    target.allow_create = true;
    let connector = Arc::new(DuckdbConnector::new(target));
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let connects = (0..8).map(|_| {
            let connector = connector.clone();
            tokio::spawn(async move { connector.connect().await.is_ok() })
        });
        for connect in connects {
            assert!(connect.await.unwrap(), "every connect opens one session");
        }
    });
}
