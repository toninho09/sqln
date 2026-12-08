//! Builds the series of a chart from the loaded rows, a few rows at a time, so the
//! interface keeps answering. The points take a charge in the shared budget, which ends
//! with the data.

use super::{ChartKind, ChartSpec, MAX_SERIES, number, parse_time};
use crate::grid::{Budget, ResultTable, Value, printable};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

/// The rows between two checks of the deadline.
const ROWS_PER_CHECK: usize = 256;
/// The points of one budget reservation.
const POINTS_PER_CHARGE: usize = 4096;
/// The most buckets of a volume chart.
const MAX_BUCKETS: f64 = 120.0;
/// The bucket widths of a volume chart, in seconds.
const BUCKET_WIDTHS: [f64; 22] = [
    1.0,
    2.0,
    5.0,
    10.0,
    15.0,
    30.0,
    60.0,
    120.0,
    300.0,
    600.0,
    900.0,
    1800.0,
    3600.0,
    7200.0,
    10_800.0,
    21_600.0,
    43_200.0,
    86_400.0,
    172_800.0,
    604_800.0,
    2_592_000.0,
    31_536_000.0,
];

/// The memory of the points in the shared budget. The charge ends with its owner.
#[derive(Debug, Default)]
struct Charge {
    budget: Option<Arc<Budget>>,
    bytes: usize,
}

impl Charge {
    fn add(&mut self, budget: &Arc<Budget>, bytes: usize) -> bool {
        if !budget.reserve_bytes(bytes) {
            return false;
        }
        self.budget = Some(budget.clone());
        self.bytes += bytes;
        true
    }
}

impl Drop for Charge {
    fn drop(&mut self) {
        if let Some(budget) = &self.budget {
            budget.release(self.bytes);
        }
    }
}

/// One line of a chart: its name and its points in X order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    pub name: String,
    pub points: Vec<(f64, f64)>,
    /// The largest value, which ranks the series.
    pub max: f64,
}

impl Series {
    /// The point nearest to an X value, by binary search.
    pub fn nearest(&self, x: f64) -> Option<(f64, f64)> {
        let index = self.points.partition_point(|(at, _)| *at < x);
        let after = self.points.get(index);
        let before = index
            .checked_sub(1)
            .and_then(|index| self.points.get(index));
        match (before, after) {
            (Some(before), Some(after)) => Some(if x - before.0 <= after.0 - x {
                *before
            } else {
                *after
            }),
            (Some(point), None) | (None, Some(point)) => Some(*point),
            (None, None) => None,
        }
    }

    /// The points to draw in `buckets` equal parts of the X range: the first, the lowest,
    /// the highest, and the last point of each part, so a peak stays visible.
    pub fn reduced(&self, min: f64, max: f64, buckets: usize) -> Vec<(f64, f64)> {
        if self.points.len() <= buckets.saturating_mul(4) || max <= min || buckets == 0 {
            return self.points.clone();
        }
        let width = (max - min) / buckets as f64;
        let mut out = Vec::with_capacity(buckets * 4);
        let mut start = 0;
        while start < self.points.len() {
            let bucket = ((self.points[start].0 - min) / width).floor();
            let end = start
                + self.points[start..]
                    .iter()
                    .position(|(x, _)| ((x - min) / width).floor() != bucket)
                    .unwrap_or(self.points.len() - start);
            let part = &self.points[start..end];
            let low = part.iter().copied().fold(
                part[0],
                |low, point| {
                    if point.1 < low.1 { point } else { low }
                },
            );
            let high =
                part.iter().copied().fold(
                    part[0],
                    |high, point| {
                        if point.1 > high.1 { point } else { high }
                    },
                );
            let mut picked = [part[0], low, high, part[part.len() - 1]];
            picked.sort_by(|left, right| left.0.total_cmp(&right.0));
            for point in picked {
                if out.last() != Some(&point) {
                    out.push(point);
                }
            }
            start = end;
        }
        out
    }
}

/// One bar of a bar chart.
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub label: String,
    pub value: f64,
}

/// The series of a chart, ready to draw.
#[derive(Debug, Default)]
pub struct ChartData {
    pub kind: ChartKind,
    /// The drawn series, at most [`MAX_SERIES`], in the order of their first row.
    pub series: Vec<Series>,
    /// The bars of a bar chart, in row order.
    pub bars: Vec<Bar>,
    /// The series that the chart does not draw, past [`MAX_SERIES`].
    pub hidden: usize,
    /// The rows without a valid X or value, such as `NaN` or text.
    pub skipped: usize,
    /// The loaded rows that the chart read.
    pub rows: usize,
    /// True when X holds times in seconds since 1970.
    pub time: bool,
    /// The X range of the drawn series.
    pub x: (f64, f64),
    /// The value range of the drawn series. It holds zero for bars and volumes.
    pub y: (f64, f64),
    /// The width of a volume bucket in seconds.
    pub bucket: f64,
    charge: Charge,
}

impl ChartData {
    /// True when the chart has nothing to draw.
    pub fn is_empty(&self) -> bool {
        self.series.iter().all(|series| series.points.is_empty()) && self.bars.is_empty()
    }
}

/// A chart that reads the rows of a table in steps.
#[derive(Debug)]
pub struct ChartBuild {
    pub spec: ChartSpec,
    generation: u64,
    row: usize,
    /// True when X holds times, known from the first X value.
    time: Option<bool>,
    keys: HashMap<String, usize>,
    /// The names of the series columns, in the order of `spec.series`.
    names: Vec<String>,
    data: ChartData,
    points: usize,
    result: Option<Result<(), String>>,
}

impl ChartBuild {
    pub fn new(spec: ChartSpec, table: &ResultTable) -> Self {
        Self {
            data: ChartData {
                kind: spec.kind,
                ..ChartData::default()
            },
            names: spec
                .series
                .iter()
                .map(|&column| printable(table.columns.get(column).map_or("", String::as_str)))
                .collect(),
            spec,
            generation: table.generation,
            row: 0,
            time: None,
            keys: HashMap::new(),
            points: 0,
            result: None,
        }
    }

    /// True when the build read a different version of the rows. A new build starts.
    pub fn is_stale(&self, table: &ResultTable) -> bool {
        self.generation != table.generation
    }

    /// True when the build has rows to read.
    pub fn has_work(&self) -> bool {
        self.result.is_none()
    }

    /// The finished data, or the reason that the chart failed.
    pub fn result(&self) -> Option<Result<&ChartData, &str>> {
        self.result.as_ref().map(|result| match result {
            Ok(()) => Ok(&self.data),
            Err(reason) => Err(reason.as_str()),
        })
    }

    /// Reads rows until the deadline. Returns true when the build is finished.
    pub fn step(&mut self, table: &ResultTable, budget: &Arc<Budget>, deadline: Instant) -> bool {
        if self.result.is_some() {
            return true;
        }
        if self.is_stale(table) {
            *self = Self::new(self.spec.clone(), table);
        }
        while self.row < table.rows.len() {
            let end = (self.row + ROWS_PER_CHECK).min(table.rows.len());
            for index in self.row..end {
                if let Err(reason) = self.read_row(table, index, budget) {
                    self.result = Some(Err(reason.to_owned()));
                    return true;
                }
            }
            self.row = end;
            if Instant::now() >= deadline && self.row < table.rows.len() {
                return false;
            }
        }
        self.data.rows = table.rows.len();
        self.finish();
        self.result = Some(Ok(()));
        true
    }

    fn read_row(
        &mut self,
        table: &ResultTable,
        index: usize,
        budget: &Arc<Budget>,
    ) -> Result<(), &'static str> {
        let row = &table.rows[index];
        let cells: Vec<Value<'_>> = row.cells().collect();
        let cell = |column: usize| cells.get(column).copied().unwrap_or(Value::Null);
        let key = self.series_key(&cell);
        match self.spec.kind {
            ChartKind::Bar => {
                let Some(value) = self.spec.ys.first().and_then(|&y| number(cell(y))) else {
                    self.data.skipped += 1;
                    return Ok(());
                };
                let label = match self.spec.x {
                    Some(x) => text_of(cell(x)),
                    None if !key.is_empty() => key,
                    None => crate::text::chart_row(index),
                };
                if !self.charge(budget, label.len() + size_of::<Bar>()) {
                    return Err(crate::text::CHART_BUDGET);
                }
                self.data.bars.push(Bar { label, value });
            }
            ChartKind::Line | ChartKind::Volume => {
                let Some(x) = self.spec.x.and_then(|x| self.x_of(cell(x))) else {
                    self.data.skipped += 1;
                    return Ok(());
                };
                if self.spec.kind == ChartKind::Volume {
                    return self.push(key, (x, 1.0), budget);
                }
                let mut any = false;
                for &y in &self.spec.ys.clone() {
                    let Some(value) = number(cell(y)) else {
                        continue;
                    };
                    any = true;
                    let name = match (self.spec.ys.len(), key.is_empty()) {
                        (1, true) => printable(table.columns.get(y).map_or("", String::as_str)),
                        (1, false) => key.clone(),
                        (_, true) => printable(table.columns.get(y).map_or("", String::as_str)),
                        (_, false) => format!(
                            "{key} {}",
                            printable(table.columns.get(y).map_or("", String::as_str))
                        ),
                    };
                    self.push(name, (x, value), budget)?;
                }
                if !any {
                    self.data.skipped += 1;
                }
            }
        }
        Ok(())
    }

    fn push(
        &mut self,
        name: String,
        point: (f64, f64),
        budget: &Arc<Budget>,
    ) -> Result<(), &'static str> {
        let index = match self.keys.get(&name) {
            Some(&index) => index,
            None => {
                if !self.charge(budget, name.len() * 2 + size_of::<Series>()) {
                    return Err(crate::text::CHART_BUDGET);
                }
                let index = self.data.series.len();
                self.keys.insert(name.clone(), index);
                self.data.series.push(Series {
                    name,
                    points: Vec::new(),
                    max: f64::MIN,
                });
                index
            }
        };
        if self.points.is_multiple_of(POINTS_PER_CHARGE)
            && !self.charge(budget, POINTS_PER_CHARGE * size_of::<(f64, f64)>())
        {
            return Err(crate::text::CHART_BUDGET);
        }
        self.points += 1;
        let series = &mut self.data.series[index];
        series.max = series.max.max(point.1);
        series.points.push(point);
        Ok(())
    }

    fn charge(&mut self, budget: &Arc<Budget>, bytes: usize) -> bool {
        self.data.charge.add(budget, bytes)
    }

    /// The X value of a cell. The first X value decides between a time and a number.
    fn x_of(&mut self, value: Value<'_>) -> Option<f64> {
        let time = *self.time.get_or_insert_with(|| match value {
            Value::Text(text) => parse_time(text).is_some(),
            _ => false,
        });
        self.data.time = time;
        match (time, value) {
            (true, Value::Text(text)) => parse_time(text),
            (false, value) => number(value),
            _ => None,
        }
    }

    /// The name of the series of a row: the metric name with its labels, or the labels
    /// alone when the result has no metric column.
    fn series_key<'a>(&self, cell: &impl Fn(usize) -> Value<'a>) -> String {
        if self.spec.series.is_empty() {
            return String::new();
        }
        let mut name = String::new();
        let mut labels = Vec::new();
        for &column in &self.spec.series {
            let value = cell(column);
            if matches!(value, Value::Null) {
                continue;
            }
            let text = text_of(value);
            // The column names are not in the row; the build keeps their order.
            labels.push((column, text));
        }
        let mut parts = Vec::new();
        for (column, text) in labels {
            if Some(column) == self.metric_column() {
                name = text;
            } else {
                parts.push(format!("{}=\"{text}\"", self.label_name(column)));
            }
        }
        // A result without a metric names a series by its labels alone: empty braces
        // would show a metric name the result does not have.
        match (name.is_empty(), parts.is_empty()) {
            (_, true) => name,
            (true, false) => parts.join(", "),
            (_, false) => format!("{name}{{{}}}", parts.join(", ")),
        }
    }

    fn metric_column(&self) -> Option<usize> {
        self.names
            .iter()
            .position(|name| name == "__name__")
            .and_then(|index| self.spec.series.get(index).copied())
    }

    fn label_name(&self, column: usize) -> &str {
        self.spec
            .series
            .iter()
            .position(|&series| series == column)
            .and_then(|index| self.names.get(index))
            .map_or("", String::as_str)
    }

    /// Sorts the points, keeps the largest series, and finds the ranges.
    fn finish(&mut self) {
        let data = &mut self.data;
        if data.kind == ChartKind::Volume {
            volume(data);
        }
        for series in &mut data.series {
            series
                .points
                .sort_by(|left, right| left.0.total_cmp(&right.0));
        }
        if data.series.len() > MAX_SERIES {
            let mut ranked: Vec<usize> = (0..data.series.len()).collect();
            ranked
                .sort_by(|&left, &right| data.series[right].max.total_cmp(&data.series[left].max));
            ranked.truncate(MAX_SERIES);
            ranked.sort_unstable();
            data.hidden = data.series.len() - MAX_SERIES;
            let mut kept = Vec::with_capacity(MAX_SERIES);
            for (index, series) in std::mem::take(&mut data.series).into_iter().enumerate() {
                if ranked.binary_search(&index).is_ok() {
                    kept.push(series);
                }
            }
            data.series = kept;
        }
        let points = data.series.iter().flat_map(|series| series.points.iter());
        let (mut x, mut y) = ((f64::MAX, f64::MIN), (f64::MAX, f64::MIN));
        for &(at, value) in points {
            x = (x.0.min(at), x.1.max(at));
            y = (y.0.min(value), y.1.max(value));
        }
        for bar in &data.bars {
            y = (y.0.min(bar.value), y.1.max(bar.value));
        }
        if x.0 > x.1 {
            x = (0.0, 0.0);
        }
        if y.0 > y.1 {
            y = (0.0, 0.0);
        }
        if matches!(data.kind, ChartKind::Bar | ChartKind::Volume) {
            y = (y.0.min(0.0), y.1.max(0.0));
        }
        data.x = x;
        data.y = y;
    }
}

/// Turns the times of each series into counts per bucket.
fn volume(data: &mut ChartData) {
    let times = data
        .series
        .iter()
        .flat_map(|series| series.points.iter().map(|point| point.0));
    let (min, max) = times.fold((f64::MAX, f64::MIN), |(min, max), at| {
        (min.min(at), max.max(at))
    });
    if min > max {
        return;
    }
    let span = max - min;
    let width = BUCKET_WIDTHS
        .iter()
        .copied()
        .find(|width| span / width <= MAX_BUCKETS)
        .unwrap_or(BUCKET_WIDTHS[BUCKET_WIDTHS.len() - 1]);
    data.bucket = width;
    let start = (min / width).floor() * width;
    for series in &mut data.series {
        let mut counts: Vec<(f64, f64)> = Vec::new();
        series
            .points
            .sort_by(|left, right| left.0.total_cmp(&right.0));
        for &(at, _) in &series.points {
            let bucket = start + ((at - start) / width).floor() * width;
            match counts.last_mut() {
                Some(last) if last.0 == bucket => last.1 += 1.0,
                _ => counts.push((bucket, 1.0)),
            }
        }
        series.max = counts.iter().map(|point| point.1).fold(0.0, f64::max);
        series.points = counts;
    }
}

/// The text of a cell for a label.
fn text_of(value: Value<'_>) -> String {
    match value {
        Value::Null => String::new(),
        Value::Text(text) | Value::Number(text) => printable(text),
        Value::Binary(bytes) => bytes.text().map(printable).unwrap_or_default(),
    }
}
