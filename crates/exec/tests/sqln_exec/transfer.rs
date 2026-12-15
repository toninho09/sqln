use sqln_core::catalog::RelationRef;
use sqln_core::grid::{Row, Value};
use sqln_exec::transfer;
use sqln_sql::sql::Dialect;

fn relation() -> RelationRef {
    RelationRef {
        schema: "public".to_owned(),
        relation: "items".to_owned(),
    }
}

fn row(cells: Vec<Value<'_>>) -> Row {
    cells.into_iter().collect()
}

#[test]
fn a_script_wraps_insert_batches_in_one_transaction() {
    let columns = vec!["id".to_owned(), "note".to_owned()];
    let rows = vec![
        row(vec![Value::Number("1"), Value::Text("a")]),
        row(vec![Value::Number("2"), Value::Null]),
    ];
    let script = transfer::script(&relation(), &columns, &rows, Dialect::Sqlite).unwrap();
    assert_eq!(script.rows, 2);
    assert_eq!(script.batches, 1);
    assert_eq!(script.statements.first().map(String::as_str), Some("BEGIN"));
    assert_eq!(script.statements.last().map(String::as_str), Some("COMMIT"));
    assert_eq!(
        script.statements[1],
        "INSERT INTO \"public\".\"items\" (\"id\", \"note\") VALUES\n  (1, 'a'),\n  (2, NULL)"
    );
    assert_eq!(
        script.text(),
        "BEGIN;\nINSERT INTO \"public\".\"items\" (\"id\", \"note\") VALUES\n  (1, 'a'),\n  (2, NULL);\nCOMMIT;\n"
    );
}

#[test]
fn the_target_dialect_writes_binary_and_text_literals() {
    let columns = vec!["data".to_owned()];
    let rows = vec![row(vec![Value::binary(&[0x00, 0xff])])];
    let postgres = transfer::script(&relation(), &columns, &rows, Dialect::Postgres).unwrap();
    assert!(postgres.statements[1].contains("E'\\\\x00FF'"));
    let mysql = transfer::script(&relation(), &columns, &rows, Dialect::MySql).unwrap();
    assert!(mysql.statements[1].contains("X'00FF'"));
}

#[test]
fn an_empty_transfer_is_refused() {
    let columns = vec!["id".to_owned()];
    assert!(transfer::script(&relation(), &columns, &[], Dialect::Sqlite).is_err());
    assert!(transfer::script(&relation(), &[], &[], Dialect::Sqlite).is_err());
}
