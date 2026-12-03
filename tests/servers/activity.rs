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
