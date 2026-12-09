//! The row of a grid search, and the range bar of a Prometheus or a Loki result.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthStr;

use super::kit::measure::{fit, last_chars};
use super::text;
use super::theme::Theme;
use crate::grid::{ResultTable, RowSearch, printable};
use crate::result::{RangeBar, RangeFocus};

pub fn search_line(search: &RowSearch, table: &ResultTable, theme: &Theme) -> Line<'static> {
    let count = if search.query().is_empty() {
        String::new()
    } else {
        text::search_count(search.position(), search.total(), search.is_partial(table))
    };
    Line::from(vec![
        Span::raw(format!(
            " {}{}",
            text::FIND_LABEL,
            printable(search.query())
        )),
        Span::styled(" ", theme.cursor),
        Span::styled(format!(" {count}"), theme.hint),
    ])
}

/// Draws the range bar of a Prometheus or a Loki result: the range, the step, and the
/// limit of a new read. The field with the focus shows a cursor.
pub fn draw_range_bar(frame: &mut Frame, area: Rect, bar: &RangeBar, focused: bool, theme: &Theme) {
    if area.width == 0 {
        return;
    }
    let focused_field = |field| focused && bar.focus == field;
    let style = |field| {
        if focused_field(field) {
            theme.field_focus
        } else {
            theme.field
        }
    };
    let range = printable(&bar.range);
    let step = printable(&bar.step);
    let limit = bar.limit.as_deref().map(printable);
    let (range_width, step_width, limit_width) =
        range_widths(area, &range, &step, limit.as_deref());
    let field = |value: &str, width, field| {
        Span::styled(
            range_field_text(value, width, focused_field(field)),
            style(field),
        )
    };
    let mut spans = vec![
        Span::styled(text::RANGE_LABEL, theme.hint),
        field(&range, range_width, RangeFocus::Range),
        Span::raw("  "),
        Span::styled(text::STEP_LABEL, theme.hint),
        field(&step, step_width, RangeFocus::Step),
    ];
    if let Some(limit) = &limit {
        spans.push(Span::raw("  "));
        spans.push(Span::styled(text::LIMIT_LABEL, theme.hint));
        spans.push(field(limit, limit_width, RangeFocus::Limit));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

/// Returns the widths of the three fields. The step and the limit keep room for their
/// value even when the range is longer than the bar.
fn range_widths(area: Rect, range: &str, step: &str, limit: Option<&str>) -> (usize, usize, usize) {
    let labels = text::RANGE_LABEL.width()
        + 2
        + text::STEP_LABEL.width()
        + limit.map_or(0, |_| 2 + text::LIMIT_LABEL.width());
    let free = usize::from(area.width).saturating_sub(labels);
    // Give Step and Limit room even when Range is longer than the bar.
    let step = (step.width() + 1).min(free.div_ceil(2));
    let limit =
        (limit.map_or(0, |limit| limit.width() + 1)).min(free.saturating_sub(step).div_ceil(2));
    let range = (range.width() + 1).min(free.saturating_sub(step + limit));
    let step = step.min(free.saturating_sub(range + limit));
    let limit = limit.min(free.saturating_sub(range + step));
    (range, step, limit)
}

fn range_field_text(value: &str, width: usize, focused: bool) -> String {
    if width == 0 {
        return String::new();
    }
    let value = if focused && value.width() >= width {
        last_chars(&value.chars().collect::<Vec<_>>(), width - 1)
    } else {
        fit(value, width - 1).0
    };
    let cursor = if focused { '_' } else { ' ' };
    let padding = width.saturating_sub(value.width() + 1);
    format!("{value}{cursor}{:padding$}", "")
}

/// Returns the field of the range bar at a column of `area`, for a click.
pub fn range_field_at(area: Rect, bar: &RangeBar, column: u16) -> Option<RangeFocus> {
    let x = usize::from(column.checked_sub(area.x)?);
    if x >= usize::from(area.width) {
        return None;
    }
    let (range_width, step_width, limit_width) = range_widths(
        area,
        &printable(&bar.range),
        &printable(&bar.step),
        bar.limit.as_deref().map(printable).as_deref(),
    );
    let range_start = text::RANGE_LABEL.width();
    let range_end = range_start + range_width;
    let step_start = range_end + 2 + text::STEP_LABEL.width();
    let step_end = step_start + step_width;
    let limit_start = step_end + 2 + text::LIMIT_LABEL.width();
    let limit_end = limit_start + limit_width;
    match x {
        x if x >= range_start && x < range_end => Some(RangeFocus::Range),
        x if x >= step_start && x < step_end => Some(RangeFocus::Step),
        x if bar.limit.is_some() && x >= limit_start && x < limit_end => Some(RangeFocus::Limit),
        _ => None,
    }
}
