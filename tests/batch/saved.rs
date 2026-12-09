//! Saved connections, protections, and password sources of the command line.

use super::*;

#[test]
fn a_missing_database_needs_authorization() {
    let home = Home::new();
    let args = [
        "new.db",
        "--execute",
        "CREATE TABLE t(id)",
        "--output",
        "csv",
    ];
    let refused = home.run(&args);
    assert_eq!(refused.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("--yes"));
    assert!(!home.0.join("new.db").exists());
    let mut authorized = args.to_vec();
    authorized.push("--yes");
    assert!(success(&home.run(&authorized)).is_empty());
    assert!(home.0.join("new.db").exists());
}

#[test]
fn saved_names_and_scopes_preserve_paths_and_preferences() {
    let home = Home::new();
    let path = home.database();
    home.config(
        false,
        json!([{"id":"g1","name":"one","kind":"sqlite","file":path}]),
    );
    home.config(
        true,
        json!([{"id":"p1","name":"ONE","kind":"sqlite","file":"one.db"}]),
    );
    let args = [
        "--connection",
        "one",
        "--execute",
        "SELECT count(*) AS n FROM items",
        "--output",
        "csv",
    ];
    assert_eq!(home.run(&args).status.code(), Some(2));
    let before = fs::read(home.0.join(".sqln/config.json")).unwrap();
    for scope in ["global", "project"] {
        let mut scoped = args.to_vec();
        scoped.extend(["--scope", scope]);
        assert_eq!(success(&home.run(&scoped)), "n\n2\n");
    }
    assert_eq!(before, fs::read(home.0.join(".sqln/config.json")).unwrap());
    assert!(!home.0.join(".sqln/workspace.json").exists());
    assert!(!home.0.join("sqln/history.jsonl").exists());
    home.config(
        false,
        json!([{"id":"g2","name":"Produção","kind":"sqlite","file":path}]),
    );
    assert_eq!(
        success(&home.run(&[
            "--connection",
            "PRODUÇÃO",
            "--execute",
            "SELECT 1 AS n",
            "--output",
            "csv"
        ])),
        "n\n1\n"
    );
}

#[test]
fn protected_writes_need_yes_and_execute_only_once() {
    let home = Home::new();
    let path = home.database();
    let target = path.to_str().unwrap();
    let args = [
        target,
        "--execute",
        "UPDATE items SET id=id+1",
        "--output",
        "json",
    ];
    let refused = home.run(&args);
    assert_eq!(refused.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("--yes"));
    let mut authorized = args.to_vec();
    authorized.push("--yes");
    let output = home.run(&authorized);
    assert!(success(&output).is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("2 rows affected"));
    let output = home.run(&[
        target,
        "--execute",
        "SELECT sum(id) AS n FROM items",
        "--output",
        "csv",
    ]);
    assert_eq!(success(&output), "n\n5\n");
}

#[test]
fn production_and_read_only_rules_apply_to_saved_connections() {
    let home = Home::new();
    let path = home.database();
    home.config(
        false,
        json!([{"id":"g1","name":"one","kind":"sqlite","file":path,"production":true}]),
    );
    let args = [
        "--connection",
        "one",
        "--execute",
        "INSERT INTO items VALUES (3)",
        "--output",
        "csv",
    ];
    assert_eq!(home.run(&args).status.code(), Some(1));
    let mut authorized = args.to_vec();
    authorized.push("--yes");
    assert!(success(&home.run(&authorized)).is_empty());
    home.config(
        false,
        json!([{"id":"g1","name":"one","kind":"sqlite","file":path,"readOnly":true}]),
    );
    let output = home.run(&authorized);
    assert_eq!(output.status.code(), Some(1));
    // The hint of the fix stands on its own line after the error.
    let errors = String::from_utf8_lossy(&output.stderr);
    let hint = sqln::connector::Fix::ReadOnly.hint();
    assert!(
        errors.lines().any(|line| line == format!("sqln: {hint}")),
        "{errors}"
    );
}

#[test]
fn continue_on_error_shows_the_fix_of_each_failure() {
    let home = Home::new();
    let path = home.database();
    home.config(
        false,
        json!([{"id":"g1","name":"one","kind":"sqlite","file":path,"readOnly":true}]),
    );
    let output = home.run(&[
        "--connection",
        "one",
        "--execute",
        "INSERT INTO items VALUES (3); SELECT * FROM absent",
        "--continue-on-error",
    ]);
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8_lossy(&output.stderr);
    let hint = sqln::connector::Fix::ReadOnly.hint();
    assert!(
        errors
            .lines()
            .any(|line| line == format!("sqln: [1] {hint}")),
        "{errors}"
    );
    assert!(!errors.contains("sqln: [2] Hint:"), "{errors}");
}

#[test]
fn sql_errors_and_open_transactions_do_not_report_success() {
    let home = Home::new();
    for sql in ["SELECT * FROM absent", "BEGIN"] {
        let output = home.query(sql, "json");
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        assert!(!output.stderr.is_empty());
    }
}

#[test]
fn database_errors_cannot_send_terminal_controls() {
    let home = Home::new();
    let output = home.query("SELECT * FROM \"bad\u{1b}[31m\"", "csv");
    assert_eq!(output.status.code(), Some(1));
    assert!(!output.stderr.contains(&0x1b));
}

#[test]
fn password_sources_preserve_spaces_and_follow_priority() {
    for source in ["file", "environment", "uri"] {
        let home = Home::new();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let observed = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut length = [0; 4];
            socket.read_exact(&mut length).unwrap();
            let mut startup = vec![0; u32::from_be_bytes(length) as usize - 4];
            socket.read_exact(&mut startup).unwrap();
            // PostgreSQL requests clear-text authentication on this loopback test socket.
            socket.write_all(b"R\0\0\0\x08\0\0\0\x03").unwrap();
            let mut kind = [0];
            socket.read_exact(&mut kind).unwrap();
            assert_eq!(kind, [b'p']);
            socket.read_exact(&mut length).unwrap();
            let mut password = vec![0; u32::from_be_bytes(length) as usize - 4];
            socket.read_exact(&mut password).unwrap();
            password.pop();
            password
        });
        let uri = format!("postgres://user:uri-password@{address}/db");
        let mut command = home.command(&[&uri, "--execute", "SELECT 1", "--output", "json"]);
        if source != "uri" {
            command.env("SQLN_PASSWORD", "environment-password");
        }
        let file = home.0.join("password");
        if source == "file" {
            fs::write(&file, " file-password \r\n").unwrap();
            command.args(["--password-file", file.to_str().unwrap()]);
        }
        let output = command.output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        let expected = match source {
            "file" => " file-password ",
            "environment" => "environment-password",
            _ => "uri-password",
        };
        assert_eq!(observed.join().unwrap(), expected.as_bytes());
        assert!(!String::from_utf8_lossy(&output.stderr).contains(expected));
    }
    let home = Home::new();
    let output = home
        .command(&[
            "postgres://user@127.0.0.1:1/db",
            "--execute",
            "SELECT 1",
            "--output",
            "csv",
            "--password-file",
            "absent",
        ])
        .env("SQLN_PASSWORD", "do-not-use")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("password file"));
    assert!(!String::from_utf8_lossy(&output.stderr).contains("do-not-use"));
}

#[test]
fn yes_does_not_authorize_a_saved_destination_or_a_new_project_path() {
    let home = Home::new();
    let definition = sqln::connection::Definition::new(
        "network",
        sqln::connection::Source::Network(parse_uri("postgres://user@127.0.0.1:1/db").unwrap()),
    );
    let entry = config::to_entry("p1", &definition);
    home.config(true, serde_json::to_value(vec![entry]).unwrap());
    let args = [
        "--connection",
        "network",
        "--execute",
        "SELECT 1",
        "--output",
        "json",
        "--yes",
    ];
    let output = home
        .command(&args)
        .env("SQLN_PASSWORD", "not-sent")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("trust"));
    assert!(!home.0.join("sqln/trust.json").exists());
    let identity = Identity::of(
        &ConnectionKey {
            scope: Scope::Project,
            id: "p1".into(),
        },
        &definition,
    )
    .unwrap();
    let store = Store {
        global: Root::global(home.0.join("sqln")),
        project: Some(Root::project(&home.0)),
    };
    let old = home.0.join("old-project");
    fs::create_dir(&old).unwrap();
    Trust::new(&store)
        .confirm(&identity, Some(&old), None)
        .unwrap();
    let before = fs::read(store.global.dir.join("trust.json")).unwrap();
    let output = home.run(&args);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("trust"));
    assert_eq!(
        before,
        fs::read(store.global.dir.join("trust.json")).unwrap()
    );
}
