//! Scripts: failures, --continue-on-error, --single-transaction, and standard input.

use super::*;

#[test]
fn a_failure_stops_the_script_by_default() {
    let home = Home::new();
    let path = home.database();
    let target = path.to_str().unwrap();
    let output = home.run(&[
        target,
        "--execute",
        "INSERT INTO items VALUES (3); SELECT * FROM absent; INSERT INTO items VALUES (4)",
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("[2]"));
    assert_eq!(rows(&path), 3);
}

#[test]
fn continue_on_error_runs_the_rest_and_reports_every_failure() {
    let home = Home::new();
    let path = home.database();
    let target = path.to_str().unwrap();
    let output = home.run(&[
        target,
        "--execute",
        "INSERT INTO items VALUES (3); SELECT * FROM absent; INSERT INTO items VALUES (4)",
        "--continue-on-error",
    ]);
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.contains("sqln: [2]"));
    assert!(errors.contains("1 of 3 instructions failed."));
    assert_eq!(rows(&path), 4);
}

#[test]
fn single_transaction_commits_and_rolls_back() {
    let home = Home::new();
    let path = home.database();
    let target = path.to_str().unwrap();
    let ok = home.run(&[
        target,
        "--execute",
        "INSERT INTO items VALUES (3); INSERT INTO items VALUES (4)",
        "--single-transaction",
    ]);
    assert_eq!(ok.status.code(), Some(0));
    assert_eq!(rows(&path), 4);
    let failed = home.run(&[
        target,
        "--execute",
        "INSERT INTO items VALUES (9); SELECT * FROM absent",
        "--single-transaction",
    ]);
    assert_eq!(failed.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&failed.stderr).contains("[2]"));
    assert_eq!(rows(&path), 4);
}

#[test]
fn single_transaction_flushes_results_before_commit() {
    for format in ["csv", "json"] {
        let home = Home::new();
        let path = home.database();
        let output = home.run(&[
            path.to_str().unwrap(),
            "--execute",
            "INSERT INTO items VALUES (3) RETURNING id",
            "--single-transaction",
            "--output",
            format,
        ]);
        let text = success(&output);
        if format == "json" {
            assert_eq!(
                serde_json::from_str::<Value>(&text).unwrap(),
                json!([{"id":3}])
            );
        } else {
            assert_eq!(text, "id\n3\n");
        }
        assert!(output.stderr.is_empty());
        assert_eq!(rows(&path), 3);
    }
}

#[test]
fn single_transaction_rolls_back_when_final_output_fails() {
    for format in ["csv", "json"] {
        for continue_on_error in [false, true] {
            let home = Home::new();
            let path = home.database();
            let (reader, writer) = std::os::unix::net::UnixStream::pair().unwrap();
            drop(reader);
            let mut command = home.command(&[
                path.to_str().unwrap(),
                "--execute",
                "INSERT INTO items VALUES (3) RETURNING id",
                "--single-transaction",
                "--output",
                format,
            ]);
            if continue_on_error {
                command.arg("--continue-on-error");
            }
            // The small result stays in BufWriter until the final flush.
            let mut child = command
                .stdout(Stdio::from(std::os::fd::OwnedFd::from(writer)))
                .spawn()
                .unwrap();
            wait(&mut child);
            let output = child.wait_with_output().unwrap();
            assert_eq!(output.status.code(), Some(1));
            assert_eq!(rows(&path), 2);
            let errors = String::from_utf8_lossy(&output.stderr);
            assert!(errors.contains("Output failed"), "{errors}");
            assert!(!errors.contains("commit failed"), "{errors}");
            assert!(!errors.contains("rollback failed"), "{errors}");
        }
    }
}

#[test]
fn single_transaction_rolls_back_when_final_output_times_out() {
    // Both formats wait the same real one-second timeout, so they run at once.
    let mut runs = Vec::new();
    for format in ["csv", "json"] {
        let home = Home::new();
        let path = home.database();
        home.config(
            false,
            json!([{"id":"g1","name":"one","kind":"sqlite","file":path,"sqlTimeoutSeconds":1}]),
        );
        let (_reader, output) = full_output();
        let child = home
            .command(&[
                "--connection",
                "one",
                "--execute",
                "INSERT INTO items VALUES (3) RETURNING id",
                "--single-transaction",
                "--output",
                format,
            ])
            .stdout(output)
            .spawn()
            .unwrap();
        runs.push((home, path, _reader, child));
    }
    for (_home, path, _reader, mut child) in runs {
        wait(&mut child);
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(rows(&path), 2);
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(errors.contains("Output failed"), "{errors}");
        assert!(errors.contains("timeout"), "{errors}");
    }
}

#[test]
fn single_transaction_rolls_back_when_final_output_gets_a_signal() {
    for format in ["csv", "json"] {
        for signal in [rustix::process::Signal::INT, rustix::process::Signal::TERM] {
            let home = Home::new();
            let path = home.database();
            home.config(
                false,
                json!([{"id":"g1","name":"one","kind":"sqlite","file":path,"sqlTimeoutSeconds":null}]),
            );
            let log = home.0.join("events.log");
            let (_reader, output) = full_output();
            let mut child = home
                .command(&[
                    "--connection",
                    "one",
                    "--execute",
                    "INSERT INTO items VALUES (3) RETURNING id",
                    "--single-transaction",
                    "--output",
                    format,
                    "--log",
                    log.to_str().unwrap(),
                ])
                .stdout(output)
                .spawn()
                .unwrap();
            wait_for_batch(&log);
            std::thread::sleep(Duration::from_millis(100));
            assert!(child.try_wait().unwrap().is_none());
            let pid = rustix::process::Pid::from_raw(child.id() as i32).unwrap();
            rustix::process::kill_process(pid, signal).unwrap();
            wait(&mut child);
            let output = child.wait_with_output().unwrap();
            assert_eq!(output.status.code(), Some(1));
            assert_eq!(rows(&path), 2);
            let errors = String::from_utf8_lossy(&output.stderr);
            assert!(errors.contains("signal"), "{errors}");
        }
    }
}

#[test]
fn single_transaction_refuses_redis() {
    let home = Home::new();
    let output = home.run(&[
        "redis://127.0.0.1:1/0",
        "--execute",
        "PING",
        "--single-transaction",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Redis"));
}

#[test]
fn standard_input_runs_a_script() {
    let home = Home::new();
    let mut child = home
        .command(&[":memory:", "--execute", "-", "--output", "csv"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"SELECT 1 AS a; SELECT 2 AS b")
        .unwrap();
    drop(child.stdin.take());
    let output = child.wait_with_output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "a\n1\nb\n2\n",
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn standard_input_above_the_limit_is_refused() {
    let home = Home::new();
    let mut child = home
        .command(&[":memory:", "--execute", "-", "--output", "csv"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    // The process stops reading after the limit, so the test writes exactly one
    // byte more and never blocks on a full pipe.
    let over = 10 * 1024 * 1024 + 1;
    let chunk = [b'x'; 65536];
    let mut sent = 0;
    while sent < over {
        let end = (over - sent).min(chunk.len());
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(&chunk[..end])
            .unwrap();
        sent += end;
    }
    drop(child.stdin.take());
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("10 MiB"));
}

#[test]
fn standard_input_on_a_terminal_is_refused() {
    let home = Home::new();
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
    grantpt(&master).unwrap();
    unlockpt(&master).unwrap();
    let path = ptsname(&master, Vec::new()).unwrap();
    let slave = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path.to_str().unwrap())
        .unwrap();
    let output = home
        .command(&[":memory:", "--execute", "-", "--output", "csv"])
        .stdin(Stdio::from(slave))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("standard input"));
}

fn rows(path: &std::path::Path) -> i64 {
    rusqlite::Connection::open(path)
        .unwrap()
        .query_row("SELECT count(*) FROM items", [], |row| row.get(0))
        .unwrap()
}
