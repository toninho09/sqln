//! The text of the values.

use super::*;

#[test]
fn values_keep_the_text_of_the_database_in_postgres() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let mut h = Harness::open(&server, Settings::default());
    let run = h.run_ok(&[
        "SELECT 12345678901234567890.123456789::numeric, NULL::text, ''::text, '\\x00ff'::bytea, \
         '2026-10-30 12:34:56.789+00'::timestamptz AT TIME ZONE 'UTC', 'ação 日本'::text, \
         '{1,2}'::int[], '{\"a\": 1}'::jsonb, 1.50::float8, 7::int8, '1 day'::interval, true",
    ]);
    let row = &run.rows[0];
    assert_eq!(
        row.get(0).unwrap(),
        Value::Number("12345678901234567890.123456789")
    );
    assert_eq!(row.get(1).unwrap(), Value::Null);
    assert_eq!(row.get(2).unwrap(), Value::Text(""));
    assert_eq!(row.get(3).unwrap(), Value::binary(&[0x00, 0xFF]));
    assert_eq!(row.get(4).unwrap(), Value::Text("2026-10-30 12:34:56.789"));
    assert_eq!(row.get(5).unwrap(), Value::Text("ação 日本"));
    assert_eq!(row.get(6).unwrap(), Value::Text("{1,2}"));
    assert_eq!(row.get(7).unwrap(), Value::Text("{\"a\": 1}"));
    assert_eq!(row.get(8).unwrap(), Value::Number("1.5"));
    assert_eq!(row.get(9).unwrap(), Value::Number("7"));
    assert_eq!(row.get(10).unwrap(), Value::Text("1 day"));
    assert_eq!(row.get(11).unwrap(), Value::Text("t"));
}

#[test]
fn binary_columns_update_with_the_dialect_literal_on_real_servers() {
    for server in servers() {
        let mut h = Harness::open(&server, Settings::default());
        let (create, insert, dialect) = match server.kind {
            Kind::Postgres => (
                "CREATE TABLE sqln_bin_edit (id integer PRIMARY KEY, data bytea)",
                "INSERT INTO sqln_bin_edit VALUES (1, '\\x00ff'::bytea)",
                Dialect::Postgres,
            ),
            Kind::MySql => (
                "CREATE TABLE sqln_bin_edit (id int PRIMARY KEY, data blob)",
                "INSERT INTO sqln_bin_edit VALUES (1, x'00ff')",
                Dialect::MySql,
            ),
        };
        for statement in [create, insert] {
            h.run_ok(&[statement]);
        }
        let literal = sqln::sql::literal::bytes_literal(&[0x41, 0x42], dialect);
        h.run_ok(&[&format!(
            "UPDATE sqln_bin_edit SET data = {literal} WHERE id = 1"
        )]);
        let run = h.run_ok(&["SELECT data FROM sqln_bin_edit WHERE id = 1"]);
        assert_eq!(run.rows[0].get(0).unwrap(), Value::binary(b"AB"));
    }
}

#[test]
fn a_text_that_looks_like_binary_stays_text_in_postgres() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let mut h = Harness::open(&server, Settings::default());
    let run = h.run_ok(&["SELECT '\\x00ff'::text"]);
    assert_eq!(run.rows[0].get(0).unwrap(), Value::Text("\\x00ff"));
}

#[test]
fn values_keep_the_text_of_the_database_in_mysql() {
    let Some(server) = only(Kind::MySql) else {
        return;
    };
    let mut h = Harness::open(&server, Settings::default());
    let run = h.run_ok(
        &["SELECT 12345678901234567890.123456789, NULL, '', x'00ff', \
         TIMESTAMP '2026-10-30 12:34:56', 'ação 日本', 1.50, 7, CAST('{\"a\": 1}' AS JSON), \
         DATE '2026-10-30', CAST(x'41' AS BINARY)"],
    );
    let row = &run.rows[0];
    assert_eq!(
        row.get(0).unwrap(),
        Value::Number("12345678901234567890.123456789")
    );
    assert_eq!(row.get(1).unwrap(), Value::Null);
    assert_eq!(row.get(2).unwrap(), Value::Text(""));
    assert_eq!(row.get(3).unwrap(), Value::binary(&[0x00, 0xFF]));
    assert_eq!(row.get(4).unwrap(), Value::Text("2026-10-30 12:34:56"));
    assert_eq!(row.get(5).unwrap(), Value::Text("ação 日本"));
    assert_eq!(row.get(6).unwrap(), Value::Number("1.50"));
    assert_eq!(row.get(7).unwrap(), Value::Number("7"));
    assert_eq!(row.get(8).unwrap(), Value::Text("{\"a\": 1}"));
    assert_eq!(row.get(9).unwrap(), Value::Text("2026-10-30"));
    assert_eq!(row.get(10).unwrap(), Value::binary(&[0x41]));
}
