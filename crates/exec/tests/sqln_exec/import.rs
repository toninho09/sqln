use std::fs;
use std::sync::Arc;

use sqln_exec::import::feed::{Feed, LotEnd};
use sqln_exec::import::statement::{Conflict, MAX_STATEMENT_BYTES, Target, TargetColumn};
use sqln_exec::import::{ImportJob, ImportMode, ImportProgress, ReadOptions};
use sqln_sql::sql::Dialect;
use sqln_testkit::temp_dir;

#[test]
fn an_import_batch_counts_source_text_kept_for_the_error_log() {
    let dir = temp_dir!("import-source-size");
    let path = dir.join("data.csv");
    let large = "x".repeat(MAX_STATEMENT_BYTES / 2 + 1);
    fs::write(
        &path,
        format!("id,extra\n1,{large}\n2,{large}\n3,{large}\n"),
    )
    .unwrap();
    let mut feed = Feed::open(ImportJob {
        path,
        read: ReadOptions::default(),
        columns: vec!["id".into(), "extra".into()],
        target: Target {
            table: "events".into(),
            columns: vec![TargetColumn {
                name: "id".into(),
                binary: false,
                source: 0,
            }],
            dialect: Dialect::Sqlite,
            base64: false,
            conflict: Default::default(),
        },
        create: None,
        mode: ImportMode::LogErrors,
        batch: 100,
        error_limit: 10,
        log: dir.join("errors.log"),
        progress: Arc::new(ImportProgress::default()),
    })
    .unwrap();

    for (index, end) in [LotEnd::More, LotEnd::More, LotEnd::Done]
        .into_iter()
        .enumerate()
    {
        let lot = feed.next_lot();
        assert_eq!(lot.end, end);
        assert_eq!(lot.rows.len(), 1);
        assert_eq!(lot.rows[0].line, index as u64 + 2);
        assert!(lot.rows[0].source.ends_with(&large));
        assert!(lot.rows[0].values.len() < 10);
    }
}

fn cells(values: &[&[Option<&str>]]) -> Vec<Vec<Option<String>>> {
    values
        .iter()
        .map(|row| row.iter().map(|cell| cell.map(str::to_owned)).collect())
        .collect()
}

#[test]
fn the_kind_of_a_column_follows_every_value_of_the_sample() {
    use sqln_exec::import::infer::{Kind, infer};
    let rows = cells(&[
        &[
            Some("1"),
            Some("1"),
            Some("2024-01-31"),
            Some("2024-01-31 10:20:30.5"),
            Some("007"),
            None,
        ],
        &[
            Some("-20"),
            Some("2.50"),
            Some("2024-02-01"),
            Some("2024-02-01T00:00:00"),
            Some("8"),
            None,
        ],
        &[
            None,
            Some("3"),
            Some("2024-03-01"),
            Some("2024-03-01 23:59:59"),
            Some("9"),
            None,
        ],
    ]);
    let kinds = infer(6, rows.iter().map(Vec::as_slice));
    assert_eq!(
        kinds,
        [
            Kind::Integer,
            Kind::Decimal,
            Kind::Date,
            Kind::Timestamp,
            Kind::Text,
            Kind::Text
        ]
    );
    // One text value makes the column text, and a month 13 is not a date.
    let rows = cells(&[
        &[Some("1"), Some("2024-13-01")],
        &[Some("x"), Some("2024-13-01")],
    ]);
    assert_eq!(
        infer(2, rows.iter().map(Vec::as_slice)),
        [Kind::Text, Kind::Text]
    );
}

#[test]
fn the_names_of_a_new_table_are_clean_unique_and_never_empty() {
    use sqln_exec::import::infer::column_names;
    let source = ["id", "ID", "", "a\u{1b}b", "id"].map(str::to_owned);
    assert_eq!(
        column_names(&source),
        ["id", "ID_2", "column3", "ab", "id_3"]
    );
}

#[test]
fn the_create_table_writes_the_types_and_the_quotes_of_the_dialect() {
    use sqln_exec::import::infer::{Kind, create_table_sql};
    let columns = [
        ("id".to_owned(), Kind::Integer),
        ("when".to_owned(), Kind::Timestamp),
    ];
    assert_eq!(
        create_table_sql(Dialect::Postgres, "public", "new\"t", &columns),
        "CREATE TABLE \"public\".\"new\"\"t\" (\"id\" bigint, \"when\" timestamp)"
    );
    assert_eq!(
        create_table_sql(Dialect::MySql, "app", "t", &columns),
        "CREATE TABLE `app`.`t` (`id` BIGINT, `when` DATETIME(6))"
    );
    assert_eq!(
        create_table_sql(Dialect::Sqlite, "main", "t", &columns),
        "CREATE TABLE \"main\".\"t\" (\"id\" INTEGER, \"when\" TEXT)"
    );
}

fn copy_target(dialect: Dialect, conflict: Conflict) -> Target {
    Target {
        table: "\"public\".\"events\"".into(),
        columns: vec![
            TargetColumn {
                name: "id".into(),
                binary: false,
                source: 0,
            },
            TargetColumn {
                name: "note".into(),
                binary: false,
                source: 1,
            },
            TargetColumn {
                name: "blob".into(),
                binary: true,
                source: 2,
            },
        ],
        dialect,
        base64: false,
        conflict,
    }
}

#[test]
fn only_postgres_with_a_failing_key_copies() {
    assert!(copy_target(Dialect::Postgres, Conflict::Fail).copies());
    assert!(!copy_target(Dialect::Postgres, Conflict::Skip).copies());
    assert!(!copy_target(Dialect::MySql, Conflict::Fail).copies());
    assert!(!copy_target(Dialect::Sqlite, Conflict::Fail).copies());
}

#[test]
fn a_copy_names_the_columns_and_reads_standard_input() {
    let target = copy_target(Dialect::Postgres, Conflict::Fail);
    assert_eq!(
        target.copy_head(),
        "COPY \"public\".\"events\" (\"id\", \"note\", \"blob\") FROM STDIN"
    );
}

#[test]
fn a_copy_line_escapes_the_separators_and_writes_null_and_bytes() {
    let target = copy_target(Dialect::Postgres, Conflict::Fail);
    let cells = [
        Some("1".to_owned()),
        Some("a\tb\nc\r\\d".to_owned()),
        Some("0x00ff".to_owned()),
    ];
    assert_eq!(
        target.copy_line(&cells).unwrap(),
        "1\ta\\tb\\nc\\r\\\\d\t\\\\x00ff\n"
    );
    let nulls = [Some("2".to_owned()), None, None];
    assert_eq!(target.copy_line(&nulls).unwrap(), "2\t\\N\t\\N\n");
}

#[test]
fn a_copy_line_refuses_a_nul_byte_with_the_column() {
    let target = copy_target(Dialect::Postgres, Conflict::Fail);
    let cells = [Some("1".to_owned()), Some("a\0b".to_owned()), None];
    let reason = target.copy_line(&cells).unwrap_err();
    assert!(reason.contains("note"), "{reason}");
}
