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
pub const CHART_X_NOT_TIME: &str =
    "A volume needs a time X column. Choose a time column, or another chart type.";
pub const CHART_X_TEXT: &str =
    "A line needs a time or a number on X. Choose another X column, or the bar chart.";
pub const CHART_VALUE_TEXT: &str =
    "A value column holds text. Choose number columns, or the Count aggregate.";
pub const CHART_NO_KIND: &str =
    "No other chart type fits these columns. Press B to choose the columns.";
/// The name of the series and of the axis of a count.
pub const CHART_COUNT: &str = "count";

/// The short name of a chart type.
pub fn chart_kind(kind: crate::chart::ChartKind) -> &'static str {
    match kind {
        crate::chart::ChartKind::Line => "Line",
        crate::chart::ChartKind::Bar => "Bars",
        crate::chart::ChartKind::Volume => "Volume",
    }
}

/// The status after a change of the chart type.
pub fn chart_kind_shown(kind: crate::chart::ChartKind) -> String {
    format!("Chart type: {}", chart_kind(kind))
}

pub fn chart_aggregate(aggregate: crate::chart::Aggregate) -> &'static str {
    use crate::chart::Aggregate;
    match aggregate {
        Aggregate::None => "None",
        Aggregate::Sum => "Sum",
        Aggregate::Count => "Count",
        Aggregate::Mean => "Mean",
        Aggregate::Min => "Minimum",
        Aggregate::Max => "Maximum",
    }
}

pub fn chart_bucket_name(bucket: crate::chart::Bucket) -> &'static str {
    use crate::chart::Bucket;
    match bucket {
        Bucket::Auto => "Automatic",
        Bucket::Minute => "Minute",
        Bucket::Hour => "Hour",
        Bucket::Day => "Day",
        Bucket::Week => "Week",
        Bucket::Month => "Month",
    }
}

pub fn chart_order(order: crate::chart::BarOrder) -> &'static str {
    use crate::chart::BarOrder;
    match order {
        BarOrder::Rows => "Row order",
        BarOrder::Value => "Value",
        BarOrder::Label => "Label",
    }
}

pub fn chart_number_format(format: crate::chart::NumberFormat) -> &'static str {
    use crate::chart::NumberFormat;
    match format {
        NumberFormat::ThinSpace => "1 234.5",
        NumberFormat::Comma => "1,234.5",
        NumberFormat::Dot => "1.234,5",
        NumberFormat::Plain => "1234.5",
    }
}

/// The type of a column in the chart panel.
pub fn chart_column_kind(kind: crate::chart::ColumnKind) -> String {
    use crate::chart::ColumnKind;
    match kind {
        ColumnKind::Time => "time".to_owned(),
        ColumnKind::Number => "number".to_owned(),
        ColumnKind::Text { distinct } if distinct > 24 => "text·24+".to_owned(),
        ColumnKind::Text { distinct } => format!("text·{distinct}"),
        ColumnKind::Empty => "empty".to_owned(),
    }
}

/// The title of a chart: the values and the X column, with the aggregate.
pub fn chart_title(
    kind: crate::chart::ChartKind,
    aggregate: crate::chart::Aggregate,
    values: &[String],
    x: &str,
) -> String {
    use crate::chart::{Aggregate, ChartKind};
    let what = match (kind, aggregate) {
        (ChartKind::Volume, _) | (_, Aggregate::Count) => "Count of rows".to_owned(),
        (_, Aggregate::None) => values.join(", "),
        (_, aggregate) => format!("{} of {}", chart_aggregate(aggregate), values.join(", ")),
    };
    if x.is_empty() {
        what
    } else {
        format!("{what} by {x}")
    }
}

pub fn chart_interval_title(title: &str, interval: &str) -> String {
    format!("{title} per {interval}")
}

pub const CHART_PANEL_TITLE: &str = "Chart";
pub const CHART_FIELD_KIND: &str = "Type";
pub const CHART_FIELD_X: &str = "X";
pub const CHART_FIELD_VALUES: &str = "Values";
pub const CHART_FIELD_SERIES: &str = "Series";
pub const CHART_FIELD_AGGREGATE: &str = "Aggregate";
pub const CHART_FIELD_BUCKET: &str = "Interval";
pub const CHART_FIELD_ORDER: &str = "Order";
pub const CHART_X_ROWS: &str = "(row)";
pub const CHART_APPLY: &str = "Apply";
pub const CHART_CANCEL: &str = "Cancel";

pub const CHART_READING: &str = "Reading the rows of the chart…";
pub const CHART_SMALL: &str =
    "The chart needs a larger area. Enlarge the window, or go back to the grid.";
pub const CHART_EXPORT_EMPTY: &str = "The chart has no data to export.";
pub const CHART_EXPORT_HIDDEN: &str = "No series of the chart is visible.";
/// The status after `chartShowAll`.
pub const CHART_ALL_SHOWN: &str = "All series shown";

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

/// The count of the series that the user hid.
pub fn chart_series_hidden(count: usize) -> String {
    format!("{count} hidden")
}

pub fn chart_skipped(count: usize) -> String {
    let noun = if count == 1 { "row" } else { "rows" };
    format!("{count} {noun} without a number skipped")
}

pub fn chart_row(index: usize) -> String {
    format!("row {}", index + 1)
}
