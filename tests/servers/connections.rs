//! Lost sessions and late cancels.

use super::*;

#[test]
fn an_idle_session_that_stopped_gets_a_replacement_without_an_error() {
    for server in servers() {
        let mut h = Harness::open(&server, sessions(1));
        let id = h.run_ok(&[server.backend_id()]).text(0, 0);
        let mut admin = Harness::open(&server, sessions(1));
        admin.run_ok(&[&server.kill(&id)]);
        wait_for_end(&server, &mut admin, &id);
        let next = h.run_ok(&[server.backend_id()]);
        assert_ne!(next.text(0, 0), id, "{:?}", server.kind);
    }
}

#[test]
fn a_lost_transaction_becomes_unknown_and_frees_the_session() {
    for server in servers() {
        let mut h = Harness::open(&server, sessions(1));
        let id = h.run_ok(&["BEGIN", server.backend_id()]).text(0, 0);
        let mut admin = Harness::open(&server, sessions(1));
        admin.run_ok(&[&server.kill(&id)]);
        wait_for_end(&server, &mut admin, &id);

        let lost = h.run(&["SELECT 1"]);
        assert_eq!(
            lost.end,
            Some(ExecutionEnd::Failed),
            "{:?}: {lost:?}",
            server.kind
        );
        assert_eq!(
            lost.transaction,
            Some(TransactionState::Unknown),
            "{:?}",
            server.kind
        );
        assert_eq!(h.manager.usage(h.connection).0, 0, "{:?}", server.kind);

        // The application asks for a confirmation, and then the next run gets a session.
        let next = h.run_ok(&[server.backend_id()]);
        assert_ne!(next.text(0, 0), id, "{:?}", server.kind);
    }
}

#[test]
fn a_statement_on_a_lost_connection_reports_an_error() {
    for server in servers() {
        let mut h = Harness::open(&server, sessions(1));
        let id = h.run_ok(&[server.backend_id()]).text(0, 0);
        let mut admin = Harness::open(&server, sessions(1));
        let execution = h.start(&[&server.sleep(30), "SELECT 1"], false);
        // The cleanup of the first run returned the same connection to this run.
        wait_for_session(&server, &mut admin, &id);
        admin.run_ok(&[&server.kill(&id)]);
        let run = h.collect(execution);
        assert_eq!(
            run.end,
            Some(ExecutionEnd::Failed),
            "{:?}: {run:?}",
            server.kind
        );
        assert_eq!(run.statuses[1], StatementStatus::NotExecuted);
        assert_eq!(
            run.transaction, None,
            "no transaction was open: {:?}",
            server.kind
        );
        assert_eq!(h.manager.usage(h.connection).0, 0, "{:?}", server.kind);
        assert_eq!(h.run_ok(&["SELECT 5"]).text(0, 0), "5", "{:?}", server.kind);
    }
}

#[test]
fn a_late_cancel_does_not_reach_the_next_statement() {
    for server in servers() {
        let connector = connector(&server);
        runtime().block_on(async {
            let mut session = connector.connect().await.unwrap();
            // The next statement leaves at once: `cancel` returns after the server
            // handled the request, so the request cannot reach that statement.
            for _ in 0..200 {
                one_value(&mut session, "SELECT 1").await.unwrap();
                session.canceller().cancel().await.unwrap();
                let next = one_value(&mut session, &server.sleep(0)).await;
                assert_eq!(next, Ok(()), "{:?}", server.kind);
                assert_ne!(session.transaction_state().await, TransactionState::Unknown);
            }
        });
    }
}

#[test]
fn the_row_cap_of_a_short_read_does_not_reach_the_next_statement() {
    for server in servers() {
        let settings = Settings {
            row_cap: 50,
            ..sessions(1)
        };
        let mut h = Harness::open(&server, settings);
        h.run_ok(&[
            "DROP TABLE IF EXISTS t_cap_next",
            "CREATE TABLE t_cap_next (a int)",
        ]);
        let values = (0..80)
            .map(|x| format!("({x})"))
            .collect::<Vec<_>>()
            .join(",");
        h.run_ok(&[&format!("INSERT INTO t_cap_next VALUES {values}")]);
        // A result a little above the cap ends near the moment of the cancel request.
        for _ in 0..100 {
            let run = h.run(&[
                "SELECT a FROM t_cap_next",
                "UPDATE t_cap_next SET a = a + 1",
            ]);
            assert_eq!(
                run.end,
                Some(ExecutionEnd::Completed),
                "{:?}: {:?}",
                server.kind,
                run.statuses
            );
        }
        h.run_ok(&["DROP TABLE t_cap_next"]);
    }
}

#[test]
fn closing_a_mysql_session_closes_its_socket_during_a_read() {
    let Some(server) = only(Kind::MySql) else {
        return;
    };
    let connector = connector(&server);
    let mut h = Harness::open(&server, Settings::default());
    server.prepare_huge_read(&mut h);
    // The comment names this statement in the process list of the server.
    let sql = format!("{} /* closed read */", server.huge_read());
    let processes =
        format!("SELECT count(*) FROM information_schema.PROCESSLIST WHERE INFO = '{sql}'");
    // The runtime stays alive during the check: the end of a runtime also closes the
    // sockets of its tasks, and that would hide a task that keeps this socket open.
    let runtime = runtime();
    runtime.block_on(async {
        let mut session = connector.connect().await.unwrap();
        let run = session.run(&sql, sink_with_cap(usize::MAX));
        assert!(
            tokio::time::timeout(Duration::from_millis(500), run)
                .await
                .is_err()
        );
        assert_eq!(
            h.run_ok(&[&processes]).text(0, 0),
            "1",
            "the statement must have started"
        );
        drop(session);
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    while h.run_ok(&[&processes]).text(0, 0) != "0" {
        assert!(
            Instant::now() < deadline,
            "the statement of the closed session continues"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_transaction_commit_failure_on_a_lost_connection_is_reported() {
    for server in servers() {
        let mut h = Harness::open(&server, sessions(1));
        let id = h.run_ok(&["BEGIN", server.backend_id()]).text(0, 0);
        let mut admin = Harness::open(&server, sessions(1));
        admin.run_ok(&[&server.kill(&id)]);
        wait_for_end(&server, &mut admin, &id);
        h.manager.transaction(h.console, TransactionCommand::Commit);
        let mut failed = false;
        let mut state = None;
        while !failed || state.is_none() {
            match h.next() {
                ExecEvent::TransactionFailed { .. } => failed = true,
                ExecEvent::TransactionChanged { state: changed, .. } => state = Some(changed),
                _ => {}
            }
        }
        assert_eq!(state, Some(TransactionState::Unknown), "{:?}", server.kind);
        assert_eq!(h.manager.usage(h.connection).0, 0, "{:?}", server.kind);
    }
}

#[test]
fn the_startup_sql_holds_in_each_run_and_a_failure_names_the_statement() {
    for server in servers() {
        let (startup, read) = match server.kind {
            Kind::Postgres => (
                "SET application_name = 'sqln_startup'",
                "SELECT current_setting('application_name')",
            ),
            Kind::MySql => ("SET @sqln_startup = 'sqln_startup'", "SELECT @sqln_startup"),
        };
        let settings = Settings {
            startup_sql: Some(format!("{startup};")),
            ..Settings::default()
        };
        let mut h = Harness::open(&server, settings);
        for _ in 0..2 {
            assert_eq!(
                h.run_ok(&[read]).text(0, 0),
                "sqln_startup",
                "{:?}",
                server.kind
            );
        }
        let failing = Settings {
            startup_sql: Some("SET a_setting_that_does_not_exist_x = 1".to_owned()),
            ..Settings::default()
        };
        let mut h = Harness::open(&server, failing);
        let execution = h.start(&["SELECT 1"], false);
        h.wait_event(|event| match event {
            ExecEvent::ExecutionFinished {
                execution: finished,
                end,
                message,
                ..
            } if finished == execution => {
                assert_eq!(end, ExecutionEnd::Failed);
                let message = message.unwrap();
                assert!(message.contains("Startup statement 1 failed"), "{message}");
                Some(())
            }
            _ => None,
        });
    }
}
