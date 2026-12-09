//! The chart model: the columns that a chart chooses, its series, its buckets, and its
//! memory reservation.

use std::sync::Arc;
use std::time::{Duration, Instant};

use sqln_core::chart::{ChartBuild, ChartData, ChartHint, ChartKind, ChartSpec, parse_time};
use sqln_core::grid::{Budget, ResultTable, Value};

fn table(columns: &[&str], rows: &[Vec<Value<'_>>]) -> ResultTable {
    let mut table = ResultTable::new(columns.iter().map(|name| (*name).to_owned()).collect());
    let rows = rows
        .iter()
        .map(|row| row.iter().copied().collect())
        .collect();
    table.append(rows, 0);
    table
}

fn build<'a>(
    chart: &'a mut ChartBuild,
    table: &ResultTable,
    budget: &Arc<Budget>,
) -> &'a ChartData {
    for _ in 0..10_000 {
        if !chart.step(table, budget, Instant::now() + Duration::from_millis(5)) {
            break;
        }
    }
    chart.result().expect("finished").expect("chart data")
}

/// A Prometheus range result: two series of two points each.
fn matrix() -> ResultTable {
    use Value::{Number, Text};
    table(
        &["__name__", "job", "time", "value"],
        &[
            vec![
                Text("up"),
                Text("api"),
                Text("2026-12-07T10:00:00Z"),
                Number("1"),
            ],
            vec![
                Text("up"),
                Text("api"),
                Text("2026-12-07T10:01:00Z"),
                Number("0"),
            ],
            vec![
                Text("up"),
                Text("db"),
                Text("2026-12-07T10:00:00Z"),
                Number("1"),
            ],
            vec![
                Text("up"),
                Text("db"),
                Text("2026-12-07T10:01:00Z"),
                Text("NaN"),
            ],
        ],
    )
}

fn series_hint(instant: bool) -> ChartHint {
    ChartHint::Series {
        time: 2,
        value: 3,
        labels: vec![0, 1],
        instant,
    }
}

#[test]
fn a_range_hint_draws_one_line_per_label_set_and_skips_values_that_are_not_numbers() {
    let table = matrix();
    let hint = series_hint(false);
    assert!(hint.opens_chart());
    let spec = ChartSpec::detect(&table, Some(&hint)).unwrap();
    assert_eq!(spec.kind, ChartKind::Line);
    let budget = Arc::new(Budget::new(1024 * 1024));
    let mut chart = ChartBuild::new(spec, &table);
    let data = build(&mut chart, &table, &budget);
    let names: Vec<&str> = data
        .series
        .iter()
        .map(|series| series.name.as_str())
        .collect();
    assert_eq!(names, ["up{job=\"api\"}", "up{job=\"db\"}"]);
    assert_eq!(data.series[0].points.len(), 2);
    assert_eq!(data.series[1].points.len(), 1);
    assert_eq!(data.skipped, 1);
    assert!(data.time);
    assert_eq!(data.x.1 - data.x.0, 60.0);
    assert!(budget.used() > 0);
    drop(chart);
    assert_eq!(budget.used(), 0);
}

#[test]
fn an_instant_hint_draws_bars_and_does_not_open_the_chart_by_itself() {
    use Value::{Number, Text};
    let table = table(
        &["__name__", "job", "time", "value"],
        &[
            vec![
                Text("up"),
                Text("api"),
                Text("2026-12-07T10:00:00Z"),
                Number("1"),
            ],
            vec![
                Text("up"),
                Text("db"),
                Text("2026-12-07T10:00:00Z"),
                Number("3"),
            ],
        ],
    );
    let hint = series_hint(true);
    assert!(!hint.opens_chart());
    let spec = ChartSpec::detect(&table, Some(&hint)).unwrap();
    assert_eq!(spec.kind, ChartKind::Bar);
    let budget = Arc::new(Budget::new(1024 * 1024));
    let mut chart = ChartBuild::new(spec, &table);
    let data = build(&mut chart, &table, &budget);
    let values: Vec<f64> = data.bars.iter().map(|bar| bar.value).collect();
    assert_eq!(values, [1.0, 3.0]);
    assert!(data.bars[1].label.contains("db"), "{:?}", data.bars);
}

#[test]
fn log_events_count_per_bucket_and_level() {
    use Value::Text;
    let table = table(
        &["level", "time", "line"],
        &[
            vec![Text("info"), Text("2026-12-07T10:00:01Z"), Text("a")],
            vec![Text("info"), Text("2026-12-07T10:00:02Z"), Text("b")],
            vec![Text("error"), Text("2026-12-07T10:30:00Z"), Text("c")],
            vec![Text("info"), Text("2026-12-07T11:00:00Z"), Text("d")],
        ],
    );
    let spec = ChartSpec::detect(&table, Some(&ChartHint::Events { time: 1 })).unwrap();
    assert_eq!(spec.kind, ChartKind::Volume);
    assert_eq!(spec.series, [0]);
    let budget = Arc::new(Budget::new(1024 * 1024));
    let mut chart = ChartBuild::new(spec, &table);
    let data = build(&mut chart, &table, &budget);
    assert!(data.bucket > 0.0);
    let total: f64 = data
        .series
        .iter()
        .flat_map(|series| series.points.iter().map(|(_, count)| count))
        .sum();
    assert_eq!(total, 4.0);
    assert_eq!(data.series.len(), 2);
}

#[test]
fn sql_columns_choose_a_line_over_time_bars_by_name_or_a_numeric_line() {
    use Value::{Number, Text};
    let over_time = table(
        &["day", "region", "sales"],
        &[
            vec![Text("2026-12-01"), Text("north"), Number("10")],
            vec![Text("2026-12-02"), Text("south"), Number("12")],
        ],
    );
    let spec = ChartSpec::detect(&over_time, None).unwrap();
    assert_eq!(
        (spec.kind, spec.x, spec.ys.clone()),
        (ChartKind::Line, Some(0), vec![2])
    );
    assert_eq!(spec.series, [1]);

    let by_name = table(
        &["name", "total"],
        &[vec![Text("a"), Number("1")], vec![Text("b"), Number("2")]],
    );
    let spec = ChartSpec::detect(&by_name, None).unwrap();
    assert_eq!((spec.kind, spec.x), (ChartKind::Bar, Some(0)));

    let numbers = table(
        &["x", "y"],
        &[
            vec![Number("1"), Number("2")],
            vec![Number("2"), Number("4")],
        ],
    );
    let spec = ChartSpec::detect(&numbers, None).unwrap();
    assert_eq!(
        (spec.kind, spec.x, spec.ys),
        (ChartKind::Line, Some(0), vec![1])
    );
}

#[test]
fn a_line_without_a_metric_names_its_series_by_its_labels_alone() {
    use Value::{Number, Text};
    let table = table(
        &["day", "status", "total"],
        &[
            vec![Text("2026-12-01"), Text("paid"), Number("10")],
            vec![Text("2026-12-02"), Text("paid"), Number("12")],
            vec![Text("2026-12-01"), Text("due"), Number("4")],
        ],
    );
    let spec = ChartSpec::detect(&table, None).unwrap();
    let budget = Arc::new(Budget::new(1024 * 1024));
    let mut chart = ChartBuild::new(spec, &table);
    let data = build(&mut chart, &table, &budget);
    let mut names: Vec<&str> = data
        .series
        .iter()
        .map(|series| series.name.as_str())
        .collect();
    names.sort();
    // Empty braces would show a metric name the result does not have.
    assert_eq!(names, ["status=\"due\"", "status=\"paid\""]);
}

#[test]
fn a_result_without_numbers_explains_why_no_chart_fits() {
    use Value::Text;
    let names = table(&["name"], &[vec![Text("a")]]);
    assert!(ChartSpec::detect(&names, None).is_err());
    let empty = ResultTable::new(Vec::new());
    assert!(ChartSpec::detect(&empty, None).is_err());
}

#[test]
fn a_chosen_spec_with_a_missing_column_or_value_is_refused() {
    let table = matrix();
    let outside = ChartSpec {
        kind: ChartKind::Line,
        x: Some(9),
        ys: vec![3],
        series: Vec::new(),
    };
    assert!(outside.check(&table).is_err());
    let without_value = ChartSpec {
        kind: ChartKind::Line,
        x: Some(2),
        ys: Vec::new(),
        series: Vec::new(),
    };
    assert!(without_value.check(&table).is_err());
    let line_without_x = ChartSpec {
        kind: ChartKind::Line,
        x: None,
        ys: vec![3],
        series: Vec::new(),
    };
    assert!(line_without_x.check(&table).is_err());
}

#[test]
fn a_build_fails_when_the_memory_budget_is_full_and_releases_what_it_took() {
    let mut rows = Vec::new();
    for second in 0..5000 {
        rows.push(vec![
            Value::Text("2026-12-07T10:00:00Z"),
            Value::Number(if second % 2 == 0 { "1" } else { "2" }),
        ]);
    }
    let table = table(&["time", "value"], &rows);
    let spec = ChartSpec::detect(&table, None).unwrap();
    let budget = Arc::new(Budget::new(16));
    let mut chart = ChartBuild::new(spec, &table);
    for _ in 0..10_000 {
        if !chart.step(&table, &budget, Instant::now() + Duration::from_millis(5)) {
            break;
        }
    }
    assert!(chart.result().expect("finished").is_err());
    assert_eq!(budget.used(), 0);
}

#[test]
fn a_new_version_of_the_rows_makes_the_build_stale() {
    let mut table = matrix();
    let spec = ChartSpec::detect(&table, Some(&series_hint(false))).unwrap();
    let chart = ChartBuild::new(spec, &table);
    assert!(!chart.is_stale(&table));
    table.append(vec![[Value::Null; 4].into_iter().collect()], 0);
    assert!(chart.is_stale(&table));
}

#[test]
fn times_read_rfc3339_sql_timestamps_and_dates() {
    let utc = parse_time("2026-12-07T10:00:00Z").unwrap();
    assert_eq!(parse_time("2026-12-07 10:00:00").unwrap(), utc);
    assert_eq!(parse_time("2026-12-07T12:00:00+02:00").unwrap(), utc);
    assert_eq!(parse_time("2026-12-07").unwrap(), utc - 36_000.0);
    assert!(parse_time("api").is_none());
    assert!(parse_time("10").is_none());
}
