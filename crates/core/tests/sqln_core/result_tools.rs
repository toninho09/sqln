// The tools of a result grid: the statistics of a selection, the column layout of the
// view, the JSON keys as columns, and the notes of a catalog column.

use sqln_core::catalog::ColumnNote;
use sqln_core::grid::json_columns::{MAX_KEYS, expand_json};
use sqln_core::grid::stats::{selection_stats, short_number};
use sqln_core::grid::{Range, ResultTable, Row, Value};
use sqln_core::mask::MASKED;

fn table(columns: &[&str], rows: &[&[Value<'_>]]) -> ResultTable {
    let mut table = ResultTable::new(columns.iter().map(|name| (*name).to_owned()).collect());
    let rows: Vec<Row> = rows
        .iter()
        .map(|cells| cells.iter().copied().collect())
        .collect();
    table.append(rows, 0);
    table
}

#[test]
fn the_statistics_count_every_cell_and_add_only_the_numbers() {
    let table = table(
        &["a", "b"],
        &[
            &[Value::Number("10"), Value::Text("x")],
            &[Value::Number("2.5"), Value::Null],
            &[Value::Text("-4"), Value::Text(MASKED)],
        ],
    );
    let all = Range {
        top: 0,
        bottom: 2,
        left: 0,
        right: 1,
    };
    let stats = selection_stats(&table, all);
    assert_eq!(stats.cells, 6);
    assert_eq!(
        stats.numbers, 3,
        "a number as text counts, a masked value does not"
    );
    assert_eq!(stats.sum, 8.5);
    assert_eq!(stats.min, -4.0);
    assert_eq!(stats.max, 10.0);
    assert_eq!(stats.average().map(short_number).as_deref(), Some("2.8333"));
}

#[test]
fn a_short_number_drops_the_zeros_at_the_end() {
    assert_eq!(short_number(12.0), "12");
    assert_eq!(short_number(0.5), "0.5");
    assert_eq!(short_number(1.0 / 3.0), "0.3333");
    assert_eq!(short_number(-0.00001), "0");
}

#[test]
fn a_copy_follows_the_order_of_the_view_and_skips_a_hidden_column() {
    let mut table = table(
        &["a", "b", "c"],
        &[&[Value::Number("1"), Value::Number("2"), Value::Number("3")]],
    );
    assert!(table.layout.hide(1, 3));
    assert_eq!(table.view_len(), 2);
    assert_eq!(table.tsv(0, 0, 0, 1), "1\t3\n");
    assert_eq!(table.layout.move_by(1, -1, 3), Some(0));
    assert_eq!(table.tsv(0, 0, 0, 1), "3\t1\n");
}

#[test]
fn the_keys_of_a_json_object_become_columns_in_their_order_with_their_digits() {
    let table = table(
        &["id", "doc"],
        &[
            &[
                Value::Number("1"),
                Value::Text(r#"{"z": 1.10, "a": "text", "n": {"x": 1}}"#),
            ],
            &[Value::Number("2"), Value::Text(r#"{"a": null, "b": true}"#)],
            &[Value::Number("3"), Value::Text("not json")],
            &[Value::Number("4"), Value::Null],
        ],
    );
    let expanded = expand_json(&table, 1).unwrap();
    assert_eq!(
        expanded.columns,
        ["id", "doc", "doc.z", "doc.a", "doc.n", "doc.b"]
    );
    assert!(!expanded.cut);
    let first: Vec<String> = expanded.rows[0]
        .cells()
        .map(|value| value.display())
        .collect();
    assert_eq!(first[2..], ["1.10", "text", r#"{"x": 1}"#, "NULL"]);
    let third: Vec<String> = expanded.rows[2]
        .cells()
        .skip(2)
        .map(|value| value.display())
        .collect();
    assert_eq!(third, ["NULL"; 4]);
}

#[test]
fn a_column_without_an_object_expands_to_nothing_and_many_keys_stop_at_the_limit() {
    let plain = table(&["doc"], &[&[Value::Text("[1, 2]")], &[Value::Number("3")]]);
    assert!(expand_json(&plain, 0).is_none());
    let wide: String = format!(
        "{{{}}}",
        (0..MAX_KEYS + 5)
            .map(|key| format!("\"k{key}\": {key}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let wide_table = table(&["doc"], &[&[Value::Text(&wide)]]);
    let expanded = expand_json(&wide_table, 0).unwrap();
    assert!(expanded.cut);
    assert_eq!(expanded.columns.len(), 1 + MAX_KEYS);
}

#[test]
fn a_column_note_joins_its_type_and_its_comment() {
    let note = |detail: &str, comment: &str| ColumnNote {
        detail: detail.into(),
        comment: comment.into(),
        ..ColumnNote::default()
    };
    assert_eq!(note("int4", "").label(), "int4");
    assert_eq!(note("", "the buyer").label(), "the buyer");
    assert_eq!(note("int4", "the buyer").label(), "int4 · the buyer");
}
