//! The formats and the result sets of the command line.

use super::*;

#[test]
fn csv_preserves_null_empty_unicode_quotes_and_binary() {
    let home = Home::new();
    let output = home.query(
        r#"SELECT NULL AS n, '' AS empty, 'ação,"x' AS text, X'00FF' AS bytes"#,
        "csv",
    );
    assert_eq!(
        success(&output),
        "n,empty,text,bytes\n,\"\",\"ação,\"\"x\",0x00FF\n"
    );
    assert!(output.stderr.is_empty());
    assert!(!output.stdout.contains(&0x1b));
    assert!(!home.0.join("sqln").exists());
    assert!(!home.0.join(".sqln").exists());
}

#[test]
fn json_preserves_precision_and_disambiguates_names() {
    let home = Home::new();
    let output = home.query(
        "SELECT 9223372036854775807 AS id, NULL AS id, X'00FF' AS bytes, '' AS empty",
        "json",
    );
    let text = success(&output);
    assert!(text.contains("9223372036854775807"));
    let value: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value[0]["id"], 9223372036854775807_i64);
    assert_eq!(value[0]["id_2"], Value::Null);
    assert_eq!(value[0]["bytes"], "AP8=");
    assert_eq!(value[0]["empty"], "");
}

#[test]
fn empty_result_keeps_its_format() {
    let home = Home::new();
    assert_eq!(
        success(&home.query("SELECT 1 AS id WHERE 0", "csv")),
        "id\n"
    );
    assert_eq!(
        success(&home.query("SELECT 1 AS id WHERE 0", "json")),
        "[]\n"
    );
}

#[test]
fn streams_more_than_the_grid_cap_without_a_reread() {
    let home = Home::new();
    let output = home.query("WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<5000) SELECT x FROM n", "csv");
    // Drain the pipe while the process writes more than its capacity.
    let text = success(&output);
    assert_eq!(text.lines().count(), 5001);
    assert!(text.ends_with("5000\n"));
}

#[test]
fn arguments_and_multiple_statements_fail_before_creation() {
    let home = Home::new();
    for args in [
        vec!["missing.db", "--execute", "SELECT 1", "--output", "xml"],
        vec!["--output", "csv"],
        vec!["missing.db", "--single-transaction"],
        vec!["missing.db", "--continue-on-error"],
        vec![":memory:", "--execute", "-"],
        vec![
            "missing.db",
            "--execute",
            "-- comment",
            "--output",
            "csv",
            "--yes",
        ],
        vec![
            "missing.db",
            "--execute",
            "SELECT 1",
            "--output",
            "csv",
            "--script",
            "file.sql",
        ],
        vec![
            "missing.db",
            "--execute",
            "SELECT 1",
            "--output",
            "csv",
            "--connection",
            "one",
        ],
        vec![
            ":memory:",
            "--execute",
            "SELECT 1",
            "--execute",
            "SELECT 2",
            "--output",
            "csv",
        ],
    ] {
        let output = home.run(&args);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stdout.is_empty());
        assert!(!home.0.join("missing.db").exists());
    }
    assert_eq!(
        success(&home.query("/* comment */ SELECT ';' AS text; -- end", "csv")),
        "text\n;\n"
    );
}

#[test]
fn several_instructions_write_every_result_set() {
    let home = Home::new();
    let sql = "SELECT 1 AS a; SELECT 2 AS b";
    assert_eq!(
        success(&home.run(&[":memory:", "--execute", sql, "--output", "csv"])),
        "a\n1\nb\n2\n"
    );
    assert_eq!(
        success(&home.run(&[":memory:", "--execute", sql, "--output", "json"])),
        "[\n{\"a\":1}\n]\n[\n{\"b\":2}\n]\n"
    );
    let output = home.run(&[":memory:", "--execute", sql]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stdout.is_empty());
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.contains("sqln: [1] 1 rows returned."));
    assert!(errors.contains("sqln: [2] 1 rows returned."));
}

#[test]
fn writes_without_output_report_rows_affected_per_instruction() {
    let home = Home::new();
    let path = home.database();
    let output = home.run(&[
        path.to_str().unwrap(),
        "--execute",
        "INSERT INTO items VALUES (3); INSERT INTO items VALUES (4)",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stdout.is_empty());
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.contains("sqln: [1] 1 rows affected."));
    assert!(errors.contains("sqln: [2] 1 rows affected."));
}
