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
        ..ChartSpec::default()
    };
    assert!(outside.check(&table).is_err());
    let without_value = ChartSpec {
        kind: ChartKind::Line,
        x: Some(2),
        ys: Vec::new(),
        series: Vec::new(),
        ..ChartSpec::default()
    };
    assert!(without_value.check(&table).is_err());
    let line_without_x = ChartSpec {
        kind: ChartKind::Line,
        x: None,
        ys: vec![3],
        series: Vec::new(),
        ..ChartSpec::default()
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

#[test]
fn axis_ticks_are_round_numbers_that_cover_the_values() {
    use sqln_core::chart::nice_axis;
    let ((low, high), ticks) = nice_axis(3.0, 97.0, 6);
    assert_eq!(ticks, [0.0, 20.0, 40.0, 60.0, 80.0, 100.0]);
    assert_eq!((low, high), (0.0, 100.0));
    let ((low, high), ticks) = nice_axis(-0.35, 0.12, 5);
    assert!(low <= -0.35 && high >= 0.12);
    assert!(ticks.len() <= 5, "{ticks:?}");
    assert!(ticks.contains(&0.0), "{ticks:?}");
    // One value still gives an axis with two ticks.
    let (_, ticks) = nice_axis(5.0, 5.0, 4);
    assert!(ticks.len() >= 2, "{ticks:?}");
}

#[test]
fn full_values_use_the_chosen_separator_of_the_digit_groups() {
    use sqln_core::chart::{NumberFormat, THIN_SPACE, full_value};
    assert_eq!(
        full_value(-1_234_567.25, NumberFormat::ThinSpace),
        format!("-1{THIN_SPACE}234{THIN_SPACE}567.25")
    );
    assert_eq!(
        full_value(1_234_567.25, NumberFormat::Comma),
        "1,234,567.25"
    );
    assert_eq!(full_value(1_234_567.25, NumberFormat::Dot), "1.234.567,25");
    assert_eq!(full_value(1_234_567.25, NumberFormat::Plain), "1234567.25");
    assert_eq!(full_value(999.0, NumberFormat::Comma), "999");
    assert_eq!(
        full_value(1e-18, NumberFormat::Plain),
        "0.000000000000000001"
    );
    assert_eq!(
        full_value(-1e-18, NumberFormat::Plain),
        "-0.000000000000000001"
    );
    assert_eq!(
        full_value(1e-300, NumberFormat::Plain),
        format!("0.{}1", "0".repeat(299))
    );
    assert_eq!(unicode_width::UnicodeWidthChar::width(THIN_SPACE), Some(1));
}

fn sales() -> ResultTable {
    use Value::{Number, Text};
    table(
        &["region", "day", "sales"],
        &[
            vec![Text("north"), Text("2026-12-07T10:00:00Z"), Number("10")],
            vec![Text("south"), Text("2026-12-07T11:00:00Z"), Number("4")],
            vec![Text("north"), Text("2026-12-08T09:00:00Z"), Number("6")],
            vec![Text("east"), Text("2026-12-14T09:00:00Z"), Number("30")],
        ],
    )
}

fn bars_of(spec: ChartSpec, table: &ResultTable) -> Vec<(String, f64, usize)> {
    let budget = Arc::new(Budget::new(1024 * 1024));
    let mut chart = ChartBuild::new(spec, table);
    build(&mut chart, table, &budget)
        .bars
        .iter()
        .map(|bar| (bar.label.clone(), bar.value, bar.series))
        .collect()
}

#[test]
fn each_aggregate_joins_the_bars_of_one_label() {
    use sqln_core::chart::Aggregate;
    let table = sales();
    let spec = |aggregate| ChartSpec {
        kind: ChartKind::Bar,
        x: Some(0),
        ys: vec![2],
        aggregate,
        ..ChartSpec::default()
    };
    let values = |aggregate| -> Vec<(String, f64)> {
        bars_of(spec(aggregate), &table)
            .into_iter()
            .map(|(label, value, _)| (label, value))
            .collect()
    };
    let expect = |rows: &[(&str, f64)]| -> Vec<(String, f64)> {
        rows.iter()
            .map(|(label, value)| ((*label).to_owned(), *value))
            .collect()
    };
    assert_eq!(
        values(Aggregate::None),
        expect(&[
            ("north", 10.0),
            ("south", 4.0),
            ("north", 6.0),
            ("east", 30.0)
        ])
    );
    assert_eq!(
        values(Aggregate::Sum),
        expect(&[("north", 16.0), ("south", 4.0), ("east", 30.0)])
    );
    assert_eq!(
        values(Aggregate::Mean),
        expect(&[("north", 8.0), ("south", 4.0), ("east", 30.0)])
    );
    assert_eq!(
        values(Aggregate::Min),
        expect(&[("north", 6.0), ("south", 4.0), ("east", 30.0)])
    );
    assert_eq!(
        values(Aggregate::Max),
        expect(&[("north", 10.0), ("south", 4.0), ("east", 30.0)])
    );
    // A count needs no value column.
    let count = ChartSpec {
        ys: Vec::new(),
        ..spec(Aggregate::Count)
    };
    assert_eq!(count.check(&table), Ok(()));
    let counted: Vec<f64> = bars_of(count, &table)
        .into_iter()
        .map(|bar| bar.1)
        .collect();
    assert_eq!(counted, [2.0, 1.0, 1.0]);
}

#[test]
fn an_interval_groups_the_times_in_utc_with_weeks_from_monday() {
    use sqln_core::chart::{Aggregate, Bucket, bucket_start};
    let time = |text: &str| parse_time(text).unwrap();
    // 2026-12-09 is a Wednesday.
    let wednesday = time("2026-12-09T15:30:00Z");
    assert_eq!(
        bucket_start(wednesday, Bucket::Week, 60.0),
        time("2026-12-07T00:00:00Z")
    );
    assert_eq!(
        bucket_start(wednesday, Bucket::Month, 60.0),
        time("2026-12-01T00:00:00Z")
    );
    assert_eq!(
        bucket_start(wednesday, Bucket::Day, 60.0),
        time("2026-12-09T00:00:00Z")
    );
    assert_eq!(
        bucket_start(wednesday, Bucket::Hour, 60.0),
        time("2026-12-09T15:00:00Z")
    );
    let table = sales();
    let budget = Arc::new(Budget::new(1024 * 1024));
    let spec = ChartSpec {
        kind: ChartKind::Line,
        x: Some(1),
        ys: vec![2],
        aggregate: Aggregate::Sum,
        bucket: Bucket::Week,
        ..ChartSpec::default()
    };
    let mut chart = ChartBuild::new(spec, &table);
    let data = build(&mut chart, &table, &budget);
    assert_eq!(
        data.series[0].points,
        [
            (time("2026-12-07T00:00:00Z"), 20.0),
            (time("2026-12-14T00:00:00Z"), 30.0)
        ]
    );
    // The first interval shows its weekday for a day or a week.
    assert_eq!(
        data.first_interval(Bucket::Week).as_deref(),
        Some("2026-12-07 (Mon)")
    );
    use sqln_core::chart::bucket_example;
    assert_eq!(
        bucket_example(wednesday, Bucket::Day, 60.0),
        "2026-12-09 (Wed)"
    );
    assert_eq!(
        bucket_example(
            bucket_start(wednesday, Bucket::Hour, 60.0),
            Bucket::Hour,
            60.0
        ),
        "2026-12-09 15:00"
    );
    assert_eq!(bucket_example(wednesday, Bucket::Month, 60.0), "2026-12");
    // Without an interval the chart has no first interval.
    let spec = ChartSpec {
        kind: ChartKind::Line,
        x: Some(1),
        ys: vec![2],
        ..ChartSpec::default()
    };
    let mut chart = ChartBuild::new(spec, &table);
    assert_eq!(build(&mut chart, &table, &budget).first, None);
}

#[test]
fn bars_follow_the_chosen_order_and_group_by_series() {
    use sqln_core::chart::{Aggregate, BarOrder};
    let table = sales();
    let spec = |order| ChartSpec {
        kind: ChartKind::Bar,
        x: Some(0),
        ys: vec![2],
        aggregate: Aggregate::Sum,
        order,
        ..ChartSpec::default()
    };
    let labels = |order| -> Vec<String> {
        bars_of(spec(order), &table)
            .into_iter()
            .map(|bar| bar.0)
            .collect()
    };
    assert_eq!(labels(BarOrder::Rows), ["north", "south", "east"]);
    assert_eq!(labels(BarOrder::Value), ["east", "north", "south"]);
    assert_eq!(labels(BarOrder::Label), ["east", "north", "south"]);
    // Two value columns give two bars for each label, one for each series.
    let table = {
        use Value::{Number, Text};
        self::table(
            &["region", "sales", "costs"],
            &[
                vec![Text("north"), Number("10"), Number("7")],
                vec![Text("south"), Number("4"), Number("5")],
            ],
        )
    };
    let grouped = ChartSpec {
        kind: ChartKind::Bar,
        x: Some(0),
        ys: vec![1, 2],
        ..ChartSpec::default()
    };
    let budget = Arc::new(Budget::new(1024 * 1024));
    let mut chart = ChartBuild::new(grouped, &table);
    let data = build(&mut chart, &table, &budget);
    assert_eq!(data.bar_series.len(), 2);
    let first: Vec<(&str, usize)> = data
        .bars
        .iter()
        .take(2)
        .map(|bar| (bar.label.as_str(), bar.series))
        .collect();
    assert_eq!(first, [("north", 0), ("north", 1)]);
}

#[test]
fn column_kinds_and_the_next_chart_type_follow_the_columns() {
    use sqln_core::chart::{ColumnKind, column_kinds};
    let table = sales();
    assert_eq!(
        column_kinds(&table),
        [
            ColumnKind::Text { distinct: 3 },
            ColumnKind::Time,
            ColumnKind::Number
        ]
    );
    let line = ChartSpec {
        kind: ChartKind::Line,
        x: Some(1),
        ys: vec![2],
        ..ChartSpec::default()
    };
    let bars = line.next_kind(&table).unwrap();
    assert_eq!(
        (bars.kind, bars.x, bars.ys.clone()),
        (ChartKind::Bar, Some(1), vec![2])
    );
    let volume = bars.next_kind(&table).unwrap();
    assert_eq!(volume.kind, ChartKind::Volume);
    // The volume keeps the value columns, so the next line has them again.
    assert_eq!(volume.next_kind(&table).unwrap(), line);
    // Bars over a text X have no other type that fits.
    let text_bars = ChartSpec {
        kind: ChartKind::Bar,
        x: Some(0),
        ys: vec![2],
        ..ChartSpec::default()
    };
    assert_eq!(
        text_bars.next_kind(&table),
        Err(sqln_core::text::CHART_NO_KIND)
    );
}
