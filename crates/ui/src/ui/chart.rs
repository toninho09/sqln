//! Draws the chart view of a result: lines over time, counts of events, or bars.

use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Axis, Chart, Dataset, GraphType, Paragraph, Widget, Wrap};
use unicode_width::UnicodeWidthStr;

use super::kit::measure::fit;
use super::theme::Theme;
use crate::chart::{ChartData, ChartKind, time_labels, value_label};
use crate::chart_view::ChartView;
use crate::text;

/// The smallest area that holds a chart.
const MIN_WIDTH: u16 = 24;
const MIN_HEIGHT: u16 = 5;

/// The style of each series in turn. Without colors, the legend numbers tell them apart.
fn series_styles(theme: &Theme) -> [Style; 6] {
    let fg = |style: Style| {
        style
            .fg
            .map_or(Style::default(), |fg| Style::default().fg(fg))
    };
    [
        fg(theme.keyword),
        fg(theme.string),
        fg(theme.number),
        fg(theme.identifier),
        fg(theme.mark_bad),
        fg(theme.mark_good),
    ]
}

/// Draws the chart of a result in the area of its grid.
pub fn draw_chart(
    buffer: &mut Buffer,
    area: Rect,
    chart: &ChartView,
    focused: bool,
    theme: &Theme,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let data = match chart.data() {
        None => return message(buffer, area, text::CHART_READING, theme),
        Some(Err(reason)) => return message(buffer, area, reason, theme),
        Some(Ok(data)) if data.is_empty() => {
            return message(buffer, area, text::CHART_EMPTY, theme);
        }
        Some(Ok(data)) => data,
    };
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        return message(buffer, area, text::CHART_SMALL, theme);
    }
    let [plot, legend, footer] = chart_areas(area, data);
    if data.bars.is_empty() {
        draw_lines(buffer, plot, chart, data, theme);
        draw_legend(buffer, legend, chart, data, focused, theme);
    } else {
        draw_bars(buffer, plot, chart, data, focused, theme);
    }
    let line = chart.cursor_text().unwrap_or_else(|| summary(data));
    let (line, _) = fit(&format!(" {line}"), usize::from(footer.width));
    Paragraph::new(line)
        .style(theme.hint)
        .render(footer, buffer);
}

/// The plot, the legend row of the lines, and the footer row. The drawing and the mouse
/// share it.
fn chart_areas(area: Rect, data: &ChartData) -> [Rect; 3] {
    Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(u16::from(data.bars.is_empty())),
        Constraint::Length(1),
    ])
    .areas(area)
}

/// What a click on the chart reaches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChartHit {
    /// An item of the legend, by place of its series.
    Series(usize),
    /// A row of the bars, by place of its bar.
    Bar(usize),
    /// A column of the plot of the lines, as a value of the X axis.
    Point(f64),
}

/// Returns what a click at `position` reaches on a chart drawn in `area` by `draw_chart`.
pub fn chart_hit(area: Rect, chart: &ChartView, position: Position) -> Option<ChartHit> {
    let Some(Ok(data)) = chart.data() else {
        return None;
    };
    if data.is_empty() || area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        return None;
    }
    let [plot, legend, _] = chart_areas(area, data);
    if !data.bars.is_empty() {
        if !plot.contains(position) {
            return None;
        }
        let bar = bars_top(chart, plot) + usize::from(position.y - plot.y);
        return (bar < data.bars.len()).then_some(ChartHit::Bar(bar));
    }
    if legend.contains(position) {
        let offset = usize::from(position.x - legend.x);
        return legend_items(chart, data, usize::from(legend.width))
            .into_iter()
            .find(|item| offset >= item.start && offset < item.start + item.width)
            .map(|item| ChartHit::Series(item.index));
    }
    if plot.contains(position) {
        return line_x_at(data, plot, position.x).map(ChartHit::Point);
    }
    None
}

/// The value of the X axis under a column of the plot of the lines. The graph area
/// repeats the layout of the ratatui `Chart`: the widest label left of the Y axis, at
/// most a third of the width, then one column for the axis line. A test checks it
/// against the drawn cursor.
fn line_x_at(data: &ChartData, plot: Rect, column: u16) -> Option<f64> {
    let (x_labels, y_labels) = line_labels(data);
    let y_width = y_labels
        .iter()
        .map(|label| label.width())
        .max()
        .unwrap_or(0);
    // The X labels align left, and the last column of the first one is under the axis.
    let first_x = x_labels
        .first()
        .map_or(0, |label| label.width())
        .saturating_sub(1);
    let left = u16::try_from(y_width.max(first_x))
        .unwrap_or(u16::MAX)
        .min(plot.width / 3);
    let mut x = plot.x + left;
    if x + 1 < plot.right() {
        x += 1;
    }
    let width = plot.right().saturating_sub(x);
    if column < x || width == 0 {
        return None;
    }
    // The canvas has two braille dots per column.
    let dots = f64::from(width) * 2.0 - 1.0;
    let place = (f64::from(column - x) * 2.0 + 0.5) / dots.max(1.0);
    let (x_min, x_max) = spread(data.x);
    Some(x_min + (x_max - x_min) * place.min(1.0))
}

fn message(buffer: &mut Buffer, area: Rect, reason: &str, theme: &Theme) {
    Paragraph::new(format!(" {reason}"))
        .style(theme.hint)
        .wrap(Wrap { trim: false })
        .render(area, buffer);
}

/// The counts under the chart while it has no cursor.
fn summary(data: &ChartData) -> String {
    let count = if data.bars.is_empty() {
        data.series.len()
    } else {
        data.bars.len()
    };
    let mut parts = vec![text::chart_count(data.kind, count)];
    if data.kind == ChartKind::Volume && data.bucket > 0.0 {
        parts.push(text::chart_bucket(&time_label_span(data.bucket)));
    }
    if data.hidden > 0 {
        parts.push(text::chart_hidden(data.hidden));
    }
    if data.skipped > 0 {
        parts.push(text::chart_skipped(data.skipped));
    }
    parts.join(" · ")
}

/// The width of a bucket as text, such as `5m` or `1h`.
fn time_label_span(seconds: f64) -> String {
    const UNITS: [(f64, &str); 5] = [
        (86_400.0, "d"),
        (3600.0, "h"),
        (60.0, "m"),
        (1.0, "s"),
        (0.0, "s"),
    ];
    let (size, unit) = UNITS
        .iter()
        .copied()
        .find(|(size, _)| seconds >= *size && *size > 0.0)
        .unwrap_or((1.0, "s"));
    format!("{}{unit}", value_label(seconds / size))
}

fn draw_lines(buffer: &mut Buffer, area: Rect, chart: &ChartView, data: &ChartData, theme: &Theme) {
    let styles = series_styles(theme);
    let (x_min, x_max) = spread(data.x);
    let (y_min, y_max) = spread(data.y);
    let buckets = usize::from(area.width) * 2;
    let reduced: Vec<Vec<(f64, f64)>> = data
        .series
        .iter()
        .map(|series| series.reduced(x_min, x_max, buckets))
        .collect();
    let graph = if data.kind == ChartKind::Volume {
        GraphType::Bar
    } else {
        GraphType::Line
    };
    let mut datasets: Vec<Dataset<'_>> = Vec::new();
    // The selected series is drawn last, so it stays on top.
    let order = (0..data.series.len())
        .filter(|&index| index != chart.selected)
        .chain(std::iter::once(chart.selected));
    for index in order {
        if chart.hidden.get(index).copied().unwrap_or(false) {
            continue;
        }
        let Some(points) = reduced.get(index) else {
            continue;
        };
        let mut style = styles[index % styles.len()];
        if index == chart.selected {
            style = style.add_modifier(Modifier::BOLD);
        }
        datasets.push(
            Dataset::default()
                .marker(Marker::Braille)
                .graph_type(graph)
                .style(style)
                .data(points),
        );
    }
    let cursor = chart.cursor_point().map(|(x, _)| [(x, y_min), (x, y_max)]);
    if let Some(line) = &cursor {
        datasets.push(
            Dataset::default()
                .marker(Marker::Braille)
                .graph_type(GraphType::Line)
                .style(theme.hint)
                .data(line),
        );
    }
    let (x_labels, y_labels) = line_labels(data);
    let x_labels: Vec<Span<'_>> = x_labels.into_iter().map(Span::raw).collect();
    let y_labels: Vec<Span<'_>> = y_labels.into_iter().map(Span::raw).collect();
    Chart::new(datasets)
        .style(theme.base)
        .x_axis(
            Axis::default()
                .style(theme.hint)
                .bounds([x_min, x_max])
                .labels(x_labels),
        )
        .y_axis(
            Axis::default()
                .style(theme.hint)
                .bounds([y_min, y_max])
                .labels(y_labels),
        )
        .legend_position(None)
        .render(area, buffer);
}

/// The labels of the X axis and of the Y axis of the lines.
fn line_labels(data: &ChartData) -> (Vec<String>, Vec<String>) {
    let (x_min, x_max) = spread(data.x);
    let (y_min, y_max) = spread(data.y);
    let x_labels = if data.time {
        time_labels(x_min, x_max).into_iter().collect()
    } else {
        [x_min, (x_min + x_max) / 2.0, x_max]
            .into_iter()
            .map(value_label)
            .collect()
    };
    let y_labels = [y_min, (y_min + y_max) / 2.0, y_max]
        .into_iter()
        .map(value_label)
        .collect();
    (x_labels, y_labels)
}

/// A range with room: a flat range grows around its value.
fn spread((min, max): (f64, f64)) -> (f64, f64) {
    if max > min {
        (min, max)
    } else if min == 0.0 {
        (0.0, 1.0)
    } else {
        let pad = min.abs() / 10.0;
        (min - pad, max + pad)
    }
}

/// The names of the series on one line. The selected series has the reverse style, and
/// a hidden series has a mark.
fn draw_legend(
    buffer: &mut Buffer,
    area: Rect,
    chart: &ChartView,
    data: &ChartData,
    focused: bool,
    theme: &Theme,
) {
    if area.height == 0 {
        return;
    }
    let styles = series_styles(theme);
    let mut spans = vec![Span::raw(" ")];
    for item in legend_items(chart, data, usize::from(area.width)) {
        let index = item.index;
        let mut style = if chart.hidden.get(index).copied().unwrap_or(false) {
            theme.hint
        } else {
            styles[index % styles.len()]
        };
        if index == chart.selected && focused {
            style = style.add_modifier(Modifier::REVERSED);
        } else if index == chart.selected {
            style = style.add_modifier(Modifier::UNDERLINED);
        }
        spans.push(Span::styled(item.label, style));
        spans.push(Span::raw("  "));
    }
    Paragraph::new(Line::from(spans)).render(area, buffer);
}

/// An item of the legend: its series, its text, and its columns from the left of the row.
struct LegendItem {
    index: usize,
    label: String,
    start: usize,
    width: usize,
}

/// The items that fit on the legend row. The drawing and the mouse share them.
fn legend_items(chart: &ChartView, data: &ChartData, width: usize) -> Vec<LegendItem> {
    let mut items = Vec::new();
    let mut used = 1;
    // The legend starts at the selected series when the earlier ones leave it out.
    let start = first_legend_item(chart, data, width);
    for (index, series) in data.series.iter().enumerate().skip(start) {
        let hidden = chart.hidden.get(index).copied().unwrap_or(false);
        let mark = if hidden { "·" } else { "■" };
        let label = format!("{mark}{} {}", index + 1, series.name);
        let (label, label_width) = fit(&label, width.saturating_sub(used));
        if label_width == 0 {
            break;
        }
        items.push(LegendItem {
            index,
            label,
            start: used,
            width: label_width,
        });
        used += label_width + 2;
        if used >= width {
            break;
        }
    }
    items
}

fn first_legend_item(chart: &ChartView, data: &ChartData, width: usize) -> usize {
    let mut used = 1;
    for (index, series) in data.series.iter().enumerate().take(chart.selected + 1) {
        used += format!("■{} {}", index + 1, series.name).width() + 2;
    }
    if used <= width { 0 } else { chart.selected }
}

/// The first bar on screen: the cursor row stays visible.
fn bars_top(chart: &ChartView, plot: Rect) -> usize {
    (chart.cursor.unwrap_or(0) + 1).saturating_sub(usize::from(plot.height))
}

/// One row per bar: its label, its bar, and its value. The cursor row stays visible.
fn draw_bars(
    buffer: &mut Buffer,
    area: Rect,
    chart: &ChartView,
    data: &ChartData,
    focused: bool,
    theme: &Theme,
) {
    let rows = usize::from(area.height);
    let top = bars_top(chart, area);
    let label_width = data
        .bars
        .iter()
        .map(|bar| bar.label.width())
        .max()
        .unwrap_or(0)
        .min(usize::from(area.width) / 3);
    let values: Vec<String> = data.bars.iter().map(|bar| value_label(bar.value)).collect();
    let value_width = values.iter().map(|value| value.width()).max().unwrap_or(0);
    let bar_width = usize::from(area.width).saturating_sub(label_width + value_width + 4);
    let (low, high) = data.y;
    let span = (high - low).max(f64::MIN_POSITIVE);
    let style = series_styles(theme)[0];
    for (offset, (bar, value)) in data
        .bars
        .iter()
        .zip(&values)
        .enumerate()
        .skip(top)
        .take(rows)
    {
        let y = area.y + (offset - top) as u16;
        let (label, used) = fit(&bar.label, label_width);
        let length = ((bar.value.max(0.0) - low.max(0.0)) / span * bar_width as f64).round();
        let length = (length as usize).min(bar_width);
        let line = format!(
            " {label}{} │{}{} {value}",
            " ".repeat(label_width - used),
            "█".repeat(length),
            " ".repeat(bar_width - length),
        );
        let current = chart.cursor == Some(offset);
        let line_style = match (current, focused) {
            (true, true) => theme.cell_cursor,
            (true, false) => theme.cell_selected,
            _ => theme.base,
        };
        let row = Rect::new(area.x, y, area.width, 1);
        buffer.set_style(row, line_style);
        buffer.set_stringn(area.x, y, &line, usize::from(area.width), line_style);
        if !current {
            let start = area.x + 3 + label_width as u16;
            buffer.set_stringn(start, y, "█".repeat(length), length, style);
        }
    }
}
