//! Transactions and session state.

use super::*;

#[test]
fn a_transaction_by_sql_keeps_the_session_until_commit() {
    for server in servers() {
        let mut h = Harness::open(&server, sessions(2));
        h.run_ok(&["DROP TABLE IF EXISTS t_tx", "CREATE TABLE t_tx (a int)"]);
        let first = h.run_ok(&["BEGIN", server.backend_id(), "INSERT INTO t_tx VALUES (1)"]);
        assert_eq!(
            first.transaction,
            Some(TransactionState::Open),
            "{:?}",
            server.kind
        );
        assert_eq!(h.manager.usage(h.connection).0, 1);
        let second = h.run_ok(&[server.backend_id()]);
        assert_eq!(first.text(0, 0), second.text(0, 0), "{:?}", server.kind);

        assert_eq!(
            h.control(TransactionCommand::Commit),
            TransactionState::None
        );
        assert_eq!(h.count("t_tx"), "1");

        h.run_ok(&["BEGIN", "INSERT INTO t_tx VALUES (2)"]);
        assert_eq!(
            h.control(TransactionCommand::Rollback),
            TransactionState::None
        );
        assert_eq!(h.count("t_tx"), "1");
        h.run_ok(&["DROP TABLE t_tx"]);
    }
}

#[test]
fn manual_mode_opens_a_transaction_before_the_first_statement() {
    for server in servers() {
        let mut h = Harness::open(&server, Settings::default());
        h.run_ok(&[
            "DROP TABLE IF EXISTS t_manual",
            "CREATE TABLE t_manual (a int)",
        ]);
        let execution = h.start(&["INSERT INTO t_manual VALUES (1)"], true);
        let run = h.collect(execution);
        assert_eq!(run.end, Some(ExecutionEnd::Completed));
        assert_eq!(
            run.transaction,
            Some(TransactionState::Open),
            "{:?}",
            server.kind
        );
        assert_eq!(
            h.control(TransactionCommand::Rollback),
            TransactionState::None
        );
        assert_eq!(h.count("t_manual"), "0");
        h.run_ok(&["DROP TABLE t_manual"]);
    }
}

#[test]
fn a_commit_by_sql_ends_the_transaction_in_the_script() {
    for server in servers() {
        let mut h = Harness::open(&server, Settings::default());
        let run = h.run_ok(&["BEGIN", "COMMIT", "SELECT 1"]);
        assert_eq!(
            run.transaction,
            Some(TransactionState::None),
            "{:?}",
            server.kind
        );
        assert_eq!(h.manager.usage(h.connection).0, 0);
    }
}

#[test]
fn mysql_ddl_ends_the_transaction_with_an_implicit_commit() {
    let Some(server) = only(Kind::MySql) else {
        return;
    };
    let mut h = Harness::open(&server, Settings::default());
    h.run_ok(&[
        "DROP TABLE IF EXISTS t_implicit",
        "CREATE TABLE t_implicit (a int)",
    ]);
    let open = h.run_ok(&["BEGIN", "INSERT INTO t_implicit VALUES (1)"]);
    assert_eq!(open.transaction, Some(TransactionState::Open));
    let ddl = h.run_ok(&["CREATE TABLE IF NOT EXISTS t_implicit_2 (a int)"]);
    assert_eq!(ddl.transaction, Some(TransactionState::None));
    h.run_ok(&["ROLLBACK"]);
    assert_eq!(h.count("t_implicit"), "1");
    h.run_ok(&["DROP TABLE t_implicit, t_implicit_2"]);
}

#[test]
fn a_failed_transaction_in_postgres_accepts_only_a_rollback() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let mut h = Harness::open(&server, Settings::default());
    h.run_ok(&[
        "DROP TABLE IF EXISTS t_failed",
        "CREATE TABLE t_failed (a int)",
    ]);
    h.run_ok(&["BEGIN", "INSERT INTO t_failed VALUES (1)"]);
    let failed = h.run(&["SELECT * FROM nowhere"]);
    assert_eq!(failed.end, Some(ExecutionEnd::Failed));
    assert!(failed.error().contains("42P01"), "{failed:?}");
    assert_eq!(failed.transaction, Some(TransactionState::Failed));

    // The first error stays the error of the statement, in the prepare step too.
    let next = h.run(&["SELECT 1"]);
    assert!(next.error().contains("25P02"), "{next:?}");

    h.manager.transaction(h.console, TransactionCommand::Commit);
    h.wait_event(|event| match event {
        ExecEvent::TransactionFailed { message, .. } => {
            assert!(message.contains("rollback"), "{message}");
            Some(())
        }
        ExecEvent::TransactionChanged { state, .. } => {
            assert_eq!(state, TransactionState::Failed);
            None
        }
        _ => None,
    });

    let rollback = h.run_ok(&["ROLLBACK"]);
    assert_eq!(rollback.transaction, Some(TransactionState::None));
    assert_eq!(h.count("t_failed"), "0");
    h.run_ok(&["DROP TABLE t_failed"]);
}

#[test]
fn a_failed_write_at_the_row_limit_rolls_back_a_failed_transaction() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let mut h = Harness::open(&server, Settings::default());
    h.run_ok(&[
        "DROP TABLE IF EXISTS t_limit",
        "CREATE TABLE t_limit (a int primary key)",
    ]);
    h.run_ok(&["INSERT INTO t_limit VALUES (1)"]);

    // The second statement fails, and the rollback of the run removes the first row.
    let execution = h.manager.run(
        h.console,
        vec![
            "INSERT INTO t_limit VALUES (2)".to_owned(),
            "INSERT INTO t_limit VALUES (1)".to_owned(),
        ],
        RunOptions {
            row_limit: Some(5),
            ..RunOptions::default()
        },
    );
    let run = h.collect(execution);
    assert_eq!(run.end, Some(ExecutionEnd::Failed));
    assert_eq!(run.transaction, Some(TransactionState::None));
    assert_eq!(h.count("t_limit"), "1");
    h.run_ok(&["DROP TABLE t_limit"]);
}

#[test]
fn a_failed_transaction_in_a_read_only_session_accepts_a_rollback() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let settings = Settings {
        read_only: true,
        ..Settings::default()
    };
    let mut h = Harness::open(&server, settings);
    h.run_ok(&["BEGIN"]);
    assert_eq!(
        h.run(&["SELECT * FROM nowhere"]).transaction,
        Some(TransactionState::Failed)
    );
    let rollback = h.run_ok(&["ROLLBACK"]);
    assert_eq!(rollback.transaction, Some(TransactionState::None));
}

#[test]
fn an_error_in_a_transaction_keeps_its_own_message() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let mut h = Harness::open(&server, Settings::default());
    h.run_ok(&["BEGIN"]);
    let run = h.run(&["SELEC 1"]);
    assert!(run.error().contains("42601"), "{run:?}");
    assert_eq!(
        h.control(TransactionCommand::Rollback),
        TransactionState::None
    );

    // A syntax error reads the same in the two protocols. This error does not: a
    // second try in the failed transaction would report only the failed transaction.
    h.run_ok(&["BEGIN"]);
    let run = h.run(&["SELECT * FROM nowhere"]);
    assert!(run.error().contains("42P01"), "{run:?}");
    assert_eq!(
        h.control(TransactionCommand::Rollback),
        TransactionState::None
    );
}

#[test]
fn the_cleanup_removes_session_state_between_executions() {
    for server in servers() {
        let mut h = Harness::open(&server, sessions(1));
        let (set, read) = match server.kind {
            Kind::Postgres => ("SET application_name = 'dirty'", "SHOW application_name"),
            Kind::MySql => ("SET @dirty = 'dirty'", "SELECT @dirty"),
        };
        let first = h.run_ok(&[
            server.backend_id(),
            set,
            "CREATE TEMPORARY TABLE t_temp (a int)",
        ]);
        let second = h.run(&[server.backend_id(), read, "SELECT * FROM t_temp"]);
        assert_eq!(
            first.text(0, 0),
            second.text(0, 0),
            "the same session: {:?}",
            server.kind
        );
        assert_ne!(
            second.rows[1].get(0).unwrap(),
            Value::Text("dirty"),
            "{:?}",
            server.kind
        );
        assert_eq!(
            second.end,
            Some(ExecutionEnd::Failed),
            "{:?}: {second:?}",
            server.kind
        );
    }
}

#[test]
fn the_postgres_cleanup_keeps_the_statements_of_the_driver() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let mut h = Harness::open(&server, sessions(1));
    h.run_ok(&[
        "DROP TYPE IF EXISTS t_mood",
        "CREATE TYPE t_mood AS ENUM ('calm')",
        "PREPARE p_dirty AS SELECT 1",
    ]);
    let run = h.run(&["EXECUTE p_dirty"]);
    assert!(run.error().contains("26000"), "{run:?}");
    // The first read of an enum makes the driver keep a statement for the type lookup.
    // The next session uses that statement again.
    for _ in 0..2 {
        h.run_ok(&["SELECT 'calm'::t_mood"]);
    }
    h.run_ok(&["DROP TYPE t_mood"]);
}

#[test]
fn a_user_removal_of_the_prepared_statements_keeps_the_types_readable() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let names = ["t_lost_a", "t_lost_b", "t_lost_c", "t_lost_d", "t_lost_e"];
    let mut h = Harness::open(&server, sessions(1));
    for name in names {
        h.run_ok(&[
            format!("DROP TYPE IF EXISTS {name}").as_str(),
            format!("CREATE TYPE {name} AS ENUM ('calm')").as_str(),
        ]);
    }
    // Each new type needs the type lookup of the driver after the removal.
    h.run_ok(&["SELECT 'calm'::t_lost_a"]);
    h.run_ok(&["DISCARD ALL", "SELECT 'calm'::t_lost_b"]);
    h.run_ok(&["SELECT 'calm'::t_lost_c"]);
    // In a transaction, a failed lookup would also stop the transaction.
    h.run_ok(&[
        "BEGIN",
        "DEALLOCATE ALL",
        "SELECT 'calm'::t_lost_d",
        "COMMIT",
    ]);
    h.run_ok(&["SELECT 'calm'::t_lost_e"]);
    for name in names {
        h.run_ok(&[format!("DROP TYPE {name}").as_str()]);
    }
}

#[test]
fn a_script_keeps_one_session_for_its_statements() {
    for server in servers() {
        let mut h = Harness::open(&server, sessions(3));
        let run = h.run_ok(&[
            "CREATE TEMPORARY TABLE t_script (a int)",
            "INSERT INTO t_script VALUES (1)",
            "SELECT * FROM t_script",
        ]);
        assert_eq!(run.rows.len(), 1, "{:?}", server.kind);
    }
}

#[test]
fn read_only_is_applied_at_each_reservation() {
    for server in servers() {
        let mut writer = Harness::open(&server, Settings::default());
        writer.run_ok(&[
            "DROP TABLE IF EXISTS t_read_only",
            "CREATE TABLE t_read_only (a int)",
        ]);
        let settings = Settings {
            read_only: true,
            ..sessions(1)
        };
        let mut h = Harness::open(&server, settings);
        for _ in 0..2 {
            let run = h.run(&["INSERT INTO t_read_only VALUES (1)"]);
            assert_eq!(
                run.end,
                Some(ExecutionEnd::Failed),
                "{:?}: {run:?}",
                server.kind
            );
        }
        assert_eq!(h.count("t_read_only"), "0");
        writer.run_ok(&["DROP TABLE t_read_only"]);
    }
}

#[test]
fn the_mysql_state_read_keeps_a_read_only_session() {
    let Some(server) = only(Kind::MySql) else {
        return;
    };
    let mut h = Harness::open(&server, Settings::default());
    h.run_ok(&[
        "DROP TABLE IF EXISTS t_probe",
        "CREATE TABLE t_probe (a int)",
    ]);
    let run = h.run(&[
        "SET SESSION TRANSACTION READ ONLY",
        "SELECT 1",
        "INSERT INTO t_probe VALUES (1)",
    ]);
    assert_eq!(run.end, Some(ExecutionEnd::Failed), "{run:?}");
    assert!(run.error().contains("1792"), "{run:?}");
    assert_eq!(h.count("t_probe"), "0");
    h.run_ok(&["DROP TABLE t_probe"]);
}

#[test]
fn the_mysql_state_read_keeps_the_settings_of_the_next_transaction() {
    let Some(server) = only(Kind::MySql) else {
        return;
    };
    let mut h = Harness::open(&server, Settings::default());
    h.run_ok(&["DROP TABLE IF EXISTS t_next", "CREATE TABLE t_next (a int)"]);
    let run = h.run(&[
        "SET TRANSACTION READ ONLY",
        "BEGIN",
        "INSERT INTO t_next VALUES (1)",
    ]);
    assert_eq!(run.end, Some(ExecutionEnd::Failed), "{run:?}");
    assert!(run.error().contains("1792"), "{run:?}");
    h.run(&["ROLLBACK"]);
    h.run_ok(&["DROP TABLE t_next"]);
}

#[test]
fn the_mysql_state_read_keeps_the_answer_of_the_last_statement() {
    let Some(server) = only(Kind::MySql) else {
        return;
    };
    let mut h = Harness::open(&server, Settings::default());
    let run = h.run_ok(&[
        "DROP TABLE IF EXISTS t_answer",
        "CREATE TABLE t_answer (a int)",
        "INSERT INTO t_answer VALUES (1), (2), (3)",
        "SELECT ROW_COUNT()",
        "SELECT CAST('x' AS SIGNED)",
        "SHOW WARNINGS",
        "DROP TABLE t_answer",
    ]);
    assert_eq!(run.text(0, 0), "3");
    assert_eq!(run.text(2, 1), "1292", "{run:?}");
}

#[test]
fn the_mysql_state_follows_each_kind_of_statement() {
    let Some(server) = only(Kind::MySql) else {
        return;
    };
    let mut h = Harness::open(&server, sessions(1));
    h.run_ok(&[
        "DROP TABLE IF EXISTS t_state",
        "CREATE TABLE t_state (a int) ENGINE=InnoDB",
    ]);
    assert_eq!(
        h.run_ok(&["BEGIN"]).transaction,
        Some(TransactionState::Open)
    );
    let read = h.run_ok(&["SELECT * FROM t_state"]);
    assert_eq!(read.transaction, None, "a read keeps the open state");
    let commit = h.run_ok(&["COMMIT", "SELECT 1"]);
    assert_eq!(commit.transaction, Some(TransactionState::None));

    let set = h.run_ok(&["SET autocommit = 0", "INSERT INTO t_state VALUES (1)"]);
    assert_eq!(set.transaction, Some(TransactionState::Open), "{set:?}");
    assert_eq!(
        h.control(TransactionCommand::Rollback),
        TransactionState::None
    );

    // An error packet has no state, so the connector asks the server.
    h.run_ok(&["BEGIN"]);
    let failed = h.run(&["SELECT * FROM nowhere"]);
    assert_eq!(failed.end, Some(ExecutionEnd::Failed));
    assert_eq!(
        failed.transaction, None,
        "the transaction stays open: {failed:?}"
    );
    assert_eq!(h.manager.usage(h.connection).0, 1);
    assert_eq!(
        h.control(TransactionCommand::Rollback),
        TransactionState::None
    );
    h.run_ok(&["DROP TABLE t_state"]);
}

#[test]
fn a_deadlock_that_ends_the_transaction_reaches_the_state() {
    let Some(server) = only(Kind::MySql) else {
        return;
    };
    let mut first = Harness::open(&server, Settings::default());
    let mut second = Harness::open(&server, Settings::default());
    first.run_ok(&[
        "DROP TABLE IF EXISTS t_deadlock",
        "CREATE TABLE t_deadlock (id int PRIMARY KEY, a int) ENGINE=InnoDB",
        "INSERT INTO t_deadlock VALUES (1, 0), (2, 0)",
    ]);
    first.run_ok(&["BEGIN", "UPDATE t_deadlock SET a = 1 WHERE id = 1"]);
    second.run_ok(&["BEGIN", "UPDATE t_deadlock SET a = 2 WHERE id = 2"]);
    let first_id = first.run_ok(&[server.backend_id()]).text(0, 0);
    let second_id = second.run_ok(&[server.backend_id()]).text(0, 0);
    let waiting = first.start(&["UPDATE t_deadlock SET a = 1 WHERE id = 2"], false);
    let mut reader = Harness::open(&server, sessions(1));
    wait_for_lock(&server, &mut reader, &second_id, &first_id);
    let victim = second.run(&["UPDATE t_deadlock SET a = 2 WHERE id = 1"]);
    assert!(victim.error().contains("1213"), "{victim:?}");
    assert_eq!(
        victim.transaction,
        Some(TransactionState::None),
        "{victim:?}"
    );
    first.collect(waiting);
    assert_eq!(
        first.control(TransactionCommand::Rollback),
        TransactionState::None
    );
    first.run_ok(&["DROP TABLE t_deadlock"]);
}
