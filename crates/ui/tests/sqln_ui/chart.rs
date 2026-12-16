//! The chart view of a console result: it opens by itself for a time series, it draws
//! its series with text labels, and its keys move a cursor over the points.

use std::sync::Arc;
use std::time::{Duration, Instant};

use ratatui::layout::{Position, Rect};
use ratatui::{Terminal, backend::TestBackend};
use sqln_core::chart::ChartHint;
use sqln_core::clipboard::MemoryClipboard;
use sqln_core::grid::{Budget, Value};
use sqln_core::input::Action;
use sqln_core::text;
use sqln_exec::exec::{ExecEvent, SinkEvent, StatementKey};
use sqln_sql::sql::Dialect;
use sqln_ui::console::Console;
use sqln_ui::editor::{KeyboardMode, RunPlan, SqlEditor};
use sqln_ui::result::{GridAction, ResultTab};
use sqln_ui::ui::chart::{ChartHit, chart_hit, draw_chart};
use sqln_ui::ui::theme::Theme;

const KEY: StatementKey = StatementKey {
    console: 1,
    execution: 1,
    index: 0,
};

fn range_hint(instant: bool) -> ChartHint {
    ChartHint::Series {
        time: 2,
        value: 3,
        labels: vec![0, 1],
        instant,
    }
}

/// A console that received two series of a range query.
fn console(hint: ChartHint, auto_open: bool, budget: &Arc<Budget>) -> Console {
    console_with(hint, auto_open, None, budget)
}

/// A console as `console` makes it. `chart_number` is the result that must open as a chart.
fn console_with(
    hint: ChartHint,
    auto_open: bool,
    chart_number: Option<usize>,
    budget: &Arc<Budget>,
) -> Console {
    use Value::{Number, Text};
    let clipboard = std::rc::Rc::new(std::cell::RefCell::new(MemoryClipboard::default()));
    let editor = SqlEditor::new(
        "",
        KeyboardMode::Conventional,
        Dialect::Prometheus,
        clipboard,
    );
    let mut console = Console::new(1, "test".into(), editor);
    console.chart_auto_open = auto_open;
    console.chart_number = chart_number;
    let plan = RunPlan {
        statements: vec!["up OVER 1h".to_owned()],
        ordinals: vec![0],
        ..RunPlan::default()
    };
    console.begin_execution(1, &plan, budget);
    let columns = ["__name__", "job", "time", "value"];
    console.on_event(
        ExecEvent::Sink(SinkEvent::Columns {
            key: KEY,
            columns: columns.iter().map(|name| (*name).to_owned()).collect(),
            types: Vec::new(),
            live: None,
            progress: None,
            chart: Some(hint),
            masked: 0,
        }),
        budget,
    );
    let rows = [
        ["up", "api", "2026-12-07T10:00:00Z", "1"],
        ["up", "api", "2026-12-07T10:01:00Z", "0"],
        ["up", "db", "2026-12-07T10:00:00Z", "3"],
        ["up", "db", "2026-12-07T10:01:00Z", "2"],
    ]
    .iter()
    .map(|row| {
        [Text(row[0]), Text(row[1]), Text(row[2]), Number(row[3])]
            .into_iter()
            .collect()
    })
    .collect();
    console.on_event(
        ExecEvent::Sink(SinkEvent::Rows {
            key: KEY,
            rows,
            bytes: 0,
        }),
        budget,
    );
    for _ in 0..1000 {
        if !console.chart_has_work() {
            break;
        }
        console.continue_chart(budget, Instant::now() + Duration::from_millis(5));
    }
    console
}

fn screen(result: &ResultTab, width: u16, height: u16, theme: &Theme) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| {
            let area = frame.area();
            let chart = result.chart.as_ref().expect("the chart is shown");
            draw_chart(frame.buffer_mut(), area, chart, true, theme);
        })
        .unwrap();
    let buffer = terminal.backend().buffer();
    let mut text = String::new();
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            text.push_str(buffer[(x, y)].symbol());
        }
        text.push('\n');
    }
    text
}

#[test]
fn a_range_result_opens_as_a_chart_with_a_legend_of_its_series() {
    let budget = Arc::new(Budget::new(1 << 20));
    let console = console(range_hint(false), true, &budget);
    let result = &console.results[0];
    let text = screen(result, 80, 20, &Theme::astrodark());
    assert!(text.contains("■1 up{job=\"api\"}"), "{text}");
    assert!(text.contains("■2 up{job=\"db\"}"), "{text}");
    assert!(text.contains("2 series"), "{text}");
    assert!(text.contains("10:00"), "{text}");
    // Without colors, the numbers of the legend still tell the series apart.
    let plain = screen(result, 80, 20, &Theme::plain());
    assert!(plain.contains("■1 up{job=\"api\"}"), "{plain}");
}

#[test]
fn an_instant_result_or_the_setting_off_keeps_the_grid() {
    let budget = Arc::new(Budget::new(1 << 20));
    assert!(
        console(range_hint(true), true, &budget).results[0]
            .chart
            .is_none()
    );
    assert!(
        console(range_hint(false), false, &budget).results[0]
            .chart
            .is_none()
    );
}

#[test]
fn the_count_of_the_server_opens_as_a_chart_with_the_setting_off() {
    let budget = Arc::new(Budget::new(1 << 20));
    let console = console_with(range_hint(false), false, Some(1), &budget);
    assert!(console.results[0].chart.is_some());
    // The request is used once: the next result follows the setting again.
    assert_eq!(console.chart_number, None);
    let other = console_with(range_hint(false), false, Some(2), &budget);
    assert!(other.results[0].chart.is_none());
    assert_eq!(other.chart_number, Some(2));
}

#[test]
fn the_grid_view_key_switches_between_the_grid_and_the_chart() {
    let budget = Arc::new(Budget::new(1 << 20));
    let mut console = console(range_hint(true), true, &budget);
    let result = &mut console.results[0];
    result.toggle_chart();
    assert!(result.chart.is_some());
    result.toggle_chart();
    assert!(result.chart.is_none());
}

#[test]
fn the_cursor_moves_over_the_points_and_copies_its_value() {
    let budget = Arc::new(Budget::new(1 << 20));
    let mut console = console(range_hint(false), true, &budget);
    let result = &mut console.results[0];
    result.on_action(Action::GridRight, false, false);
    let text = screen(result, 80, 20, &Theme::astrodark());
    assert!(text.contains("up{job=\"api\"}"), "{text}");
    assert!(text.contains("2026-12-07"), "{text}");
    // The next series keeps the time of the cursor.
    result.on_action(Action::GridDown, false, false);
    let copied = match result.on_action(Action::GridCopy, false, false) {
        GridAction::Copy(text) => text,
        _ => panic!("the chart copies the point under the cursor"),
    };
    assert!(copied.contains("db"), "{copied}");
    assert!(copied.contains('3'), "{copied}");
    // Enter hides the selected series, and the legend marks it.
    result.on_action(Action::GridOpenValue, false, false);
    let text = screen(result, 80, 20, &Theme::astrodark());
    assert!(text.contains("·2 up{job=\"db\"}"), "{text}");
}

#[test]
fn a_small_area_explains_that_the_chart_needs_more_room() {
    let budget = Arc::new(Budget::new(1 << 20));
    let console = console(range_hint(false), true, &budget);
    let text = screen(&console.results[0], 20, 4, &Theme::astrodark());
    let first = text.lines().next().unwrap().trim();
    assert!(text::CHART_SMALL.starts_with(first), "{text}");
}

#[test]
fn closing_the_result_releases_the_memory_of_the_chart() {
    let budget = Arc::new(Budget::new(1 << 20));
    let mut console = console(range_hint(false), true, &budget);
    let before = budget.used();
    console.results[0].toggle_chart();
    assert!(budget.used() < before, "{} < {before}", budget.used());
}

/// The place of `needle` on the drawn chart, as a terminal position.
fn find(text: &str, needle: &str) -> Position {
    text.lines()
        .enumerate()
        .find_map(|(y, line)| {
            let at = line.find(needle)?;
            Some(Position::new(
                u16::try_from(line[..at].chars().count()).unwrap(),
                u16::try_from(y).unwrap(),
            ))
        })
        .unwrap_or_else(|| panic!("{needle} is on the chart:\n{text}"))
}

#[test]
fn a_click_on_the_legend_selects_its_series() {
    let budget = Arc::new(Budget::new(1 << 20));
    let mut console = console(range_hint(false), true, &budget);
    let result = &mut console.results[0];
    let area = Rect::new(0, 0, 80, 20);
    let text = screen(result, 80, 20, &Theme::astrodark());
    let at = find(&text, "■2 up");
    let chart = result.chart.as_mut().unwrap();
    assert_eq!(chart_hit(area, chart, at), Some(ChartHit::Series(1)));
    let before = find(&text, "■1 up");
    assert_eq!(chart_hit(area, chart, before), Some(ChartHit::Series(0)));
    chart.click_series(1);
    result.on_action(Action::GridRight, false, false);
    let text = screen(result, 80, 20, &Theme::astrodark());
    assert!(text.contains("up{job=\"db\"}  "), "{text}");
}

#[test]
fn a_click_on_the_plot_puts_the_cursor_on_the_drawn_column_of_the_point() {
    let budget = Arc::new(Budget::new(1 << 20));
    let mut console = console(range_hint(false), true, &budget);
    let result = &mut console.results[0];
    let area = Rect::new(0, 0, 80, 20);
    let plain = screen(result, 80, 20, &Theme::plain());
    // The cursor of the last point draws a vertical line: its column is where the
    // drawing changes.
    result.on_action(Action::GridLastColumn, false, false);
    let last = result.chart.as_ref().unwrap().cursor;
    let point = result.chart.as_ref().unwrap().cursor_point().unwrap().0;
    let Some(Ok(data)) = result.chart.as_ref().unwrap().data() else {
        panic!("the chart has data");
    };
    let span = data.x.1 - data.x.0;
    let marked = screen(result, 80, 20, &Theme::plain());
    let column = plain
        .lines()
        .zip(marked.lines())
        .take(15)
        .find_map(|(a, b)| a.chars().zip(b.chars()).position(|(x, y)| x != y))
        .expect("the cursor line is drawn");
    let row = 5;
    result.on_action(Action::GridFirstColumn, false, false);
    let chart = result.chart.as_mut().unwrap();
    let hit = chart_hit(
        area,
        chart,
        Position::new(u16::try_from(column).unwrap(), row),
    );
    let Some(ChartHit::Point(x)) = hit else {
        panic!("the column {column} is in the plot: {hit:?}\n{marked}");
    };
    // The column maps back to the X of the point, within a column or two of the plot.
    assert!((x - point).abs() < span / 30.0, "{x} {point}\n{marked}");
    chart.click_point(x);
    assert_eq!(chart.cursor, last, "{marked}");
}
