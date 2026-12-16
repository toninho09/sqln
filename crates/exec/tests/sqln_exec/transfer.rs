use sqln_core::catalog::RelationRef;
use sqln_core::grid::{Row, Value};
use sqln_exec::compare::schema::{Column, Table};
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

fn table(columns: &[(&str, &str)], primary: &[&str]) -> Table {
    Table {
        name: "items".to_owned(),
        columns: columns
            .iter()
            .map(|(name, ty)| Column {
                name: (*name).to_owned(),
                ty: (*ty).to_owned(),
                ..Column::default()
            })
            .collect(),
        primary: primary.iter().map(|name| (*name).to_owned()).collect(),
        ..Table::default()
    }
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn a_source_column_in_another_case_reaches_its_target_column() {
    let target = table(&[("id", "integer"), ("Note", "text")], &["id"]);
    let plan = transfer::plan(
        &names(&["ID", "note"]),
        &target,
        transfer::Mode::Upsert,
        &[],
        Dialect::Postgres,
    )
    .unwrap();
    assert_eq!(plan.columns, ["id", "Note"]);
    assert_eq!(plan.key, ["id"]);
    let exact = table(&[("id", "integer"), ("ID", "integer")], &[]);
    let plan = transfer::plan(
        &names(&["ID"]),
        &exact,
        transfer::Mode::Insert,
        &[],
        Dialect::Postgres,
    )
    .unwrap();
    assert_eq!(plan.columns, ["ID"]);
}

#[test]
fn an_ambiguous_or_repeated_target_column_is_refused() {
    let target = table(&[("id", "integer"), ("ID", "integer")], &[]);
    let error = transfer::plan(
        &names(&["Id"]),
        &target,
        transfer::Mode::Insert,
        &[],
        Dialect::Postgres,
    )
    .unwrap_err();
    assert!(error.contains("id and ID"), "{error}");
    let target = table(&[("id", "integer")], &[]);
    let error = transfer::plan(
        &names(&["id", "ID"]),
        &target,
        transfer::Mode::Insert,
        &[],
        Dialect::Postgres,
    )
    .unwrap_err();
    assert!(
        error.contains("Columns id and ID both go to column id"),
        "{error}"
    );
}

#[test]
fn booleans_and_offsets_change_to_the_form_of_the_target() {
    let target = table(
        &[
            ("flag", "tinyint(1)"),
            ("at", "datetime(6)"),
            ("note", "text"),
        ],
        &[],
    );
    let plan = transfer::plan(
        &names(&["flag", "at", "note"]),
        &target,
        transfer::Mode::Insert,
        &[],
        Dialect::MySql,
    )
    .unwrap();
    let rows = vec![row(vec![
        Value::Text("t"),
        Value::Text("2024-01-02 03:04:05.5+00"),
        Value::Text("t"),
    ])];
    let script = transfer::script_plan(&relation(), &plan, &rows, Dialect::MySql).unwrap();
    assert!(
        script.statements[1].ends_with("(TRUE, '2024-01-02 03:04:05.5+00:00', 't')"),
        "{}",
        script.statements[1]
    );
    assert_eq!(
        transfer::target_literal(Value::Number("0"), "boolean", Dialect::Postgres),
        "FALSE"
    );
    assert_eq!(
        transfer::target_literal(Value::Number("2"), "boolean", Dialect::Postgres),
        "2"
    );
    assert_eq!(
        transfer::target_literal(
            Value::Text("2024-01-02 03:04:05-0330"),
            "timestamp",
            Dialect::MySql
        ),
        "'2024-01-02 03:04:05-03:30'"
    );
    assert_eq!(
        transfer::target_literal(
            Value::Text("2024-01-02 03:04:05+00"),
            "timestamptz",
            Dialect::Postgres
        ),
        "E'2024-01-02 03:04:05+00'"
    );
}

#[test]
fn a_mysql_upsert_uses_a_row_alias_from_8_0_19() {
    assert!(transfer::reads_row_alias("8.0.19"));
    assert!(transfer::reads_row_alias("8.4.3-log"));
    assert!(!transfer::reads_row_alias("8.0.18"));
    assert!(!transfer::reads_row_alias("5.7.44"));
    assert!(!transfer::reads_row_alias("10.11.6-MariaDB"));
    assert!(!transfer::reads_row_alias("8.0.11-TiDB-v7.5.0"));
    let target = table(&[("id", "int"), ("note", "text")], &["id"]);
    let plan = transfer::plan(
        &names(&["id", "note"]),
        &target,
        transfer::Mode::Upsert,
        &[],
        Dialect::MySql,
    )
    .unwrap();
    let rows = vec![row(vec![Value::Number("1"), Value::Text("x")])];
    let old = transfer::script_plan(&relation(), &plan, &rows, Dialect::MySql).unwrap();
    assert!(
        old.statements[1].contains("`note` = VALUES(`note`)"),
        "{:?}",
        old.statements
    );
    let plan = transfer::Plan {
        row_alias: true,
        ..plan
    };
    let new = transfer::script_plan(&relation(), &plan, &rows, Dialect::MySql).unwrap();
    assert!(
        new.statements[1].contains(" AS sqln_new ON DUPLICATE KEY UPDATE `note` = sqln_new.`note`"),
        "{:?}",
        new.statements
    );
}

#[test]
fn an_upsert_key_comes_from_the_user_and_leaves_its_columns_unchanged() {
    let target = table(
        &[("id", "int"), ("Code", "text"), ("note", "text")],
        &["id"],
    );
    let plan = transfer::plan(
        &names(&["code", "note"]),
        &target,
        transfer::Mode::Upsert,
        &names(&["CODE"]),
        Dialect::Postgres,
    )
    .unwrap();
    assert_eq!(plan.key, ["Code"]);
    let rows = vec![row(vec![Value::Text("a"), Value::Text("x")])];
    let script = transfer::script_plan(&relation(), &plan, &rows, Dialect::Postgres).unwrap();
    assert!(
        script.statements[1]
            .contains("ON CONFLICT (\"Code\") DO UPDATE SET \"note\" = excluded.\"note\""),
        "{:?}",
        script.statements
    );
    let error = transfer::plan(
        &names(&["code", "note"]),
        &target,
        transfer::Mode::Upsert,
        &names(&["missing"]),
        Dialect::Postgres,
    )
    .unwrap_err();
    assert!(error.contains("missing"), "{error}");
    // Without the primary key in the rows, the primary key cannot be the key.
    assert!(
        transfer::plan(
            &names(&["code", "note"]),
            &target,
            transfer::Mode::Upsert,
            &[],
            Dialect::Postgres,
        )
        .is_err()
    );
}

/// One row of the transfer read of the target: the column name and its unique indexes.
fn column_row(name: &'static str, indexes: Option<&'static str>) -> Row {
    let mut cells = vec![Value::Null; 12];
    cells[1] = Value::Text(name);
    cells[11] = indexes.map_or(Value::Null, Value::Text);
    row(cells)
}

#[test]
fn a_chosen_key_must_be_the_primary_key_or_one_unique_index() {
    let rows = [
        column_row("id", None),
        column_row("code", Some("A1,B2")),
        column_row("region", Some("B2")),
        column_row("note", None),
    ];
    let unique = transfer::unique_keys(&rows);
    assert_eq!(
        unique,
        vec![names(&["code"]), names(&["code", "region"])],
        "an index lists its columns in the order of the table"
    );
    let target = table(
        &[
            ("id", "integer"),
            ("code", "text"),
            ("region", "text"),
            ("note", "text"),
        ],
        &["id"],
    );
    let source = names(&["id", "code", "region", "note"]);
    let plan_of = |key: &[&str]| {
        transfer::plan(
            &source,
            &target,
            transfer::Mode::Upsert,
            &names(key),
            Dialect::Postgres,
        )
        .unwrap()
    };
    for key in [&[][..], &["code"], &["region", "code"]] {
        assert_eq!(
            transfer::key_refusal(&plan_of(key), &target.primary, &unique),
            None,
            "{key:?}"
        );
    }
    let refusal = transfer::key_refusal(&plan_of(&["note"]), &target.primary, &unique).unwrap();
    assert!(refusal.contains("note"), "{refusal}");
    let insert = transfer::plan(
        &source,
        &target,
        transfer::Mode::Insert,
        &[],
        Dialect::Postgres,
    )
    .unwrap();
    assert_eq!(
        transfer::key_refusal(&insert, &target.primary, &unique),
        None
    );
}

#[test]
fn the_window_names_the_form_of_the_upsert() {
    let target = table(&[("id", "integer"), ("note", "text")], &["id"]);
    let source = names(&["id", "note"]);
    let upsert =
        |dialect| transfer::plan(&source, &target, transfer::Mode::Upsert, &[], dialect).unwrap();
    let postgres = transfer::upsert_form(&upsert(Dialect::Postgres), Dialect::Postgres).unwrap();
    assert!(postgres.contains("ON CONFLICT"), "{postgres}");
    let old = transfer::upsert_form(&upsert(Dialect::MySql), Dialect::MySql).unwrap();
    assert!(old.contains("VALUES()"), "{old}");
    let new = transfer::Plan {
        row_alias: true,
        ..upsert(Dialect::MySql)
    };
    let new = transfer::upsert_form(&new, Dialect::MySql).unwrap();
    assert!(new.contains("alias"), "{new}");
    let insert = transfer::plan(
        &source,
        &target,
        transfer::Mode::Insert,
        &[],
        Dialect::Postgres,
    )
    .unwrap();
    assert_eq!(transfer::upsert_form(&insert, Dialect::Postgres), None);
}

#[test]
fn a_chosen_key_that_matches_two_columns_in_another_case_is_ambiguous() {
    // Regression: the key `id` with the target columns `ID` and `Id` was reported as a
    // column that the target does not have.
    let target = table(&[("ID", "integer"), ("Id", "integer")], &["ID"]);
    let source = names(&["ID", "Id"]);
    let error = transfer::plan(
        &source,
        &target,
        transfer::Mode::Upsert,
        &names(&["id"]),
        Dialect::Postgres,
    )
    .unwrap_err();
    assert_eq!(
        error,
        sqln_core::text::transfer_key_ambiguous("id", &["ID", "Id"])
    );
}
