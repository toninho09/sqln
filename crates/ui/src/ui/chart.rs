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
use crate::chart::{
    Bar, ChartData, ChartKind, NumberFormat, full_value, nice_axis, span_text, spread, time_axis,
    time_label, value_label,
};
use crate::chart_view::ChartView;
use crate::text;

/// The smallest area that holds a chart.
const MIN_WIDTH: u16 = 24;
const MIN_HEIGHT: u16 = 5;
/// The smallest area that also holds the title row, and the plot that also holds the
/// name of the value axis.
const TITLE_HEIGHT: u16 = 8;
const Y_TITLE_HEIGHT: u16 = 8;
/// The most ticks of an axis.
const MAX_TICKS: usize = 6;
/// The blocks of a bar in eighths of a cell, from one eighth to a full cell.
const EIGHTHS: [char; 8] = ['▏', '▎', '▍', '▌', '▋', '▊', '▉', '█'];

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

fn series_style(theme: &Theme, index: usize) -> Style {
    let styles = series_styles(theme);
    styles[index % styles.len()]
}

/// Draws the chart of a result in the area of its grid.
pub fn draw_chart(
    buffer: &mut Buffer,
    area: Rect,
    chart: &ChartView,
    focused: bool,
    theme: &Theme,
    format: NumberFormat,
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
    let [title, plot, legend, footer] = chart_areas(area, data);
    if title.height > 0 {
        let (line, _) = fit(&format!(" {}", data.title), usize::from(title.width));
        Paragraph::new(line)
            .style(theme.base.add_modifier(Modifier::BOLD))
            .render(title, buffer);
    }
    if data.bars.is_empty() {
        draw_lines(buffer, plot, chart, data, theme);
    } else {
        draw_bars(buffer, plot, chart, data, focused, theme, format);
    }
    draw_legend(buffer, legend, chart, data, focused, theme);
    let line = chart
        .cursor_line(format)
        .unwrap_or_else(|| summary(data, chart.hidden_count()));
    let (line, _) = fit(&format!(" {line}"), usize::from(footer.width));
    Paragraph::new(line)
        .style(theme.hint)
        .render(footer, buffer);
}

/// True when the chart shows a legend: lines, or bars of more than one series.
fn has_legend(data: &ChartData) -> bool {
    data.bars.is_empty() || data.bar_series.len() > 1
}

/// The title row, the plot, the legend row, and the footer row. The drawing and the
/// mouse share it.
fn chart_areas(area: Rect, data: &ChartData) -> [Rect; 4] {
    Layout::vertical([
        Constraint::Length(u16::from(area.height >= TITLE_HEIGHT)),
        Constraint::Min(0),
        Constraint::Length(u16::from(has_legend(data))),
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
    let [_, plot, legend, _] = chart_areas(area, data);
    if !data.bars.is_empty() && plot.contains(position) {
        let bar = bars_top(chart, plot) + usize::from(position.y - plot.y);
        return (bar < chart.shown_bars().len()).then_some(ChartHit::Bar(bar));
    }
    if legend.contains(position) {
        let offset = usize::from(position.x - legend.x);
        return legend_items(chart, data, usize::from(legend.width))
            .into_iter()
            .find(|item| offset >= item.start && offset < item.start + item.width)
            .map(|item| ChartHit::Series(item.index));
    }
    if !data.bars.is_empty() {
        return None;
    }
    let layout = LineLayout::new(data, plot);
    if layout.graph.contains(position) {
        return Some(ChartHit::Point(layout.x_at(position.x)));
    }
    None
}

fn message(buffer: &mut Buffer, area: Rect, reason: &str, theme: &Theme) {
    Paragraph::new(format!(" {reason}"))
        .style(theme.hint)
        .wrap(Wrap { trim: false })
        .render(area, buffer);
}

/// The counts under the chart while it has no cursor, with the count of the series
/// that the user hid.
fn summary(data: &ChartData, hidden: usize) -> String {
    let count = if data.bars.is_empty() {
        data.series.len()
    } else {
        data.bars.len()
    };
    let mut parts = vec![text::chart_count(data.kind, count)];
    if data.kind == ChartKind::Volume && data.bucket > 0.0 {
        parts.push(text::chart_bucket(&span_text(data.bucket)));
    }
    if hidden > 0 {
        parts.push(text::chart_series_hidden(hidden));
    }
    if data.hidden > 0 {
        parts.push(text::chart_hidden(data.hidden));
    }
    if data.skipped > 0 {
        parts.push(text::chart_skipped(data.skipped));
    }
    parts.join(" · ")
}

/// The places of the parts of a chart of lines in its plot: the row of the value axis
/// name, the graph, and the round ticks of both axes. It repeats the layout of the
/// ratatui `Chart`: the widest Y label left of the Y axis, at most a third of the width,
/// then one column for the axis line, and two rows under the graph for the X axis line
/// and its labels. The drawing and the mouse share it, and a test checks it against the
/// drawn cursor.
struct LineLayout {
    /// The plot without the row of the name of the value axis.
    chart: Rect,
    /// The row of the name of the value axis, empty in a small plot.
    y_title: Rect,
    /// The area of the points.
    graph: Rect,
    x_bounds: (f64, f64),
    x_ticks: Vec<f64>,
    y_bounds: (f64, f64),
    y_ticks: Vec<f64>,
    y_labels: Vec<String>,
}

impl LineLayout {
    fn new(data: &ChartData, plot: Rect) -> Self {
        let [y_title, chart] = Layout::vertical([
            Constraint::Length(u16::from(plot.height >= Y_TITLE_HEIGHT)),
            Constraint::Min(0),
        ])
        .areas(plot);
        let rows = usize::from(chart.height.saturating_sub(2));
        let y_count = (rows / 3 + 1).clamp(2, MAX_TICKS);
        let x_count = (usize::from(chart.width) / 14).clamp(2, MAX_TICKS);
        let (y_bounds, y_ticks) = nice_axis(data.y.0, data.y.1, y_count);
        let (x_bounds, x_ticks) = if data.time {
            time_axis(data.x.0, data.x.1, x_count)
        } else {
            nice_axis(data.x.0, data.x.1, x_count)
        };
        let y_labels: Vec<String> = y_ticks.iter().copied().map(value_label).collect();
        let label_width = y_labels
            .iter()
            .map(|label| label.width())
            .max()
            .unwrap_or(0);
        let left = u16::try_from(label_width)
            .unwrap_or(u16::MAX)
            .min(chart.width / 3);
        let mut x = chart.x + left;
        if x + 1 < chart.right() {
            x += 1;
        }
        let graph = Rect::new(
            x,
            chart.y,
            chart.right().saturating_sub(x),
            chart.height.saturating_sub(2).max(1),
        );
        Self {
            chart,
            y_title,
            graph,
            x_bounds,
            x_ticks,
            y_bounds,
            y_ticks,
            y_labels,
        }
    }

    /// The value of the X axis under a column of the graph.
    fn x_at(&self, column: u16) -> f64 {
        // The canvas has two braille dots per column.
        let dots = f64::from(self.graph.width) * 2.0 - 1.0;
        let place = (f64::from(column.saturating_sub(self.graph.x)) * 2.0 + 0.5) / dots.max(1.0);
        let (min, max) = self.x_bounds;
        min + (max - min) * place.min(1.0)
    }

    /// The column of the graph that draws an X value, as the braille canvas does.
    fn column_of(&self, x: f64) -> Option<u16> {
        let (min, max) = self.x_bounds;
        if !(min..=max).contains(&x) || self.graph.width == 0 {
            return None;
        }
        let dots = f64::from(self.graph.width) * 2.0 - 1.0;
        let dot = ((x - min) * dots / (max - min)) as u16;
        Some(self.graph.x + dot / 2)
    }

    /// The row of the graph that draws a value, as the braille canvas does.
    fn row_of(&self, y: f64) -> Option<u16> {
        let (min, max) = self.y_bounds;
        if !(min..=max).contains(&y) || self.graph.height == 0 {
            return None;
        }
        let dots = f64::from(self.graph.height) * 4.0 - 1.0;
        let dot = ((max - y) * dots / (max - min)) as u16;
        Some(self.graph.y + dot / 4)
    }

    /// The rows of the Y ticks, at the places where ratatui draws their labels.
    fn tick_rows(&self) -> impl Iterator<Item = u16> + '_ {
        let count = self.y_ticks.len() as u16;
        let height = self.graph.height;
        (0..count).filter_map(move |index| {
            let dy = index * (height - 1) / (count - 1).max(1);
            (dy < height).then(|| self.graph.bottom() - 1 - dy)
        })
    }
}

fn draw_lines(buffer: &mut Buffer, area: Rect, chart: &ChartView, data: &ChartData, theme: &Theme) {
    let layout = LineLayout::new(data, area);
    let (x_min, x_max) = layout.x_bounds;
    let (y_min, y_max) = layout.y_bounds;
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
        let mut style = series_style(theme, index);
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
    let cursor = chart.cursor_point();
    let cursor_line = cursor.map(|(x, _)| [(x, y_min), (x, y_max)]);
    if let Some(line) = &cursor_line {
        datasets.push(
            Dataset::default()
                .marker(Marker::Braille)
                .graph_type(GraphType::Line)
                .style(theme.hint)
                .data(line),
        );
    }
    let y_labels: Vec<Span<'_>> = layout.y_labels.iter().map(Span::raw).collect();
    // Two empty X labels keep the rows of the X axis; the labels go at their ticks below.
    let x_labels = vec![Span::raw(""), Span::raw("")];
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
        .render(layout.chart, buffer);
    draw_grid(buffer, &layout, theme);
    draw_x_labels(buffer, &layout, data, theme);
    draw_axis_titles(buffer, &layout, data, theme);
    if let Some((x, y)) = cursor
        && let (Some(column), Some(row)) = (layout.column_of(x), layout.row_of(y))
    {
        let style = series_style(theme, chart.selected).add_modifier(Modifier::BOLD);
        buffer[(column, row)].set_char('●').set_style(style);
    }
}

/// A dotted line on the empty cells of each Y tick row.
fn draw_grid(buffer: &mut Buffer, layout: &LineLayout, theme: &Theme) {
    let graph = layout.graph;
    for row in layout.tick_rows() {
        for column in graph.x..graph.right() {
            let cell = &mut buffer[(column, row)];
            if cell.symbol() == " " {
                cell.set_char('·').set_style(theme.hint);
            }
        }
    }
}

/// The labels of the X ticks, centered under their columns. A label that touches the
/// one before it is left out.
fn draw_x_labels(buffer: &mut Buffer, layout: &LineLayout, data: &ChartData, theme: &Theme) {
    let row = layout.chart.bottom().saturating_sub(1);
    if row <= layout.graph.bottom() {
        return;
    }
    let (min, max) = layout.x_bounds;
    let mut free = layout.chart.x;
    for &tick in &layout.x_ticks {
        let label = if data.time {
            time_label(tick, max - min)
        } else {
            value_label(tick)
        };
        let Some(column) = layout.column_of(tick) else {
            continue;
        };
        let width = u16::try_from(label.width()).unwrap_or(u16::MAX);
        let start = column
            .saturating_sub(width / 2)
            .max(layout.chart.x)
            .min(layout.chart.right().saturating_sub(width));
        if start < free || start + width > layout.chart.right() {
            continue;
        }
        buffer.set_stringn(start, row, &label, usize::from(width), theme.hint);
        free = start + width + 1;
    }
}

/// The name of the value axis above it, and the name of the X axis at the right end of
/// the X axis line.
fn draw_axis_titles(buffer: &mut Buffer, layout: &LineLayout, data: &ChartData, theme: &Theme) {
    if layout.y_title.height > 0 && !data.y_title.is_empty() {
        let start = layout.graph.x.saturating_sub(1);
        let room = usize::from(layout.y_title.right().saturating_sub(start));
        let (title, _) = fit(&data.y_title, room);
        buffer.set_stringn(start, layout.y_title.y, &title, room, theme.hint);
    }
    let row = layout.graph.bottom();
    let width = usize::from(layout.graph.width);
    if data.x_title.is_empty() || row >= layout.chart.bottom() || width < 8 {
        return;
    }
    let (title, used) = fit(&format!(" {} ", data.x_title), width / 2);
    let start = layout.graph.right() - u16::try_from(used).unwrap_or(0);
    buffer.set_stringn(start, row, &title, used, theme.hint);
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
    let mut spans = vec![Span::raw(" ")];
    for item in legend_items(chart, data, usize::from(area.width)) {
        let index = item.index;
        let mut style = if chart.hidden.get(index).copied().unwrap_or(false) {
            theme.hint
        } else {
            series_style(theme, index)
        };
        if index == chart.selected {
            style = style.add_modifier(if focused {
                Modifier::REVERSED
            } else {
                Modifier::UNDERLINED
            });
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

/// The names of the series of the legend: of the lines, or of the bars.
fn legend_names(data: &ChartData) -> Vec<&str> {
    if data.bars.is_empty() {
        data.series
            .iter()
            .map(|series| series.name.as_str())
            .collect()
    } else {
        data.bar_series.iter().map(String::as_str).collect()
    }
}

/// The items that fit on the legend row. The drawing and the mouse share them.
fn legend_items(chart: &ChartView, data: &ChartData, width: usize) -> Vec<LegendItem> {
    let names = legend_names(data);
    let mut items = Vec::new();
    let mut used = 1;
    // The legend starts at the selected series when the earlier ones leave it out.
    let start = first_legend_item(chart, &names, width);
    for (index, name) in names.iter().enumerate().skip(start) {
        let hidden = chart.hidden.get(index).copied().unwrap_or(false);
        let mark = if hidden { "·" } else { "■" };
        let label = format!("{mark}{} {name}", index + 1);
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

fn first_legend_item(chart: &ChartView, names: &[&str], width: usize) -> usize {
    let mut used = 1;
    for (index, name) in names.iter().enumerate().take(chart.selected + 1) {
        used += format!("■{} {name}", index + 1).width() + 2;
    }
    if used <= width {
        0
    } else {
        chart.selected.min(names.len().saturating_sub(1))
    }
}

/// The first bar on screen: the cursor row stays visible.
fn bars_top(chart: &ChartView, plot: Rect) -> usize {
    (chart.cursor.unwrap_or(0) + 1).saturating_sub(usize::from(plot.height))
}

/// The cells of a bar of `length` eighths. A bar that grows to the left has only half
/// blocks at its end, because Unicode has no right-aligned eighths.
fn bar_cells(length: usize, left: bool) -> String {
    let (full, part) = (length / 8, length % 8);
    let mut cells = "█".repeat(full);
    match (left, part) {
        (_, 0) => {}
        (false, part) => cells.push(EIGHTHS[part - 1]),
        (true, 1) => {}
        (true, 2..=5) => cells.insert(0, '▐'),
        (true, _) => cells.insert(0, '█'),
    }
    cells
}

/// One row per bar: its label, its bar from the zero column, and its full value. Bars of
/// more than one series show the label on the first bar of a group and the number of the
/// series before each bar. The cursor row stays visible.
fn draw_bars(
    buffer: &mut Buffer,
    area: Rect,
    chart: &ChartView,
    data: &ChartData,
    focused: bool,
    theme: &Theme,
    format: NumberFormat,
) {
    let rows = usize::from(area.height);
    let top = bars_top(chart, area);
    let width = usize::from(area.width);
    let grouped = data.bar_series.len() > 1;
    let shown = data.shown_bars(&chart.hidden);
    let bars: Vec<&Bar> = shown.iter().map(|&index| &data.bars[index]).collect();
    let label_width = bars
        .iter()
        .map(|bar| bar.label.width())
        .max()
        .unwrap_or(0)
        .min(width / 3);
    let number_width = if grouped {
        data.bar_series.len().to_string().len() + 1
    } else {
        0
    };
    let values: Vec<String> = bars
        .iter()
        .map(|bar| full_value(bar.value, format))
        .collect();
    let value_width = values
        .iter()
        .map(|value| value.width())
        .max()
        .unwrap_or(0)
        .min(width / 4);
    let bar_width = width.saturating_sub(label_width + number_width + value_width + 4);
    let (low, high) = data.bar_range(&shown);
    let (low, high) = spread(low, high);
    let span = high - low;
    let eighths = (bar_width * 8) as f64;
    let zero = ((-low / span) * bar_width as f64).round() as usize;
    for (offset, (bar, value)) in bars.iter().zip(&values).enumerate().skip(top).take(rows) {
        let y = area.y + (offset - top) as u16;
        let first = offset == 0 || bars[offset - 1].label != bar.label || !grouped;
        let label = if first { bar.label.as_str() } else { "" };
        let (label, used) = fit(label, label_width);
        let number = if grouped {
            format!("{:>w$} ", bar.series + 1, w = number_width - 1)
        } else {
            String::new()
        };
        let length = ((bar.value.abs() / span) * eighths).round() as usize;
        let cells = if bar.value < 0.0 {
            let mut cells = bar_cells(length.min(zero * 8), true);
            let drawn = cells.chars().count();
            cells.insert_str(0, &" ".repeat(zero.saturating_sub(drawn)));
            cells
        } else {
            let cells = bar_cells(length.min((bar_width - zero) * 8), false);
            format!("{}{cells}", " ".repeat(zero))
        };
        let drawn = cells.chars().count();
        let (value, _) = fit(value, value_width);
        let line = format!(
            " {label}{} {number}│{cells}{} {value}",
            " ".repeat(label_width - used),
            " ".repeat(bar_width.saturating_sub(drawn)),
        );
        let current = chart.cursor == Some(offset);
        let line_style = match (current, focused) {
            (true, true) => theme.cell_cursor,
            (true, false) => theme.cell_selected,
            _ => theme.base,
        };
        let row = Rect::new(area.x, y, area.width, 1);
        buffer.set_style(row, line_style);
        buffer.set_stringn(area.x, y, &line, width, line_style);
        let start = area.x + u16::try_from(3 + label_width + number_width).unwrap_or(0);
        if !current {
            let style = series_style(theme, bar.series);
            buffer.set_stringn(start, y, &cells, bar_width, style);
            if grouped {
                let at = start.saturating_sub(u16::try_from(number_width + 1).unwrap_or(0));
                buffer.set_stringn(at, y, number.trim_end(), number_width, style);
            }
        }
        // The zero column of a chart with negative bars, where no bar covers it.
        let at = start + u16::try_from(zero).unwrap_or(0);
        if zero > 0 && at < area.right() && buffer[(at, y)].symbol() == " " {
            buffer[(at, y)]
                .set_char('│')
                .set_style(line_style.patch(theme.hint));
        }
    }
}
