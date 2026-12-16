//! The window of columns that `GridView::keep_visible` keeps around the cursor.

use sqln_core::grid::{COLUMN_GAP, GridView, ResultTable, SORT_ARROW_WIDTH};

/// The window search of the first versions: the range from the left column to the cursor
/// is summed again for each column that leaves. It stays here as the oracle of the one
/// walk back from the cursor that replaced it.
fn keep_visible_before(view: &mut GridView, table: &ResultTable, width: usize) {
    if view.col < view.left {
        view.left = view.col;
    }
    while view.left < view.col {
        let used: usize = (view.left..=view.col)
            .map(|column| table.width(column) + COLUMN_GAP)
            .sum();
        if used <= width {
            break;
        }
        view.left += 1;
    }
}

/// A table with one row and the given column widths. The widths clamp to the limits of
/// the grid, and the oracle reads the clamped widths too.
fn table(widths: &[usize]) -> ResultTable {
    let mut table = ResultTable::new(vec!["x".to_owned(); widths.len()]);
    for (column, width) in widths.iter().enumerate() {
        table.set_width(column, *width);
    }
    table
}

#[test]
fn the_window_of_the_cursor_is_the_one_of_the_range_sum() {
    for columns in [1, 2, 3, 7, 16, 64] {
        for manual in [false, true] {
            let widths: Vec<usize> = (0..columns)
                .map(|column| if manual { 3 + column % 9 } else { column % 5 })
                .collect();
            let table = table(&widths);
            for width in [0, 5, 10, 17, 40, 200] {
                for col in 0..columns {
                    for left in 0..=columns {
                        let start = GridView {
                            col,
                            left,
                            ..GridView::default()
                        };
                        let mut before = start;
                        keep_visible_before(&mut before, &table, width);
                        let mut after = start;
                        after.keep_visible(0, &table, width);
                        assert_eq!(
                            after.left, before.left,
                            "{columns} columns, manual {manual}, width {width}, col {col}, left {left}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn a_jump_far_to_the_right_and_back_keeps_the_cursor_inside_the_window() {
    let columns = 2_000;
    let table = &table(&vec![7; columns]);
    let width = 100;
    let mut view = GridView {
        col: columns - 1,
        ..GridView::default()
    };
    let mut before = view;
    keep_visible_before(&mut before, table, width);
    view.keep_visible(0, table, width);
    assert_eq!(view.left, before.left);
    let used: usize = (view.left..=view.col)
        .map(|column| table.width(column) + COLUMN_GAP)
        .sum();
    assert!(used <= width, "the window fits");
    assert!(
        view.left > 0 && view.left < view.col,
        "the cursor is inside the window, not at its start"
    );

    view.col = 0;
    view.keep_visible(0, table, width);
    assert_eq!(view.left, 0, "a cursor before the window pulls it back");
}

#[test]
fn the_range_bar_refusal_gives_the_reason_of_the_question() {
    use sqln_core::text::{RunRisk, range_needs_question, run_risk};
    let warning = run_risk(&RunRisk {
        production: Some("prod"),
        changes: 1,
        no_where: 0,
        total: 1,
        first: "up",
    });
    assert_eq!(
        range_needs_question(&warning),
        "prod is a production connection. Statements that can change data: 1 of 1. \
         The range bar does not ask. Run the statement from the console."
    );
}

#[test]
fn the_fitting_columns_count_whole_columns_with_their_gap() {
    let table = table(&[10, 10, 10, 10]);
    let mut view = GridView::default();
    assert_eq!(view.fitting_columns(&table, 26), 2);
    assert_eq!(view.fitting_columns(&table, 25), 1);
    // A column wider than the grid counts as one.
    assert_eq!(view.fitting_columns(&table, 5), 1);
    view.left = 3;
    assert_eq!(view.fitting_columns(&table, 100), 1);
    assert_eq!(
        GridView::default().fitting_columns(&ResultTable::new(Vec::new()), 10),
        0
    );
}

#[test]
fn a_scroll_of_the_columns_stops_at_the_last_window_and_keeps_the_cursor_in_it() {
    let table = table(&[10; 8]);
    let mut view = GridView {
        col: 1,
        anchor: Some((0, 0)),
        ..GridView::default()
    };
    // Two columns fit, so the last window starts at column 6.
    view.scroll_columns_to(100, &table, 26);
    assert_eq!((view.left, view.col, view.anchor), (6, 6, None));
    view.keep_visible(1, &table, 26);
    assert_eq!(view.left, 6);

    // A cursor that stays in the window keeps its place and the selection.
    view.anchor = Some((0, 6));
    view.col = 7;
    view.scroll_columns_to(6, &table, 26);
    assert_eq!((view.left, view.col, view.anchor), (6, 7, Some((0, 6))));

    view.scroll_columns_to(0, &table, 26);
    assert_eq!((view.left, view.col, view.anchor), (0, 1, None));
    view.scroll_columns_to(3, &ResultTable::new(Vec::new()), 26);
    assert_eq!(view.left, 0);
}

#[test]
fn the_last_window_starts_where_the_last_columns_fit_the_width() {
    let table = table(&[20, 4, 4, 4, 4, 4]);
    let view = GridView::default();
    // One column fits from the start, so the count of the columns suggests a start at 5.
    assert_eq!(view.fitting_columns(&table, 26), 1);
    // Three narrow columns and their gaps fit, with the wide column out of the window.
    assert_eq!(view.last_window_start(&table, 26), 3);
    assert_eq!(view.last_window_start(&ResultTable::new(Vec::new()), 26), 0);
}

#[test]
fn the_sorted_column_is_wider_by_the_arrow_unless_the_user_set_its_width() {
    let mut table = ResultTable::new(vec!["name".into()]);
    let natural = table.width(0);
    table.set_sorted(Some(0));
    assert_eq!(table.width(0), natural + SORT_ARROW_WIDTH);
    table.set_width(0, 6);
    assert_eq!(table.width(0), 6, "a width that the user sets stays");
    let mut table = ResultTable::new(vec!["name".into()]);
    table.set_sorted(Some(0));
    table.set_sorted(None);
    assert_eq!(table.width(0), natural);
}
