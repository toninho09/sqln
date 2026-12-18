//! The chart view of a console result: it opens by itself for a time series, it draws
//! its series with text labels, and its keys move a cursor over the points.

use std::sync::Arc;
use std::time::{Duration, Instant};

use ratatui::layout::{Position, Rect};
use ratatui::{Terminal, backend::TestBackend};
use sqln_core::chart::{Aggregate, ChartHint, ChartKind, ChartSpec, NumberFormat};
use sqln_core::clipboard::MemoryClipboard;
use sqln_core::grid::{Budget, Value};
use sqln_core::input::Action;
use sqln_core::text;
use sqln_exec::exec::{ExecEvent, SinkEvent, StatementKey};
use sqln_sql::sql::Dialect;
use sqln_ui::chart_panel::{PanelKey, PanelRow};
use sqln_ui::console::Console;
use sqln_ui::editor::{KeyboardMode, RunPlan, SqlEditor};
use sqln_ui::result::{GridAction, ResultTab};
use sqln_ui::ui::chart::{ChartHit, chart_hit, draw_chart};
use sqln_ui::ui::chart_panel::{draw_chart_panel, panel_areas};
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
    screen_with(result, (width, height), theme, NumberFormat::default())
}

/// Draws the chart of a result, and its panel of the chart columns when it is open.
fn screen_with(
    result: &ResultTab,
    (width, height): (u16, u16),
    theme: &Theme,
    format: NumberFormat,
) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| {
            let (chart_area, panel_area) = panel_areas(frame.area());
            let area = match result.chart_panel {
                Some(_) => chart_area,
                None => frame.area(),
            };
            let chart = result.chart.as_ref().expect("the chart is shown");
            draw_chart(frame.buffer_mut(), area, chart, true, theme, format);
            if let Some(panel) = &result.chart_panel {
                draw_chart_panel(
                    frame,
                    panel_area,
                    panel,
                    &result.table.columns,
                    result.chart_first_interval().as_deref(),
                    theme,
                );
            }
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
    assert_eq!(chart.selected, 1);
    result.on_action(Action::GridRight, false, false);
    // The cursor line shows the time and the value of each series at it.
    let text = screen(result, 80, 20, &Theme::astrodark());
    let footer = footer(&text);
    assert!(footer.contains("2026-12-07"), "{text}");
    assert!(footer.contains("■1 ") && footer.contains("■2 "), "{text}");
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

/// The last line of a screen with text: the cursor line or the summary of the chart.
fn footer(text: &str) -> &str {
    text.lines()
        .rfind(|line| !line.trim().is_empty())
        .unwrap_or_default()
}

/// A result of text and number columns, with the chart of `spec` built.
fn table(columns: &[&str], rows: &[&[&str]], spec: Option<ChartSpec>) -> ResultTab {
    let mut result = ResultTab::new(1, columns.iter().map(|name| (*name).to_owned()).collect());
    let rows = rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|cell| match cell.parse::<f64>() {
                    Ok(_) => Value::Number(cell),
                    Err(_) => Value::Text(cell),
                })
                .collect()
        })
        .collect();
    result.table.append(rows, 0);
    match spec {
        Some(spec) => result.show_chart(spec),
        None => result.toggle_chart(),
    }
    finish(&mut result);
    result
}

fn finish(result: &mut ResultTab) {
    let budget = Arc::new(Budget::new(1 << 20));
    for _ in 0..1000 {
        if !result.chart_has_work() {
            break;
        }
        result.continue_chart(&budget, Instant::now() + Duration::from_millis(5));
    }
}

fn bars(ys: Vec<usize>) -> ChartSpec {
    ChartSpec {
        kind: ChartKind::Bar,
        x: Some(0),
        ys,
        ..ChartSpec::default()
    }
}

#[test]
fn bars_draw_eighths_of_a_cell_and_negative_values_left_of_zero() {
    let result = table(
        &["region", "sales"],
        &[&["north", "10"], &["south", "-4"], &["east", "2.7"]],
        Some(bars(vec![1])),
    );
    let text = screen(&result, 80, 20, &Theme::plain());
    assert!(text.contains("-4"), "{text}");
    assert!(text.contains("2.7"), "{text}");
    assert!(text.contains('│'), "the zero column is drawn: {text}");
    assert!(
        text.chars().any(|cell| "▏▎▍▌▋▊▉▐".contains(cell)),
        "a part of a cell is drawn: {text}"
    );
    // A single series needs no legend.
    assert!(!text.contains("■1"), "{text}");
}

#[test]
fn grouped_bars_name_each_label_once_and_show_a_legend_of_their_series() {
    let result = table(
        &["region", "q1", "q2"],
        &[&["north", "10", "7"], &["south", "4", "9"]],
        Some(bars(vec![1, 2])),
    );
    let text = screen(&result, 80, 20, &Theme::plain());
    assert_eq!(text.matches("north").count(), 1, "{text}");
    assert!(text.contains("■1 q1") && text.contains("■2 q2"), "{text}");
    let Some(Ok(data)) = result.chart.as_ref().unwrap().data() else {
        panic!("the chart has data");
    };
    assert_eq!(data.bars.len(), 4);
}

#[test]
fn a_click_on_the_legend_of_grouped_bars_hides_and_shows_its_series() {
    let mut result = table(
        &["region", "q1", "q2"],
        &[&["north", "10", "77"], &["south", "4", "99"]],
        Some(bars(vec![1, 2])),
    );
    let area = Rect::new(0, 0, 80, 20);
    let text = screen(&result, 80, 20, &Theme::plain());
    let at = find(&text, "■2 q2");
    // The cursor is on the last bar: south, q2.
    result.on_action(Action::GridLastColumn, false, false);
    let chart = result.chart.as_mut().unwrap();
    assert_eq!(chart_hit(area, chart, at), Some(ChartHit::Series(1)));
    chart.click_series(1);
    assert_eq!(chart.shown_bars().len(), 2);
    // The cursor stays on a shown bar.
    assert_eq!(chart.cursor_text().as_deref(), Some("south  q1  4"));
    let text = screen(&result, 80, 20, &Theme::plain());
    assert!(
        text.contains("·2 q2"),
        "the legend marks the hidden series: {text}"
    );
    assert!(!text.contains("99") && !text.contains("77"), "{text}");
    assert_eq!(text.matches("north").count(), 1, "{text}");
    let chart = result.chart.as_mut().unwrap();
    chart.click_series(1);
    let text = screen(&result, 80, 20, &Theme::plain());
    assert!(text.contains("■2 q2") && text.contains("99"), "{text}");
}

#[test]
fn up_down_and_enter_select_and_hide_a_series_of_grouped_bars() {
    let mut result = table(
        &["region", "q1", "q2"],
        &[&["north", "10", "77"], &["south", "4", "99"]],
        Some(bars(vec![1, 2])),
    );
    result.on_action(Action::GridLastColumn, false, false);
    result.on_action(Action::GridDown, false, false);
    let chart = result.chart.as_ref().unwrap();
    // Down selects the next series, and the cursor stays on its bar.
    assert_eq!(chart.selected, 1);
    assert_eq!(chart.cursor_text().as_deref(), Some("south  q2  99"));
    result.on_action(Action::GridOpenValue, false, false);
    let chart = result.chart.as_ref().unwrap();
    assert_eq!(chart.hidden_names(), ["q2"]);
    assert_eq!(chart.cursor_text().as_deref(), Some("south  q1  4"));
    result.on_action(Action::GridClearSelection, false, false);
    let text = screen(&result, 80, 20, &Theme::plain());
    assert!(text.contains("·2 q2") && !text.contains("99"), "{text}");
    // The footer counts the hidden series.
    assert!(footer(&text).contains("1 hidden"), "{text}");
    // Up selects the first series again, and Enter on the hidden series shows it.
    result.on_action(Action::GridUp, false, false);
    assert_eq!(result.chart.as_ref().unwrap().selected, 0);
    result.on_action(Action::GridDown, false, false);
    result.on_action(Action::GridOpenValue, false, false);
    let text = screen(&result, 80, 20, &Theme::plain());
    assert!(text.contains("■2 q2") && text.contains("99"), "{text}");
    assert!(!footer(&text).contains("hidden"), "{text}");
}

#[test]
fn show_all_shows_the_hidden_series_and_keeps_the_cursor_on_its_bar() {
    let mut result = table(
        &["region", "q1", "q2"],
        &[&["north", "10", "77"], &["south", "4", "99"]],
        Some(bars(vec![1, 2])),
    );
    result.chart.as_mut().unwrap().click_series(0);
    result.on_action(Action::GridLastColumn, false, false);
    let chart = result.chart.as_mut().unwrap();
    assert_eq!(chart.cursor_text().as_deref(), Some("south  q2  99"));
    chart.show_all();
    assert_eq!(chart.hidden_count(), 0);
    assert_eq!(chart.cursor_text().as_deref(), Some("south  q2  99"));
    let text = screen(&result, 80, 20, &Theme::plain());
    assert!(text.contains("■1 q1") && text.contains("77"), "{text}");
}

#[test]
fn the_grid_view_keeps_the_hidden_series_for_the_next_chart() {
    let mut result = table(
        &["region", "q1", "q2"],
        &[&["north", "10", "77"], &["south", "4", "99"]],
        Some(bars(vec![1, 2])),
    );
    result.chart.as_mut().unwrap().click_series(1);
    result.toggle_chart();
    assert!(result.chart.is_none());
    assert_eq!(result.chart_hidden, ["q2"]);
    result.toggle_chart();
    finish(&mut result);
    assert_eq!(result.chart.as_ref().unwrap().hidden_names(), ["q2"]);
    // Other chart columns show all the series.
    result.toggle_chart();
    result.show_chart(bars(vec![1, 2]));
    finish(&mut result);
    assert!(result.chart_hidden.is_empty());
    assert_eq!(result.chart.as_ref().unwrap().hidden_count(), 0);
}

#[test]
fn a_hidden_line_counts_in_the_footer() {
    let mut result = table(
        &["x", "load", "free"],
        &[&["0", "3", "9"], &["1", "47", "8"]],
        Some(ChartSpec {
            kind: ChartKind::Line,
            x: Some(0),
            ys: vec![1, 2],
            ..ChartSpec::default()
        }),
    );
    result.on_action(Action::GridOpenValue, false, false);
    let text = screen(&result, 80, 20, &Theme::plain());
    assert!(footer(&text).contains("1 hidden"), "{text}");
}

#[test]
fn the_chart_hides_the_series_of_the_given_names_when_its_build_finishes() {
    let mut result = ResultTab::new(1, vec!["region".into(), "q1".into(), "q2".into()]);
    result.table.append(
        vec![
            [
                Value::Text("north"),
                Value::Number("10"),
                Value::Number("77"),
            ]
            .into_iter()
            .collect(),
        ],
        0,
    );
    result.chart_spec = Some(bars(vec![1, 2]));
    // A name that the data does not have changes nothing.
    result.chart_hidden = vec!["q2".into(), "q9".into()];
    result.toggle_chart();
    assert!(result.chart_hidden.is_empty(), "the chart takes the names");
    let chart = result.chart.as_ref().unwrap();
    assert_eq!(chart.hidden_names(), ["q2", "q9"], "the build still reads");
    finish(&mut result);
    let chart = result.chart.as_ref().unwrap();
    assert_eq!(chart.hidden, [false, true]);
    assert_eq!(chart.hidden_names(), ["q2"]);
}

#[test]
fn the_chart_panel_shows_the_first_interval_of_a_time_x() {
    let mut result = table(
        &["day", "sales"],
        &[
            &["2026-12-09T15:30:00Z", "10"],
            &["2026-12-15T08:00:00Z", "4"],
        ],
        Some(ChartSpec {
            aggregate: Aggregate::Sum,
            bucket: sqln_core::chart::Bucket::Week,
            ..bars(vec![1])
        }),
    );
    result.open_chart_panel();
    finish(&mut result);
    let text = screen_with(&result, (100, 24), &Theme::plain(), NumberFormat::Plain);
    // The Interval row shows the label of the first interval as an example.
    let interval = find(&text, "< Week >");
    let example = find(&text, "2026-12-07 (Mon)");
    assert_eq!(example.y, interval.y + 1, "{text}");
}

#[test]
fn a_line_has_a_title_axis_titles_round_ticks_and_a_dotted_grid() {
    let result = table(
        &["x", "load"],
        &[&["0", "3"], &["1", "47"], &["2", "88"]],
        Some(ChartSpec {
            kind: ChartKind::Line,
            x: Some(0),
            ys: vec![1],
            ..ChartSpec::default()
        }),
    );
    let text = screen(&result, 80, 24, &Theme::plain());
    let Some(Ok(data)) = result.chart.as_ref().unwrap().data() else {
        panic!("the chart has data");
    };
    assert!(text.contains(&data.title), "{text}");
    assert!(text.contains("load"), "{text}");
    assert!(text.contains('·'), "{text}");
    // The ticks of the Y axis are round numbers.
    assert!(text.contains("100") || text.contains("80"), "{text}");
}

#[test]
fn the_number_format_changes_the_full_values_and_keeps_the_short_axis() {
    let result = table(
        &["region", "sales"],
        &[&["north", "12345.5"], &["south", "800"]],
        Some(bars(vec![1])),
    );
    for (format, full) in [
        (NumberFormat::Plain, "12345.5"),
        (NumberFormat::Comma, "12,345.5"),
        (NumberFormat::Dot, "12.345,5"),
        (NumberFormat::ThinSpace, "12\u{202f}345.5"),
    ] {
        let text = screen_with(&result, (80, 20), &Theme::plain(), format);
        assert!(text.contains(full), "{format:?}: {text}");
    }
}

#[test]
fn a_sum_by_label_joins_the_repeated_labels_in_one_bar() {
    let result = table(
        &["region", "sales"],
        &[&["north", "10"], &["south", "4"], &["north", "5"]],
        Some(ChartSpec {
            aggregate: Aggregate::Sum,
            ..bars(vec![1])
        }),
    );
    let text = screen(&result, 80, 20, &Theme::plain());
    assert_eq!(text.matches("north").count(), 1, "{text}");
    assert!(text.contains("15"), "{text}");
}

#[test]
fn the_chart_panel_previews_applies_cancels_and_explains_a_refusal() {
    let mut result = table(
        &["region", "sales"],
        &[&["north", "10"], &["south", "4"]],
        Some(bars(vec![1])),
    );
    let kind = |result: &ResultTab| {
        let chart = result.chart.as_ref().unwrap();
        chart.spec.as_ref().ok().map(|spec| spec.kind)
    };
    result.open_chart_panel();
    let text = screen_with(&result, (100, 24), &Theme::plain(), NumberFormat::Plain);
    assert!(text.contains(text::CHART_PANEL_TITLE), "{text}");
    assert!(
        text.contains("text·2"),
        "the type of a column shows: {text}"
    );
    // Bar → Volume: a text X makes no volume. The chart stays and the panel explains.
    result.on_chart_panel_key(PanelKey::Right);
    assert_eq!(kind(&result), Some(ChartKind::Bar));
    let text = screen_with(&result, (100, 24), &Theme::plain(), NumberFormat::Plain);
    assert!(text.contains("A volume needs"), "{text}");
    result.on_chart_panel_key(PanelKey::Apply);
    assert!(
        result.chart_panel.is_some(),
        "a refused chart is not applied"
    );
    // The X of the rows draws bars at once, as a preview.
    result.on_chart_panel_key(PanelKey::Left);
    result.on_chart_panel_click(PanelRow::X);
    assert_eq!(result.chart_panel.as_ref().unwrap().draft.x, Some(1));
    result.on_chart_panel_key(PanelKey::Cancel);
    assert!(result.chart_panel.is_none());
    assert_eq!(result.chart_spec, Some(bars(vec![1])));
    // Enter applies the change.
    result.open_chart_panel();
    result.on_chart_panel_click(PanelRow::Order);
    result.on_chart_panel_key(PanelKey::Apply);
    assert!(result.chart_panel.is_none());
    assert_ne!(result.chart_spec, Some(bars(vec![1])));
}

#[test]
fn the_chart_panel_covers_a_narrow_chart_and_fits_80_by_24_without_colors() {
    let mut result = table(
        &["region", "sales"],
        &[&["north", "10"], &["south", "4"]],
        Some(bars(vec![1])),
    );
    result.open_chart_panel();
    let text = screen_with(&result, (60, 24), &Theme::plain(), NumberFormat::Plain);
    assert!(text.contains(text::CHART_PANEL_TITLE), "{text}");
    assert!(text.contains(text::CHART_APPLY), "{text}");
    let text = screen_with(&result, (80, 24), &Theme::plain(), NumberFormat::Plain);
    assert!(text.contains(text::CHART_CANCEL), "{text}");
    assert!(
        text.contains("north"),
        "the chart stays at the left: {text}"
    );
}
