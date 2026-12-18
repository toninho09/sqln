//! The SVG picture of a chart: the visible series or bars, the axes, and the legend.

use std::fmt::Write;

use unicode_width::UnicodeWidthChar;
use unicode_width::UnicodeWidthStr;

use super::{
    Bar, ChartData, ChartKind, NumberFormat, Series, full_value, nice_axis, span_text, time_axis,
    time_label, value_label,
};
use crate::grid::printable;
use crate::text::{CHART_EXPORT_EMPTY, CHART_EXPORT_HIDDEN, chart_series_hidden};

const WIDTH: f64 = 900.0;
const HEIGHT: f64 = 540.0;
const LEFT: f64 = 80.0;
const RIGHT: f64 = 870.0;
const TOP: f64 = 50.0;
const BOTTOM: f64 = 440.0;
/// The rows of the text under the plot.
const LABEL_Y: f64 = 462.0;
const X_TITLE_Y: f64 = 484.0;
const LEGEND_Y: f64 = 500.0;
const NOTE_Y: f64 = 532.0;
/// The most ticks of an axis.
const TICKS: usize = 6;
/// The most columns of one name of the legend.
const NAME_COLUMNS: usize = 24;
/// The width of one column of the text of the legend.
const COLUMN: f64 = 8.0;
const COLORS: [&str; 6] = [
    "#2f6feb", "#d35400", "#188038", "#9c27b0", "#c62828", "#00838f",
];

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in printable(text).chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\u{fffe}' | '\u{ffff}' => out.push('\u{fffd}'),
            c => out.push(c),
        }
    }
    out
}

fn x_of(value: f64, (min, max): (f64, f64)) -> f64 {
    LEFT + (value - min) / (max - min) * (RIGHT - LEFT)
}

fn y_of(value: f64, (min, max): (f64, f64)) -> f64 {
    BOTTOM - (value - min) / (max - min) * (BOTTOM - TOP)
}

/// Writes the title, the names of the axes, the value ticks with their grid lines, and
/// the X labels at their places.
fn frame(
    svg: &mut String,
    data: &ChartData,
    x_labels: &[(f64, String)],
    y_ticks: &[f64],
    y_range: (f64, f64),
) {
    let _ = writeln!(
        svg,
        "<text x=\"{LEFT}\" y=\"22\" font-size=\"15\" font-weight=\"bold\" fill=\"#222222\">{}</text>",
        escape(&data.title),
    );
    if !data.y_title.is_empty() {
        let _ = writeln!(
            svg,
            "<text x=\"{LEFT}\" y=\"{}\" fill=\"#666666\">{}</text>",
            TOP - 12.0,
            escape(&data.y_title),
        );
    }
    if !data.x_title.is_empty() {
        let _ = writeln!(
            svg,
            "<text x=\"{RIGHT}\" y=\"{X_TITLE_Y}\" text-anchor=\"end\" fill=\"#666666\">{}</text>",
            escape(&data.x_title),
        );
    }
    for &tick in y_ticks {
        let y = y_of(tick, y_range);
        let _ = writeln!(
            svg,
            "<line x1=\"{LEFT}\" y1=\"{y:.1}\" x2=\"{RIGHT}\" y2=\"{y:.1}\" stroke=\"#eeeeee\"/>\
             \n<text x=\"{}\" y=\"{:.1}\" text-anchor=\"end\" fill=\"#444444\">{}</text>",
            LEFT - 8.0,
            y + 4.0,
            escape(&value_label(tick)),
        );
    }
    for (x, label) in x_labels {
        let _ = writeln!(
            svg,
            "<text x=\"{x:.1}\" y=\"{LABEL_Y}\" text-anchor=\"middle\" fill=\"#444444\">{}</text>",
            escape(label),
        );
    }
    let _ = writeln!(
        svg,
        "<line x1=\"{LEFT}\" y1=\"{BOTTOM}\" x2=\"{RIGHT}\" y2=\"{BOTTOM}\" stroke=\"#999999\"/>\
         \n<line x1=\"{LEFT}\" y1=\"{TOP}\" x2=\"{LEFT}\" y2=\"{BOTTOM}\" stroke=\"#999999\"/>"
    );
}

/// The name with at most `NAME_COLUMNS` columns. A cut name ends with an ellipsis.
fn short_name(name: &str) -> String {
    if name.width() <= NAME_COLUMNS {
        return name.to_owned();
    }
    let mut short: String = name
        .chars()
        .scan(0usize, |used, c| {
            *used += c.width().unwrap_or(0);
            Some((*used < NAME_COLUMNS).then_some(c))
        })
        .take_while(Option::is_some)
        .flatten()
        .collect();
    short.push('…');
    short
}

/// Writes the legend in one row. The entries without a place give the last one to
/// their count.
fn legend(svg: &mut String, names: impl Iterator<Item = (usize, String)>) {
    let mut entries = Vec::new();
    let mut x = LEFT;
    let mut rest = 0;
    for (index, name) in names {
        let name = short_name(&name);
        let width = 30.0 + name.width() as f64 * COLUMN;
        if x + width > RIGHT {
            rest += 1;
            continue;
        }
        entries.push((x, index, name));
        x += width;
    }
    let mut count = None;
    if rest > 0 {
        rest += 1;
        count = entries.pop().map(|(x, ..)| (x, rest));
    }
    for (x, index, name) in entries {
        let color = COLORS[index % COLORS.len()];
        let _ = writeln!(
            svg,
            "<rect x=\"{x:.1}\" y=\"{LEGEND_Y}\" width=\"12\" height=\"12\" fill=\"{color}\"/>"
        );
        let _ = writeln!(
            svg,
            "<text x=\"{:.1}\" y=\"{}\" fill=\"#222222\">{}</text>",
            x + 18.0,
            LEGEND_Y + 11.0,
            escape(&name),
        );
    }
    if let Some((x, count)) = count {
        let _ = writeln!(
            svg,
            "<text x=\"{x:.1}\" y=\"{}\" fill=\"#222222\">+{count}</text>",
            LEGEND_Y + 11.0,
        );
    }
}

fn lines_svg(svg: &mut String, data: &ChartData, hidden: &[bool]) {
    let (x_range, x_ticks) = if data.time {
        time_axis(data.x.0, data.x.1, TICKS)
    } else {
        nice_axis(data.x.0, data.x.1, TICKS)
    };
    let (y_range, y_ticks) = nice_axis(data.y.0, data.y.1, TICKS);
    let span = x_range.1 - x_range.0;
    let x_labels: Vec<(f64, String)> = x_ticks
        .iter()
        .map(|&tick| {
            let label = if data.time {
                time_label(tick, span)
            } else {
                value_label(tick)
            };
            (x_of(tick, x_range), label)
        })
        .collect();
    frame(svg, data, &x_labels, &y_ticks, y_range);
    let visible: Vec<(usize, &Series)> = data
        .series
        .iter()
        .enumerate()
        .filter(|(index, _)| !hidden.get(*index).copied().unwrap_or(false))
        .collect();
    for (index, series) in &visible {
        let color = COLORS[index % COLORS.len()];
        let reduced = series.reduced(x_range.0, x_range.1, 400);
        if reduced.is_empty() {
            continue;
        }
        let _ = write!(
            svg,
            "<polyline fill=\"none\" stroke=\"{color}\" stroke-width=\"2\" points=\""
        );
        for (x, y) in reduced {
            let _ = write!(svg, "{:.2},{:.2} ", x_of(x, x_range), y_of(y, y_range));
        }
        svg.push_str("\"/>\n");
    }
    legend(
        svg,
        visible
            .into_iter()
            .map(|(index, series)| (index, series.name.clone())),
    );
}

/// One column per bar. The bars of one label stand side by side, with the color of
/// their series; a chart of one series gives each bar its own color.
fn bars_svg(svg: &mut String, data: &ChartData, hidden: &[bool], format: NumberFormat) {
    let shown = data.shown_bars(hidden);
    let (low, high) = data.bar_range(&shown);
    let (y_range, y_ticks) = nice_axis(low, high, TICKS);
    let grouped = data.bar_series.len() > 1;
    let bars: Vec<&Bar> = shown.iter().map(|&index| &data.bars[index]).collect();
    // The place of each bar: its group and its place in the group.
    let mut groups: Vec<(usize, usize)> = Vec::new();
    let mut labels: Vec<&str> = Vec::new();
    let mut sizes: Vec<usize> = Vec::new();
    for (index, bar) in bars.iter().enumerate() {
        let same = grouped && labels.last() == Some(&bar.label.as_str());
        if !same {
            labels.push(&bar.label);
            sizes.push(0);
        }
        let group = labels.len() - 1;
        sizes[group] += 1;
        let place = if same { groups[index - 1].1 + 1 } else { 0 };
        groups.push((group, place));
    }
    let count = labels.len().max(1);
    let width = (RIGHT - LEFT) / count as f64;
    let shown: Vec<(f64, String)> = [0, count / 2, count - 1]
        .into_iter()
        .filter(|&group| group < labels.len())
        .fold(Vec::new(), |mut shown: Vec<usize>, group| {
            if !shown.contains(&group) {
                shown.push(group);
            }
            shown
        })
        .into_iter()
        .map(|group| {
            (
                LEFT + width * (group as f64 + 0.5),
                labels[group].to_owned(),
            )
        })
        .collect();
    frame(svg, data, &shown, &y_ticks, y_range);
    // A bar starts at the zero line, or at the edge of the range when it has no zero.
    let zero = y_of(0.0_f64.clamp(y_range.0, y_range.1), y_range);
    for (index, bar) in bars.iter().enumerate() {
        let (group, place) = groups[index];
        let inner = width * 0.7 / sizes[group].max(1) as f64;
        let end = y_of(bar.value.clamp(y_range.0, y_range.1), y_range);
        let height = (zero - end).abs();
        let x = LEFT + width * group as f64 + width * 0.15 + inner * place as f64;
        let color = if grouped {
            COLORS[bar.series % COLORS.len()]
        } else {
            COLORS[index % COLORS.len()]
        };
        let _ = writeln!(
            svg,
            "<rect x=\"{x:.2}\" y=\"{:.2}\" width=\"{inner:.2}\" height=\"{height:.2}\" fill=\"{color}\">\
             <title>{} {}</title></rect>",
            end.min(zero),
            escape(&bar.label),
            escape(&full_value(bar.value, format)),
        );
    }
    if grouped {
        legend(
            svg,
            data.bar_series
                .iter()
                .cloned()
                .enumerate()
                .filter(|(index, _)| !hidden.get(*index).copied().unwrap_or(false)),
        );
    } else {
        legend(
            svg,
            bars.iter()
                .enumerate()
                .map(|(index, bar)| (index, bar.label.clone())),
        );
    }
}

/// Writes the chart as an SVG document. `scale` multiplies the size of the picture while
/// the coordinates of the view box stay the same. `format` writes the full numbers.
pub fn to_svg(
    data: &ChartData,
    hidden: &[bool],
    scale: u32,
    format: NumberFormat,
) -> Result<String, &'static str> {
    if data.is_empty() {
        return Err(CHART_EXPORT_EMPTY);
    }
    let scale = scale.clamp(1, 8);
    let bars = !data.bars.is_empty();
    let all_hidden = if bars {
        data.shown_bars(hidden).is_empty()
    } else {
        data.series.iter().enumerate().all(|(index, series)| {
            hidden.get(index).copied().unwrap_or(false) || series.points.is_empty()
        })
    };
    if all_hidden {
        return Err(CHART_EXPORT_HIDDEN);
    }
    let width = WIDTH * scale as f64;
    let height = HEIGHT * scale as f64;
    let mut svg = String::new();
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width:.0}\" height=\"{height:.0}\" \
         viewBox=\"0 0 {WIDTH} {HEIGHT}\" font-family=\"monospace\" font-size=\"13\">"
    );
    let _ = writeln!(
        svg,
        "<rect width=\"{WIDTH}\" height=\"{HEIGHT}\" fill=\"#ffffff\"/>"
    );
    if bars {
        bars_svg(&mut svg, data, hidden, format);
    } else {
        lines_svg(&mut svg, data, hidden);
    }
    // The note under the legend: the interval of a volume, and the count of the hidden
    // series.
    let mut note = Vec::new();
    if data.kind == ChartKind::Volume && data.bucket > 0.0 {
        note.push(format!("bucket {}", span_text(data.bucket)));
    }
    let hidden_count = hidden.iter().filter(|hidden| **hidden).count();
    if hidden_count > 0 {
        note.push(chart_series_hidden(hidden_count));
    }
    if !note.is_empty() {
        let _ = writeln!(
            svg,
            "<text x=\"{LEFT}\" y=\"{NOTE_Y}\" fill=\"#666666\">{}</text>",
            escape(&note.join(" · "))
        );
    }
    svg.push_str("</svg>\n");
    Ok(svg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::{ChartData, ChartKind, Series};

    fn data() -> ChartData {
        let mut data = ChartData::default();
        data.kind = ChartKind::Line;
        data.series = vec![
            Series {
                name: "a <b>".to_owned(),
                points: vec![(0.0, 1.0), (1.0, 2.0)],
                max: 2.0,
            },
            Series {
                name: "hidden".to_owned(),
                points: vec![(0.0, 5.0), (1.0, 6.0)],
                max: 6.0,
            },
        ];
        data.x = (0.0, 1.0);
        data.y = (1.0, 6.0);
        data
    }

    #[test]
    fn a_chart_writes_visible_series_escapes_names_and_scales_the_size() {
        let svg = to_svg(&data(), &[false, true], 2, NumberFormat::ThinSpace).unwrap();
        assert!(svg.contains("width=\"1800\" height=\"1080\""), "{svg}");
        assert!(svg.contains("viewBox=\"0 0 900 540\""), "{svg}");
        assert!(svg.contains("<polyline"), "{svg}");
        assert!(svg.contains("a &lt;b&gt;"), "{svg}");
        assert!(!svg.contains(">hidden<"), "{svg}");
    }

    #[test]
    fn an_empty_or_all_hidden_chart_is_refused() {
        let empty = ChartData::default();
        assert!(to_svg(&empty, &[], 1, NumberFormat::ThinSpace).is_err());
        assert!(to_svg(&data(), &[true, true], 1, NumberFormat::ThinSpace).is_err());
    }

    #[test]
    fn a_bar_chart_writes_one_rectangle_per_bar() {
        let mut data = ChartData::default();
        data.kind = ChartKind::Bar;
        data.bars = vec![
            super::super::Bar {
                label: "one".to_owned(),
                value: 2.0,
                series: 0,
            },
            super::super::Bar {
                label: "two".to_owned(),
                value: 4.0,
                series: 0,
            },
        ];
        data.y = (0.0, 4.0);
        let svg = to_svg(&data, &[], 1, NumberFormat::ThinSpace).unwrap();
        assert!(svg.matches("<rect").count() >= 3, "{svg}");
        assert!(svg.contains(">one<") && svg.contains(">two<"), "{svg}");
    }

    #[test]
    fn a_hidden_series_of_bars_leaves_the_picture_and_all_hidden_is_refused() {
        let mut data = ChartData::default();
        data.kind = ChartKind::Bar;
        data.bar_series = vec!["q1".to_owned(), "q2".to_owned()];
        data.bars = vec![
            super::super::Bar {
                label: "north".to_owned(),
                value: 2.0,
                series: 0,
            },
            super::super::Bar {
                label: "north".to_owned(),
                value: 400.0,
                series: 1,
            },
        ];
        data.y = (0.0, 400.0);
        let svg = to_svg(&data, &[false, true], 1, NumberFormat::Plain).unwrap();
        assert!(svg.contains(">q1<") && !svg.contains(">q2<"), "{svg}");
        assert!(
            !svg.contains("400"),
            "the range follows the shown bars: {svg}"
        );
        assert!(
            svg.contains(">1 hidden</text>"),
            "the note counts it: {svg}"
        );
        let all = to_svg(&data, &[false, false], 1, NumberFormat::Plain).unwrap();
        assert!(!all.contains("hidden"), "{all}");
        assert_eq!(
            to_svg(&data, &[true, true], 1, NumberFormat::Plain),
            Err(CHART_EXPORT_HIDDEN)
        );
    }

    #[test]
    fn a_negative_bar_starts_at_the_zero_line() {
        let mut data = ChartData::default();
        data.kind = ChartKind::Bar;
        // The other bars give the range from -10 to 10, so the zero line is in the middle.
        data.bars = [("loss", -5.0), ("low", -10.0), ("high", 10.0)]
            .into_iter()
            .map(|(label, value)| super::super::Bar {
                label: label.to_owned(),
                value,
                series: 0,
            })
            .collect();
        data.y = (-10.0, 10.0);
        let svg = to_svg(&data, &[], 1, NumberFormat::ThinSpace).unwrap();
        assert!(
            svg.contains("y=\"245.00\"") && svg.contains("height=\"97.50\""),
            "{svg}"
        );
    }

    #[test]
    fn a_chart_writes_its_title_the_axis_names_and_round_ticks() {
        let mut data = data();
        data.title = "price by day".to_owned();
        data.x_title = "day".to_owned();
        data.y_title = "price".to_owned();
        data.y = (0.0, 9.3);
        let svg = to_svg(&data, &[], 1, NumberFormat::ThinSpace).unwrap();
        assert!(svg.contains(">price by day</text>"), "{svg}");
        assert!(
            svg.contains(">day</text>") && svg.contains(">price</text>"),
            "{svg}"
        );
        for tick in ["0", "2", "4", "6", "8", "10"] {
            assert!(svg.contains(&format!(">{tick}</text>")), "{tick}: {svg}");
        }
    }

    #[test]
    fn grouped_bars_stand_side_by_side_in_the_color_of_their_series_with_full_values() {
        let mut data = ChartData::default();
        data.kind = ChartKind::Bar;
        data.bar_series = vec!["2025".to_owned(), "2026".to_owned()];
        let bar = |label: &str, value: f64, series: usize| super::super::Bar {
            label: label.to_owned(),
            value,
            series,
        };
        data.bars = vec![
            bar("north", 1234.5, 0),
            bar("north", 2.0, 1),
            bar("south", 3.0, 0),
        ];
        data.y = (0.0, 1234.5);
        let svg = to_svg(&data, &[], 1, NumberFormat::Comma).unwrap();
        assert!(svg.contains("<title>north 1,234.5</title>"), "{svg}");
        assert_eq!(
            svg.matches(&format!("fill=\"{}\">", COLORS[0])).count(),
            2,
            "{svg}"
        );
        assert_eq!(
            svg.matches(&format!("fill=\"{}\">", COLORS[1])).count(),
            1,
            "{svg}"
        );
        assert!(
            svg.contains(">2025</text>") && svg.contains(">2026</text>"),
            "{svg}"
        );
    }

    #[test]
    fn a_long_legend_cuts_the_names_and_counts_the_entries_without_a_place() {
        let names = (0..12).map(|index| (index, format!("series number {index} of a long name")));
        let mut svg = String::new();
        legend(&mut svg, names);
        assert!(svg.contains(">series number 0 of a lo…</text>"), "{svg}");
        assert!(svg.contains(">series number 1 of a lo…</text>"), "{svg}");
        assert!(svg.contains(">+10</text>"), "{svg}");
        assert!(!svg.contains("series number 2"), "{svg}");
    }
}
