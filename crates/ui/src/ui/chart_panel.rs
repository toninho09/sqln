//! Draws the panel at the right of a chart that chooses its columns.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::kit::buttons::{self, RowOptions};
use super::kit::form::{choice_line, draw_row, flag_mark};
use super::kit::geometry::LEFT;
use super::kit::measure::fit;
use super::kit::modal::open_modal;
use super::theme::Theme;
use crate::chart::{ChartKind, ColumnKind};
use crate::chart_panel::{ChartPanel, PanelRow};
use crate::text;

/// The width of the panel, with its border.
pub const PANEL_WIDTH: u16 = 36;
/// A results area under this width shows the panel over the chart.
const NARROW: u16 = 72;
/// The width of the labels of the rows.
const LABEL_WIDTH: u16 = 10;

/// The places of the panel that the mouse uses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChartPanelLayout {
    pub window: Rect,
    /// Each row and each button, with its area.
    pub rows: Vec<(PanelRow, Rect)>,
}

impl ChartPanelLayout {
    /// The row or the button at a position.
    pub fn row_at(&self, column: u16, row: u16) -> Option<PanelRow> {
        let position = ratatui::layout::Position::new(column, row);
        self.rows
            .iter()
            .find(|(_, area)| area.contains(position))
            .map(|(row, _)| *row)
    }
}

/// The area of the chart and the area of the panel in a results area. A narrow area
/// keeps the whole width for the chart, and the panel covers its right part.
pub fn panel_areas(area: Rect) -> (Rect, Rect) {
    let width = PANEL_WIDTH.min(area.width);
    let panel = Rect {
        x: area.right() - width,
        width,
        ..area
    };
    let chart = if area.width < NARROW {
        area
    } else {
        Rect {
            width: area.width - width,
            ..area
        }
    };
    (chart, panel)
}

/// A line of the panel, from the top.
enum Item {
    Row(PanelRow),
    /// The chosen columns of the Values or Series row, or the first interval under the
    /// Interval row.
    Chosen(String),
    Reason(String),
    Buttons,
}

/// Draws the panel and returns the places that the mouse uses. `first` is the text of
/// the first interval of the chart, under the Interval row.
pub fn draw_chart_panel(
    frame: &mut Frame,
    area: Rect,
    panel: &ChartPanel,
    columns: &[String],
    first: Option<&str>,
    theme: &Theme,
) -> ChartPanelLayout {
    if area.width < 4 || area.height < 3 {
        return ChartPanelLayout::default();
    }
    let inner = open_modal(frame, area, text::CHART_PANEL_TITLE, theme);
    let items = fit_items(
        items(panel, columns, first, inner.width),
        panel,
        inner.height,
    );
    let mut layout = ChartPanelLayout {
        window: area,
        rows: Vec::new(),
    };
    for (offset, item) in items.iter().enumerate() {
        let row = Rect {
            y: inner.y + offset as u16,
            height: 1,
            ..inner
        };
        match item {
            Item::Row(field) => {
                let focused = panel.focus == *field;
                let value = row_value(panel, columns, *field);
                draw_row(
                    frame,
                    row,
                    (field_name(*field), LABEL_WIDTH),
                    focused,
                    choice_line(&value, focused, theme),
                    theme,
                );
                layout.rows.push((*field, row));
            }
            Item::Chosen(names) => {
                let start = row.x + LEFT + LABEL_WIDTH + 1;
                let width = usize::from(row.right().saturating_sub(start + 1));
                let (names, _) = fit(names, width);
                frame
                    .buffer_mut()
                    .set_stringn(start, row.y, names, width, theme.hint);
            }
            Item::Reason(line) => {
                let line = Line::from(Span::styled(format!(" {line}"), theme.mark_bad));
                frame.render_widget(Paragraph::new(line), row);
            }
            Item::Buttons => {
                let focus = match panel.focus {
                    PanelRow::Cancel => PanelRow::Cancel,
                    _ => PanelRow::Apply,
                };
                let shown = buttons::dialog_items(
                    [
                        (PanelRow::Apply, text::CHART_APPLY),
                        (PanelRow::Cancel, text::CHART_CANCEL),
                    ],
                    focus,
                    theme,
                );
                let place = Rect {
                    x: row.x + 1,
                    width: row.width.saturating_sub(1),
                    ..row
                };
                layout.rows.extend(buttons::draw(
                    frame,
                    place,
                    RowOptions::DIALOG,
                    &shown,
                    theme,
                ));
            }
        }
    }
    layout
}

/// All the lines of the panel, before they meet the height.
fn items(panel: &ChartPanel, columns: &[String], first: Option<&str>, width: u16) -> Vec<Item> {
    let mut items = Vec::new();
    for row in panel.rows() {
        match row {
            PanelRow::Apply => {}
            PanelRow::Cancel => {
                if let Some(reason) = panel.reason {
                    let room = usize::from(width.saturating_sub(2)).max(8);
                    items.extend(wrap(reason, room).into_iter().map(Item::Reason));
                }
                items.push(Item::Buttons);
            }
            PanelRow::Values => {
                items.push(Item::Row(row));
                let names = if panel.draft.counts() {
                    text::CHART_COUNT.to_owned()
                } else {
                    chosen(&panel.draft.ys, columns)
                };
                items.push(Item::Chosen(names));
            }
            PanelRow::Series => {
                items.push(Item::Row(row));
                items.push(Item::Chosen(chosen(&panel.draft.series, columns)));
            }
            PanelRow::Bucket => {
                items.push(Item::Row(row));
                if let Some(first) = first {
                    items.push(Item::Chosen(first.to_owned()));
                }
            }
            row => items.push(Item::Row(row)),
        }
    }
    items
}

/// Leaves out the lines that do not fit: the chosen columns first, then the lines of the
/// reason after its first. Then the lines stay around the focus.
fn fit_items(mut items: Vec<Item>, panel: &ChartPanel, height: u16) -> Vec<Item> {
    let height = usize::from(height);
    if items.len() > height {
        items.retain(|item| !matches!(item, Item::Chosen(_)));
    }
    if items.len() > height {
        let mut first = true;
        items.retain(|item| match item {
            Item::Reason(_) if first => {
                first = false;
                true
            }
            Item::Reason(_) => false,
            _ => true,
        });
    }
    if items.len() > height {
        let focus = items
            .iter()
            .position(|item| match item {
                Item::Row(row) => *row == panel.focus,
                Item::Buttons => matches!(panel.focus, PanelRow::Apply | PanelRow::Cancel),
                _ => false,
            })
            .unwrap_or(0);
        let start = (focus + 1).saturating_sub(height);
        items = items.into_iter().skip(start).take(height).collect();
    }
    items
}

fn field_name(row: PanelRow) -> &'static str {
    match row {
        PanelRow::Kind => text::CHART_FIELD_KIND,
        PanelRow::X => text::CHART_FIELD_X,
        PanelRow::Values => text::CHART_FIELD_VALUES,
        PanelRow::Series => text::CHART_FIELD_SERIES,
        PanelRow::Aggregate => text::CHART_FIELD_AGGREGATE,
        PanelRow::Bucket => text::CHART_FIELD_BUCKET,
        PanelRow::Order => text::CHART_FIELD_ORDER,
        PanelRow::Apply => text::CHART_APPLY,
        PanelRow::Cancel => text::CHART_CANCEL,
    }
}

/// The value of a row of the panel.
fn row_value(panel: &ChartPanel, columns: &[String], row: PanelRow) -> String {
    let draft = &panel.draft;
    match row {
        PanelRow::Kind => text::chart_kind(draft.kind).to_owned(),
        PanelRow::X => match draft.x {
            None => text::CHART_X_ROWS.to_owned(),
            Some(x) => column_text(panel, columns, x, x_fits(draft.kind, kind_of(panel, x))),
        },
        PanelRow::Values => {
            let column = panel.value_column;
            let fits = draft.counts() || kind_of(panel, column).holds_numbers();
            let mark = flag_mark(draft.ys.contains(&column));
            format!("{mark} {}", column_text(panel, columns, column, fits))
        }
        PanelRow::Series => {
            let column = panel.series_column;
            let mark = flag_mark(draft.series.contains(&column));
            format!("{mark} {}", column_text(panel, columns, column, true))
        }
        PanelRow::Aggregate => text::chart_aggregate(draft.aggregate).to_owned(),
        PanelRow::Bucket => text::chart_bucket_name(draft.bucket).to_owned(),
        PanelRow::Order => text::chart_order(draft.order).to_owned(),
        PanelRow::Apply | PanelRow::Cancel => String::new(),
    }
}

fn kind_of(panel: &ChartPanel, column: usize) -> ColumnKind {
    panel
        .kinds
        .get(column)
        .copied()
        .unwrap_or(ColumnKind::Empty)
}

/// True when a column of this type can be the X of the chart.
fn x_fits(kind: ChartKind, column: ColumnKind) -> bool {
    match kind {
        ChartKind::Line => !matches!(column, ColumnKind::Text { .. }),
        ChartKind::Volume => matches!(column, ColumnKind::Time | ColumnKind::Empty),
        ChartKind::Bar => true,
    }
}

/// The name of a column and its type. A column that does not fit the row has a mark.
fn column_text(panel: &ChartPanel, columns: &[String], column: usize, fits: bool) -> String {
    let name = columns
        .get(column)
        .map_or_else(String::new, |name| crate::grid::printable(name));
    let kind = text::chart_column_kind(kind_of(panel, column));
    let mark = if fits { "" } else { " ✗" };
    format!("{name} · {kind}{mark}")
}

/// The names of the chosen columns, or a dash without one.
fn chosen(list: &[usize], columns: &[String]) -> String {
    if list.is_empty() {
        return "—".to_owned();
    }
    list.iter()
        .filter_map(|&column| columns.get(column))
        .map(|name| crate::grid::printable(name))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Splits a text into lines of at most `width` columns, at the spaces.
fn wrap(text: &str, width: usize) -> Vec<String> {
    use unicode_width::UnicodeWidthStr;
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        if !line.is_empty() && line.width() + 1 + word.width() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}
