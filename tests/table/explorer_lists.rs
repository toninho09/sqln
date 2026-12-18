//! Long lists and long names of the explorer: the row of more items, the cut name, and
//! the full name in the status line.

use super::*;

/// The tree of one SQLite file with the tables `t000` to `t{count - 1}` and the given
/// extra tables.
fn tree_with_tables(name: &str, count: usize, extra: &[&str]) -> Fixture {
    let tables = (0..count).map(|index| format!("t{index:03}"));
    let setup: String = tables
        .chain(extra.iter().map(|&name| name.to_owned()))
        .map(|table| format!("CREATE TABLE {table}(id INTEGER);"))
        .collect();
    let mut f = Fixture::sqlite(name, &setup, Settings::default());
    f.prefix('h');
    f.code(KeyCode::Right);
    f.pump_until(|f| f.app.connections()[0].catalog().is_some());
    // The cursor goes to the schema `main` and opens it.
    press_down(&mut f, 2);
    f.code(KeyCode::Right);
    f
}

/// Returns the column and the row of the first cell that shows `text`.
fn place(f: &mut Fixture, text: &str) -> (u16, u16) {
    let screen = f.screen();
    for (y, line) in screen.lines().enumerate() {
        if let Some(byte) = line.find(text) {
            return (line[..byte].chars().count() as u16, y as u16);
        }
    }
    panic!("{text:?} is not on the screen:\n{screen}");
}

fn press_down(f: &mut Fixture, times: usize) {
    for _ in 0..times {
        f.code(KeyCode::Down);
    }
}

#[test]
fn enter_on_the_row_of_more_items_shows_the_next_items() {
    let mut f = tree_with_tables("explorer-more-enter", 55, &[]);
    // The schema shows the count of the items that show and of all its items.
    f.assert_sees("main (50 of 55)");
    press_down(&mut f, 60);
    f.assert_sees("… 5 more");
    f.assert_not_sees("t050");
    f.code(KeyCode::Enter);
    // The cursor is on the first new item, `t050`.
    f.assert_sees("t050");
    press_down(&mut f, 10);
    f.assert_sees("t054");
    f.assert_not_sees("… 5 more");
    let screen = f.screen();
    let status = screen.lines().rev().nth(1).unwrap_or_default();
    assert!(status.contains("EXPLORER"), "{screen}");
}

#[test]
fn a_click_on_the_row_of_more_items_shows_the_next_items() {
    let mut f = tree_with_tables("explorer-more-click", 105, &[]);
    press_down(&mut f, 60);
    let (column, row) = place(&mut f, "… 55 more");
    f.click(column, row);
    press_down(&mut f, 60);
    f.assert_sees("… 5 more");
}

#[test]
fn a_cut_name_ends_with_a_mark_and_the_status_line_shows_it_in_full() {
    let long = "a_table_with_a_very_long_name_for_the_tree";
    let mut f = tree_with_tables("explorer-long-name", 0, &[long]);
    f.assert_not_sees(long);
    f.assert_sees("▸ a_table_with_a_v…");
    press_down(&mut f, 1);
    let screen = f.screen();
    let status = screen.lines().rev().nth(1).unwrap_or_default();
    assert!(status.trim_start().starts_with("EXPLORER"), "{screen}");
    assert!(status.contains(long), "{screen}");

    // A short name keeps the normal status line.
    f.code(KeyCode::Up);
    let screen = f.screen();
    let status = screen.lines().rev().nth(1).unwrap_or_default();
    assert!(!status.contains(long), "{screen}");
}
