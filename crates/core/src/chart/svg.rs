//! The SVG picture of a chart: the visible series or bars, the axes, and the legend.

use std::fmt::Write;

use unicode_width::UnicodeWidthChar;
use unicode_width::UnicodeWidthStr;

use super::{ChartData, ChartKind, Series, time_labels, value_label};
use crate::grid::printable;
use crate::text::{CHART_EXPORT_EMPTY, CHART_EXPORT_HIDDEN};

const WIDTH: f64 = 900.0;
const HEIGHT: f64 = 520.0;
const LEFT: f64 = 80.0;
const RIGHT: f64 = 870.0;
const TOP: f64 = 30.0;
const BOTTOM: f64 = 450.0;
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

fn x_of(value: f64, (min, max): (f64, f64)) -> f64 {
    LEFT + (value - min) / (max - min) * (RIGHT - LEFT)
}

fn y_of(value: f64, (min, max): (f64, f64)) -> f64 {
    BOTTOM - (value - min) / (max - min) * (BOTTOM - TOP)
}

fn axis_text(svg: &mut String, x_labels: [String; 3], y_labels: [String; 3]) {
    for (index, label) in x_labels.iter().enumerate() {
        let x = LEFT + (RIGHT - LEFT) * index as f64 / 2.0;
        let _ = writeln!(
            svg,
            "<text x=\"{x:.1}\" y=\"{}\" text-anchor=\"middle\" fill=\"#444444\">{}</text>",
            BOTTOM + 24.0,
            escape(label),
        );
    }
    for (index, label) in y_labels.iter().enumerate() {
        let y = BOTTOM - (BOTTOM - TOP) * index as f64 / 2.0;
        let _ = writeln!(
            svg,
            "<text x=\"{}\" y=\"{:.1}\" text-anchor=\"end\" fill=\"#444444\">{}</text>",
            LEFT - 8.0,
            y + 4.0,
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
            "<rect x=\"{x:.1}\" y=\"478\" width=\"12\" height=\"12\" fill=\"{color}\"/>"
        );
        let _ = writeln!(
            svg,
            "<text x=\"{:.1}\" y=\"489\" fill=\"#222222\">{}</text>",
            x + 18.0,
            escape(&name),
        );
    }
    if let Some((x, count)) = count {
        let _ = writeln!(
            svg,
            "<text x=\"{x:.1}\" y=\"489\" fill=\"#222222\">+{count}</text>"
        );
    }
}

fn lines_svg(svg: &mut String, data: &ChartData, hidden: &[bool]) {
    let (x_min, x_max) = spread(data.x);
    let (y_min, y_max) = spread(data.y);
    let x_range = (x_min, x_max);
    let y_range = (y_min, y_max);
    let visible: Vec<(usize, &Series)> = data
        .series
        .iter()
        .enumerate()
        .filter(|(index, _)| !hidden.get(*index).copied().unwrap_or(false))
        .collect();
    let x_labels = if data.time {
        time_labels(x_min, x_max)
    } else {
        [
            value_label(x_min),
            value_label((x_min + x_max) / 2.0),
            value_label(x_max),
        ]
    };
    let y_labels = [
        value_label(y_min),
        value_label((y_min + y_max) / 2.0),
        value_label(y_max),
    ];
    axis_text(svg, x_labels, y_labels);
    for (index, series) in &visible {
        let color = COLORS[index % COLORS.len()];
        let reduced = series.reduced(x_min, x_max, 400);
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

fn bars_svg(svg: &mut String, data: &ChartData) {
    let (y_min, y_max) = spread(data.y);
    let y_range = (y_min, y_max);
    let count = data.bars.len().max(1);
    let width = (RIGHT - LEFT) / count as f64;
    let y_labels = [
        value_label(y_min),
        value_label((y_min + y_max) / 2.0),
        value_label(y_max),
    ];
    let first = data
        .bars
        .first()
        .map_or_else(String::new, |bar| bar.label.clone());
    let last = data
        .bars
        .last()
        .map_or_else(String::new, |bar| bar.label.clone());
    let middle = data
        .bars
        .get(count / 2)
        .map_or_else(String::new, |bar| bar.label.clone());
    axis_text(svg, [first, middle, last], y_labels);
    // A bar starts at the zero line, or at the edge of the range when it has no zero.
    let zero = y_of(0.0_f64.clamp(y_min, y_max), y_range);
    for (index, bar) in data.bars.iter().enumerate() {
        let end = y_of(bar.value.clamp(y_min, y_max), y_range);
        let height = (zero - end).abs();
        let x = LEFT + width * index as f64 + width * 0.15;
        let _ = writeln!(
            svg,
            "<rect x=\"{x:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{height:.2}\" fill=\"{}\"/>",
            end.min(zero),
            width * 0.7,
            COLORS[index % COLORS.len()],
        );
    }
}

/// Writes the chart as an SVG document. `scale` multiplies the size of the picture while
/// the coordinates of the view box stay the same.
pub fn to_svg(data: &ChartData, hidden: &[bool], scale: u32) -> Result<String, &'static str> {
    if data.is_empty() {
        return Err(CHART_EXPORT_EMPTY);
    }
    let scale = scale.clamp(1, 8);
    let bars = !data.bars.is_empty();
    if !bars
        && data.series.iter().enumerate().all(|(index, series)| {
            hidden.get(index).copied().unwrap_or(false) || series.points.is_empty()
        })
    {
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
        bars_svg(&mut svg, data);
        legend(
            &mut svg,
            data.bars
                .iter()
                .enumerate()
                .map(|(index, bar)| (index, bar.label.clone())),
        );
    } else {
        lines_svg(&mut svg, data, hidden);
    }
    if data.kind == ChartKind::Volume && data.bucket > 0.0 {
        let _ = writeln!(
            svg,
            "<text x=\"{LEFT}\" y=\"510\" fill=\"#666666\">bucket {}</text>",
            escape(&value_label(data.bucket))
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
        let svg = to_svg(&data(), &[false, true], 2).unwrap();
        assert!(svg.contains("width=\"1800\" height=\"1040\""), "{svg}");
        assert!(svg.contains("viewBox=\"0 0 900 520\""), "{svg}");
        assert!(svg.contains("<polyline"), "{svg}");
        assert!(svg.contains("a &lt;b&gt;"), "{svg}");
        assert!(!svg.contains("hidden"), "{svg}");
    }

    #[test]
    fn an_empty_or_all_hidden_chart_is_refused() {
        let empty = ChartData::default();
        assert!(to_svg(&empty, &[], 1).is_err());
        assert!(to_svg(&data(), &[true, true], 1).is_err());
    }

    #[test]
    fn a_bar_chart_writes_one_rectangle_per_bar() {
        let mut data = ChartData::default();
        data.kind = ChartKind::Bar;
        data.bars = vec![
            super::super::Bar {
                label: "one".to_owned(),
                value: 2.0,
            },
            super::super::Bar {
                label: "two".to_owned(),
                value: 4.0,
            },
        ];
        data.y = (0.0, 4.0);
        let svg = to_svg(&data, &[], 1).unwrap();
        assert!(svg.matches("<rect").count() >= 3, "{svg}");
        assert!(svg.contains(">one<") && svg.contains(">two<"), "{svg}");
    }

    #[test]
    fn a_negative_bar_starts_at_the_zero_line() {
        let mut data = ChartData::default();
        data.kind = ChartKind::Bar;
        data.bars = vec![super::super::Bar {
            label: "loss".to_owned(),
            value: -5.0,
        }];
        data.y = (-10.0, 10.0);
        let svg = to_svg(&data, &[], 1).unwrap();
        assert!(
            svg.contains("y=\"240.00\"") && svg.contains("height=\"105.00\""),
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
