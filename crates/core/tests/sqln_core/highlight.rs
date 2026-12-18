//! The conditional formats of the columns of a grid.

use sqln_core::grid::highlight::{CellFormat, CellMark, ColumnFormats, is_number_column};
use sqln_core::grid::{ResultTable, Value};

fn table(columns: &[&str], rows: &[Vec<Value<'_>>]) -> ResultTable {
    let mut table = ResultTable::new(columns.iter().map(|name| (*name).to_owned()).collect());
    let rows = rows
        .iter()
        .map(|row| row.iter().copied().collect())
        .collect();
    table.append(rows, 0);
    table
}

fn marks(formats: &ColumnFormats, table: &ResultTable, column: usize) -> Vec<Option<CellMark>> {
    table
        .rows
        .iter()
        .map(|row| formats.mark(column, row.get(column).unwrap()))
        .collect()
}

#[test]
fn a_scale_puts_the_lowest_number_in_the_first_step_and_the_highest_in_the_last() {
    let table = table(
        &["name", "total"],
        &[
            vec![Value::Text("a"), Value::Number("10")],
            vec![Value::Text("b"), Value::Number("55")],
            vec![Value::Text("c"), Value::Null],
            vec![Value::Text("d"), Value::Number("100")],
        ],
    );
    let mut formats = ColumnFormats::default();
    formats.set("total", CellFormat::Scale);
    formats.prepare(&table);
    assert_eq!(
        marks(&formats, &table, 1),
        [
            Some(CellMark::Step(0)),
            Some(CellMark::Step(2)),
            None,
            Some(CellMark::Step(4)),
        ]
    );
    assert_eq!(marks(&formats, &table, 0), [None, None, None, None]);
}

#[test]
fn negative_and_equal_formats_mark_only_their_cells() {
    let table = table(
        &["delta", "status"],
        &[
            vec![Value::Number("-3"), Value::Text("open")],
            vec![Value::Number("4"), Value::Null],
            vec![Value::Number("0"), Value::Text("open")],
        ],
    );
    let mut formats = ColumnFormats::default();
    formats.set("delta", CellFormat::Negative);
    formats.set("status", CellFormat::Equal(Some("open".to_owned())));
    formats.prepare(&table);
    assert_eq!(
        marks(&formats, &table, 0),
        [Some(CellMark::Negative), None, None]
    );
    assert_eq!(
        marks(&formats, &table, 1),
        [Some(CellMark::Equal), None, Some(CellMark::Equal)]
    );

    formats.set("status", CellFormat::Equal(None));
    formats.prepare(&table);
    assert_eq!(
        marks(&formats, &table, 1),
        [None, Some(CellMark::Equal), None]
    );
}

#[test]
fn new_rows_change_the_range_of_a_scale() {
    let mut table = table(
        &["n"],
        &[vec![Value::Number("1")], vec![Value::Number("2")]],
    );
    let mut formats = ColumnFormats::default();
    formats.set("n", CellFormat::Scale);
    formats.prepare(&table);
    assert_eq!(formats.mark(0, Value::Number("2")), Some(CellMark::Step(4)));
    table.append(vec![[Value::Number("10")].into_iter().collect()], 0);
    formats.prepare(&table);
    assert_eq!(formats.mark(0, Value::Number("2")), Some(CellMark::Step(0)));
}

#[test]
fn a_new_run_keeps_the_formats_of_the_columns_that_stay() {
    let mut formats = ColumnFormats::default();
    formats.set("a", CellFormat::Scale);
    formats.set("b", CellFormat::Negative);
    formats.keep_columns(&["b".to_owned(), "c".to_owned()]);
    assert_eq!(formats.of("a"), None);
    assert_eq!(formats.of("b"), Some(&CellFormat::Negative));
    assert!(formats.clear("b"));
    assert!(formats.is_empty());
}

#[test]
fn a_column_of_numbers_can_hold_nulls_but_not_text() {
    let table = table(
        &["n", "t", "empty"],
        &[
            vec![Value::Number("1"), Value::Text("1"), Value::Null],
            vec![Value::Null, Value::Text("x"), Value::Null],
        ],
    );
    assert!(is_number_column(&table, 0));
    assert!(!is_number_column(&table, 1));
    assert!(!is_number_column(&table, 2));
}

#[test]
fn a_scale_makes_its_column_one_cell_wider_for_the_step_mark() {
    let mut table = table(
        &["n", "total"],
        &[vec![Value::Number("1"), Value::Number("178.0")]],
    );
    let (before, other) = (table.width(1), table.width(0));
    let mut formats = ColumnFormats::default();
    formats.set("total", CellFormat::Scale);
    let flags = formats.scales(&table.columns);
    for (column, flag) in flags.into_iter().enumerate() {
        table.set_lead(column, flag);
    }
    assert_eq!(
        table.width(1),
        before + 1,
        "the mark does not cut the value"
    );
    assert_eq!(table.width(0), other);

    formats.clear("total");
    let flags = formats.scales(&table.columns);
    for (column, flag) in flags.into_iter().enumerate() {
        table.set_lead(column, flag);
    }
    assert_eq!(table.width(1), before);

    table.set_width(1, before);
    table.set_lead(1, true);
    assert_eq!(
        table.width(1),
        before + 1,
        "a manual width reserves the mark"
    );
}

#[test]
fn an_equal_format_marks_a_binary_cell_by_its_display() {
    let bytes = [1_u8, 2, 3];
    let wanted = Value::binary(&bytes).full_text();
    let table = table(&["data"], &[vec![Value::binary(&bytes)], vec![Value::Null]]);
    let mut formats = ColumnFormats::default();
    formats.set("data", CellFormat::Equal(Some(wanted)));
    formats.prepare(&table);
    assert_eq!(marks(&formats, &table, 0), [Some(CellMark::Equal), None]);
}
