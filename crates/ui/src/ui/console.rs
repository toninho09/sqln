//! The console view: bars, editor, results, grid, dialogs, and overlays.

use std::time::Instant;

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Constraint, Layout, Position, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Clear, Paragraph, Wrap};
use unicode_width::UnicodeWidthStr;

use super::kit::buttons::{self, ButtonState, RowOptions};
use super::kit::geometry::{
    MODAL_FREE_COLUMNS, MODAL_FREE_ROWS, MODAL_WIDTH_LIMIT, SHORT_MODAL_WIDTH_LIMIT, centered,
    fitted, list_rows, short_modal_width,
};
use super::kit::list::{draw_rows, viewport};
use super::kit::measure::fit;
use super::kit::modal::{float_block, open_modal};
use super::kit::panel::{draw_panel_title, draw_rule};
use super::kit::style::{self, ListRow};
use super::searchbar::search_line;
use super::theme::Theme;
use super::welcome::{Welcome, draw_welcome};
use super::wrap::WrappedText;
use super::{draw_editor, draw_scrollbar, text};
use crate::connector::Namespace;
use crate::console::{Console, Focus, Phase, ResultTab, RunClock, RunEnd};
use crate::grid::{COLUMN_GAP, GridView, ResultTable, RowSearch, Value, printable};

mod grid;
pub use self::grid::*;

mod dialogs;
pub use self::dialogs::*;

const PICKER_WIDTH: u16 = 48;
/// The rows of a list on a small screen.
const PICKER_ROWS: u16 = 12;
/// The rows of the list window without the list.
const PICKER_CHROME_ROWS: u16 = 3;
/// The text between two buttons of a toolbar.
pub(super) const BUTTON_GAP: u16 = 2;
/// The columns between a row number and the first column: a space, a rule, and a space.
const NUMBER_END: u16 = 3;
/// The columns between two columns of the grid.
const GAP: u16 = COLUMN_GAP as u16;

/// A button of the console bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Run,
    Script,
    Stop,
    Mode,
    Commit,
    Rollback,
    Schema,
    /// Copies the SQL of an agent tab to a new user console.
    NewConsole,
    /// Empties the SQL of an agent tab.
    Clear,
    /// Opens the session dialog of an agent tab.
    Access,
    /// Lists the tasks of the session of an agent tab.
    Tasks,
}

/// The screen areas of the last frame. The mouse uses them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConsoleLayout {
    pub controls: Rect,
    /// Each button, with its first column and the column after its end.
    pub control_buttons: Vec<(Control, Rect)>,
    pub editor: Rect,
    pub parameters: super::parameters::ParameterLayout,
    pub tabs: Rect,
    /// The range bar of a Prometheus result. Its height is 0 without a bar.
    pub range: Rect,
    pub results: Rect,
    /// The panel of the chart columns. It is empty when the panel is closed.
    pub chart_panel: super::chart_panel::ChartPanelLayout,
    /// The rows that the editor and the results share.
    pub split: Rect,
}

pub struct BarData<'a> {
    pub show_system_commands: bool,
    /// The separator of the digit groups of the full numbers of a chart.
    pub chart_numbers: crate::chart::NumberFormat,
    pub parameters_shortcut: &'a str,
    pub connection: &'a str,
    pub namespace: Namespace,
    /// The schema that a session reads without a selection, when the catalog gives it.
    pub default_schema: Option<&'a str>,
    pub transactions: bool,
    /// True on a tall screen, which has a title row.
    pub title: bool,
    /// The first screen, for a console without text.
    pub welcome: Option<Welcome>,
    /// True for an agent console without SQL. It shows its messages and results, without an editor.
    pub agent: bool,
    /// True for an agent console. With SQL, its bar offers Run, New console, and Clear.
    pub agent_sql: bool,
    /// The access button of an agent console with a live session, such as `Access: Allow`.
    pub agent_access: Option<String>,
    /// The active tasks of the session of an agent console, on all its connections.
    pub agent_tasks: usize,
}

/// Lists the buttons of the console bar. A button that has no effect now looks disabled.
fn control_items(console: &Console, bar: &BarData, theme: &Theme) -> Vec<(Control, String, bool)> {
    let idle = !console.is_busy();
    let run_label = text::run_label(console.editor.selection_range().is_some());
    let open = idle && console.in_transaction();
    let icons = &theme.icons;
    let mode = if console.manual {
        text::MODE_MANUAL
    } else {
        text::MODE_AUTO
    };
    let stop = (
        Control::Stop,
        theme.tool(icons.stop, text::CONTROL_STOP),
        !idle,
    );
    // The session buttons of an agent tab go last, so a narrow bar drops them first. Tasks
    // goes before Access because a running task can need a stop. The palette keeps both.
    let session = bar.agent_access.as_ref().map(|access| {
        [
            (
                Control::Tasks,
                theme.button(&text::agent_tasks_button(bar.agent_tasks)),
                bar.agent_tasks != 0,
            ),
            (Control::Access, theme.button(access), true),
        ]
    });
    if bar.agent {
        let mut items = vec![stop];
        items.extend(session.into_iter().flatten());
        return items;
    }
    if bar.agent_sql {
        // Auto mode only. Commit and Rollback stay for a transaction that the user opened.
        let mut items = vec![
            (Control::Run, theme.tool(icons.run, run_label), idle),
            (
                Control::NewConsole,
                theme.button(text::CONTROL_NEW_CONSOLE),
                true,
            ),
            (Control::Clear, theme.button(text::CONTROL_CLEAR), true),
            stop,
        ];
        if bar.transactions && console.in_transaction() {
            items.push((
                Control::Commit,
                theme.tool(icons.commit, text::CONTROL_COMMIT),
                open,
            ));
            items.push((
                Control::Rollback,
                theme.tool(icons.rollback, text::CONTROL_ROLLBACK),
                open,
            ));
        }
        items.extend(session.into_iter().flatten());
        return items;
    }
    let mut items = vec![
        (Control::Run, theme.tool(icons.run, run_label), idle),
        (
            Control::Script,
            theme.tool(icons.script, text::CONTROL_SCRIPT),
            idle,
        ),
        stop,
    ];
    if bar.transactions {
        items.push((Control::Mode, theme.tool(icons.mode, mode), idle));
        items.push((
            Control::Commit,
            theme.tool(icons.commit, text::CONTROL_COMMIT),
            open,
        ));
        items.push((
            Control::Rollback,
            theme.tool(icons.rollback, text::CONTROL_ROLLBACK),
            open,
        ));
    }
    let label = match bar.namespace {
        Namespace::None => None,
        Namespace::Schema => Some(text::LABEL_SCHEMA),
        Namespace::Database => Some(text::LABEL_DATABASE),
    };
    if let Some(label) = label {
        let value = console
            .schema
            .as_deref()
            .or(bar.default_schema)
            .unwrap_or("-");
        let value = printable(value);
        let shown = if icons.schema.is_empty() {
            format!("{label}: [{value}]")
        } else {
            format!("{} {value}", icons.schema)
        };
        items.push((Control::Schema, shown, idle && !console.in_transaction()));
    }
    items
}

/// Writes the label of a main tab. A tab with a text that no file holds has a mark.
pub fn main_tab_label(icon: &str, name: &str, unsaved: bool) -> String {
    let mut label = Theme::icon(icon);
    label.push_str(&printable(name));
    if unsaved {
        label.push_str(" !");
    }
    label
}

/// One main tab before the draw. The badge is a block of color at the start of the tab.
pub struct TabView {
    pub label: String,
    pub badge: Option<(String, Style)>,
    /// True for an agent tab. Agent tabs come last, at the right end of the row when it
    /// has room, so they stay apart from the other tabs.
    pub right: bool,
}

/// Returns the badge of a tab: the mark and the time of a run in progress, or the end
/// of the last run. `frame` chooses the picture of the mark.
pub fn run_badge(
    phase: Phase,
    run: &RunClock,
    now: Instant,
    frame: usize,
    theme: &Theme,
) -> Option<(String, Style)> {
    let icons = &theme.icons;
    if phase != Phase::Idle {
        let mark = icons.running[frame % icons.running.len()];
        let shown = run.elapsed(now).map_or_else(
            || mark.to_owned(),
            |time| format!("{mark} {}", text::elapsed(time)),
        );
        return Some((format!(" {shown} "), theme.run_active));
    }
    let (mark, style) = match run.end? {
        RunEnd::Done => (icons.done, theme.run_done),
        RunEnd::Failed => (icons.failed, theme.run_failed),
        RunEnd::Stopped => (icons.stopped, theme.run_stopped),
    };
    Some((format!(" {mark} "), style))
}

/// The columns of one main tab on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MainTab {
    pub start: u16,
    pub end: u16,
    /// The first column that closes the tab. A tab that the row cuts has no close mark.
    pub close: Option<u16>,
    pub index: usize,
}

/// Returns the tab at a position in the tab row, for mouse hit testing.
pub fn main_tab_at(tabs: &[MainTab], position: Position) -> Option<MainTab> {
    tabs.iter()
        .copied()
        .find(|tab| position.y == 0 && position.x >= tab.start && position.x < tab.end)
}

/// The buttons at the right end of the main tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TabButtons {
    /// The **Menu** button. It opens the command palette.
    pub menu: Rect,
    /// The **Quit** button.
    pub quit: Rect,
}

/// Draws the main tabs and the **Menu** and **Quit** buttons at the right end. It returns
/// the columns of each tab and the areas of the buttons. The row starts at a later tab
/// when the active tab does not fit.
pub fn draw_main_tabs(
    frame: &mut Frame,
    area: Rect,
    views: Vec<TabView>,
    active: usize,
    theme: &Theme,
) -> (Vec<MainTab>, TabButtons) {
    frame.buffer_mut().set_style(area, theme.tabline);
    let quit = draw_row_button(frame, area, text::CONTROL_QUIT, theme);
    let left = Rect {
        width: area.width.saturating_sub(quit.width + 2),
        ..area
    };
    let menu = draw_row_button(frame, left, text::CONTROL_MENU, theme);
    let buttons = TabButtons { menu, quit };
    // One column stays free before the buttons.
    let area = Rect {
        width: left.width.saturating_sub(menu.width + 2),
        ..area
    };
    // A tab is one column, the badge with a column after it, its label, one column,
    // the close mark, and one column.
    let width_of = |view: &TabView| {
        let badge = view.badge.as_ref().map_or(0, |(text, _)| text.width() + 1);
        u16::try_from(badge + view.label.width() + 4).unwrap_or(u16::MAX)
    };
    let widths: Vec<u16> = views.iter().map(width_of).collect();
    let mut first = 0;
    while first < active
        && widths[first..=active]
            .iter()
            .map(|width| u32::from(*width))
            .sum::<u32>()
            > u32::from(area.width)
    {
        first += 1;
    }
    let used: u32 = widths[first..].iter().map(|width| u32::from(*width)).sum();
    let mut room = u16::try_from(u32::from(area.width).saturating_sub(used)).unwrap_or(0);
    let mut spans = Vec::new();
    let mut tabs = Vec::new();
    let mut x = area.x;
    for (index, view) in views.into_iter().enumerate().skip(first) {
        if view.right && room > 0 {
            spans.push(Span::raw(" ".repeat(usize::from(room))));
            x = x.saturating_add(room);
            room = 0;
        }
        let end = x.saturating_add(widths[index]).min(area.right());
        // The close mark and the column after it close the tab, so a click has two columns.
        let close = x.saturating_add(widths[index].saturating_sub(2));
        tabs.push(MainTab {
            start: x,
            end,
            close: (close < end).then_some(close),
            index,
        });
        let style = if index == active {
            theme.tab_active
        } else {
            theme.tab
        };
        let mark = if index == active {
            Span::styled(theme.icons.tab_mark, theme.tab_mark)
        } else {
            Span::styled(" ", style)
        };
        spans.push(mark);
        if let Some((text, badge)) = view.badge {
            spans.push(Span::styled(text, badge));
            spans.push(Span::styled(" ", style));
        }
        spans.push(Span::styled(format!("{} ", view.label), style));
        spans.push(Span::styled(
            theme.icons.close,
            style.patch(theme.tab_close),
        ));
        spans.push(Span::styled(" ", style));
        x = end;
        if x >= area.right() {
            break;
        }
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
    (tabs, buttons)
}

/// Draws a button at the right end of `area`, with one column after it, as the buttons
/// of a console. It returns the area of the button.
fn draw_row_button(frame: &mut Frame, area: Rect, text: &str, theme: &Theme) -> Rect {
    let label = theme.button(text);
    let width = u16::try_from(label.width())
        .unwrap_or(u16::MAX)
        .min(area.width.saturating_sub(1));
    let button = Rect {
        x: area.right().saturating_sub(width + 1),
        width,
        ..area
    };
    frame.render_widget(Paragraph::new(Span::styled(label, theme.control)), button);
    button
}

pub fn draw_console(
    frame: &mut Frame,
    area: Rect,
    console: &mut Console,
    bar: &BarData,
    editor_ratio: u16,
    focused: bool,
    theme: &Theme,
) -> ConsoleLayout {
    let title_rows = u16::from(bar.title);
    let items = buttons::toolbar_items(control_items(console, bar, theme));
    let mut control_rows = Vec::new();
    let mut start = 0;
    let mut used = 1usize;
    for (index, (_, label, _)) in items.iter().enumerate() {
        if index > start && used + label.width() > usize::from(area.width) {
            control_rows.push(start..index);
            start = index;
            used = 1;
        }
        used += label.width() + usize::from(RowOptions::TOOLBAR.gap);
    }
    control_rows.push(start..items.len());
    let control_height = u16::try_from(control_rows.len()).unwrap_or(1);
    let bar_rows = control_height + 2;
    let preview = (!bar.agent && !console.is_busy() && !console.editor.is_blank()).then(|| {
        let selection = console.editor.selection_range().is_some();
        text::run_preview(console.editor.run_preview(), selection, !bar.agent_sql)
    });
    let preview_rows = u16::from(preview.is_some() && area.height > bar_rows + title_rows + 1);
    let shared = area
        .height
        .saturating_sub(bar_rows + title_rows + preview_rows);
    let parameter_rows = if bar.agent {
        0
    } else {
        super::parameters::height(&console.parameters, shared)
    };
    let editor_rows = if bar.agent {
        0
    } else {
        u16::try_from(
            u32::from(shared.saturating_sub(parameter_rows)) * u32::from(editor_ratio) / 100,
        )
        .unwrap_or(0)
        .max(1)
    };
    let range_rows = u16::from(console.range_bar_shown());
    let [
        title,
        controls,
        target,
        editor,
        parameters,
        tabs,
        range,
        results,
        summary,
    ] = Layout::vertical([
        Constraint::Length(title_rows),
        Constraint::Length(control_height),
        Constraint::Length(preview_rows),
        Constraint::Length(editor_rows),
        Constraint::Length(parameter_rows),
        Constraint::Length(1),
        Constraint::Length(range_rows),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);

    let editor_focused = focused && console.focus == Focus::Editor;
    if bar.title {
        let chosen = console.schema.as_deref().or(bar.default_schema);
        let schema = chosen.filter(|_| bar.namespace != Namespace::None);
        let sql = (bar.agent_sql && !bar.agent).then_some(text::AGENT_SQL_TITLE);
        let parts: Vec<&str> = [
            Some(bar.connection),
            schema,
            Some(console.name.as_str()),
            sql,
        ]
        .into_iter()
        .flatten()
        .collect();
        let path = printable(&parts.join(" › "));
        draw_panel_title(frame, title, &path, editor_focused, theme);
    }
    if let Some(preview) = preview {
        frame.render_widget(Paragraph::new(preview).style(theme.hint), target);
    }
    let mut control_buttons = Vec::new();
    for (row, range) in control_rows.into_iter().enumerate() {
        let place = Rect::new(controls.x, controls.y + row as u16, controls.width, 1);
        control_buttons.extend(buttons::draw(
            frame,
            place,
            RowOptions::TOOLBAR,
            &items[range],
            theme,
        ));
    }
    if !bar.agent {
        draw_editor(frame, editor, &mut console.editor, editor_focused, theme);
    }
    if let Some(welcome) = bar.welcome.as_ref().filter(|_| {
        console.editor.search().is_none() && console.editor.review().is_none() && !bar.agent
    }) {
        draw_welcome(frame, editor, welcome, theme);
    }
    let parameters = super::parameters::draw(
        frame,
        parameters,
        &mut console.parameters,
        focused && console.focus == Focus::Parameters,
        bar.parameters_shortcut,
        theme,
    );
    let focused = focused && console.focus == Focus::Results;
    let active = console.active.min(console.results.len());
    draw_tab_places(
        frame,
        tabs,
        result_tab_places(console, tabs),
        active,
        focused,
        theme,
    );

    let mut chart_panel = super::chart_panel::ChartPanelLayout::default();
    if console.showing_messages() {
        console
            .messages
            .set_show_system_commands(bar.show_system_commands);
        draw_messages(frame, results, console, theme);
    } else if let Some(result) = console.results.get_mut(console.active) {
        let (chart_area, panel_area) = super::chart_panel::panel_areas(results);
        let chart_area = if result.chart_panel.is_some() {
            chart_area
        } else {
            results
        };
        match &result.chart {
            Some(chart) => {
                super::chart::draw_chart(
                    frame.buffer_mut(),
                    chart_area,
                    chart,
                    focused,
                    theme,
                    bar.chart_numbers,
                );
            }
            None => draw_grid(frame.buffer_mut(), results, result, focused, theme),
        }
        if let Some(panel) = &result.chart_panel {
            chart_panel = super::chart_panel::draw_chart_panel(
                frame,
                panel_area,
                panel,
                &result.table.columns,
                result.chart_first_interval().as_deref(),
                theme,
            );
        }
        if let Some(bar) = &result.range {
            super::searchbar::draw_range_bar(frame, range, bar, focused, theme);
        }
        let line = match &result.search {
            Some(search) => search_line(search, &result.table, theme),
            None => {
                let summary = match result.refresh_summary() {
                    Some(changes) => format!("{}{}{changes}", result.summary, text::SUMMARY_GAP),
                    None => result.summary.clone(),
                };
                Line::from(Span::styled(
                    format!(" {}", printable(&summary)),
                    theme.hint,
                ))
            }
        };
        frame.render_widget(Paragraph::new(line), summary);
    }
    let split = Rect {
        y: editor.y,
        height: shared,
        ..editor
    };
    ConsoleLayout {
        controls,
        control_buttons,
        editor,
        parameters,
        tabs,
        range,
        results,
        chart_panel,
        split,
    }
}

/// Lists visible result tabs and overflow controls with their original indices.
/// Work stays bounded by the row width, not the number of results.
fn result_tab_places(console: &Console, area: Rect) -> Vec<(usize, String, u16)> {
    if area.width == 0 || area.height == 0 {
        return Vec::new();
    }
    let last = console.results.len();
    let active = console.active.min(last);
    let label = |index: usize| match console.results.get(index) {
        Some(result) => result.label(),
        None => text::messages_tab(console.warnings()),
    };
    if area.width <= 2 {
        return vec![(
            active,
            fit(&label(active), usize::from(area.width)).0,
            area.x,
        )];
    }

    let mut first = active;
    let mut used = label(active).width() + 3;
    let reserve_next = usize::from(active < last);
    while first > 0 {
        let previous = label(first - 1).width() + 3;
        if used + previous + reserve_next > usize::from(area.width) {
            break;
        }
        used += previous;
        first -= 1;
    }

    let mut places = Vec::new();
    if first > 0 {
        places.push((first - 1, "<".to_owned(), area.x));
    }
    let mut x = area.x + 1;
    let mut next = first;
    for index in first..=last {
        let shown = format!(" {} ", label(index));
        let room =
            usize::from(area.right().saturating_sub(x)).saturating_sub(usize::from(index < last));
        if shown.width() > room && index > active {
            break;
        }
        let (shown, width) = fit(&shown, room);
        places.push((index, shown, x));
        next = index + 1;
        x = x.saturating_add(u16::try_from(width + 1).unwrap_or(u16::MAX));
        if x >= area.right() {
            break;
        }
    }
    if next <= last {
        places.push((next, ">".to_owned(), area.right() - 1));
    }
    places
}

/// Lists each tab with its text and its first column. The row of the tabs starts
/// with a rule, and each tab has one column on each side of its label.
fn tab_places(labels: &[String], area: Rect) -> Vec<(String, u16)> {
    let mut x = area.x.saturating_add(1);
    let mut places = Vec::new();
    for label in labels {
        let shown = format!(" {label} ");
        let width = u16::try_from(shown.width()).unwrap_or(u16::MAX);
        places.push((shown, x));
        x = x.saturating_add(width).saturating_add(1);
    }
    places
}

/// Draws a row of tabs: the results of a console, or the sections of a structure.
pub fn draw_tabs(
    frame: &mut Frame,
    area: Rect,
    labels: &[String],
    active: usize,
    focused: bool,
    theme: &Theme,
) {
    let places = tab_places(labels, area)
        .into_iter()
        .enumerate()
        .map(|(index, (label, x))| (index, label, x));
    draw_tab_places(frame, area, places, active, focused, theme);
}

fn draw_tab_places(
    frame: &mut Frame,
    area: Rect,
    places: impl IntoIterator<Item = (usize, String, u16)>,
    active: usize,
    focused: bool,
    theme: &Theme,
) {
    draw_rule(frame, area, theme);
    let active_style = if focused {
        theme.result_tab_active.patch(theme.panel_title_focused)
    } else {
        theme.result_tab_active
    };
    let buffer = frame.buffer_mut();
    for (index, label, x) in places {
        if x >= area.right() {
            break;
        }
        let style = if index == active {
            active_style
        } else {
            theme.result_tab
        };
        buffer.set_stringn(x, area.y, label, usize::from(area.right() - x), style);
    }
}

/// Returns the tab at a screen column.
pub fn label_at(labels: &[String], area: Rect, column: u16) -> Option<usize> {
    tab_places(labels, area).iter().position(|(label, x)| {
        let end = usize::from(*x) + label.width();
        column >= *x && usize::from(column) < end
    })
}

/// Returns the result tab of a console at a screen column.
pub fn tab_at(console: &Console, area: Rect, column: u16) -> Option<usize> {
    result_tab_places(console, area)
        .into_iter()
        .find_map(|(index, label, x)| {
            (column >= x && usize::from(column - x) < label.width()).then_some(index)
        })
}

fn draw_messages(frame: &mut Frame, area: Rect, console: &mut Console, theme: &Theme) {
    let area = Rect {
        x: area.x + 1,
        width: area.width.saturating_sub(1),
        ..area
    };
    let rows = super::messages::viewport(
        &mut console.messages,
        &mut console.messages_scroll,
        usize::from(area.width),
        usize::from(area.height),
        theme,
    );
    if rows.is_empty() {
        let line = Span::styled(text::NO_MESSAGES, theme.hint);
        frame.render_widget(Paragraph::new(Line::from(line)), area);
        return;
    }
    let paragraph = Paragraph::new(rows);
    frame.render_widget(paragraph, area);
}

pub fn draw_small_terminal(frame: &mut Frame, area: Rect, minimum: (u16, u16), theme: &Theme) {
    let lines = vec![
        Line::raw(format!(
            "{}: {} x {}",
            text::SMALL_TERMINAL,
            area.width,
            area.height
        )),
        Line::raw(format!(
            "{}: {} x {}",
            text::MINIMUM_SIZE,
            minimum.0,
            minimum.1
        )),
    ];
    frame.render_widget(
        Paragraph::new(lines).block(float_block("SQLN", theme)),
        area,
    );
}
