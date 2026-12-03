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
        &["connections", "--project", "work"],
    ] {
        refused(
            &home.run(args),
            2,
            "Use sqln connections list [--project <folder>].",
        );
    }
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
