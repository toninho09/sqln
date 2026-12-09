//! The timeout, the signals, and a full output of the command line.

use super::*;

#[test]
fn saved_timeout_still_applies_to_streaming() {
    let home = Home::new();
    home.config(
        false,
        json!([{"id":"g1","name":"one","kind":"sqlite","file":":memory:","sqlTimeoutSeconds":1}]),
    );
    let output = home.run(&["--connection", "one", "--execute", "WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<1000000000) SELECT sum(x) FROM n", "--output", "json"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Timeout"));
}

#[test]
fn saved_timeout_stops_a_full_output_pipe() {
    let home = Home::new();
    home.config(
        false,
        json!([{"id":"g1","name":"one","kind":"sqlite","file":":memory:","sqlTimeoutSeconds":1}]),
    );
    let mut child = home.command(&["--connection", "one", "--execute", "WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<1000000000) SELECT x FROM n", "--output", "csv"]).spawn().unwrap();
    // Keep the pipe open without reading until the process stops.
    wait(&mut child);
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .to_lowercase()
            .contains("timeout")
    );
}

#[test]
fn saved_timeout_stops_output_after_a_finite_query_finishes() {
    // Both formats wait the same real one-second timeout, so they run at once.
    let mut runs = Vec::new();
    for format in ["csv", "json"] {
        let home = Home::new();
        home.config(
            false,
            json!([{"id":"g1","name":"one","kind":"sqlite","file":":memory:","sqlTimeoutSeconds":1}]),
        );
        let child = home
            .command(&[
                "--connection",
                "one",
                "--execute",
                "SELECT hex(zeroblob(1024 * 1024)) AS payload",
                "--output",
                format,
            ])
            .spawn()
            .unwrap();
        runs.push((home, child));
    }
    for (_home, mut child) in runs {
        // One row fills stdout, but the executor can queue ResultDone and finish the query.
        wait(&mut child);
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(
            String::from_utf8_lossy(&output.stderr)
                .to_lowercase()
                .contains("timeout")
        );
    }
}

#[test]
fn saved_timeout_stops_a_full_error_stream() {
    let home = Home::new();
    let path = home.database();
    home.config(
        false,
        json!([{"id":"g1","name":"one","kind":"sqlite","file":path,"sqlTimeoutSeconds":1}]),
    );
    let (_reader, errors) = full_output();
    let mut child = home
        .command(&[
            "--connection",
            "one",
            "--execute",
            "INSERT INTO items VALUES (3)",
            "--output",
            "csv",
        ])
        .stderr(errors)
        .spawn()
        .unwrap();
    wait(&mut child);
    assert_eq!(child.wait().unwrap().code(), Some(1));
}

#[test]
fn signals_stop_a_full_error_stream_without_repeating_the_write() {
    for signal in [rustix::process::Signal::INT, rustix::process::Signal::TERM] {
        let home = Home::new();
        let path = home.database();
        home.config(
            false,
            json!([{"id":"g1","name":"one","kind":"sqlite","file":path,"sqlTimeoutSeconds":null}]),
        );
        let log = home.0.join("events.log");
        let (_reader, errors) = full_output();
        let mut child = home
            .command(&[
                "--connection",
                "one",
                "--execute",
                "INSERT INTO items VALUES (3)",
                "--output",
                "csv",
                "--log",
                log.to_str().unwrap(),
            ])
            .stderr(errors)
            .spawn()
            .unwrap();
        wait_for_batch(&log);
        std::thread::sleep(Duration::from_millis(100));
        assert!(child.try_wait().unwrap().is_none());
        let pid = rustix::process::Pid::from_raw(child.id() as i32).unwrap();
        rustix::process::kill_process(pid, signal).unwrap();
        wait(&mut child);
        assert_eq!(child.wait().unwrap().code(), Some(1));
        let inserted: i64 = rusqlite::Connection::open(&path)
            .unwrap()
            .query_row("SELECT count(*) FROM items WHERE id=3", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(inserted, 1);
    }
}

#[test]
fn a_disabled_timeout_allows_error_output_to_wait_for_its_reader() {
    let home = Home::new();
    let path = home.database();
    home.config(
        false,
        json!([{"id":"g1","name":"one","kind":"sqlite","file":path,"sqlTimeoutSeconds":null}]),
    );
    let (mut reader, errors) = full_output();
    let mut child = home
        .command(&[
            "--connection",
            "one",
            "--execute",
            "INSERT INTO items VALUES (3)",
            "--output",
            "csv",
        ])
        .stderr(errors)
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(1200));
    assert!(child.try_wait().unwrap().is_none());
    let reader = std::thread::spawn(move || {
        let mut errors = String::new();
        reader.read_to_string(&mut errors).unwrap();
        errors
    });
    wait(&mut child);
    assert_eq!(child.wait().unwrap().code(), Some(0));
    assert!(
        reader
            .join()
            .unwrap()
            .ends_with("sqln: [1] 1 rows affected.\n")
    );
}

#[test]
fn final_errors_do_not_wait_for_a_full_error_stream() {
    let home = Home::new();
    let (_reader, errors) = full_output();
    let mut child = home
        .command(&[
            ":memory:",
            "--execute",
            "SELECT * FROM no_such_table",
            "--output",
            "csv",
        ])
        .stderr(errors)
        .spawn()
        .unwrap();
    wait(&mut child);
    assert_eq!(child.wait().unwrap().code(), Some(1));
}

#[test]
fn a_disabled_timeout_allows_finite_output_to_wait_for_its_reader() {
    let home = Home::new();
    home.config(
        false,
        json!([{"id":"g1","name":"one","kind":"sqlite","file":":memory:","sqlTimeoutSeconds":null}]),
    );
    let mut child = home
        .command(&[
            "--connection",
            "one",
            "--execute",
            "SELECT hex(zeroblob(1024 * 1024)) AS payload",
            "--output",
            "csv",
        ])
        .spawn()
        .unwrap();
    child.stdout.as_mut().unwrap().read_exact(&mut [0]).unwrap();
    std::thread::sleep(Duration::from_millis(1200));
    assert!(child.try_wait().unwrap().is_none());
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.len() > 1024 * 1024);
}

#[test]
fn broken_output_cancels_execution() {
    let home = Home::new();
    let mut child = home.command(&[":memory:", "--execute", "WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<1000000000) SELECT x FROM n", "--output", "csv"]).spawn().unwrap();
    drop(child.stdout.take());
    wait(&mut child);
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Output failed"));
}

#[test]
fn signals_cancel_queries_and_blocked_output() {
    for blocked in [false, true] {
        let home = Home::new();
        let sql = if blocked {
            "WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<1000000000) SELECT x FROM n"
        } else {
            "WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<1000000000) SELECT sum(x) FROM n"
        };
        let log = home.0.join("events.log");
        let mut child = home
            .command(&[
                ":memory:",
                "--execute",
                sql,
                "--output",
                "csv",
                "--log",
                log.to_str().unwrap(),
            ])
            .spawn()
            .unwrap();
        wait_for_batch(&log);
        if blocked {
            std::thread::sleep(Duration::from_millis(100));
        }
        let pid = rustix::process::Pid::from_raw(child.id() as i32).unwrap();
        rustix::process::kill_process(
            pid,
            if blocked {
                rustix::process::Signal::TERM
            } else {
                rustix::process::Signal::INT
            },
        )
        .unwrap();
        wait(&mut child);
        let output = child.wait_with_output().unwrap();
        assert_eq!(
            output.status.code(),
            Some(1),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
