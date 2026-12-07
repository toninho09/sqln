//! The window of columns that `GridView::keep_visible` keeps around the cursor.

use sqln_core::grid::{COLUMN_GAP, GridView, ResultTable};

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
