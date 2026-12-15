//! The text of the chart view of a result.

pub const CHART_NO_COLUMNS: &str =
    "No chart: the chosen columns are not in the result. Choose the chart columns again.";
pub const CHART_NO_NUMBERS: &str =
    "No chart: the result has no numeric column. Choose the chart columns, or go back to the grid.";
pub const CHART_NO_X: &str =
    "No chart: a line or a volume needs an X column. Choose the chart columns.";
pub const CHART_BUDGET: &str = "No chart: the points exceed the memory limit. Read fewer rows, or raise the memory limit in Settings.";
pub const CHART_EMPTY: &str = "No chart: no row has a valid X and a number. Choose the chart columns, or go back to the grid.";
pub const CHART_COUNT_UNAVAILABLE: &str =
    "Count on the server needs the count chart of a Loki log result: press V on a log result.";
pub const CHART_UNAVAILABLE: &str =
    "No chart for this tab. Open a result tab with columns; a plan and Messages have no chart.";
pub const CHART_STALE: &str = "The columns of the result changed. Choose the chart columns again.";
pub const CHART_PICK_KIND: &str = "Chart type";
pub const CHART_PICK_X: &str = "Choose the X column";
pub const CHART_PICK_ROWS: &str = "(one bar per row)";
pub const CHART_PICK_VALUES: &str = "Value columns: Enter toggles; first row goes on";
pub const CHART_PICK_SERIES: &str = "Series columns: Enter toggles; first row shows the chart";
pub const CHART_PICK_DONE: &str = "Go on with the checked columns";
pub const CHART_PICK_NO_VALUE: &str = "Check at least one value column.";

/// The name of a chart type in the list.
pub fn chart_kind(kind: crate::chart::ChartKind) -> &'static str {
    match kind {
        crate::chart::ChartKind::Line => "Line over time or a number",
        crate::chart::ChartKind::Volume => "Count of rows over time",
        crate::chart::ChartKind::Bar => "Bars",
    }
}

pub const CHART_READING: &str = "Reading the rows of the chart…";
pub const CHART_SMALL: &str =
    "The chart needs a larger area. Enlarge the window, or go back to the grid.";
pub const CHART_EXPORT_EMPTY: &str = "The chart has no data to export.";
pub const CHART_EXPORT_HIDDEN: &str = "No series of the chart is visible.";

/// The count of series, bars, or levels of a chart.
pub fn chart_count(kind: crate::chart::ChartKind, count: usize) -> String {
    let noun = match (kind, count) {
        (crate::chart::ChartKind::Bar, 1) => "bar",
        (crate::chart::ChartKind::Bar, _) => "bars",
        _ => "series",
    };
    format!("{count} {noun}")
}

pub fn chart_bucket(width: &str) -> String {
    format!("counts per {width}")
}

pub fn chart_hidden(count: usize) -> String {
    format!("{count} more series not drawn")
}

pub fn chart_skipped(count: usize) -> String {
    let noun = if count == 1 { "row" } else { "rows" };
    format!("{count} {noun} without a number skipped")
}

pub fn chart_row(index: usize) -> String {
    format!("row {}", index + 1)
}
