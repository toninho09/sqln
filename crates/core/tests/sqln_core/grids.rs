use sqln_core::input::{Action, Grid, Region};

/// The grid actions that some grids do not have, with the grids that have them: the
/// results of a console, a table tab, and a compare tab.
const LIMITED: &[(Action, [bool; 3])] = &[
    (Action::GridCloseResult, [true, false, false]),
    (Action::GridComparePrevious, [true, false, false]),
    (Action::GridCompareConnection, [true, false, false]),
    (Action::GridView, [true, false, false]),
    (Action::ChartColumns, [true, false, false]),
    (Action::ChartKind, [true, false, false]),
    (Action::ChartShowAll, [true, false, false]),
    (Action::ChartServerCount, [true, false, false]),
    (Action::GridPreviousResult, [true, true, false]),
    (Action::GridNextResult, [true, true, false]),
    (Action::GridImport, [true, true, false]),
    (Action::GridApply, [false, true, false]),
    (Action::GridClearFilters, [false, true, false]),
    // The filter fields exist in the table and in a Prometheus result of the console.
    (Action::GridFocusFilter, [true, true, false]),
    (Action::GridFocusOrder, [true, true, false]),
    (Action::GridSortColumn, [false, true, false]),
    (Action::GridLoadMore, [false, true, false]),
    (Action::GridCountRows, [false, true, false]),
    (Action::GridEditCell, [false, true, false]),
    (Action::GridSetNull, [false, true, false]),
    (Action::GridNewRow, [false, true, false]),
    (Action::GridDeleteRow, [false, true, false]),
    (Action::GridRevertCell, [false, true, false]),
    (Action::GridPaste, [false, true, false]),
    (Action::GridReviewEdits, [false, true, false]),
    (Action::GridSaveEdits, [false, true, false]),
    (Action::GridDiscardEdits, [false, true, false]),
    (Action::GridStructure, [false, true, false]),
    (Action::GridFollowKey, [false, true, false]),
    (Action::GridPeekKey, [false, true, false]),
    (Action::GridFilterValue, [false, true, false]),
    (Action::GridExcludeValue, [false, true, false]),
    (Action::GridCancelQuery, [false, true, false]),
    (Action::GridEndSession, [false, true, false]),
    (Action::GridReload, [false, true, true]),
    (Action::GridFreezeColumns, [true, true, false]),
    (Action::GridHideColumn, [true, true, false]),
    (Action::GridShowColumns, [true, true, false]),
    (Action::GridMoveColumnLeft, [true, true, false]),
    (Action::GridMoveColumnRight, [true, true, false]),
    (Action::GridExpandJson, [true, true, false]),
    (Action::CompareScript, [false, false, true]),
    (Action::CompareCopy, [false, false, true]),
];

#[test]
fn each_grid_has_its_actions() {
    for action in Action::in_region(Region::Grid) {
        let expected = LIMITED
            .iter()
            .find(|(item, _)| *item == action)
            .map_or([true; 3], |(_, grids)| *grids);
        let found = [Grid::Console, Grid::Table, Grid::Compare].map(|grid| action.on_grid(grid));
        assert_eq!(found, expected, "{action:?}");
    }
}

#[test]
fn an_action_outside_the_grid_has_no_grid_limit() {
    for region in [Region::Global, Region::Editor, Region::Navigator] {
        for action in Action::in_region(region) {
            for grid in [Grid::Console, Grid::Table, Grid::Compare] {
                assert!(action.on_grid(grid), "{action:?}");
            }
        }
    }
}
