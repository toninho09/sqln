//! The table view: the title, the filter bar, the grid, and the status lines.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use unicode_width::UnicodeWidthStr;

use super::console::{BUTTON_GAP, draw_grid, draw_tabs, label_at};
use super::kit::buttons::{self, RowOptions};
use super::kit::feedback::message_style;
use super::kit::input::{self, FieldMode, FieldText, TextSpot};
use super::kit::panel::draw_panel_title;
use super::searchbar::search_line;
use super::theme::Theme;
use super::{draw_suggestions, draw_waiting, text};
use crate::console::Phase;
use crate::exec::ReadLimit;
use crate::grid::printable;
use crate::line_input::LineInput;
use crate::structure::{Scope, Section};
use crate::table::{TableFocus, TableTab};

const LABEL_WIDTH: u16 = 10;

/// The buttons of the pages, with the text and the state of each one.
type Pager = Vec<(TableControl, String, bool)>;

/// A button of the filter bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableControl {
    Apply,
    Clear,
    ApplyEdits,
    ReviewEdits,
    DiscardEdits,
    LoadMore,
    Stop,
    PreviousPage,
    /// The place of the page, between the two buttons. A click on it does nothing.
    PageLabel,
    NextPage,
}

/// The screen areas of the last frame. The mouse uses them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableLayout {
    /// The rows of the two fields, with their labels.
    pub filter: Rect,
    pub order: Rect,
    pub controls: Rect,
    /// Each button, with its first column and the column after its end.
    pub buttons: Vec<(TableControl, Rect)>,
    /// The row of the sections of a structure. It has no height in other tabs.
    pub sections: Rect,
    pub grid: Rect,
    /// The row under the grid, with the buttons of the pages.
    pub summary: Rect,
    pub pager: Vec<(TableControl, Rect)>,
    /// The texts of the two fields. A click puts the cursor under the pointer.
    pub filter_text: Option<TextSpot>,
    pub order_text: Option<TextSpot>,
}

pub struct TableBar<'a> {
    pub connection: &'a str,
    /// True when the data budget refuses a new page.
    pub blocked: bool,
    /// True on a tall screen, which has a title row.
    pub title: bool,
    /// The first line of the comment of the relation, for the title row.
    pub comment: Option<&'a str>,
}

fn section_labels(sections: &[Section]) -> Vec<String> {
    sections
        .iter()
        .map(|section| section.label().to_owned())
        .collect()
}

/// Returns the section at a screen column.
pub fn section_at(sections: &[Section], area: Rect, column: u16) -> Option<Section> {
    let labels = section_labels(sections);
    let index = label_at(&labels, area, column)?;
    sections.get(index).copied()
}

/// Writes the label of a table tab.
pub fn tab_label(tab: &TableTab, theme: &Theme) -> String {
    let icon = if tab.is_view {
        theme.icons.view
    } else {
        theme.icons.table
    };
    super::main_tab_label(icon, &tab.label(), !tab.result.edits.is_empty())
}

fn control_items(
    tab: &TableTab,
    blocked: bool,
    theme: &Theme,
) -> Vec<(TableControl, String, bool)> {
    let idle = !tab.is_busy();
    let icons = &theme.icons;
    let apply = if tab.filters {
        text::BUTTON_APPLY_FILTERS
    } else {
        text::BUTTON_RELOAD
    };
    let mut items = vec![(TableControl::Apply, theme.tool(icons.apply, apply), idle)];
    if tab.filters {
        items.push((
            TableControl::Clear,
            theme.tool(icons.clear, text::BUTTON_CLEAR_FILTERS),
            idle,
        ));
    }
    if !tab.result.edits.is_empty() {
        let certain = idle && !tab.edit_uncertain;
        items.extend([
            (
                TableControl::ApplyEdits,
                theme.button(text::EDIT_APPLY),
                certain,
            ),
            (
                TableControl::ReviewEdits,
                theme.button(text::BUTTON_REVIEW),
                certain,
            ),
            (
                TableControl::DiscardEdits,
                theme.button(text::BUTTON_DISCARD),
                idle,
            ),
        ]);
    }
    items.extend([
        (
            TableControl::LoadMore,
            theme.tool(icons.load_more, text::BUTTON_LOAD_MORE),
            idle && tab.has_more && !blocked,
        ),
        (
            TableControl::Stop,
            theme.tool(icons.stop, text::CONTROL_STOP),
            !idle,
        ),
    ]);
    items
}

/// Draws a field between brackets. It returns the area of the text, the index of its
/// first visible character, and its spot for a click.
fn draw_field(
    frame: &mut Frame,
    area: Rect,
    label: &str,
    input: &LineInput,
    focused: bool,
    theme: &Theme,
) -> (Rect, usize, Option<TextSpot>) {
    let [name, field] =
        Layout::horizontal([Constraint::Length(LABEL_WIDTH), Constraint::Min(0)]).areas(area);
    frame.render_widget(Paragraph::new(format!(" {label}")), name);
    let width = usize::from(field.width).saturating_sub(2).max(1);
    let text = printable(input.text());
    let shown = FieldText {
        text: &text,
        cursor: input.cursor(),
        width,
        focused,
        mode: FieldMode::Text,
    };
    let view = input::view(shown, theme);
    let spot = TextSpot::new(shown, view.first, Position::new(field.x + 1, field.y))
        .filter(|_| field.height > 0);
    let mut line = vec![Span::raw(theme.button_marks.0)];
    line.extend(view.spans);
    line.push(Span::raw(" ".repeat(width.saturating_sub(view.used))));
    line.push(Span::raw(theme.button_marks.1));
    frame.render_widget(Paragraph::new(Line::from(line)).style(theme.field), field);
    (
        Rect {
            x: field.x + 1,
            width: field.width.saturating_sub(2),
            ..field
        },
        view.first,
        spot,
    )
}

/// Lists the buttons of the pages, with words or in the short form.
fn pager_items(tab: &TableTab, blocked: bool, wide: bool, theme: &Theme) -> Pager {
    let page = tab.page();
    let pages = tab.loaded_pages();
    let can_load = tab.has_more && !blocked && !tab.is_busy();
    let icons = &theme.icons;
    let short = |icon: &str, mark: &str| theme.button(if icon.is_empty() { mark } else { icon });
    let (previous, label, next) = if wide {
        (
            theme.tool(icons.previous_page, text::BUTTON_PREVIOUS),
            text::table_page(page + 1, pages, tab.has_more),
            theme.tool(icons.next_page, text::BUTTON_NEXT),
        )
    } else {
        (
            short(icons.previous_page, "<"),
            text::table_page_short(page + 1, pages, tab.has_more),
            short(icons.next_page, ">"),
        )
    };
    vec![
        (TableControl::PreviousPage, previous, page > 0),
        (TableControl::PageLabel, label, false),
        (TableControl::NextPage, next, page + 1 < pages || can_load),
    ]
}

fn pager_width(pager: &Pager) -> usize {
    pager
        .iter()
        .map(|(_, label, _)| label.width() + usize::from(BUTTON_GAP))
        .sum()
}

/// Chooses the parts of the row under the grid. The state of the load always stays, the
/// buttons come next, and the note about more rows goes first. A long state leaves no
/// place for the buttons, and the keys still work.
fn summary_row(tab: &TableTab, blocked: bool, width: usize, theme: &Theme) -> (String, Pager) {
    let (state, note) = summary_parts(tab);
    let full = note.map_or_else(
        || state.clone(),
        |note| format!("{state}{}{note}", text::SUMMARY_GAP),
    );
    if !tab.has_pages() {
        return (full, Vec::new());
    }
    let wide = pager_items(tab, blocked, true, theme);
    let short = pager_items(tab, blocked, false, theme);
    for (text, pager) in [
        (&full, &wide),
        (&full, &short),
        (&state, &wide),
        (&state, &short),
    ] {
        if 1 + text.width() + 1 + pager_width(pager) <= width {
            return (text.clone(), pager.clone());
        }
    }
    (full, Vec::new())
}

/// Returns the state of the loaded rows, and a note that can leave the row.
fn summary_parts(tab: &TableTab) -> (String, Option<&'static str>) {
    let rows = tab.total.map_or_else(
        || text::rows_loaded(tab.loaded()),
        |total| text::rows_of_total(tab.loaded(), total),
    );
    let mut parts = vec![rows];
    if !tab.result.edits.is_empty() {
        parts.push(text::edit_pending(
            tab.result.edits.rows.len(),
            tab.result.edits.deletes.len(),
            tab.result.edits.inserts.len(),
        ));
    }
    if let Some(auto) = tab.auto_refresh {
        parts.push(text::auto_refresh_label(auto.every.as_secs()));
    }
    if let Some(changes) = tab.result.refresh_summary() {
        parts.push(changes);
    }
    if tab.edit_uncertain {
        parts.push(text::EDIT_UNCERTAIN_LABEL.to_owned());
    }
    let mut note = None;
    match tab.phase {
        Phase::Waiting => parts.push(text::TABLE_WAITING.to_owned()),
        Phase::Running if tab.is_counting() => parts.push(text::TABLE_COUNTING.to_owned()),
        Phase::Running => {
            parts.push(text::TABLE_LOADING.to_owned());
            if let Some(meter) = &tab.result.progress {
                parts.push(text::kafka_progress(&meter.snapshot(), meter.rate()));
            }
        }
        Phase::Stopping => parts.push(text::TABLE_STOPPING.to_owned()),
        Phase::Idle => match tab.limit {
            ReadLimit::Budget => parts.push(text::TABLE_BUDGET.to_owned()),
            ReadLimit::ValueTooLarge => parts.push(text::TABLE_VALUE_TOO_LARGE.to_owned()),
            _ if tab.has_more => note = Some(text::TABLE_MORE),
            _ if tab.message.is_none() => note = Some(text::TABLE_NO_MORE_ROWS),
            _ => {}
        },
    }
    (parts.join(text::SUMMARY_GAP), note)
}

/// Draws the table view. It returns the areas for the mouse.
pub fn draw_table(
    frame: &mut Frame,
    area: Rect,
    tab: &mut TableTab,
    bar: &TableBar,
    focused: bool,
    theme: &Theme,
) -> TableLayout {
    let [
        title,
        filter,
        order,
        controls,
        sections,
        grid,
        summary,
        notice,
    ] = Layout::vertical([
        Constraint::Length(u16::from(bar.title)),
        Constraint::Length(u16::from(tab.filters)),
        Constraint::Length(u16::from(tab.filters && !tab.filter_only)),
        Constraint::Length(1),
        Constraint::Length(u16::from(tab.section().is_some())),
        Constraint::Min(0),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);

    if bar.title {
        let heading = match &tab.structure {
            Some(structure) if structure.scope == Scope::Connection => {
                text::structure_title(bar.connection, text::ALL_SCHEMAS)
            }
            Some(structure) if structure.scope == Scope::Sessions => {
                text::sessions_title(bar.connection)
            }
            Some(structure) if structure.scope == Scope::Locks => text::locks_title(bar.connection),
            Some(structure) if structure.scope == Scope::Queries => {
                text::queries_title(bar.connection)
            }
            Some(structure) if structure.scope == Scope::TableSizes => {
                text::table_sizes_title(bar.connection)
            }
            Some(structure) if structure.scope == Scope::UnusedIndexes => {
                text::unused_indexes_title(bar.connection)
            }
            Some(structure) if structure.scope == Scope::Statements => {
                text::statements_title(bar.connection)
            }
            Some(structure) => text::structure_title(bar.connection, &structure.name),
            None => text::table_title(
                bar.connection,
                &tab.relation.schema,
                &tab.relation.relation,
                tab.kind(),
            ),
        };
        let heading = match bar.comment {
            Some(comment)
                if tab
                    .structure
                    .as_ref()
                    .is_none_or(|s| s.scope == Scope::Relation) =>
            {
                text::titled_comment(&heading, comment)
            }
            _ => heading,
        };
        draw_panel_title(frame, title, &printable(&heading), focused, theme);
    }

    let (filter_text, filter_first, filter_spot) = draw_field(
        frame,
        filter,
        text::LABEL_WHERE,
        &tab.filter,
        focused && tab.focus == TableFocus::Filter,
        theme,
    );
    let (order_text, order_first, order_spot) = draw_field(
        frame,
        order,
        text::LABEL_ORDER_BY,
        &tab.order,
        focused && tab.focus == TableFocus::Order,
        theme,
    );
    let items = buttons::toolbar_items(control_items(tab, bar.blocked, theme));
    let buttons = buttons::draw(frame, controls, RowOptions::TOOLBAR, &items, theme);

    let shown = tab.sections();
    if let Some(section) = tab.section() {
        let labels = section_labels(shown);
        let place = shown.iter().position(|item| *item == section).unwrap_or(0);
        draw_tabs(frame, sections, &labels, place, focused, theme);
    }

    let message_in_grid = tab.result.table.columns.is_empty() && tab.message.is_some();
    if tab.result.table.columns.is_empty() {
        draw_empty(frame, grid, tab, theme);
    } else {
        let grid_focused = focused && tab.focus == TableFocus::Grid;
        draw_grid(
            frame.buffer_mut(),
            grid,
            &mut tab.result,
            grid_focused,
            theme,
        );
    }

    let (state_text, pager_items) =
        summary_row(tab, bar.blocked, usize::from(summary.width), theme);
    let pager_columns = u16::try_from(pager_width(&pager_items)).unwrap_or(0);
    let searching = tab.result.search.is_some();
    let [state, buttons_area] = Layout::horizontal([
        Constraint::Min(0),
        Constraint::Length(if searching { 0 } else { pager_columns }),
    ])
    .areas(summary);
    let line = match &tab.result.search {
        Some(search) => search_line(search, &tab.result.table, theme),
        None => Line::styled(format!(" {state_text}"), theme.hint),
    };
    frame.render_widget(Paragraph::new(line), state);
    let items = buttons::toolbar_items(pager_items);
    let pager = buttons::draw(frame, buttons_area, RowOptions::TOOLBAR, &items, theme);
    let note = match &tab.message {
        Some(message) if !message_in_grid => Some(Line::styled(
            format!(" {}", printable(&message.text)),
            message_style(message, theme),
        )),
        _ if tab.filters && !tab.filter_only && tab.applied_order().is_empty() => Some(
            Line::styled(format!(" {}", text::TABLE_NO_ORDER), theme.hint),
        ),
        _ => None,
    };
    if let Some(note) = note {
        frame.render_widget(Paragraph::new(note), notice);
    }

    if tab.list.is_some() || tab.waiting().is_some() {
        let (field, first, input) = match tab.focus {
            TableFocus::Filter => (filter_text, filter_first, &tab.filter),
            _ => (order_text, order_first, &tab.order),
        };
        let start = tab
            .list
            .as_ref()
            .map_or(input.byte_cursor(), |list| list.completion.replace.start);
        // The field shows the characters from `first`, and a wide one takes two columns.
        let shown: String = printable(&input.text()[..start.min(input.text().len())])
            .chars()
            .skip(first)
            .collect();
        let offset = u16::try_from(shown.width()).unwrap_or(u16::MAX);
        let anchor = Position::new(field.x.saturating_add(offset).min(field.right()), field.y);
        match (&tab.list, tab.waiting()) {
            (Some(list), _) => {
                draw_suggestions(frame, area, anchor, list, theme);
            }
            (None, Some(dialect)) => {
                let note = text::reading_columns(&tab.relation.relation, dialect);
                draw_waiting(frame, area, anchor, &note, theme);
            }
            (None, None) => {}
        }
    }
    TableLayout {
        filter,
        order,
        filter_text: filter_spot,
        order_text: order_spot,
        controls,
        buttons,
        sections,
        grid,
        summary,
        pager,
    }
}

/// Draws the area of a grid without columns: the reason, or the wait.
fn draw_empty(frame: &mut Frame, area: Rect, tab: &TableTab, theme: &Theme) {
    let line = match &tab.message {
        Some(message) => Line::styled(printable(&message.text), message_style(message, theme)),
        None if tab.is_busy() => Line::styled(text::TABLE_LOADING, theme.hint),
        None => return,
    };
    frame.render_widget(Paragraph::new(line).wrap(Wrap { trim: false }), area);
}
