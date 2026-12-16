//! The chart view of a result: which columns it draws, and the series that it reads
//! from the loaded rows. The model does not depend on the interface.
//!
//! A connector can give a [`ChartHint`] with its columns, such as the samples of a
//! Prometheus range query. Without a hint, [`ChartSpec::detect`] reads the columns and the
//! first rows of a SQL result.

mod axis;
mod build;
pub mod svg;

pub use axis::{parse_time, time_label, time_labels, time_text, value_label};
pub use build::{Bar, ChartBuild, ChartData, Series};

use crate::grid::{ResultTable, Value};

/// The most series that a chart draws. The others count as hidden.
pub const MAX_SERIES: usize = 12;
/// The most value columns that a detected chart draws.
const MAX_VALUES: usize = 6;
/// The rows that the detection reads to choose the columns.
const SAMPLE_ROWS: usize = 200;
/// The most distinct values of a text column that splits the series.
const MAX_SERIES_VALUES: usize = 24;
/// The names of a log label that splits the volume of a log query, in order.
const LEVEL_LABELS: [&str; 3] = ["level", "detected_level", "severity"];

/// What a connector knows about the shape of its result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChartHint {
    /// Samples of a time series: one row per sample.
    Series {
        time: usize,
        value: usize,
        /// The label columns that name a series.
        labels: Vec<usize>,
        /// True for one sample per series at one time, such as a Prometheus vector.
        instant: bool,
    },
    /// Events with a time, such as log lines. The chart counts them by time.
    Events { time: usize },
}

impl ChartHint {
    /// True when the chart is the first view of the result: a series over time.
    pub fn opens_chart(&self) -> bool {
        matches!(self, Self::Series { instant: false, .. })
    }
}

/// The form of the chart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChartKind {
    /// One line per series over a time or numeric X axis.
    #[default]
    Line,
    /// One bar per row or per series.
    Bar,
    /// The count of rows in each time bucket.
    Volume,
}

/// The columns that a chart draws.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChartSpec {
    pub kind: ChartKind,
    /// The X column: a time or a number for a line, a time for a volume, and the name of
    /// each bar for a bar chart. `None` names each bar by its series or its row.
    pub x: Option<usize>,
    /// The value columns. A volume has none.
    pub ys: Vec<usize>,
    /// The columns whose values name a series.
    pub series: Vec<usize>,
}

/// What the detection learns of one column from the first rows.
#[derive(Clone, Copy, Debug, Default)]
struct Column {
    values: usize,
    times: usize,
    numbers: usize,
    texts: usize,
    distinct: usize,
}

impl Column {
    fn is_time(&self) -> bool {
        self.values > 0 && self.times == self.values
    }

    fn is_number(&self) -> bool {
        self.values > 0 && self.numbers == self.values
    }

    fn splits_series(&self) -> bool {
        self.texts > 0
            && self.texts + self.numbers == self.values
            && self.distinct <= MAX_SERIES_VALUES
            && !self.is_time()
            && !self.is_number()
    }
}

impl ChartSpec {
    /// Chooses the columns of a chart from the hint of the connector, or from the
    /// columns and the first rows of the result. The error explains why no chart fits.
    pub fn detect(table: &ResultTable, hint: Option<&ChartHint>) -> Result<Self, &'static str> {
        match hint {
            Some(ChartHint::Series {
                time,
                value,
                labels,
                instant,
            }) => Ok(Self {
                kind: if *instant {
                    ChartKind::Bar
                } else {
                    ChartKind::Line
                },
                x: (!instant).then_some(*time),
                ys: vec![*value],
                series: labels.clone(),
            }),
            Some(ChartHint::Events { time }) => {
                let level = LEVEL_LABELS
                    .iter()
                    .find_map(|name| table.columns.iter().position(|column| column == name));
                Ok(Self {
                    kind: ChartKind::Volume,
                    x: Some(*time),
                    ys: Vec::new(),
                    series: level.into_iter().collect(),
                })
            }
            None => Self::detect_columns(table),
        }
    }

    fn detect_columns(table: &ResultTable) -> Result<Self, &'static str> {
        if table.columns.is_empty() {
            return Err(crate::text::CHART_NO_COLUMNS);
        }
        let columns = sample(table);
        let time = columns.iter().position(Column::is_time);
        let numbers: Vec<usize> = (0..columns.len())
            .filter(|&index| columns[index].is_number() && Some(index) != time)
            .collect();
        if numbers.is_empty() {
            return Err(crate::text::CHART_NO_NUMBERS);
        }
        let texts: Vec<usize> = (0..columns.len())
            .filter(|&index| Some(index) != time && !numbers.contains(&index))
            .collect();
        let series: Vec<usize> = texts
            .iter()
            .copied()
            .filter(|&index| columns[index].splits_series())
            .collect();
        if let Some(time) = time {
            return Ok(Self {
                kind: ChartKind::Line,
                x: Some(time),
                ys: numbers.into_iter().take(MAX_VALUES).collect(),
                series,
            });
        }
        // Without a time, a text column names the bars, and two numbers draw a line.
        if let Some(&name) = texts.first() {
            return Ok(Self {
                kind: ChartKind::Bar,
                x: Some(name),
                ys: vec![numbers[0]],
                series: Vec::new(),
            });
        }
        if numbers.len() >= 2 {
            return Ok(Self {
                kind: ChartKind::Line,
                x: Some(numbers[0]),
                ys: numbers[1..].iter().copied().take(MAX_VALUES).collect(),
                series: Vec::new(),
            });
        }
        Ok(Self {
            kind: ChartKind::Bar,
            x: None,
            ys: numbers,
            series: Vec::new(),
        })
    }

    /// Checks the columns of a spec that the user chose. The error explains the problem.
    pub fn check(&self, table: &ResultTable) -> Result<(), &'static str> {
        let count = table.columns.len();
        let inside = |column: &usize| *column < count;
        if !self.x.iter().all(inside) || !self.ys.iter().all(inside) {
            return Err(crate::text::CHART_NO_COLUMNS);
        }
        if self.kind != ChartKind::Volume && self.ys.is_empty() {
            return Err(crate::text::CHART_NO_NUMBERS);
        }
        if self.kind != ChartKind::Bar && self.x.is_none() {
            return Err(crate::text::CHART_NO_X);
        }
        Ok(())
    }
}

/// Reads the first rows to learn the type of each column.
fn sample(table: &ResultTable) -> Vec<Column> {
    let mut columns = vec![Column::default(); table.columns.len()];
    let mut seen: Vec<Vec<&str>> = vec![Vec::new(); table.columns.len()];
    for row in table.rows.iter().take(SAMPLE_ROWS) {
        for (index, value) in row.cells().enumerate().take(columns.len()) {
            let column = &mut columns[index];
            let text = match value {
                Value::Null | Value::Binary(_) => continue,
                Value::Number(text) => {
                    column.numbers += 1;
                    text
                }
                Value::Text(text) => {
                    column.texts += 1;
                    if parse_time(text).is_some() {
                        column.times += 1;
                    }
                    text
                }
            };
            column.values += 1;
            let distinct = &mut seen[index];
            if distinct.len() <= MAX_SERIES_VALUES && !distinct.contains(&text) {
                distinct.push(text);
            }
            column.distinct = distinct.len();
        }
    }
    columns
}

/// Reads a finite number from a value. A text value counts when it is a number.
pub fn number(value: Value<'_>) -> Option<f64> {
    match value {
        Value::Number(text) | Value::Text(text) => text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite()),
        Value::Null | Value::Binary(_) => None,
    }
}
