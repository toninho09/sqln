//! Command history.

use super::*;

#[test]
fn command_history_captures_effective_sql_cleanup_and_session_reuse() {
    for server in servers() {
        let mut h = Harness::open(&server, Settings::default());
        h.manager
            .set_console_history(h.console, 1, "test database".to_owned());
        let run = h.run_ok(&["SELECT 123 AS history_value"]);
        let commands = run.commands.join("\n");
        assert!(
            commands.contains("SELECT 123 AS history_value\nLIMIT 1001"),
            "{commands}"
        );
        assert!(commands.contains("Internal"));
        match server.kind {
            Kind::Postgres => {
                assert!(commands.contains("Parse/Describe"));
                assert!(commands.contains("transaction_timestamp()"));
                assert!(commands.contains("DISCARD TEMP"));
            }
            Kind::MySql => assert!(commands.contains("COM_RESET_CONNECTION")),
        }
        let run = h.run_ok(&["SELECT 456 AS history_value"]);
        let commands = run.commands.join("\n");
        assert!(commands.contains("SELECT 456 AS history_value\nLIMIT 1001"));
        if server.kind == Kind::MySql {
            assert!(commands.contains("COM_PING"));
        }
    }
}

#[test]
fn command_history_captures_internal_cancellation_requests() {
    for server in servers() {
        let mut h = Harness::open(&server, sessions(1));
        let id = h.run_ok(&[server.backend_id()]).text(0, 0);
        h.manager
            .set_console_history(h.console, 1, "test database".to_owned());
        let execution = h.start(&[&server.sleep(10)], false);
        wait_for_session(&server, &mut Harness::open(&server, sessions(1)), &id);
        h.manager.stop(h.console);
        let run = h.collect(execution);
        let commands = run.commands.join("\n");
        let expected = match server.kind {
            Kind::Postgres => "PostgreSQL CancelRequest",
            Kind::MySql => "KILL QUERY",
        };
        assert!(commands.contains(expected), "{commands}");
    }
}
