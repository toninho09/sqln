// Where a table or a column is used: the usage queries, their rows, and the match in
// the saved texts.

use sqln_core::grid::{Row, Value};
use sqln_exec::usage::{UsageKind, naming_line, read_usages, usage_sql, word_pattern};
use sqln_sql::sql::Dialect;

fn row(cells: &[Option<&str>]) -> Row {
    cells
        .iter()
        .map(|cell| cell.map_or(Value::Null, Value::Text))
        .collect()
}

#[test]
fn each_sql_database_has_a_usage_query_and_the_others_have_none() {
    let postgres = usage_sql(Dialect::Postgres, "public", "orders", None).unwrap();
    assert!(postgres.contains("pg_rewrite"), "{postgres}");
    assert!(postgres.contains("prosrc"), "{postgres}");
    let column = usage_sql(Dialect::Postgres, "public", "orders", Some("total")).unwrap();
    assert!(column.contains("refobjsubid"), "{column}");
    let mysql = usage_sql(Dialect::MySql, "shop", "orders", None).unwrap();
    assert!(mysql.contains("VIEW_DEFINITION"), "{mysql}");
    assert!(mysql.contains("ROUTINE_DEFINITION"), "{mysql}");
    let sqlite = usage_sql(Dialect::Sqlite, "main", "orders", None).unwrap();
    assert!(sqlite.contains("sqlite_schema"), "{sqlite}");
    assert_eq!(usage_sql(Dialect::DuckDb, "main", "orders", None), None);
    assert_eq!(usage_sql(Dialect::Mongodb, "db", "orders", None), None);
}

#[test]
fn a_quote_in_a_name_stays_inside_its_literal() {
    let sql = usage_sql(Dialect::Postgres, "public", "o'rders", None).unwrap();
    assert!(!sql.contains("o'rders"), "{sql}");
    assert!(sql.contains("o''rders"), "{sql}");
}

#[test]
fn the_word_pattern_holds_punctuation_in_brackets_and_refuses_a_backslash() {
    assert_eq!(
        word_pattern("orders").as_deref(),
        Some("(^|[^[:alnum:]_$])orders([^[:alnum:]_$]|$)")
    );
    assert_eq!(
        word_pattern("my-table").as_deref(),
        Some("(^|[^[:alnum:]_$])my[-]table([^[:alnum:]_$]|$)")
    );
    assert_eq!(word_pattern("a\\b"), None);
    assert_eq!(word_pattern("a]b"), None);
    assert_eq!(word_pattern(""), None);
}

#[test]
fn the_rows_skip_the_relation_itself_and_an_unknown_kind() {
    let rows = [
        row(&[Some("view"), Some("public"), Some("v_orders"), None]),
        row(&[Some("view"), Some("public"), Some("orders"), None]),
        row(&[
            Some("routine"),
            Some("public"),
            Some("total_of"),
            Some("text"),
        ]),
        row(&[Some("trigger"), Some("public"), Some("audit"), Some("text")]),
        row(&[Some("index"), Some("public"), Some("ix"), None]),
    ];
    let usages = read_usages(&rows, "public", "orders");
    let found: Vec<(UsageKind, &str, bool)> = usages
        .iter()
        .map(|usage| (usage.kind, usage.name.as_str(), usage.text_match))
        .collect();
    assert_eq!(
        found,
        [
            (UsageKind::View, "v_orders", false),
            (UsageKind::Routine, "total_of", true),
            (UsageKind::Trigger, "audit", true),
        ]
    );
}

#[test]
fn a_saved_text_names_a_table_as_a_whole_word_and_a_column_next_to_its_table() {
    let text = "-- report\nSELECT id, total\nFROM Orders o\nJOIN orders_old x ON true";
    assert_eq!(naming_line(text, "orders", None), Some(3));
    assert_eq!(naming_line(text, "orders", Some("total")), Some(2));
    assert_eq!(naming_line(text, "order", None), None);
    assert_eq!(
        naming_line("SELECT total FROM items", "orders", Some("total")),
        None
    );
    assert_eq!(
        naming_line("SELECT * FROM \"orders\"", "orders", None),
        Some(1)
    );
    assert_eq!(naming_line("SELECT * FROM my_orders", "orders", None), None);
}
