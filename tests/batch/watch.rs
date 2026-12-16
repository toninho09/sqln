//! `sqln watch`: the condition, the command of a match, the refusals, and the stops.

use super::*;

fn errors(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn watch(home: &Home, path: &std::path::Path, extra: &[&str]) -> Output {
    let mut args = vec!["watch", path.to_str().unwrap()];
    args.extend_from_slice(extra);
    home.run(&args)
}

#[test]
fn a_match_with_exit_on_match_prints_one_line_and_ends() {
    let home = Home::new();
    let path = home.database();
    let output = watch(
        &home,
        &path,
        &["--execute", "SELECT id FROM items", "--exit-on-match"],
    );
    let text = success(&output);
    let line: Vec<&str> = text.trim_end().split('\t').collect();
    assert_eq!(line.len(), 3, "{text}");
    assert!(line[0].ends_with('Z'), "{text}");
    assert_eq!(&line[1..], ["2", "match"]);
}

#[test]
fn the_command_gets_the_values_by_the_environment_and_runs_once_per_match() {
    let home = Home::new();
    let path = home.database();
    home.config(
        false,
        json!([{"id":"g1","name":"one","kind":"sqlite","file":path}]),
    );
    let out = home.0.join("exec.txt");
    let command = format!(
        "printf '%s:%s:%s\\n' \"$SQLN_WATCH_ROWS\" \"$SQLN_WATCH_VALUE\" \"$SQLN_WATCH_CONNECTION\" >> {}",
        out.display()
    );
    let output = home.run(&[
        "watch",
        "-c",
        "one",
        "--execute",
        "SELECT id FROM items ORDER BY id",
        "--exec",
        &command,
        "--exit-on-match",
    ]);
    success(&output);
    assert_eq!(fs::read_to_string(out).unwrap(), "2:1:one\n");
}

#[test]
fn a_comparison_on_the_first_row_decides_the_match() {
    let home = Home::new();
    let path = home.database();
    for (when, state) in [("n >= 2", "match"), ("n > 2", "no match")] {
        let mut child = home
            .command(&[
                "watch",
                path.to_str().unwrap(),
                "--execute",
                "SELECT count(*) AS n FROM items",
                "--when",
                when,
                "--interval",
                "1",
                "--exit-on-match",
            ])
            .spawn()
            .unwrap();
        if state == "no match" {
            std::thread::sleep(Duration::from_millis(1500));
            let pid = rustix::process::Pid::from_raw(child.id() as i32).unwrap();
            rustix::process::kill_process(pid, rustix::process::Signal::INT).unwrap();
        }
        wait(&mut child);
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{}", errors(&output));
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains(&format!("\t1\t{state}")), "{when}: {text}");
    }
}

#[test]
fn a_signal_ends_the_watch_with_success() {
    let home = Home::new();
    let path = home.database();
    let mut child = home
        .command(&[
            "watch",
            path.to_str().unwrap(),
            "--execute",
            "SELECT id FROM items",
            "--when",
            "rows=0",
            "--interval",
            "1",
        ])
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    let pid = rustix::process::Pid::from_raw(child.id() as i32).unwrap();
    rustix::process::kill_process(pid, rustix::process::Signal::TERM).unwrap();
    wait(&mut child);
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", errors(&output));
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.lines().count() >= 1, "{text}");
    assert!(
        text.lines().all(|line| line.ends_with("\t2\tno match")),
        "{text}"
    );
}

#[test]
fn three_failures_in_a_row_end_with_exit_code_one() {
    let home = Home::new();
    let path = home.database();
    let output = watch(
        &home,
        &path,
        &["--execute", "SELECT * FROM missing", "--interval", "1"],
    );
    assert_eq!(output.status.code(), Some(1), "{}", errors(&output));
    let text = errors(&output);
    assert!(text.contains("The check failed (1 of 3)"), "{text}");
    assert!(text.contains("(3 of 3)"), "{text}");
    assert!(text.contains("3 times in a row"), "{text}");
    assert!(output.stdout.is_empty());
}

#[test]
fn the_command_stdout_goes_to_stderr_and_a_signal_stops_it() {
    let home = Home::new();
    let path = home.database();
    let output = watch(
        &home,
        &path,
        &[
            "--execute",
            "SELECT id FROM items",
            "--exec",
            "printf 'from-exec\\n'",
            "--exit-on-match",
        ],
    );
    let stdout = success(&output);
    let stderr = errors(&output);
    assert!(!stdout.contains("from-exec"), "stdout: {stdout}");
    assert!(stdout.contains("\t2\tmatch\n"), "stdout: {stdout}");
    assert!(stderr.contains("from-exec"), "stderr: {stderr}");

    let started = home.0.join("exec-started");
    let command = format!("printf 'up' > {} && exec sleep 30", started.display());
    let mut child = home
        .command(&[
            "watch",
            path.to_str().unwrap(),
            "--execute",
            "SELECT id FROM items",
            "--exec",
            &command,
        ])
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !started.exists() {
        assert!(Instant::now() < deadline, "--exec did not start");
        std::thread::sleep(Duration::from_millis(20));
    }
    let pid = rustix::process::Pid::from_raw(child.id() as i32).unwrap();
    rustix::process::kill_process(pid, rustix::process::Signal::TERM).unwrap();
    wait(&mut child);
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", errors(&output));
}

#[test]
fn a_comparison_matches_columns_ignoring_ascii_case() {
    let home = Home::new();
    let path = home.database();
    let output = watch(
        &home,
        &path,
        &[
            "--execute",
            "SELECT count(*) AS n FROM items",
            "--when",
            "N >= 2",
            "--exit-on-match",
        ],
    );
    let text = success(&output);
    assert!(text.contains("\t1\tmatch"), "{text}");
}

#[test]
fn a_statement_that_writes_or_a_script_is_refused_without_a_run() {
    let home = Home::new();
    let path = home.database();
    for (sql, reason) in [
        ("DELETE FROM items", "only reads"),
        ("BEGIN", "only reads"),
        ("ROLLBACK", "only reads"),
        ("SELECT 1; SELECT 2", "one statement"),
    ] {
        let output = watch(&home, &path, &["--execute", sql]);
        assert_eq!(output.status.code(), Some(2), "{}", errors(&output));
        assert!(errors(&output).contains(reason), "{}", errors(&output));
    }
    let rows = rusqlite::Connection::open(&path)
        .unwrap()
        .query_row("SELECT count(*) FROM items", [], |row| row.get::<_, i64>(0))
        .unwrap();
    assert_eq!(rows, 2);
}

#[test]
fn the_options_of_watch_belong_to_it_and_are_checked() {
    let home = Home::new();
    let path = home.database();
    let target = path.to_str().unwrap();
    for (args, reason) in [
        (&["watch", target][..], "needs --execute"),
        (
            &["watch", target, "--execute", "SELECT 1", "--interval", "0"],
            "--interval needs",
        ),
        (
            &["watch", target, "--execute", "SELECT 1", "--when", "soon"],
            "--when needs",
        ),
        (
            &["watch", target, "--execute", "SELECT 1", "--output", "csv"],
            "takes no",
        ),
        (
            &["watch", target, "--execute", "SELECT 1", "--pool", "2"],
            "changes nothing in a read",
        ),
        (
            &[target, "--execute", "SELECT 1", "--interval", "5"],
            "need sqln watch",
        ),
        (&["watch", "--execute", "SELECT 1"], "needs a target"),
    ] {
        let output = home.run(args);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{args:?}: {}",
            errors(&output)
        );
        assert!(
            errors(&output).contains(reason),
            "{args:?}: {}",
            errors(&output)
        );
    }
}
