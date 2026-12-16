//! The SVG picture of a diagram. It draws the boxes and the lines of the layout, with the
//! same cells as the terminal, so the picture holds what the boxes show.

use std::fmt::Write;

use unicode_width::UnicodeWidthStr;

use super::layout::{ARM_DOWN, ARM_LEFT, ARM_RIGHT, ARM_UP, Layout};
use super::{Detail, Model};
use crate::grid::printable;

/// The size of a cell of the layout in the picture.
const CELL_WIDTH: u32 = 9;
const CELL_HEIGHT: u32 = 18;
const MARGIN: u32 = 12;
/// The columns of a mark of a key. The picture writes `PK` and `FK`.
const MARK_WIDTH: u32 = 2;

/// Writes the text for an XML element or attribute. A character that the terminal would
/// not print, or that XML does not accept, becomes the replacement mark.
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

/// Cuts a name to the columns of its place, with an ellipsis.
fn fit(text: &str, columns: u32) -> String {
    let text = printable(text);
    if text.width() <= columns as usize {
        return text;
    }
    let mut out = String::new();
    if columns == 0 {
        // A place without columns holds nothing, not even the mark of a cut.
        return out;
    }
    let mut used = 0;
    for c in text.chars() {
        let width = unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
        if used + width + 1 > columns as usize {
            break;
        }
        used += width;
        out.push(c);
    }
    out.push('…');
    out
}

fn x_of(column: u32) -> u32 {
    MARGIN + column * CELL_WIDTH
}

fn y_of(row: u32) -> u32 {
    MARGIN + row * CELL_HEIGHT
}

/// Writes the diagram as an SVG document. The boxes show the detail that `detail` asks, and
/// the picture places them for its own marks of two columns, so a type never loses a column
/// to a font of the terminal that draws a mark in one.
pub fn to_svg(model: &Model, detail: Detail, scale: u32) -> String {
    let layout = Layout::new(model, detail, MARK_WIDTH);
    let width = layout.width * CELL_WIDTH + 2 * MARGIN;
    let height = layout.height * CELL_HEIGHT + 2 * MARGIN;
    let scale = scale.clamp(1, 8);
    let mut svg = String::new();
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" \
         viewBox=\"0 0 {width} {height}\" font-family=\"monospace\" font-size=\"13\">",
        width * scale,
        height * scale,
    );
    let _ = writeln!(
        svg,
        "<rect width=\"{width}\" height=\"{height}\" fill=\"#ffffff\"/>"
    );
    lines(&mut svg, &layout);
    for (entity, placed) in model.entities.iter().zip(&layout.boxes) {
        let dashed = if entity.stub {
            " stroke-dasharray=\"4 3\""
        } else {
            ""
        };
        let _ = writeln!(
            svg,
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"#f8f8f8\" \
             stroke=\"#444444\"{dashed}/>",
            x_of(placed.x),
            y_of(placed.y),
            placed.width * CELL_WIDTH,
            placed.height * CELL_HEIGHT,
        );
        let inner = placed.width.saturating_sub(2);
        let baseline = |row: u32| y_of(row) + CELL_HEIGHT - 5;
        if entity.stub {
            let name = format!("{}.{}", entity.relation.schema, entity.relation.relation);
            let _ = writeln!(
                svg,
                "<text x=\"{}\" y=\"{}\" fill=\"#777777\">{}</text>",
                x_of(placed.x + 2),
                baseline(placed.y + 1),
                escape(&fit(&name, inner.saturating_sub(2))),
            );
            continue;
        }
        // The title sits on the top border, as in the terminal.
        let title = fit(&entity.relation.relation, inner.saturating_sub(2));
        let _ = writeln!(
            svg,
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"#f8f8f8\"/>",
            x_of(placed.x + 1),
            y_of(placed.y) + 1,
            (title.width() as u32 + 2) * CELL_WIDTH,
            CELL_HEIGHT - 2,
        );
        let _ = writeln!(
            svg,
            "<text x=\"{}\" y=\"{}\" font-weight=\"bold\" fill=\"#111111\">{}</text>",
            x_of(placed.x + 2),
            baseline(placed.y),
            escape(&title),
        );
        let name_width = placed.name_width;
        let type_width = inner.saturating_sub(MARK_WIDTH + name_width + 5);
        for (place, &column) in placed.rows.iter().enumerate() {
            let column = &entity.columns[column];
            let row = placed.y + 1 + place as u32;
            let mark = if column.primary.is_some() {
                "PK"
            } else if column.foreign {
                "FK"
            } else {
                ""
            };
            let at = placed.x + 2;
            if !mark.is_empty() {
                let _ = writeln!(
                    svg,
                    "<text x=\"{}\" y=\"{}\" fill=\"#a05a00\">{mark}</text>",
                    x_of(at),
                    baseline(row),
                );
            }
            let at = at + MARK_WIDTH + 1;
            let _ = writeln!(
                svg,
                "<text x=\"{}\" y=\"{}\" fill=\"#111111\">{}</text>",
                x_of(at),
                baseline(row),
                escape(&fit(&column.name, name_width)),
            );
            let at = at + name_width + 2;
            let _ = writeln!(
                svg,
                "<text x=\"{}\" y=\"{}\" fill=\"#777777\">{}</text>",
                x_of(at),
                baseline(row),
                escape(&fit(&column.ty, type_width)),
            );
        }
    }
    svg.push_str("</svg>\n");
    svg
}

/// Draws the pieces of the lines and the arrows.
fn lines(svg: &mut String, layout: &Layout) {
    for (row, pieces) in layout.rows.iter().enumerate() {
        let y = y_of(row as u32);
        let mid_y = y + CELL_HEIGHT / 2;
        for piece in pieces {
            let left = x_of(piece.x);
            let mid_x = left + CELL_WIDTH / 2;
            let arms = [
                (ARM_UP, (mid_x, y)),
                (ARM_DOWN, (mid_x, y + CELL_HEIGHT)),
                (ARM_LEFT, (left, mid_y)),
                (ARM_RIGHT, (left + CELL_WIDTH, mid_y)),
            ];
            for (arm, (to_x, to_y)) in arms {
                if piece.arms & arm != 0 {
                    let _ = writeln!(
                        svg,
                        "<line x1=\"{mid_x}\" y1=\"{mid_y}\" x2=\"{to_x}\" y2=\"{to_y}\" \
                         stroke=\"#6b7a8f\" stroke-width=\"1.5\"/>"
                    );
                }
            }
        }
    }
    for arrow in &layout.arrows {
        let left = x_of(arrow.x);
        let top = y_of(arrow.y);
        let mid = top + CELL_HEIGHT / 2;
        let (tip, base) = if arrow.left {
            (left, left + CELL_WIDTH)
        } else {
            (left + CELL_WIDTH, left)
        };
        let _ = writeln!(
            svg,
            "<polygon points=\"{tip},{mid} {base},{} {base},{}\" fill=\"#6b7a8f\"/>",
            mid.saturating_sub(4),
            mid + 4,
        );
    }
}
