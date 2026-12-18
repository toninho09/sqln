//! The navigator panel.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::draw_scrollbar;
use super::icons::{Icons, connection_symbol};
use super::kit::list::draw_prompt_field;
use super::kit::measure::fit_label;
use super::text;
use super::theme::Theme;
use crate::arrange::folder_label;
use crate::connection::Connection;
use crate::dialect::features;
use crate::grid::printable;
use crate::navigator::{Navigator, Row, RowKind, RowNote};
use unicode_width::UnicodeWidthStr;

const MARK_OPEN: &str = "▾";
const MARK_CLOSED: &str = "▸";
/// The empty column at the start of each row.
pub const TREE_PAD: u16 = 1;

/// Returns the marks before and after the name of a connection. An icon of the connection
/// takes the first place, and the symbol of the engine stays after the name.
fn connection_marks(icons: &Icons, connection: &Connection) -> (&'static str, &'static str) {
    let engine = icons.engine(connection.dialect);
    let icon = connection.definition().and_then(|item| item.icon);
    match icon {
        Some(icon) => (connection_symbol(icon), engine),
        None if icons.logos => (engine, ""),
        None => (icons.database, engine),
    }
}

/// Draws the field of the filter on the first row, and returns the row and the tree.
fn draw_filter(
    frame: &mut Frame,
    area: Rect,
    navigator: &Navigator,
    focused: bool,
    theme: &Theme,
) -> (Rect, Rect) {
    let Some(input) = navigator.filter_input() else {
        return (Rect::default(), area);
    };
    let [field, tree] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    let editing = focused && navigator.filter_is_editing();
    draw_prompt_field(frame, input, field, editing, theme);
    (field, tree)
}

/// The areas of the drawn panel.
pub struct NavigatorLayout {
    /// The row of the filter.
    pub filter: Rect,
    /// The rows of the tree.
    pub rows: Rect,
    /// The full name of the cursor row, when the row shows a different text: a cut name
    /// or a short name.
    pub cursor_name: Option<String>,
}

/// The shared parts of the names of the lists of the drawn rows, by connection and
/// schema. The explorer writes the names without them.
#[derive(Default)]
struct SharedParts(Vec<((usize, usize), Vec<String>)>);

impl SharedParts {
    fn of(&mut self, row: &Row, connections: &[Connection]) -> &[String] {
        let place = (row.connection, row.schema);
        if let Some(index) = self.0.iter().position(|(key, _)| *key == place) {
            return &self.0[index].1;
        }
        let item = &connections[row.connection];
        let parts = match (item.catalog(), row.schema_name(connections)) {
            (Some(catalog), Some(schema)) => {
                catalog
                    .schemas
                    .get(row.schema)
                    .map_or_else(Vec::new, |found| {
                        let mut names = found
                            .relations
                            .iter()
                            .map(|relation| relation.name.as_str());
                        features(item.dialect).shared_parts(schema, &mut names)
                    })
            }
            _ => Vec::new(),
        };
        self.0.push((place, parts));
        self.0.last().map_or(&[][..], |(_, parts)| parts.as_slice())
    }
}

/// Returns the text of a row: its name, its short name, or the count of a `More` row.
fn row_text(
    row: &Row,
    connections: &[Connection],
    shared: &mut SharedParts,
) -> (String, Option<String>) {
    if let Some(folder) = row.folder(connections) {
        return (printable(&folder_label(connections, &folder)), None);
    }
    if let RowKind::More(_) = row.kind {
        return (text::tree_more(row.column), None);
    }
    let name = row.name(connections);
    if matches!(row.kind, RowKind::Table | RowKind::View) {
        let item = &connections[row.connection];
        let parts = shared.of(row, connections);
        if let Some(short) = features(item.dialect).short_name(name, parts) {
            return (printable(&short), Some(printable(name)));
        }
    }
    (printable(name), None)
}

/// The space between the name of a row and its comment.
const COMMENT_GAP: &str = "  ";

/// Returns the note after the name of a row.
fn note_span(note: Option<RowNote>, theme: &Theme) -> Option<Span<'static>> {
    let detail = theme.tree_detail;
    match note? {
        RowNote::Loading => Some(Span::styled(format!(" {}", text::NOTE_LOADING), detail)),
        RowNote::Failed => Some(Span::styled(format!(" {}", text::NOTE_FAILED), theme.error)),
        RowNote::Partial => Some(Span::styled(
            format!(" {}", text::NOTE_PARTIAL_KEYS),
            detail,
        )),
        RowNote::Open => Some(Span::styled(text::MARK_OPEN, detail)),
        RowNote::Filtered => Some(Span::styled(format!(" {}", text::NOTE_FILTERED), detail)),
        RowNote::Count(count) => Some(Span::styled(format!(" ({count})"), detail)),
        RowNote::Shown { shown, total } => {
            Some(Span::styled(text::tree_shown(shown, total), detail))
        }
        RowNote::More(_) => None,
    }
}

/// Draws the panel, and returns its areas.
pub fn draw_navigator(
    frame: &mut Frame,
    area: Rect,
    navigator: &mut Navigator,
    connections: &[Connection],
    connected: &[bool],
    focused: bool,
    theme: &Theme,
) -> NavigatorLayout {
    let (field, area) = draw_filter(frame, area, navigator, focused, theme);
    let mut layout = NavigatorLayout {
        filter: field,
        rows: area,
        cursor_name: None,
    };
    let rows = navigator.rows(connections);
    if rows.is_empty() {
        let notes = if navigator.is_filtered() {
            [text::NO_TREE_MATCH, text::LOADED_CATALOGS_ONLY]
        } else {
            [text::NO_CONNECTIONS_ROW, text::ADD_CONNECTION_ROW]
        };
        let lines = notes.map(|note| Line::styled(format!(" {note}"), theme.tree_detail));
        frame.render_widget(Paragraph::new(lines.to_vec()), area);
        return layout;
    }
    let height = usize::from(area.height);
    let cursor = navigator.cursor_index(&rows, connections);
    if cursor < navigator.top {
        navigator.top = cursor;
    } else if cursor >= navigator.top + height {
        navigator.top = cursor + 1 - height;
    }
    navigator.top = navigator.top.min(rows.len().saturating_sub(height));

    let icons = &theme.icons;
    let detail = theme.tree_detail;
    // The scroll bar takes the last column when the rows do not fit.
    let width = usize::from(area.width).saturating_sub(usize::from(rows.len() > height));
    let mut shared = SharedParts::default();
    let mut lines = Vec::with_capacity(height);
    for (offset, row) in rows.iter().enumerate().skip(navigator.top).take(height) {
        let indent = "  ".repeat(row.indent());
        let mark = if !Navigator::is_branch(row) {
            " "
        } else if navigator.is_open(row, connections) {
            MARK_OPEN
        } else {
            MARK_CLOSED
        };
        let start = if navigator.drop_target == Some(offset) {
            text::MARK_DROP
        } else {
            " "
        };
        let mut spans = vec![Span::raw(format!("{start}{indent}{mark} "))];
        match row.kind {
            RowKind::Connection if connected[row.connection] => {
                spans.push(Span::styled(Theme::icon(icons.connected), theme.mark_good));
            }
            RowKind::Connection => {
                spans.push(Span::styled(Theme::icon(icons.disconnected), detail))
            }
            RowKind::Folder | RowKind::Consoles | RowKind::Schema | RowKind::Prefix => {
                spans.push(Span::styled(Theme::icon(icons.schema), detail));
            }
            RowKind::More(_) => {}
            RowKind::Console => spans.push(Span::styled(Theme::icon(icons.console), detail)),
            RowKind::Table => spans.push(Span::styled(Theme::icon(icons.table), detail)),
            RowKind::View => spans.push(Span::styled(Theme::icon(icons.view), detail)),
            RowKind::Column => spans.push(Span::styled(Theme::icon(icons.column), detail)),
            RowKind::Group(_) => spans.push(Span::styled(Theme::icon(icons.schema), detail)),
            RowKind::Object(group) => {
                spans.push(Span::styled(Theme::icon(icons.object(group)), detail));
            }
        }
        let (before_name, after_name) = if row.kind == RowKind::Connection {
            connection_marks(icons, &connections[row.connection])
        } else {
            ("", "")
        };
        spans.push(Span::styled(Theme::icon(before_name), detail));
        let mut tail = Vec::new();
        if !after_name.is_empty() {
            tail.push(Span::styled(format!("  {after_name}"), detail));
        }
        if row.kind == RowKind::View && icons.view.is_empty() {
            tail.push(Span::styled(format!(" {}", text::MARK_VIEW), detail));
        }
        tail.extend(note_span(navigator.suffix(row, connections), theme));
        let used: usize = spans
            .iter()
            .chain(&tail)
            .map(|span| span.content.width())
            .sum();
        let (name, full) = row_text(row, connections, &mut shared);
        let shown = fit_label(&name, width.saturating_sub(used));
        if offset == cursor && (shown != name || full.is_some()) {
            layout.cursor_name = Some(full.unwrap_or(name));
        }
        let style = if matches!(row.kind, RowKind::More(_)) {
            detail
        } else {
            Default::default()
        };
        let rest = width.saturating_sub(used + shown.width());
        spans.push(Span::styled(shown, style));
        spans.extend(tail);
        // The comment comes last and takes only the free width of the row.
        if let Some(comment) = row
            .comment(connections)
            .filter(|_| rest > COMMENT_GAP.len() + 2)
        {
            let comment = fit_label(&printable(comment), rest - COMMENT_GAP.len());
            spans.push(Span::styled(format!("{COMMENT_GAP}{comment}"), detail));
        }
        if offset == cursor {
            let y = area.y + u16::try_from(offset - navigator.top).unwrap_or(0);
            let style = if focused {
                theme.tree_selected
            } else {
                theme.tree_cursor
            };
            frame.buffer_mut().set_style(
                Rect {
                    y,
                    height: 1,
                    ..area
                },
                style,
            );
        }
        lines.push(Line::from(spans));
    }
    if let Some(end) = navigator.drop_end
        && lines.len() < height
    {
        lines.push(Line::styled(format!("{} {end}", text::MARK_DROP), detail));
    }
    frame.render_widget(Paragraph::new(lines), area);
    draw_scrollbar(
        frame.buffer_mut(),
        area,
        rows.len(),
        height,
        navigator.top,
        theme,
    );
    layout
}
