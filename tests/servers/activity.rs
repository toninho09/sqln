//! Sessions and lock waits of a server.

use super::*;

/// Starts a long statement in a session of its own. It returns the number of the
/// session and the execution.
fn start_busy_session(server: &Server, busy: &mut Harness) -> (String, u64) {
    let id = busy.run_ok(&[server.backend_id()]).text(0, 0);
    let execution = busy.start(&[&server.sleep(30)], false);
    busy.wait_started();
    (id, execution)
}

#[test]
fn the_list_shows_another_session_and_hides_its_reader() {
    for server in servers() {
        let mut busy = Harness::open(&server, sessions(1));
        let (id, execution) = start_busy_session(&server, &mut busy);
        let mut reader = Harness::open(&server, sessions(1));
        let own = reader.run_ok(&[server.backend_id()]).text(0, 0);
        let run = wait_for_session(&server, &mut reader, &id);
        assert!(!session_ids(&run).contains(&own), "{:?}", server.kind);

        let signal = signal_sql(
            server.dialect(),
            SessionSignal::EndSession,
            id.parse().unwrap(),
        );
        reader.run_ok(&[&signal.unwrap()]);
        busy.collect(execution);
    }
}

#[test]
fn a_cancel_stops_the_query_and_keeps_the_session() {
    for server in servers() {
        let mut busy = Harness::open(&server, sessions(1));
        let (id, execution) = start_busy_session(&server, &mut busy);
        let mut reader = Harness::open(&server, sessions(1));
        wait_for_session(&server, &mut reader, &id);
        let start = Instant::now();
        let signal = signal_sql(
            server.dialect(),
            SessionSignal::CancelQuery,
            id.parse().unwrap(),
        );
        reader.run_ok(&[&signal.unwrap()]);
        busy.collect(execution);
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{:?}",
            server.kind
        );
        let next = busy.run_ok(&[server.backend_id()]);
        assert_eq!(next.text(0, 0), id, "{:?}", server.kind);
    }
}

#[test]
fn an_end_closes_the_other_session() {
    for server in servers() {
        let mut busy = Harness::open(&server, sessions(1));
        let (id, execution) = start_busy_session(&server, &mut busy);
        let mut reader = Harness::open(&server, sessions(1));
        wait_for_session(&server, &mut reader, &id);
        let signal = signal_sql(
            server.dialect(),
            SessionSignal::EndSession,
            id.parse().unwrap(),
        );
        reader.run_ok(&[&signal.unwrap()]);
        let ended = busy.collect(execution);
        assert_ne!(
            ended.end,
            Some(ExecutionEnd::Completed),
            "{:?}",
            server.kind
        );
        wait_for_end(&server, &mut reader, &id);
        let next = busy.run_ok(&[server.backend_id()]);
        assert_ne!(next.text(0, 0), id, "{:?}", server.kind);
    }
}

/// A transaction holds a row and another statement waits for it. The list names the
/// holder first, and ending it lets the waiting statement finish.
#[test]
fn the_lock_list_names_the_blocker_and_its_end_frees_the_wait() {
    for server in servers() {
        let mut holder = Harness::open(&server, sessions(1));
        holder.run_ok(&[
            "DROP TABLE IF EXISTS t_lock_wait",
            "CREATE TABLE t_lock_wait (id int PRIMARY KEY, a int)",
            "INSERT INTO t_lock_wait VALUES (1, 0)",
        ]);
        let holder_id = holder.run_ok(&[server.backend_id()]).text(0, 0);
        holder.run_ok(&["BEGIN", "UPDATE t_lock_wait SET a = 1 WHERE id = 1"]);

        let mut waiter = Harness::open(&server, sessions(1));
        let waiter_id = waiter.run_ok(&[server.backend_id()]).text(0, 0);
        let waiting = waiter.start(&["UPDATE t_lock_wait SET a = 2 WHERE id = 1"], false);
        waiter.wait_started();

        let mut reader = Harness::open(&server, sessions(1));
        let run = wait_for_lock(&server, &mut reader, &holder_id, &waiter_id);
        let own = reader.run_ok(&[server.backend_id()]).text(0, 0);
        assert!(
            run.rows
                .iter()
                .all(|row| row.get(0).unwrap().full_text() != own),
            "{:?}",
            server.kind
        );

        let signal = signal_sql(
            server.dialect(),
            SessionSignal::EndSession,
            holder_id.parse().unwrap(),
        );
        reader.run_ok(&[&signal.unwrap()]);
        let freed = waiter.collect(waiting);
        assert_eq!(
            freed.end,
            Some(ExecutionEnd::Completed),
            "{:?} {freed:?}",
            server.kind
        );
        waiter.run_ok(&["DROP TABLE t_lock_wait"]);
    }
}

/// Three sessions wait in a line for one row: the second waits for the first, and the
/// third for the second. The list shows the line as a chain from the session that waits
/// for no one, and each row names its direct blocker first.
#[test]
fn the_lock_list_shows_a_line_of_waits_as_a_chain() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let mut first = Harness::open(&server, sessions(1));
    first.run_ok(&[
        "DROP TABLE IF EXISTS t_lock_chain",
        "CREATE TABLE t_lock_chain (id int PRIMARY KEY, a int)",
        "INSERT INTO t_lock_chain VALUES (1, 0)",
    ]);
    let first_id = first.run_ok(&[server.backend_id()]).text(0, 0);
    first.run_ok(&["BEGIN", "UPDATE t_lock_chain SET a = 1 WHERE id = 1"]);
    let mut second = Harness::open(&server, sessions(1));
    let second_id = second.run_ok(&[server.backend_id()]).text(0, 0);
    let waiting_second = second.start(&["UPDATE t_lock_chain SET a = 2 WHERE id = 1"], false);
    second.wait_started();
    let mut third = Harness::open(&server, sessions(1));
    let third_id = third.run_ok(&[server.backend_id()]).text(0, 0);
    let waiting_third = third.start(&["UPDATE t_lock_chain SET a = 3 WHERE id = 1"], false);
    third.wait_started();

    let mut reader = Harness::open(&server, sessions(1));
    let run = wait_for_lock(&server, &mut reader, &second_id, &third_id);
    let chain = run.column("chain");
    let line = format!("{first_id} > {second_id} > {third_id}");
    assert!(chain.contains(&line), "{line} {chain:?}");
    let short = format!("{first_id} > {second_id}");
    assert!(chain.contains(&short), "{short} {chain:?}");

    let end = signal_sql(
        server.dialect(),
        SessionSignal::EndSession,
        first_id.parse().unwrap(),
    );
    reader.run_ok(&[&end.unwrap()]);
    assert_eq!(
        second.collect(waiting_second).end,
        Some(ExecutionEnd::Completed)
    );
    assert_eq!(
        third.collect(waiting_third).end,
        Some(ExecutionEnd::Completed)
    );
    third.run_ok(&["DROP TABLE t_lock_chain"]);
}

#[test]
fn a_signal_to_a_missing_session_reaches_the_tab_of_each_server() {
    let missing = 2_147_483_647;
    if let Some(server) = only(Kind::Postgres) {
        let mut h = Harness::open(&server, Settings::default());
        let sql = signal_sql(Dialect::Postgres, SessionSignal::CancelQuery, missing);
        let run = h.run_ok(&[&sql.unwrap()]);
        assert_eq!(run.rows[0].get(0).unwrap().full_text(), "f");
    }
    if let Some(server) = only(Kind::MySql) {
        let mut h = Harness::open(&server, Settings::default());
        let sql = signal_sql(Dialect::MySql, SessionSignal::EndSession, missing);
        let run = h.run(&[&sql.unwrap()]);
        assert_eq!(run.end, Some(ExecutionEnd::Failed));
        assert!(run.error().contains("Unknown thread id"), "{run:?}");
    }
}

#[test]
fn the_keys_of_a_tab_end_a_session_of_each_server() {
    for server in servers() {
        let mut busy = Harness::open(&server, sessions(1));
        let (id, execution) = start_busy_session(&server, &mut busy);
        let mut reader = Harness::open(&server, sessions(1));
        wait_for_session(&server, &mut reader, &id);

        let mut s = Screen::with_definition(&server);
        s.prefix('h');
        s.press(KeyEvent::new(KeyCode::Char('S'), KeyModifiers::SHIFT));
        s.wait_until(|s| {
            let done = s
                .app
                .table()
                .is_some_and(|tab| tab.loaded() > 0 && !tab.is_busy());
            done && s.screen().contains("(sessions)")
        });
        // The active sessions come first, and the long statement can have company.
        let row = {
            let tab = s.app.table().unwrap();
            let rows = &tab.result.table.rows;
            rows.iter()
                .position(|row| row.get(0).unwrap().full_text() == id)
                .unwrap()
        };
        for _ in 0..row {
            s.code(KeyCode::Down);
        }
        s.press(KeyEvent::new(KeyCode::Char('K'), KeyModifiers::SHIFT));
        s.wait_until(|s| s.screen().contains(&format!("Session {id} of")));
        s.code(KeyCode::Right);
        s.code(KeyCode::Enter);
        let ended = busy.collect(execution);
        assert_ne!(
            ended.end,
            Some(ExecutionEnd::Completed),
            "{:?}",
            server.kind
        );
        s.wait_until(|s| {
            s.app
                .table()
                .is_some_and(|tab| !tab.is_busy() && tab.signal_note.is_none())
                && s.screen().contains(text::SESSION_SIGNAL_SENT)
        });
        s.app.shutdown();
    }
}

fn monitor_list(h: &mut Harness, dialect: Dialect, scope: Scope) -> Run {
    let nothing = RelationRef::default();
    let sql = structure_sql(dialect, scope, &nothing, Section::Columns).unwrap();
    h.run_ok(&[&sql])
}

/// Only a session with a statement in progress is a running query, and the reader is not.
#[test]
fn the_running_queries_list_a_busy_session_and_hide_its_reader() {
    for server in servers() {
        let mut busy = Harness::open(&server, sessions(1));
        let (id, execution) = start_busy_session(&server, &mut busy);
        let mut reader = Harness::open(&server, sessions(1));
        let own = reader.run_ok(&[server.backend_id()]).text(0, 0);
        let deadline = Instant::now() + Duration::from_secs(10);
        let run = loop {
            let run = monitor_list(&mut reader, server.dialect(), Scope::Queries);
            if session_ids(&run).contains(&id) {
                break run;
            }
            assert!(Instant::now() < deadline, "{:?} {run:?}", server.kind);
            std::thread::sleep(Duration::from_millis(250));
        };
        assert!(!session_ids(&run).contains(&own), "{:?}", server.kind);

        let signal = signal_sql(
            server.dialect(),
            SessionSignal::EndSession,
            id.parse().unwrap(),
        );
        reader.run_ok(&[&signal.unwrap()]);
        busy.collect(execution);
    }
}

/// A new table is listed with its sizes, and a plain index that no statement reads is
/// listed as unused while its primary key is not.
#[test]
fn the_table_sizes_and_the_unused_indexes_list_a_new_table() {
    for server in servers() {
        let mut h = Harness::open(&server, sessions(1));
        h.run_ok(&[
            "DROP TABLE IF EXISTS t_monitor",
            "CREATE TABLE t_monitor (id int PRIMARY KEY, a int)",
            "CREATE INDEX t_monitor_a ON t_monitor (a)",
            "INSERT INTO t_monitor VALUES (1, 1), (2, 2)",
        ]);
        let sizes = monitor_list(&mut h, server.dialect(), Scope::TableSizes);
        let tables = sizes.column("table");
        assert!(
            tables.iter().any(|name| name == "t_monitor"),
            "{:?} {tables:?}",
            server.kind
        );
        let bytes: Vec<i64> = sizes
            .column("total_bytes")
            .iter()
            .map(|text| text.parse().unwrap())
            .collect();
        assert!(bytes.windows(2).all(|pair| pair[0] >= pair[1]), "{bytes:?}");

        let unused = monitor_list(&mut h, server.dialect(), Scope::UnusedIndexes);
        let indexes = unused.column("index");
        assert!(
            indexes.iter().any(|name| name == "t_monitor_a"),
            "{:?} {indexes:?}",
            server.kind
        );
        assert!(
            !indexes
                .iter()
                .any(|name| name == "t_monitor_pkey" || name == "PRIMARY"),
            "{:?} {indexes:?}",
            server.kind
        );
        h.run_ok(&["DROP TABLE t_monitor"]);
    }
}

/// A statement that ran is ranked with its calls and its text.
#[test]
fn the_slowest_statements_list_a_statement_that_ran() {
    for server in servers() {
        let mut h = Harness::open(&server, sessions(1));
        if server.dialect() == Dialect::Postgres {
            h.run_ok(&["CREATE EXTENSION IF NOT EXISTS pg_stat_statements"]);
        }
        // A slow statement ranks near the top, so the cap of 200 rows keeps it.
        let sleep = match server.dialect() {
            Dialect::Postgres => "SELECT pg_sleep(0.5) AS sqln_marker",
            _ => "SELECT SLEEP(0.5) AS sqln_marker",
        };
        h.run_ok(&[sleep]);
        let run = monitor_list(&mut h, server.dialect(), Scope::Statements);
        assert!(!run.column("calls").is_empty(), "{:?}", server.kind);
        let texts = run.column("query");
        assert!(
            texts.iter().any(|text| text.contains("sqln_marker")),
            "{:?} {texts:?}",
            server.kind
        );
    }
}
