//! The command line on DuckDB, PostgreSQL, MySQL, Cassandra, and data files, and its read-only rules.

use super::*;

#[test]
fn duckdb_uses_the_same_output_contract() {
    let home = Home::new();
    let output = home.run(&[
        "duckdb:",
        "--execute",
        "SELECT 123456789012345678901234567890::HUGEINT AS n",
        "--output",
        "json",
    ]);
    assert!(success(&output).contains("123456789012345678901234567890"));
}

#[test]
fn duckdb_url_needs_authorization_to_download_an_extension() {
    let home = Home::new();
    for target in [
        "duckdb:https://example.test/items.csv.gz",
        "duckdb:s3://bucket.example/items.parquet",
        "duckdb:hf://datasets/owner/repo/items.parquet",
    ] {
        let output = home.run(&[
            target,
            "--execute",
            "SELECT * FROM items",
            "--output",
            "csv",
        ]);
        assert_eq!(output.status.code(), Some(1));
        assert!(
            String::from_utf8_lossy(&output.stderr)
                .contains("Use --yes to authorize the download.")
        );
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn postgres_notices_stop_on_a_full_error_stream() {
    let Some(uri) = server("SQLN_TEST_POSTGRES") else {
        return;
    };
    let home = Home::new();
    let target = parse_uri(&uri).unwrap();
    let password = target.password.clone().unwrap();
    let mut definition =
        sqln::connection::Definition::new("network", sqln::connection::Source::Network(target));
    definition.sql_timeout = Some(Duration::from_secs(1));
    home.config(
        false,
        serde_json::to_value(vec![config::to_entry("g1", &definition)]).unwrap(),
    );
    let identity = Identity::of(
        &ConnectionKey {
            scope: Scope::Global,
            id: "g1".into(),
        },
        &definition,
    )
    .unwrap();
    Trust::new(&Store {
        global: Root::global(home.0.join("sqln")),
        project: None,
    })
    .confirm(&identity, None, None)
    .unwrap();
    let (_reader, errors) = full_output();
    let mut child = home
        .command(&[
            "--connection",
            "network",
            "--execute",
            "DO $$ BEGIN RAISE NOTICE 'batch notice'; END $$",
            "--output",
            "csv",
        ])
        .env("SQLN_PASSWORD", password.expose())
        .stderr(errors)
        .spawn()
        .unwrap();
    wait(&mut child);
    assert_eq!(child.wait().unwrap().code(), Some(1));
}

#[test]
fn postgres_batch_credentials() {
    network_credentials("SQLN_TEST_POSTGRES");
}

#[test]
fn mysql_multiple_results_write_every_set() {
    let Some(uri) = server("SQLN_TEST_MYSQL") else {
        return;
    };
    let home = Home::new();
    let name = format!("sqln_batch_{}", uuid::Uuid::new_v4().simple());
    let create = format!(
        "CREATE PROCEDURE {name}() BEGIN SELECT 1 AS first_column; SELECT 2 AS second_column; END"
    );
    success(&home.run(&[&uri, "--execute", &create, "--output", "csv"]));
    let output = home.run(&[
        &uri,
        "--execute",
        &format!("CALL {name}()"),
        "--output",
        "csv",
    ]);
    let cleanup = home.run(&[
        &uri,
        "--execute",
        &format!("DROP PROCEDURE {name}"),
        "--output",
        "csv",
    ]);
    success(&cleanup);
    let text = success(&output);
    assert!(text.contains("first_column"));
    assert!(text.contains("second_column"));
}

#[test]
fn mysql_batch_credentials() {
    network_credentials("SQLN_TEST_MYSQL");
}

/// Creates a table, reads it with `describe`, and drops it. `extra` creates two
/// functions with the name of the second argument.
fn describe_server(variable: &str, extra: Option<fn(&str) -> [String; 2]>) {
    let Some(uri) = server(variable) else { return };
    let home = Home::new();
    let table = format!("sqln_describe_{}", uuid::Uuid::new_v4().simple());
    let function = format!("{table}_f");
    let execute = |sql: &str| success(&home.run(&[&uri, "--yes", "--execute", sql]));
    execute(&format!(
        "CREATE TABLE {table} (id INTEGER PRIMARY KEY, label VARCHAR(20))"
    ));
    let functions = extra.map(|extra| extra(&function));
    for sql in functions.iter().flatten() {
        execute(sql);
    }
    let list = home.run(&["describe", &uri, "--output", "json"]);
    let sections = home.run(&["describe", &uri, &table, "--output", "csv"]);
    let ddl = home.run(&["describe", &uri, &table, "--ddl"]);
    let overloads = functions
        .is_some()
        .then(|| home.run(&["describe", &uri, &function, "--ddl"]));
    execute(&format!("DROP TABLE {table}"));
    if overloads.is_some() {
        execute(&format!("DROP FUNCTION {function}(INTEGER)"));
        execute(&format!("DROP FUNCTION {function}(TEXT)"));
    }
    assert!(success(&list).contains(&table));
    let text = success(&sections);
    assert!(text.starts_with("name,type,"), "{text}");
    assert!(text.contains("label"), "{text}");
    let errors = String::from_utf8_lossy(&sections.stderr);
    assert!(errors.contains("Statistics"), "{errors}");
    let text = success(&ddl);
    assert!(text.contains("CREATE TABLE"), "{text}");
    assert!(text.contains("label"), "{text}");
    if let Some(output) = overloads {
        let text = success(&output);
        assert_eq!(text.matches("FUNCTION").count(), 2, "{text}");
    }
}

#[test]
fn postgres_describe_reads_the_sections_and_the_ddl() {
    describe_server(
        "SQLN_TEST_POSTGRES",
        Some(|name| {
            ["INTEGER", "TEXT"].map(|kind| {
                format!(
                    "CREATE FUNCTION {name}(a {kind}) RETURNS {kind} LANGUAGE sql AS 'SELECT a'"
                )
            })
        }),
    );
}

#[test]
fn mysql_describe_reads_the_sections_and_the_ddl() {
    describe_server("SQLN_TEST_MYSQL", None);
}

/// Creates a keyspace and a table on each CQL server, lists them and reads the sections
/// with `describe`, and drops them. CQL has no DDL of an object, so `--ddl` refuses.
#[test]
fn cassandra_describe_lists_the_tables_and_reads_the_sections() {
    for variable in ["SQLN_TEST_CASSANDRA", "SQLN_TEST_SCYLLA"] {
        let Some(uri) = server(variable) else {
            continue;
        };
        let home = Home::new();
        let keyspace = format!("sqln_describe_{}", uuid::Uuid::new_v4().simple());
        let execute = |sql: &str| success(&home.run(&[&uri, "--yes", "--execute", sql]));
        execute(&format!(
            "CREATE KEYSPACE {keyspace} WITH replication = \
             {{'class': 'NetworkTopologyStrategy', 'replication_factor': 1}}"
        ));
        execute(&format!(
            "CREATE TABLE {keyspace}.orders (id int PRIMARY KEY, label text)"
        ));
        let list = home.run(&["describe", &uri, "--schema", &keyspace, "--output", "json"]);
        let sections = home.run(&[
            "describe", &uri, "orders", "--schema", &keyspace, "--output", "csv",
        ]);
        let ddl = home.run(&["describe", &uri, "orders", "--schema", &keyspace, "--ddl"]);
        execute(&format!("DROP TABLE {keyspace}.orders"));
        execute(&format!("DROP KEYSPACE {keyspace}"));
        let list: Value = serde_json::from_str(&success(&list)).unwrap();
        assert_eq!(
            list[0],
            json!({"schema": keyspace, "name": "orders", "kind": "table", "detail": null}),
            "{uri}"
        );
        let text = success(&sections);
        assert!(
            text.starts_with("name,type,key,position\n"),
            "{uri}: {text}"
        );
        assert!(text.contains("label,text,regular,"), "{uri}: {text}");
        let errors = String::from_utf8_lossy(&sections.stderr);
        assert!(errors.contains("sqln: Columns"), "{uri}: {errors}");
        assert!(errors.contains("sqln: Indexes"), "{uri}: {errors}");
        assert!(!errors.contains("Statistics"), "{uri}: {errors}");
        let errors = String::from_utf8_lossy(&ddl.stderr);
        assert_eq!(ddl.status.code(), Some(2), "{uri}: {errors}");
        assert!(errors.contains("no DDL"), "{uri}: {errors}");
    }
}

#[test]
fn read_only_on_the_command_line_refuses_a_write() {
    let home = Home::new();
    success(&home.run(&[
        "data.db",
        "--execute",
        "CREATE TABLE t (id INTEGER)",
        "--yes",
    ]));
    let output = home.run(&[
        "data.db",
        "--read-only",
        "--execute",
        "INSERT INTO t VALUES (1)",
    ]);
    assert_eq!(
        output.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        success(&home.run(&[
            "data.db",
            "--read-only",
            "--execute",
            "SELECT count(*) AS n FROM t",
            "--output",
            "csv",
        ])),
        "n\n0\n"
    );
}

#[test]
fn a_read_only_target_does_not_create_its_file() {
    let home = Home::new();
    let output = home.run(&["new.db", "--read-only", "--yes", "--execute", "SELECT 1"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot create it"));
    assert!(!home.0.join("new.db").exists());
}

#[test]
fn connection_options_of_another_source_fail_before_the_connection() {
    let home = Home::new();
    for (args, message) in [
        (
            vec![
                "postgres://u@127.0.0.1:1/d",
                "--busy-timeout",
                "1",
                "--execute",
                "SELECT 1",
            ],
            "Busy timeout is valid only for SQLite.",
        ),
        (
            vec!["kafka://127.0.0.1:1?max_scan=5", "--execute", "TOPICS"],
            "Max scan has no effect with --execute",
        ),
    ] {
        let output = home.run(&args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(message),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn a_data_file_runs_as_a_view_also_with_read_only() {
    let home = Home::new();
    fs::write(home.0.join("sales.csv"), "region,total\nsouth,3\nnorth,5\n").unwrap();
    let output = home.run(&[
        "sales.csv",
        "--read-only",
        "--execute",
        "SELECT region, total FROM sales ORDER BY total",
        "--output",
        "csv",
    ]);
    assert_eq!(success(&output), "region,total\nsouth,3\nnorth,5\n");
}

#[test]
fn yes_does_not_authorize_the_command_before_a_connection() {
    let home = Home::new();
    let mut definition = sqln::connection::Definition::new(
        "tunnel",
        sqln::connection::Source::Network(parse_uri("postgres://user@127.0.0.1:1/db").unwrap()),
    );
    definition.pre_connect = Some("echo run > ran # $SQLN_LOCAL_PORT".into());
    let entry = config::to_entry("g1", &definition);
    home.config(false, serde_json::to_value(vec![entry]).unwrap());
    let identity = Identity::of(
        &ConnectionKey {
            scope: Scope::Global,
            id: "g1".into(),
        },
        &definition,
    )
    .unwrap();
    let trust = Trust::new(&Store {
        global: Root::global(home.0.join("sqln")),
        project: None,
    });
    // The destination is known. The command is not.
    trust.confirm(&identity, None, None).unwrap();
    let args = [
        "--connection",
        "tunnel",
        "--execute",
        "SELECT 1",
        "--output",
        "csv",
        "--yes",
    ];
    let output = home.run(&args);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("trust"));
    assert!(!home.0.join("ran").exists());
    trust
        .confirm(&identity, None, definition.pre_connect.as_deref())
        .unwrap();
    let output = home.run(&args);
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.contains("ended before"), "{errors}");
    assert!(home.0.join("ran").exists());
}
