//! The rows, the values, the parameters, and the column types of DuckDB results.

use super::*;

#[test]
fn a_query_delivers_columns_and_rows_as_database_text() {
    let mut h = Harness::open("rows", Settings::default());
    let run = h.run(&["SELECT 1 AS a, 1.5 AS b, 'ação' AS c, NULL AS d, 1e20 AS f"]);
    assert_eq!(run.columns, [["a", "b", "c", "d", "f"]]);
    assert_eq!(run.statuses, success(1));
    assert_eq!(run.end, Some(ExecutionEnd::Completed));
    assert_eq!(run.rows[0].get(0).unwrap(), number("1"));
    assert_eq!(run.rows[0].get(1).unwrap(), number("1.5"));
    assert_eq!(run.rows[0].get(2).unwrap(), Value::Text("ação"));
    assert_eq!(run.rows[0].get(3).unwrap(), Value::Null);
    assert_eq!(run.rows[0].get(4).unwrap(), number("1e20"));
}

#[test]
fn a_blob_keeps_its_bytes() {
    let mut h = Harness::open("blob", Settings::default());
    let row = h.cell("SELECT '\\x00\\xFF'::BLOB AS v");
    assert_eq!(row.get(0).unwrap(), Value::binary(&[0x00, 0xFF]));
}

#[test]
fn a_list_and_a_date_keep_the_text_of_duckdb() {
    let mut h = Harness::open("types", Settings::default());
    let row = h.cell("SELECT [1, 2, 3] AS list, DATE '2024-02-29' AS day");
    assert_eq!(row.get(0).unwrap(), Value::Text("[1, 2, 3]"));
    assert_eq!(row.get(1).unwrap(), Value::Text("2024-02-29"));
}

#[test]
fn a_result_without_rows_keeps_its_columns() {
    let mut h = Harness::open("empty", Settings::default());
    let run = h.run(&["SELECT 1 AS a, 2 AS b WHERE 0"]);
    assert_eq!(run.columns, [["a", "b"]]);
    assert!(run.rows.is_empty());
    assert_eq!(run.statuses, success(1));
}

#[test]
fn changes_report_their_row_count() {
    let mut h = Harness::open("changes", Settings::default());
    let run = h.run(&[
        "CREATE TABLE t(a INTEGER)",
        "INSERT INTO t VALUES (1), (2), (3)",
        "DELETE FROM t WHERE a > 1",
    ]);
    assert_eq!(run.statuses, success(3));
    assert_eq!(run.changed, [None, Some(3), Some(2)]);
}

#[test]
fn an_error_stops_the_script() {
    let mut h = Harness::open("error", Settings::default());
    let run = h.run(&["SELECT 1", "SELECT * FROM missing", "SELECT 2"]);
    assert_eq!(run.statuses[0], StatementStatus::Success);
    assert!(matches!(run.statuses[1], StatementStatus::Error(_)));
    assert_eq!(run.statuses[2], StatementStatus::NotExecuted);
    assert_eq!(run.end, Some(ExecutionEnd::Failed));
}

#[test]
fn a_parameter_keeps_its_type() {
    use sqln::sql::parameters::{Kind, Parameter};

    let mut h = Harness::open("parameters", Settings::default());
    let cases = [
        (
            Parameter {
                name: "a".to_owned(),
                kind: Kind::Number,
                value: "1234567890123456789".to_owned(),
            },
            Value::Number("1234567890123456789"),
        ),
        (
            Parameter {
                name: "a".to_owned(),
                kind: Kind::Text,
                value: "'; SELECT 999; -- 雪".to_owned(),
            },
            Value::Text("'; SELECT 999; -- 雪"),
        ),
        (
            Parameter {
                name: "a".to_owned(),
                kind: Kind::Null,
                value: String::new(),
            },
            Value::Null,
        ),
    ];
    for (parameter, expected) in cases {
        let execution = h.manager.run(
            h.console,
            vec!["SELECT :a AS value".to_owned()],
            RunOptions {
                parameters: vec![parameter.clone()],
                ..RunOptions::default()
            },
        );
        let run = h.collect(execution);
        assert_eq!(run.end, Some(ExecutionEnd::Completed), "{parameter:?}");
        assert_eq!(run.rows[0].get(0), Some(expected), "{parameter:?}");
    }
    // The value never becomes SQL text.
    let run = h.run(&["SELECT count(*) AS count FROM duckdb_tables()"]);
    assert_eq!(run.statuses, success(1));
}

#[test]
fn a_decimal_parameter_keeps_its_digits() {
    use sqln::sql::parameters::{Kind, Parameter};

    let mut h = Harness::memory();
    h.run(&["CREATE TABLE prices (price DECIMAL(10,2))"]);
    // A literal rounds half away from zero. A float would store 1.00 for the first value.
    for value in ["1.005", "-0.005", "2.5e1"] {
        let parameter = Parameter {
            name: "p".to_owned(),
            kind: Kind::Number,
            value: value.to_owned(),
        };
        let execution = h.manager.run(
            h.console,
            vec!["INSERT INTO prices (price) VALUES (:p)".to_owned()],
            RunOptions {
                parameters: vec![parameter],
                ..RunOptions::default()
            },
        );
        let run = h.collect(execution);
        assert_eq!(run.end, Some(ExecutionEnd::Completed), "{value}");
    }
    let run = h.run(&["SELECT price FROM prices ORDER BY price"]);
    let prices: Vec<_> = run.rows.iter().map(|row| row.get(0)).collect();
    assert_eq!(
        prices,
        [
            Some(Value::Number("-0.01")),
            Some(Value::Number("1.01")),
            Some(Value::Number("25.00")),
        ],
        "{run:?}"
    );
}

#[test]
fn a_pragma_and_a_call_deliver_their_rows() {
    let mut h = Harness::open("pragma", Settings::default());
    h.run(&["CREATE TABLE t(a INTEGER, b VARCHAR)"]);

    let run = h.run(&["PRAGMA table_info('t')"]);
    assert_eq!(run.statuses, success(1));
    assert_eq!(run.rows.len(), 2, "one row per column");
    assert_eq!(run.columns[0][1], "name");
    assert_eq!(run.rows[0].get(1).unwrap(), Value::Text("a"));

    let run = h.run(&["CALL duckdb_settings()"]);
    // The settings of this DuckDB version carry a `Variant` column, and the Arrow reader
    // of the crate refuses that type. The error reaches the user instead of a silent row.
    match &run.statuses[0] {
        StatementStatus::Success => assert!(!run.rows.is_empty()),
        StatementStatus::Error(message) => assert!(message.contains("Variant"), "{message}"),
        other => panic!("unexpected status: {other:?}"),
    }
}

#[test]
fn a_statement_with_returning_delivers_its_rows() {
    let mut h = Harness::open("returning", Settings::default());
    h.run(&["CREATE TABLE t(a INTEGER)"]);
    let run = h.run(&["INSERT INTO t VALUES (1), (2) RETURNING a"]);
    assert_eq!(run.statuses, success(1));
    assert_eq!(run.rows.len(), 2);
    // The changed count belongs to a statement without a result of its own.
    assert_eq!(run.changed, [None]);
    assert_eq!(
        h.cell("SELECT count(*) FROM t").get(0).unwrap(),
        number("2")
    );
}

#[test]
fn the_form_keeps_the_visible_schemas_of_a_duckdb_connection() {
    use sqln::form::{ConnectionForm, Field};

    let mut form = ConnectionForm::new();
    form.kind = SourceKind::Duckdb;
    form.focus_on(Field::Name);
    form.on_paste("local");
    form.focus_on(Field::File);
    form.on_paste("app.duckdb");
    form.focus_on(Field::Schemas);
    form.on_paste("main, analytics");
    let definition = form.definition().expect("a definition");
    assert_eq!(definition.schemas, ["main", "analytics"]);
}

#[test]
fn a_cte_insert_reports_its_changed_rows_without_a_count_column() {
    let mut h = Harness::open("cte-change", Settings::default());
    h.run(&["CREATE TABLE t(a INTEGER)"]);
    let run =
        h.run(&["WITH two AS (SELECT 1 AS a UNION ALL SELECT 2) INSERT INTO t SELECT a FROM two"]);
    assert_eq!(run.statuses, success(1));
    assert!(
        run.columns.is_empty(),
        "no result of its own: {:?}",
        run.columns
    );
    assert_eq!(run.changed, [Some(2)]);
    assert_eq!(
        h.cell("SELECT count(*) AS count FROM t").get(0).unwrap(),
        number("2")
    );
}

#[test]
fn results_carry_the_duckdb_column_types() {
    let mut h = Harness::memory();
    let run =
        h.run(&["SELECT 1::INTEGER AS id, 'a'::VARCHAR AS label, 1.5::DECIMAL(5,2) AS amount"]);
    let types: Vec<_> = run.types[0].iter().map(Option::as_deref).collect();
    assert_eq!(
        types,
        [Some("INTEGER"), Some("VARCHAR"), Some("DECIMAL(5,2)")],
        "{run:?}"
    );
}
