//! The tools of the console grid: the statistics of a selection, the column layout of
//! the view, the time of a value in the row window, and the JSON keys as columns.

use super::*;
use sqln::ui::text;

#[test]
fn a_selection_of_numbers_shows_its_statistics_in_the_status_line() {
    let mut f = Fixture::new("grid-stats");
    grid_of(
        &mut f,
        "SELECT 1 AS a UNION ALL SELECT 2 UNION ALL SELECT 6;",
    );
    f.press(shift(KeyCode::Down));
    f.press(shift(KeyCode::Down));
    f.assert_sees("n 3");
    f.assert_sees("Σ 9");
    f.assert_sees("avg 3");
    f.assert_sees("min 1");
    f.assert_sees("max 6");
    f.press(key(KeyCode::Esc));
    assert!(!f.screen().contains("Σ 9"), "one cell shows no statistics");
}

#[test]
fn hide_freeze_and_move_change_only_the_view_and_the_copy() {
    let mut f = Fixture::new("grid-layout");
    grid_of(&mut f, "SELECT 1 AS a, 2 AS b, 3 AS c;");
    f.press(key(KeyCode::Right));
    f.press(shift(KeyCode::Char('H')));
    f.assert_sees(&text::column_hidden("b"));
    f.assert_sees(&text::columns_not_shown(1));
    f.press(ctrl('a'));
    f.press(ctrl('c'));
    assert_eq!(f.clipboard.borrow().text, "1\t3\n");

    f.press(key(KeyCode::Char('}')));
    f.assert_sees(text::MOVE_COLUMN_EDGE);
    f.press(key(KeyCode::Char('{')));
    f.press(ctrl('a'));
    f.press(ctrl('c'));
    assert_eq!(
        f.clipboard.borrow().text,
        "3\t1\n",
        "the copy follows the view"
    );

    f.press(key(KeyCode::Esc));
    f.press(key(KeyCode::Home));
    f.press(key(KeyCode::Char('z')));
    f.assert_sees(&text::columns_frozen(1));
    f.press(key(KeyCode::Char('z')));
    f.assert_sees(text::COLUMNS_UNFROZEN);
}

#[test]
fn the_last_visible_column_does_not_hide() {
    let mut f = Fixture::new("grid-hide-last");
    grid_of(&mut f, "SELECT 1 AS a;");
    f.press(shift(KeyCode::Char('H')));
    f.assert_sees(text::HIDE_LAST_COLUMN);
}

#[test]
fn the_row_window_shows_the_distance_of_a_time_value() {
    let mut f = Fixture::new("grid-time");
    grid_of(
        &mut f,
        "SELECT '2001-02-03 04:05:06+00:00' AS at, '2001-02-03 04:05:06' AS naive;",
    );
    f.press(key(KeyCode::Char('r')));
    f.assert_sees("(local ");
    f.assert_sees("y ago");
    f.assert_sees("· no zone)");
}

#[test]
fn json_keys_become_columns_of_a_new_result_tab() {
    let mut f = Fixture::new("grid-json");
    grid_of(
        &mut f,
        "SELECT 1 AS id, '{\"name\": \"Ana\", \"age\": 30}' AS doc \
         UNION ALL SELECT 2, '{\"name\": \"Bo\", \"city\": \"Rio\"}';",
    );
    f.press(key(KeyCode::Right));
    f.press(shift(KeyCode::Char('J')));
    f.assert_sees(&text::json_expanded(3, 2, false));
    f.assert_sees("doc.name");
    f.assert_sees("doc.city");
    f.press(key(KeyCode::Left));
    f.press(shift(KeyCode::Char('J')));
    f.assert_sees(text::JSON_NO_OBJECT);
}

#[test]
fn j_on_an_expanded_object_column_expands_its_keys_again() {
    let mut f = Fixture::new("grid-json-nested");
    grid_of(
        &mut f,
        "SELECT '{\"name\": \"Ana\", \"address\": {\"city\": \"Rio\", \"zip\": 123}}' AS doc;",
    );
    f.press(shift(KeyCode::Char('J')));
    f.assert_sees(&text::json_expanded(2, 1, false));
    // The new tab has doc, doc.name, and doc.address: go to doc.address.
    f.press(key(KeyCode::Right));
    f.press(key(KeyCode::Right));
    f.press(shift(KeyCode::Char('J')));
    f.assert_sees(&text::json_expanded(2, 1, false));
    let result = &f.app.console().results[f.app.console().active];
    assert_eq!(
        result.table.columns[3..],
        ["doc.address.city", "doc.address.zip"]
    );
    // The keys of doc are already columns, so doc does not expand again.
    f.press(key(KeyCode::Home));
    f.press(shift(KeyCode::Char('J')));
    f.assert_sees(text::JSON_NO_OBJECT);
}
