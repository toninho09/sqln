//! The session of Redis: login, cleanup, stop, time limit, MULTI, and database.

use super::*;

#[test]
fn a_shared_session_keeps_its_login() {
    for uri in uris() {
        let mut h = open(&uri);
        for command in ["AUTH x", "HELLO 2", "RESET"] {
            let run = h.run(&[command]);
            assert!(run.error().contains("login"), "{command}: {run:?}");
        }
    }
}

#[test]
fn a_command_without_an_answer_is_refused() {
    for uri in uris() {
        let mut h = open(&uri);
        for command in ["CLIENT REPLY OFF", "client reply skip"] {
            let run = h.run(&[command]);
            assert!(run.error().contains("answers"), "{command}: {run:?}");
        }
        assert_eq!(h.run_ok(&["PING"]).grid(), [["PONG"]]);
    }
}

#[test]
fn the_cleanup_removes_the_client_state_between_executions() {
    for uri in uris() {
        let settings = Settings {
            max_connections: 1,
            ..Settings::default()
        };
        let mut h = Harness::open(&uri, settings);
        let first = h.run_ok(&[
            "CLIENT ID",
            "CLIENT SETNAME dirty",
            "CLIENT TRACKING ON",
            "CLIENT NO-EVICT ON",
            "CLIENT NO-TOUCH ON",
        ]);
        let second = h.run_ok(&["CLIENT ID", "CLIENT INFO"]);
        let grid = second.grid();
        assert_eq!(first.grid()[0], grid[0], "the same session: {uri}");
        let info = &grid[1][0];
        let field = |name: &str| {
            info.split_whitespace()
                .find_map(|pair| pair.strip_prefix(name))
                .unwrap_or_else(|| panic!("no {name}: {info}"))
                .to_owned()
        };
        assert_eq!(field("name="), "", "{info}");
        assert!(!field("flags=").contains(['t', 'e', 'T']), "{info}");
    }
}

/// Waits until the server shows that the client `id` is blocked in a command.
fn wait_for_block(uri: &str, id: &str) {
    let mut reader = open(uri);
    let command = format!("CLIENT LIST ID {id}");
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let list = reader.run_ok(&[&command]).grid();
        if list[0][0].contains("cmd=blpop") && list[0][0].contains("flags=b") {
            return;
        }
        assert!(Instant::now() < deadline, "{list:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn stop_ends_a_blocking_command_and_the_session_stays() {
    for uri in uris() {
        let mut h = open(&uri);
        let id = h.run_ok(&["CLIENT ID"]).grid()[0][0].clone();
        let execution = h.start(&["BLPOP stop:none 0"]);
        wait_for_block(&uri, &id);
        h.manager.stop(h.console);
        let run = h.collect(execution);
        assert_eq!(run.end, Some(ExecutionEnd::Stopped), "{run:?}");
        assert_eq!(h.run_ok(&["PING"]).grid(), [["PONG"]]);
    }
}

#[test]
fn the_time_limit_ends_a_blocking_command() {
    for uri in uris() {
        let settings = Settings {
            sql_timeout: Some(Duration::from_millis(200)),
            ..Settings::default()
        };
        let mut h = Harness::open(&uri, settings);
        let run = h.run(&["BLPOP limit:none 0"]);
        assert_eq!(run.end, Some(ExecutionEnd::TimedOut), "{run:?}");
    }
}

#[test]
fn a_script_runs_multi_and_exec_on_one_session() {
    for uri in uris() {
        let mut h = open(&uri);
        h.run_ok(&["DEL multi:a"]);
        let run = h.run_ok(&["MULTI", "INCR multi:a", "INCR multi:a", "EXEC"]);
        assert_eq!(run.grid().last().unwrap(), &["2"]);
    }
}

#[test]
fn a_multi_that_stays_open_ends_with_the_execution() {
    for uri in uris() {
        let mut h = open(&uri);
        h.run_ok(&["DEL open:a"]);
        h.run_ok(&["MULTI", "SET open:a v"]);
        let run = h.run_ok(&["GET open:a"]);
        assert_eq!(run.rows[0].get(0).unwrap(), Value::Null, "{run:?}");
    }
}

#[test]
fn the_session_returns_to_its_database() {
    for uri in uris() {
        let mut h = open(&uri);
        h.run_ok(&["DEL back:a"]);
        h.run_ok(&["SELECT 5", "SET back:a v", "EXPIRE back:a 60"]);
        let run = h.run_ok(&["GET back:a"]);
        assert_eq!(run.rows[0].get(0).unwrap(), Value::Null, "{run:?}");
    }
}

#[test]
fn a_console_can_choose_a_database() {
    for uri in uris() {
        let mut h = open(&uri);
        let options = |schema: &str| RunOptions {
            schema: Some(schema.to_owned()),
            ..RunOptions::default()
        };
        let set = vec!["SET chosen:a v".to_owned(), "EXPIRE chosen:a 60".to_owned()];
        let execution = h.manager.run(h.console, set, options("6"));
        h.collect(execution);
        let get = vec!["GET chosen:a".to_owned()];
        let execution = h.manager.run(h.console, get, options("6"));
        assert_eq!(h.collect(execution).grid(), [["v"]]);
    }
}
