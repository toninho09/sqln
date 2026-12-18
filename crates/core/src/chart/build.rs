//! Builds the series of a chart from the loaded rows, a few rows at a time, so the
//! interface keeps answering. The points take a charge in the shared budget, which ends
//! with the data.

use super::axis::{auto_bucket, bucket_label, bucket_start, bucket_width, span_text};
use super::{Aggregate, BarOrder, Bucket, ChartKind, ChartSpec, MAX_SERIES, number, parse_time};
use crate::grid::{Budget, ResultTable, Value, printable};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

/// The rows between two checks of the deadline.
const ROWS_PER_CHECK: usize = 256;
/// The points of one budget reservation.
const POINTS_PER_CHARGE: usize = 4096;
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
    /// The place of its series in [`ChartData::bar_series`].
    pub series: usize,
}

/// The series of a chart, ready to draw.
#[derive(Debug, Default)]
pub struct ChartData {
    pub kind: ChartKind,
    /// The drawn series, at most [`MAX_SERIES`], in the order of their first row.
    pub series: Vec<Series>,
    /// The bars of a bar chart, in their order. With more than one series, the bars of
    /// one label follow each other.
    pub bars: Vec<Bar>,
    /// The names of the series of the bars: a value column, a series key, or both.
    pub bar_series: Vec<String>,
    /// The title of the chart: the values, the X column, the aggregate, and the interval.
    pub title: String,
    /// The name of the X axis.
    pub x_title: String,
    /// The name of the value axis.
    pub y_title: String,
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
    /// The width of a volume bucket, or of the interval of an aggregate, in seconds.
    pub bucket: f64,
    /// The start of the first interval of an aggregate over a time X.
    pub first: Option<f64>,
    charge: Charge,
}

impl ChartData {
    /// True when the chart has nothing to draw.
    pub fn is_empty(&self) -> bool {
        self.series.iter().all(|series| series.points.is_empty()) && self.bars.is_empty()
    }

    /// The text of the first interval of an aggregate over a time X, such as
    /// `2026-12-07 (Mon)`. `bucket` is the interval of the chart.
    pub fn first_interval(&self, bucket: Bucket) -> Option<String> {
        self.first
            .map(|start| super::axis::bucket_example(start, bucket, self.bucket))
    }

    /// The places of the bars whose series `hidden` does not hide, in their order.
    pub fn shown_bars(&self, hidden: &[bool]) -> Vec<usize> {
        self.bars
            .iter()
            .enumerate()
            .filter(|(_, bar)| !hidden.get(bar.series).copied().unwrap_or(false))
            .map(|(index, _)| index)
            .collect()
    }

    /// The value range of the bars at the places `shown`. It holds zero.
    pub fn bar_range(&self, shown: &[usize]) -> (f64, f64) {
        shown
            .iter()
            .filter_map(|&index| self.bars.get(index))
            .fold((0.0, 0.0), |(low, high), bar| {
                (bar.value.min(low), bar.value.max(high))
            })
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
    /// The place of each name in `data.bar_series`.
    bar_keys: HashMap<String, usize>,
    /// The time of the X of each bar, for the interval of an aggregate.
    bar_times: Vec<Option<f64>>,
    /// The names of the series columns, in the order of `spec.series`.
    names: Vec<String>,
    data: ChartData,
    points: usize,
    result: Option<Result<(), String>>,
}

impl ChartBuild {
    pub fn new(spec: ChartSpec, table: &ResultTable) -> Self {
        let name = |column: usize| printable(table.columns.get(column).map_or("", String::as_str));
        let x_title = spec.x.map(name).unwrap_or_default();
        let values: Vec<String> = spec.ys.iter().map(|&column| name(column)).collect();
        let y_title = if spec.kind == ChartKind::Volume || spec.counts() {
            crate::text::CHART_COUNT.to_owned()
        } else {
            values.join(", ")
        };
        let title = crate::text::chart_title(spec.kind, spec.aggregate, &values, &x_title);
        Self {
            data: ChartData {
                kind: spec.kind,
                title,
                x_title,
                y_title,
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
            bar_keys: HashMap::new(),
            bar_times: Vec::new(),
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
                let values: Vec<(Option<usize>, f64)> = if self.spec.counts() {
                    vec![(None, 1.0)]
                } else {
                    self.spec
                        .ys
                        .iter()
                        .filter_map(|&y| number(cell(y)).map(|value| (Some(y), value)))
                        .collect()
                };
                if values.is_empty() {
                    self.data.skipped += 1;
                    return Ok(());
                }
                let (label, key) = match self.spec.x {
                    Some(x) => (text_of(cell(x)), key),
                    None if !key.is_empty() => (key, String::new()),
                    None => (crate::text::chart_row(index), String::new()),
                };
                let time = match self.spec.x.map(&cell) {
                    Some(Value::Text(text)) if self.spec.aggregate != Aggregate::None => {
                        parse_time(text)
                    }
                    _ => None,
                };
                for (y, value) in values {
                    let name = self.value_name(table, &key, y);
                    let series = self.bar_series(name, budget)?;
                    let bytes = label.len() + size_of::<Bar>() + size_of::<Option<f64>>();
                    if !self.charge(budget, bytes) {
                        return Err(crate::text::CHART_BUDGET);
                    }
                    self.data.bars.push(Bar {
                        label: label.clone(),
                        value,
                        series,
                    });
                    self.bar_times.push(time);
                }
            }
            ChartKind::Line | ChartKind::Volume => {
                let Some(x) = self.spec.x.and_then(|x| self.x_of(cell(x))) else {
                    self.data.skipped += 1;
                    return Ok(());
                };
                if self.spec.kind == ChartKind::Volume {
                    return self.push(key, (x, 1.0), budget);
                }
                if self.spec.counts() {
                    let name = self.value_name(table, &key, None);
                    return self.push(name, (x, 1.0), budget);
                }
                let mut any = false;
                for index in 0..self.spec.ys.len() {
                    let y = self.spec.ys[index];
                    let Some(value) = number(cell(y)) else {
                        continue;
                    };
                    any = true;
                    let name = self.value_name(table, &key, Some(y));
                    self.push(name, (x, value), budget)?;
                }
                if !any {
                    self.data.skipped += 1;
                }
            }
        }
        Ok(())
    }

    /// The name of a series: the value column, the series key, or both. A count without
    /// a key is named by the text of a count.
    fn value_name(&self, table: &ResultTable, key: &str, y: Option<usize>) -> String {
        let column = y.map(|y| printable(table.columns.get(y).map_or("", String::as_str)));
        match (column, key.is_empty()) {
            (None, true) => crate::text::CHART_COUNT.to_owned(),
            (None, false) => key.to_owned(),
            (Some(column), true) => column,
            (Some(_), false) if self.spec.ys.len() == 1 => key.to_owned(),
            (Some(column), false) => format!("{key} {column}"),
        }
    }

    /// The place of a series of the bars. A new series takes a charge.
    fn bar_series(&mut self, name: String, budget: &Arc<Budget>) -> Result<usize, &'static str> {
        if let Some(&index) = self.bar_keys.get(&name) {
            return Ok(index);
        }
        if !self.charge(budget, name.len() * 2 + size_of::<String>()) {
            return Err(crate::text::CHART_BUDGET);
        }
        let index = self.data.bar_series.len();
        self.bar_keys.insert(name.clone(), index);
        self.data.bar_series.push(name);
        Ok(index)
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
        let spec = &self.spec;
        let data = &mut self.data;
        if data.kind == ChartKind::Volume {
            volume(data);
        } else if spec.aggregate != Aggregate::None {
            aggregate_lines(data, spec.aggregate, spec.bucket);
        }
        if !data.bars.is_empty() {
            finish_bars(data, spec, std::mem::take(&mut self.bar_times));
        }
        if data.kind != ChartKind::Volume && data.bucket > 0.0 {
            let interval = match spec.bucket {
                Bucket::Auto => span_text(data.bucket),
                bucket => crate::text::chart_bucket_name(bucket).to_lowercase(),
            };
            data.title = crate::text::chart_interval_title(&data.title, &interval);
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
    let width = auto_bucket(max - min);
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

/// The running values of one group of an aggregate.
#[derive(Clone, Copy)]
struct Group {
    sum: f64,
    count: usize,
    min: f64,
    max: f64,
}

impl Group {
    fn new(value: f64) -> Self {
        Self {
            sum: value,
            count: 1,
            min: value,
            max: value,
        }
    }

    fn add(&mut self, value: f64) {
        self.sum += value;
        self.count += 1;
        self.min = self.min.min(value);
        self.max = self.max.max(value);
    }

    fn value(self, aggregate: Aggregate) -> f64 {
        match aggregate {
            Aggregate::None | Aggregate::Sum => self.sum,
            Aggregate::Count => self.count as f64,
            Aggregate::Mean => self.sum / self.count as f64,
            Aggregate::Min => self.min,
            Aggregate::Max => self.max,
        }
    }
}

/// The automatic interval of a set of times, or zero without a time.
fn auto_width(times: impl Iterator<Item = f64>) -> f64 {
    let (min, max) = times.fold((f64::MAX, f64::MIN), |(min, max), at| {
        (min.min(at), max.max(at))
    });
    if min > max {
        0.0
    } else {
        auto_bucket(max - min)
    }
}

/// Joins the points of each series that share an X, or an interval of a time X.
fn aggregate_lines(data: &mut ChartData, aggregate: Aggregate, bucket: Bucket) {
    if data.series.is_empty() {
        return;
    }
    let time = data.time;
    let auto = if time {
        auto_width(
            data.series
                .iter()
                .flat_map(|series| series.points.iter().map(|point| point.0)),
        )
    } else {
        0.0
    };
    if time {
        data.bucket = bucket_width(bucket, auto);
    }
    for series in &mut data.series {
        if time {
            for point in &mut series.points {
                point.0 = bucket_start(point.0, bucket, auto);
                data.first = Some(data.first.map_or(point.0, |first| first.min(point.0)));
            }
        }
        series
            .points
            .sort_by(|left, right| left.0.total_cmp(&right.0));
        let mut joined: Vec<(f64, Group)> = Vec::new();
        for &(at, value) in &series.points {
            match joined.last_mut() {
                Some((last, group)) if *last == at => group.add(value),
                _ => joined.push((at, Group::new(value))),
            }
        }
        series.points = joined
            .into_iter()
            .map(|(at, group)| (at, group.value(aggregate)))
            .collect();
        series.max = series
            .points
            .iter()
            .map(|point| point.1)
            .fold(f64::MIN, f64::max);
    }
}

/// Joins, groups, limits, and orders the bars.
fn finish_bars(data: &mut ChartData, spec: &ChartSpec, times: Vec<Option<f64>>) {
    if spec.aggregate != Aggregate::None {
        // The interval applies when every bar has a time.
        if !times.is_empty() && times.iter().all(Option::is_some) {
            let auto = auto_width(times.iter().flatten().copied());
            data.time = true;
            data.bucket = bucket_width(spec.bucket, auto);
            for (bar, time) in data.bars.iter_mut().zip(&times) {
                let start = bucket_start(time.unwrap_or_default(), spec.bucket, auto);
                bar.label = bucket_label(start, spec.bucket, auto);
                data.first = Some(data.first.map_or(start, |first| first.min(start)));
            }
        }
        let mut places: HashMap<(String, usize), usize> = HashMap::new();
        let mut joined: Vec<(Bar, Group)> = Vec::new();
        for bar in std::mem::take(&mut data.bars) {
            match places.get(&(bar.label.clone(), bar.series)) {
                Some(&place) => joined[place].1.add(bar.value),
                None => {
                    places.insert((bar.label.clone(), bar.series), joined.len());
                    let group = Group::new(bar.value);
                    joined.push((bar, group));
                }
            }
        }
        data.bars = joined
            .into_iter()
            .map(|(bar, group)| Bar {
                value: group.value(spec.aggregate),
                ..bar
            })
            .collect();
    }
    let grouped = data.bar_series.len() > 1;
    if data.bar_series.len() > MAX_SERIES {
        let mut top = vec![f64::MIN; data.bar_series.len()];
        for bar in &data.bars {
            top[bar.series] = top[bar.series].max(bar.value);
        }
        let mut ranked: Vec<usize> = (0..top.len()).collect();
        ranked.sort_by(|&left, &right| top[right].total_cmp(&top[left]));
        ranked.truncate(MAX_SERIES);
        ranked.sort_unstable();
        data.hidden = data.bar_series.len() - MAX_SERIES;
        data.bars
            .retain(|bar| ranked.binary_search(&bar.series).is_ok());
        for bar in &mut data.bars {
            bar.series = ranked.binary_search(&bar.series).unwrap_or(0);
        }
        data.bar_series = ranked
            .iter()
            .map(|&index| std::mem::take(&mut data.bar_series[index]))
            .collect();
    }
    if grouped {
        // The bars of one label follow each other, in the order of the first one.
        let mut first: HashMap<&str, usize> = HashMap::new();
        for (index, bar) in data.bars.iter().enumerate() {
            first.entry(bar.label.as_str()).or_insert(index);
        }
        let keys: Vec<(usize, usize)> = data
            .bars
            .iter()
            .map(|bar| (first[bar.label.as_str()], bar.series))
            .collect();
        let mut keyed: Vec<((usize, usize), Bar)> = keys
            .into_iter()
            .zip(std::mem::take(&mut data.bars))
            .collect();
        keyed.sort_by_key(|(key, _)| *key);
        data.bars = keyed.into_iter().map(|(_, bar)| bar).collect();
    }
    if spec.order == BarOrder::Rows {
        return;
    }
    // A group is the run of bars of one label, or one bar without series.
    let mut groups: Vec<Vec<Bar>> = Vec::new();
    for bar in std::mem::take(&mut data.bars) {
        match groups.last_mut() {
            Some(group) if grouped && group[0].label == bar.label => group.push(bar),
            _ => groups.push(vec![bar]),
        }
    }
    match spec.order {
        BarOrder::Value => groups.sort_by(|left, right| {
            let sum = |group: &[Bar]| group.iter().map(|bar| bar.value).sum::<f64>();
            sum(right).total_cmp(&sum(left))
        }),
        BarOrder::Label => {
            groups.sort_by(|left, right| label_order(&left[0].label, &right[0].label))
        }
        BarOrder::Rows => {}
    }
    data.bars = groups.into_iter().flatten().collect();
}

/// The order of two labels: numbers by value, before other text in character order.
fn label_order(left: &str, right: &str) -> std::cmp::Ordering {
    match (left.trim().parse::<f64>(), right.trim().parse::<f64>()) {
        (Ok(left), Ok(right)) => left.total_cmp(&right),
        (Ok(_), Err(_)) => std::cmp::Ordering::Less,
        (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
        (Err(_), Err(_)) => left.cmp(right),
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
