//! Draws the chart view of a result: lines over time, counts of events, or bars.

use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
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
    let [plot, legend, footer] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(u16::from(data.bars.is_empty())),
        Constraint::Length(1),
    ])
    .areas(area);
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
    let x_labels: Vec<Span<'_>> = if data.time {
        time_labels(x_min, x_max)
            .into_iter()
            .map(Span::raw)
            .collect()
    } else {
        [x_min, (x_min + x_max) / 2.0, x_max]
            .into_iter()
            .map(|value| Span::raw(value_label(value)))
            .collect()
    };
    let y_labels: Vec<Span<'_>> = [y_min, (y_min + y_max) / 2.0, y_max]
        .into_iter()
        .map(|value| Span::raw(value_label(value)))
        .collect();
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
    let mut used = 1;
    let width = usize::from(area.width);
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
        let mut style = if hidden {
            theme.hint
        } else {
            styles[index % styles.len()]
        };
        if index == chart.selected && focused {
            style = style.add_modifier(Modifier::REVERSED);
        } else if index == chart.selected {
            style = style.add_modifier(Modifier::UNDERLINED);
        }
        spans.push(Span::styled(label, style));
        spans.push(Span::raw("  "));
        used += label_width + 2;
        if used >= width {
            break;
        }
    }
    Paragraph::new(Line::from(spans)).render(area, buffer);
}

fn first_legend_item(chart: &ChartView, data: &ChartData, width: usize) -> usize {
    let mut used = 1;
    for (index, series) in data.series.iter().enumerate().take(chart.selected + 1) {
        used += format!("■{} {}", index + 1, series.name).width() + 2;
    }
    if used <= width { 0 } else { chart.selected }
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
    let cursor = chart.cursor.unwrap_or(0);
    let top = (cursor + 1).saturating_sub(rows);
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
