//! Real rows of SQLite.

use super::*;

#[test]
fn sqlite_pages_filters_and_orders_real_rows() {
    let mut f = Fixture::sqlite("real-pages", &numbered(250), Settings::default());
    f.open_table("t");
    assert_eq!(f.rows_loaded(), 100);
    f.load_more();
    f.load_more();
    assert_eq!(f.rows_loaded(), 250);
    assert!(!f.app.table().unwrap().has_more);

    f.type_filter("id % 50 = 0");
    f.type_order("id DESC");
    f.apply();
    assert_eq!(ids(&f), ["250", "200", "150", "100", "50"]);
    f.assert_sees("5 rows loaded · no more rows");
    f.assert_not_sees("No ORDER BY");
}

#[test]
fn sqlite_orders_make_pages_continue_without_gaps_or_repeats() {
    let mut f = Fixture::sqlite("real-order", &numbered(130), Settings::default());
    f.open_table("t");
    f.type_order("id DESC");
    f.apply();
    f.load_more();
    let all = ids(&f);
    assert_eq!(all.len(), 130);
    let expected: Vec<String> = (1..=130).rev().map(|id| id.to_string()).collect();
    assert_eq!(all, expected);
}

#[test]
fn sqlite_reports_a_bad_column_in_the_filter() {
    let mut f = Fixture::sqlite("real-error", &numbered(5), Settings::default());
    f.open_table("t");
    f.type_filter("nope = 1");
    f.apply();
    assert_eq!(f.rows_loaded(), 0);
    f.assert_sees("no such column: nope");
    f.assert_not_sees("row1");
}

#[test]
fn sqlite_keeps_a_comment_in_the_filter_from_removing_the_limit() {
    let mut f = Fixture::sqlite("real-comment", &numbered(150), Settings::default());
    f.open_table("t");
    f.type_filter("id > 0 -- a note");
    f.apply();
    assert_eq!(f.rows_loaded(), 100);
    assert!(f.app.table().unwrap().has_more);
}

#[test]
fn sqlite_sorts_by_a_click_on_the_header() {
    let mut f = Fixture::sqlite_sorted(
        "real-click",
        &numbered(20),
        Settings::default(),
        HeaderSort::Database,
    );
    f.open_table("t");
    let (column, row) = f.locate_below("[Apply filters]", "name");
    f.click(column, row);
    f.loaded();
    assert_eq!(ids(&f)[0], "1");
    assert_eq!(ids(&f)[1], "10", "text order");
    let (column, row) = f.locate_below("[Apply filters]", "name");
    f.click_header_again(column, row);
    f.loaded();
    assert_eq!(ids(&f)[0], "9");
}

#[test]
fn a_header_click_orders_the_loaded_rows_without_a_new_read() {
    let mut f = Fixture::sqlite("memory-click", &numbered(20), Settings::default());
    f.open_table("t");
    let reads = f.app.table().unwrap().applied_order().to_owned();
    let (column, row) = f.locate_below("[Apply filters]", "name");
    f.click(column, row);
    assert!(!f.app.table().unwrap().is_busy(), "no new read starts");
    assert_eq!(f.app.table().unwrap().applied_order(), reads);
    assert_eq!(ids(&f)[0], "1");
    assert_eq!(ids(&f)[1], "10", "text order");
    f.assert_sees("name ↑ │");
}

#[test]
fn a_view_shows_its_rows() {
    let setup = format!(
        "{} CREATE VIEW big AS SELECT id FROM t WHERE id > 5;",
        numbered(8)
    );
    let mut f = Fixture::sqlite("real-view", &setup, Settings::default());
    f.open_table("big");
    assert_eq!(ids(&f), ["6", "7", "8"]);
    f.assert_sees("big (view)");
}
