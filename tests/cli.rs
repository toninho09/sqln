// The subcommands of the command line, and the connection that `-c` names.

use std::fs;
use std::process::Output;

use serde_json::json;
use sqln::connector::target::OptionName;
use sqln::sql::Dialect;
use sqln::ui::text;

use crate::batch::Home;

fn text_of(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn refused(output: &Output, code: i32, reason: &str) {
    assert_eq!(
        output.status.code(),
        Some(code),
        "{}",
        text_of(&output.stderr)
    );
    assert!(
        text_of(&output.stderr).contains(reason),
        "{}",
        text_of(&output.stderr)
    );
}

fn two_scopes() -> Home {
    let home = Home::new();
    home.config(
        false,
        json!([
            {"id":"g1","name":"prod","kind":"postgres","host":"db.example","database":"shop","username":"ana"},
            {"id":"g2","name":"local","kind":"sqlite","file":"local.db"}
        ]),
    );
    home.config(
        true,
        json!([{"id":"p1","name":"prod","kind":"duckdb","file":"p.duckdb"}]),
    );
    home
}

#[test]
fn the_list_gives_the_name_the_scope_and_the_kind_of_each_connection() {
    let output = two_scopes().run(&["connections", "list"]);
    assert_eq!(output.status.code(), Some(0), "{}", text_of(&output.stderr));
    assert_eq!(
        text_of(&output.stdout),
        "prod\tglobal\tPostgreSQL\nlocal\tglobal\tSQLite\nprod\tproject\tDuckDB\n"
    );
}

#[test]
fn the_project_of_another_folder_needs_the_project_option() {
    let home = Home::new();
    home.config(
        false,
        json!([{"id":"g1","name":"prod","kind":"postgres","host":"db.example","database":"shop","username":"ana"}]),
    );
    // The project is in a folder below the working folder, so no search finds it.
    let work = home.0.join("work");
    fs::create_dir_all(work.join(".sqln")).unwrap();
    fs::write(
        work.join(".sqln/config.json"),
        json!({"version":1,"connections":[{"id":"p1","name":"prod","kind":"duckdb","file":"p.duckdb"}]})
            .to_string(),
    )
    .unwrap();
    let output = home.run(&["connections", "list"]);
    assert_eq!(output.status.code(), Some(0), "{}", text_of(&output.stderr));
    assert_eq!(text_of(&output.stdout), "prod\tglobal\tPostgreSQL\n");
    let output = home.run(&["connections", "list", "--project", "work"]);
    assert_eq!(output.status.code(), Some(0), "{}", text_of(&output.stderr));
    assert_eq!(
        text_of(&output.stdout),
        "prod\tglobal\tPostgreSQL\nprod\tproject\tDuckDB\n"
    );
    refused(
        &home.run(&["connections", "list", "--project"]),
        2,
        "--project needs a folder.",
    );
    for args in [
        &["connections", "list", "extra"][..],
        &["connections", "list", "--project", "work", "extra"],
        &["connections", "list", "--output", "csv"],
    ] {
        refused(
            &home.run(args),
            2,
            "Use sqln connections list [--project <folder>] [--output json].",
        );
    }
    refused(
        &home.run(&["connections", "--project", "work"]),
        2,
        "Use sqln connections list or sqln connections test <name>.",
    );
}

fn stdout(output: &Output) -> String {
    assert_eq!(output.status.code(), Some(0), "{}", text_of(&output.stderr));
    text_of(&output.stdout)
}

/// A home with the saved connection `local` on a database with one table, one index,
/// one view, and one trigger.
fn local() -> Home {
    let home = Home::new();
    let database = home.database();
    rusqlite::Connection::open(&database)
        .unwrap()
        .execute_batch(
            "CREATE TABLE owners(id INTEGER PRIMARY KEY, name TEXT NOT NULL);
             CREATE INDEX owners_name ON owners(name);
             CREATE VIEW names AS SELECT name FROM owners;
             CREATE TRIGGER added AFTER INSERT ON owners BEGIN SELECT 1; END;",
        )
        .unwrap();
    home.config(
        false,
        json!([
            {"id":"l1","name":"local","kind":"sqlite","file":database},
            {"id":"l2","name":"gone","kind":"sqlite","file":home.0.join("gone.db")},
            {"id":"n1","name":"remote","kind":"postgres","host":"db.example","username":"ana"},
            {"id":"k1","name":"bus","kind":"kafka","host":"127.0.0.1","port":1}
        ]),
    );
    home
}

#[test]
fn the_json_list_gives_the_protections_and_keeps_each_name() {
    let home = Home::new();
    home.config(
        false,
        json!([
            {"id":"g1","name":"a\u{1b}[31m","kind":"postgres","host":"db.example","username":"ana","production":true},
            {"id":"g2","name":"local","kind":"sqlite","file":"local.db","readOnly":true}
        ]),
    );
    let output = home.run(&["connections", "list", "--output", "json"]);
    let text = stdout(&output);
    assert!(!output.stdout.contains(&0x1b));
    assert!(!text.contains("db.example"), "{text}");
    let list: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        list,
        json!([
            {"name":"a\u{1b}[31m","scope":"global","kind":"PostgreSQL","readOnly":false,"production":true},
            {"name":"local","scope":"global","kind":"SQLite","readOnly":true,"production":false}
        ])
    );
    assert_eq!(
        stdout(&Home::new().run(&["connections", "list", "--output", "json"])),
        "[]\n"
    );
}

#[test]
fn each_help_form_prints_its_text_and_creates_no_file() {
    let home = Home::new();
    for (args, expected) in [
        (&["help"][..], "sqln: terminal database client"),
        (&["--help"], "sqln: terminal database client"),
        (&["version", "--help"], "sqln: terminal database client"),
        (&["help", "describe"], "sqln describe: read the schema"),
        (&["describe", "--help"], "sqln describe: read the schema"),
        (
            &["describe", "app.db", "-h"],
            "sqln describe: read the schema",
        ),
        (&["help", "execute"], "sqln --execute: run SQL"),
        (&["connections", "--help"], "sqln connections: the saved"),
        (
            &["connections", "list", "-h"],
            "sqln connections: the saved",
        ),
        (
            &["connections", "test", "--help"],
            "sqln connections: the saved",
        ),
        (
            &["completions", "--help"],
            "sqln completions: the completion",
        ),
        (&["mcp", "--help"], "sqln mcp: the MCP server"),
        (&["help", "kafka"], "CONSUME"),
        (&["help", "mongodb"], "find"),
        (&["help", "elasticsearch"], "_search"),
        (&["help", "cassandra"], "ALLOW FILTERING"),
    ] {
        let text = stdout(&home.run(args));
        assert!(text.contains(expected), "{args:?}: {text}");
    }
    for topic in text::HELP_TOPICS {
        assert!(!stdout(&home.run(&["help", topic])).is_empty(), "{topic}");
    }
    assert!(stdout(&home.run(&["version"])).starts_with("sqln "));
    assert_eq!(fs::read_dir(&home.0).unwrap().count(), 0);
}

#[test]
fn duckdb_storage_options_are_in_execute_help() {
    let home = Home::new();
    let help = home.run(&["help", "execute"]);
    assert!(help.status.success());
    for flag in [
        "--storage-key",
        "--storage-key-file",
        "--storage-region",
        "--storage-endpoint",
    ] {
        assert!(text_of(&help.stdout).contains(flag), "Missing {flag}");
    }
    let output = home.run(&[
        "duckdb:s3://bucket.example/a.parquet",
        "--storage-key",
        "KEY",
    ]);
    refused(&output, 2, "need --execute");
}

#[test]
fn a_usage_error_names_the_help_and_does_not_print_it() {
    let home = Home::new();
    for (args, reason) in [
        (&["help", "tables"][..], "Unknown help topic: tables."),
        (&["help", "describe", "execute"], "Use sqln help [topic]."),
        (&["version", "extra"], "Use sqln version."),
        (&["--nothing"], "Unknown option: --nothing"),
        (&["describe"], "needs a target or --connection"),
        (&["describe", "a.db", "items", "more"], "takes one object."),
        (
            &["describe", "a.db", "--single-transaction"],
            "takes no --execute",
        ),
        (
            &["connections", "test", "a", "--yes"],
            "Use sqln connections test",
        ),
        (&["describe", "a.db", "--ddl"], "--ddl needs an object."),
        (
            &["describe", "a.db", "items", "--ddl", "--output", "csv"],
            "Remove --output.",
        ),
        (&["a.db", "--schema", "main"], "need sqln describe."),
        (
            &["describe", "a.db", "--pool", "2"],
            "sqln describe takes --read-only, --connect-timeout, --sql-timeout, \
             --registry-user of the connection options. --pool changes nothing in a read.",
        ),
        (&["connections", "test"], "Use sqln connections test <name>"),
        (
            &["connections", "test", "local", "--yes"],
            "Use sqln connections test <name>",
        ),
    ] {
        let output = home.run(args);
        refused(&output, 2, reason);
        let errors = text_of(&output.stderr);
        assert!(errors.contains(text::USAGE_HINT), "{args:?}: {errors}");
        assert!(errors.lines().count() <= 3, "{args:?}: {errors}");
        assert!(output.stdout.is_empty(), "{args:?}");
    }
}

#[test]
fn a_start_without_a_terminal_names_the_commands_that_need_none() {
    refused(&Home::new().run(&[]), 1, text::NEEDS_TERMINAL);
}

#[test]
fn each_command_of_the_list_is_a_command_of_the_parser() {
    let home = Home::new();
    for command in text::COMMANDS {
        // A word that the parser does not know is a target, so the interface opens on a
        // file of that name and fails with this line. `mcp` fails too, on its closed
        // standard input, but with its own message.
        let output = home.run(&[command]);
        assert!(
            !text_of(&output.stderr).contains(text::NEEDS_TERMINAL),
            "{command}: {}",
            text_of(&output.stderr)
        );
    }
    assert_eq!(fs::read_dir(&home.0).unwrap().count(), 0);
}

#[test]
fn a_connection_test_opens_one_session_and_creates_nothing() {
    let home = local();
    let output = home.run(&["connections", "test", "local"]);
    refused(&output, 0, text::FORM_TEST_OK);
    assert!(output.stdout.is_empty());
    refused(&home.run(&["connections", "test", "gone"]), 1, "gone.db");
    assert!(!home.0.join("gone.db").exists());
    refused(
        &home.run(&["connections", "test", "nothing"]),
        2,
        text::CONNECTION_NOT_FOUND,
    );
    refused(
        &home.run(&["connections", "test", "remote"]),
        1,
        "--yes does not authorize trust.",
    );
}

#[test]
fn describe_lists_the_relations_and_the_objects() {
    let home = local();
    let text = stdout(&home.run(&["describe", "-c", "local"]));
    assert_eq!(
        text,
        "schema\tname\tkind\tdetail\n\
         main\titems\ttable\t\n\
         main\tnames\tview\t\n\
         main\towners\ttable\t\n\
         main\tadded\ttrigger\towners\n"
    );
    let path = home.0.join("one.db");
    let output = home.run(&[
        "describe",
        path.to_str().unwrap(),
        "--schema",
        "main",
        "--output",
        "json",
    ]);
    let list: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(
        list[0],
        json!({"schema":"main","name":"items","kind":"table","detail":null})
    );
}

#[test]
fn describe_writes_one_set_for_each_section_of_a_relation() {
    let home = local();
    let output = home.run(&["describe", "-c", "local", "OWNERS", "--output", "csv"]);
    assert_eq!(
        stdout(&output),
        "name,type,nullable,default,key\n\
         id,INTEGER,yes,,PK\n\
         name,TEXT,no,,\n\
         name,columns,unique\n\
         owners_name,name,no\n\
         name,columns,references,on_update,on_delete\n"
    );
    let errors = text_of(&output.stderr);
    for section in ["Columns", "Indexes", "Foreign keys"] {
        assert!(errors.contains(section), "{errors}");
    }
}

#[test]
fn describe_writes_the_ddl_of_a_relation_and_of_another_object() {
    let home = local();
    let text = stdout(&home.run(&["describe", "-c", "local", "owners", "--ddl"]));
    assert!(text.contains("CREATE TABLE owners"), "{text}");
    assert!(text.contains("CREATE INDEX owners_name"), "{text}");
    let text = stdout(&home.run(&["describe", "-c", "local", "ADDED", "--ddl"]));
    assert!(text.contains("CREATE TRIGGER added"), "{text}");
}

#[test]
fn describe_refuses_a_missing_object_schema_or_database() {
    let home = local();
    for args in [
        &["describe", "-c", "local", "nothing"][..],
        &["describe", "-c", "local", "nothing", "--ddl"],
        &["describe", "-c", "local", "added"],
    ] {
        let output = home.run(args);
        refused(&output, 1, "is not in the database.");
        assert!(output.stdout.is_empty(), "{args:?}");
    }
    refused(
        &home.run(&["describe", "-c", "local", "--schema", "other"]),
        1,
        "Schema other is not in the database.",
    );
    refused(&home.run(&["describe", "missing.db"]), 1, "missing.db");
    assert!(!home.0.join("missing.db").exists());
    refused(
        &home.run(&["describe", "redis://127.0.0.1:1", "key"]),
        2,
        text::DESCRIBE_NO_STRUCTURE,
    );
}

#[test]
fn describe_reads_a_duckdb_database_in_a_read_only_session() {
    let home = Home::new();
    stdout(&home.run(&[
        "duckdb:one.duckdb",
        "--yes",
        "--execute",
        "CREATE TABLE p(id INTEGER PRIMARY KEY); \
         CREATE TABLE c(p INTEGER REFERENCES p(id)); \
         CREATE TABLE p2(x INTEGER, y INTEGER, PRIMARY KEY (x, y)); \
         CREATE TABLE c2(a INTEGER, b INTEGER, FOREIGN KEY (a, b) REFERENCES p2(x, y))",
    ]));
    let output = home.run(&["describe", "duckdb:one.duckdb", "c", "--output", "json"]);
    let text = stdout(&output);
    assert!(text.contains(r#""references":"p (id)""#), "{text}");
    // A key of two columns gives one row, with each list of columns in one cell.
    let output = home.run(&["describe", "duckdb:one.duckdb", "c2", "--output", "json"]);
    let text = stdout(&output);
    assert!(text.contains(r#""columns":"a, b""#), "{text}");
    assert!(text.contains(r#""references":"p2 (x, y)""#), "{text}");
    refused(
        &home.run(&["describe", "duckdb:one.duckdb", "c", "--ddl"]),
        2,
        text::DESCRIBE_NO_DDL,
    );
}

#[test]
fn read_only_applies_to_a_saved_connection_for_one_command() {
    let home = local();
    let config = fs::read(home.0.join("sqln/config.json")).unwrap();
    refused(
        &home.run(&[
            "-c",
            "local",
            "--read-only",
            "--execute",
            "DELETE FROM items",
        ]),
        1,
        "readonly",
    );
    let output = home.run(&[
        "-c",
        "local",
        "--read-only",
        "--execute",
        "SELECT count(*) AS rows FROM items",
        "--output",
        "csv",
    ]);
    assert_eq!(stdout(&output), "rows\n2\n");
    refused(
        &home.run(&["-c", "local", "--pool", "2", "--execute", "SELECT 1"]),
        2,
        "only --read-only works.",
    );
    refused(
        &home.run(&["-c", "bus", "--read-only", "--execute", "TOPICS"]),
        2,
        "Read only has no effect on Kafka.",
    );
    refused(
        &home.run(&["-c", "bus", "--read-only"]),
        2,
        "Read only has no effect on Kafka.",
    );
    assert_eq!(fs::read(home.0.join("sqln/config.json")).unwrap(), config);
}

#[test]
fn a_wrong_connection_name_ends_the_start_before_the_interface() {
    let home = two_scopes();
    refused(&home.run(&["-c", "missing"]), 2, text::CONNECTION_NOT_FOUND);
    refused(
        &home.run(&["--connection", "PROD"]),
        2,
        text::CONNECTION_AMBIGUOUS,
    );
    refused(&home.run(&["-c", "prod", "file.db"]), 2, "not both");
    refused(
        &home.run(&["--scope", "global"]),
        2,
        "--scope needs --connection.",
    );
}

#[test]
fn each_shell_gets_a_script_with_each_option() {
    let home = Home::new();
    for shell in ["bash", "zsh", "fish"] {
        let output = home.run(&["completions", shell]);
        assert_eq!(output.status.code(), Some(0), "{shell}");
        let script = text_of(&output.stdout);
        assert!(script.contains("sqln connections list"), "{shell}");
        assert!(
            script.contains(&Dialect::ALL.map(Dialect::name).join(" ")),
            "{shell}"
        );
        for flag in text::OPTIONS
            .iter()
            .copied()
            .chain(OptionName::ALL.map(OptionName::flag))
        {
            let long = flag.trim_start_matches('-');
            assert!(script.contains(long), "{shell}: {flag}");
        }
    }
    refused(&home.run(&["completions", "tcsh"]), 2, "bash|zsh|fish");
    refused(
        &home.run(&["connections", "drop"]),
        2,
        "sqln connections list",
    );
}

#[test]
fn each_shell_completes_the_commands_and_the_help_topics() {
    let home = Home::new();
    let topics = text::HELP_TOPICS.join(" ");
    for shell in ["bash", "zsh", "fish"] {
        let script = stdout(&home.run(&["completions", shell]));
        for words in text::COMMANDS.into_iter().chain(["test", topics.as_str()]) {
            assert!(script.contains(words), "{shell}: {words}");
        }
    }
}

#[test]
fn demo_takes_no_target_connection_script_or_execute() {
    let home = two_scopes();
    for arguments in [
        &["--demo", "file.db"][..],
        &["--demo", "-c", "prod"],
        &["--demo", "--execute", "SELECT 1"],
        &["describe", "x.db", "--demo"],
    ] {
        refused(&home.run(arguments), 2, text::DEMO_ALONE);
    }
    let help = home.run(&["--help"]);
    assert!(text_of(&help.stdout).contains("sqln --demo"));
}
