// "Copy as": the text of a range of the grid in each format.

use sqln_core::grid::{Range, ResultTable, Row, Value};
use sqln_core::text;
use sqln_export::{CopyFormat, copy_text};
use sqln_sql::sql::Dialect;

fn table() -> ResultTable {
    let mut table = ResultTable::new(vec!["id".to_owned(), "note".to_owned()]);
    let binary = [0, 255];
    let rows = [
        [Value::Number("1"), Value::Text("a,b \"c\"")],
        [Value::Number("2"), Value::Null],
        [Value::Number("3"), Value::Text("x|y\\\r\nz")],
        [Value::Number("4"), Value::binary(&binary)],
    ];
    let rows: Vec<Row> = rows
        .into_iter()
        .map(|row| row.into_iter().collect())
        .collect();
    table.append(rows, 0);
    table
}

fn range(top: usize, bottom: usize, left: usize, right: usize) -> Range {
    Range {
        top,
        bottom,
        left,
        right,
    }
}

fn copy(range: Range, format: CopyFormat) -> Result<String, String> {
    copy_text(
        &table(),
        range,
        format,
        "table_name",
        None,
        Dialect::Postgres,
    )
    .map(|copied| copied.text)
}

#[test]
fn csv_and_json_use_the_rules_of_the_export_files() {
    let all = range(0, 3, 0, 1);
    assert_eq!(
        copy(all, CopyFormat::Csv).unwrap(),
        "id,note\n1,\"a,b \"\"c\"\"\"\n2,\n3,\"x|y\\\r\nz\"\n4,0x00FF\n"
    );
    assert_eq!(
        copy(all, CopyFormat::Json).unwrap(),
        "[\n{\"id\":1,\"note\":\"a,b \\\"c\\\"\"},\n{\"id\":2,\"note\":null},\n\
         {\"id\":3,\"note\":\"x|y\\\\\\r\\nz\"},\n{\"id\":4,\"note\":\"AP8=\"}\n]\n"
    );
}

#[test]
fn markdown_keeps_each_cell_inside_its_line_and_its_column() {
    assert_eq!(
        copy(range(0, 3, 0, 1), CopyFormat::Markdown).unwrap(),
        "| id | note |\n| --- | --- |\n| 1 | a,b \"c\" |\n| 2 |  |\n\
         | 3 | x\\|y\\\\ z |\n| 4 | 0x00FF |\n"
    );
}

#[test]
fn insert_writes_one_statement_for_each_row_of_the_range() {
    assert_eq!(
        copy(range(0, 1, 0, 1), CopyFormat::SqlInsert).unwrap(),
        "INSERT INTO table_name (\"id\", \"note\") VALUES (1, 'a,b \"c\"');\n\
         INSERT INTO table_name (\"id\", \"note\") VALUES (2, NULL);\n"
    );
}

#[test]
fn an_in_list_takes_one_column_and_leaves_out_null() {
    let table = table();
    let copied = copy_text(
        &table,
        range(0, 2, 1, 1),
        CopyFormat::InList,
        "",
        None,
        Dialect::Postgres,
    )
    .unwrap();
    assert_eq!(copied.text, "('a,b \"c\"', 'x|y\\\r\nz')");
    assert_eq!(copied.skipped_nulls, 1);
    assert_eq!(
        copy(range(0, 0, 0, 1), CopyFormat::InList).unwrap_err(),
        text::COPY_IN_ONE_COLUMN
    );
    assert_eq!(
        copy(range(1, 1, 1, 1), CopyFormat::InList).unwrap_err(),
        text::COPY_IN_ONLY_NULL
    );
}

#[test]
fn a_range_outside_the_rows_gives_a_reason() {
    assert_eq!(
        copy(range(9, 9, 0, 0), CopyFormat::Csv).unwrap_err(),
        text::COPY_FAILED
    );
}

#[test]
fn a_command_line_source_has_no_sql_formats() {
    assert_eq!(
        CopyFormat::offered(Dialect::Redis, false),
        [CopyFormat::Csv, CopyFormat::Json, CopyFormat::Markdown]
    );
    assert_eq!(CopyFormat::offered(Dialect::Sqlite, false).len(), 5);
    assert_eq!(CopyFormat::offered(Dialect::Sqlite, true).len(), 6);
}

#[test]
fn markdown_with_the_query_puts_the_statement_before_the_table() {
    let table = table();
    let copied = copy_text(
        &table,
        range(0, 0, 0, 0),
        CopyFormat::MarkdownWithQuery,
        "",
        Some("SELECT id FROM t\n"),
        Dialect::Postgres,
    )
    .unwrap();
    assert_eq!(
        copied.text,
        "```sql\nSELECT id FROM t\n```\n\n| id |\n| --- |\n| 1 |\n"
    );
    // A statement with backticks gets a longer fence.
    let copied = copy_text(
        &table,
        range(0, 0, 0, 0),
        CopyFormat::MarkdownWithQuery,
        "",
        Some("SELECT `id` FROM ```t"),
        Dialect::MySql,
    )
    .unwrap();
    assert!(copied.text.starts_with("````sql\n"), "{}", copied.text);
    assert_eq!(
        copy(range(0, 0, 0, 0), CopyFormat::MarkdownWithQuery).unwrap_err(),
        text::COPY_NO_STATEMENT
    );
}

#[test]
fn a_copy_follows_the_column_layout_of_the_view() {
    let mut table = table();
    // The view shows `note` before `id`.
    table.layout.move_by(0, 1, 2);
    let copied = copy_text(
        &table,
        range(0, 0, 0, 1),
        CopyFormat::Csv,
        "",
        None,
        Dialect::Postgres,
    )
    .unwrap();
    assert_eq!(copied.text, "note,id\n\"a,b \"\"c\"\"\",1\n");
    // A hidden column is not in the copy.
    table.layout.hide(0, 2);
    let copied = copy_text(
        &table,
        range(0, 0, 0, 0),
        CopyFormat::Csv,
        "",
        None,
        Dialect::Postgres,
    )
    .unwrap();
    assert_eq!(copied.text, "id\n1\n");
}
