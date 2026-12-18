//! The status line: the focus, the connection, the state, and the use of resources.

use std::time::{Duration, Instant};

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthStr;

use super::kit::measure::fit;
use super::text;
use super::theme::Theme;
use crate::connector::TransactionState;
use crate::console::{Phase, RunClock};
use crate::grid::printable;

const MIB: usize = 1024 * 1024;
const SEPARATOR: &str = " · ";
const GAP: &str = "  ";
/// The name of the connection keeps this width before a part of the row goes.
const MIN_NAME: usize = 8;
/// A transaction of this age holds its locks for a long time, so its text shows an error.
const LONG_TRANSACTION: Duration = Duration::from_secs(300);

/// The place of the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusPanel {
    Editor,
    Normal,
    Insert,
    Visual,
    Results,
    Explorer,
    Filter,
    Parameters,
    Table,
    Diagram,
    Home,
}

pub struct StatusData<'a> {
    pub panel: StatusPanel,
    pub connection: &'a str,
    /// True for a connection with the production mark.
    pub production: bool,
    pub schema: Option<&'a str>,
    /// The manual mode and the transaction. A table has neither.
    pub session: Option<(bool, TransactionState)>,
    /// The time since the application first saw the open transaction.
    pub transaction_age: Option<Duration>,
    pub phase: Phase,
    /// True while a continuous statement grows its result.
    pub live: bool,
    /// The time of the run in progress, or of the last run.
    pub run_time: Option<String>,
    pub pool: Option<(usize, usize)>,
    pub data: (usize, usize),
    /// The row and the column of the cursor, from 1.
    pub position: Option<(usize, usize)>,
    pub selected_characters: usize,
    /// The parts about the grid: the numbers of a selection or the time of the cell, and
    /// the columns that the view does not show. The last parts go first on a short row.
    pub grid: Vec<String>,
    /// The label of the MCP sessions with access, such as `MCP 1 all`.
    pub agent: Option<&'a str>,
    /// The seconds of the auto-refresh of the tab, when it is armed.
    pub auto: Option<u64>,
    /// True when the console keeps its session between executions.
    pub pinned: bool,
    /// The full name of the cursor row of the explorer, when the tree cuts it. It takes
    /// the place of the connection, the schema, and the state.
    pub tree_name: Option<&'a str>,
}

fn panel_label(panel: StatusPanel, theme: &Theme) -> (&'static str, Style) {
    match panel {
        StatusPanel::Editor => (text::STATUS_EDITOR, theme.label_editor),
        StatusPanel::Normal => (text::STATUS_NORMAL, theme.label_editor),
        StatusPanel::Insert => (text::STATUS_INSERT, theme.label_insert),
        StatusPanel::Visual => (text::STATUS_VISUAL, theme.label_visual),
        StatusPanel::Results => (text::STATUS_RESULTS, theme.label_results),
        StatusPanel::Explorer => (text::STATUS_EXPLORER, theme.label_explorer),
        StatusPanel::Filter => (text::STATUS_FILTER, theme.label_insert),
        StatusPanel::Parameters => (text::STATUS_PARAMETERS, theme.label_insert),
        StatusPanel::Table => (text::STATUS_TABLE, theme.label_results),
        StatusPanel::Diagram => (text::STATUS_DIAGRAM, theme.label_results),
        StatusPanel::Home => (text::STATUS_HOME, theme.label_explorer),
    }
}

fn transaction_part(
    state: TransactionState,
    age: Option<Duration>,
    theme: &Theme,
) -> (String, Style) {
    let (label, style) = match state {
        TransactionState::None => (text::TRANSACTION_NONE, theme.status_detail),
        TransactionState::Open => (text::TRANSACTION_OPEN, theme.status_warning),
        TransactionState::Failed => (text::TRANSACTION_FAILED, theme.status_error),
        TransactionState::Unknown => (text::TRANSACTION_UNKNOWN, theme.status_error),
    };
    let style = if age.is_some_and(|age| age >= LONG_TRANSACTION) {
        theme.status_error
    } else {
        style
    };
    match age.and_then(text::transaction_age) {
        Some(age) => (format!("{label} {age}"), style),
        None => (label.to_owned(), style),
    }
}

fn phase_part(phase: Phase, live: bool, theme: &Theme) -> (&'static str, Style) {
    match phase {
        Phase::Running if live => (text::PHASE_LIVE, theme.status_warning),
        Phase::Idle => (text::PHASE_IDLE, theme.status_detail),
        Phase::Waiting => (text::PHASE_WAITING, theme.status_warning),
        Phase::Running => (text::PHASE_RUNNING, theme.status_warning),
        Phase::Stopping => (text::PHASE_STOPPING, theme.status_warning),
    }
}

/// Returns the text of the time of a run, for the status line.
pub fn run_time(phase: Phase, run: &RunClock, now: Instant) -> Option<String> {
    if phase == Phase::Idle {
        run.last.map(text::last_run)
    } else {
        run.elapsed(now).map(text::elapsed)
    }
}

/// Lists the state. This part always stays on the row, because the user must see
/// the transaction and the execution.
fn state_parts(data: &StatusData, theme: &Theme) -> Vec<(String, Style)> {
    let mut parts = Vec::new();
    if data.production {
        parts.push((text::MARK_PRODUCTION.to_owned(), theme.run_failed));
    }
    if let Some((manual, transaction)) = data.session {
        let mode = if manual {
            text::MODE_MANUAL
        } else {
            text::MODE_AUTO
        };
        parts.push((mode.to_owned(), theme.statusline));
        parts.push(transaction_part(transaction, data.transaction_age, theme));
    }
    let (phase, style) = phase_part(data.phase, data.live, theme);
    let phase = data
        .run_time
        .as_ref()
        .map_or_else(|| phase.to_owned(), |time| format!("{phase} {time}"));
    parts.push((phase, style));
    if let Some(seconds) = data.auto {
        parts.push((text::auto_refresh_label(seconds), theme.status_detail));
    }
    if data.pinned {
        parts.push((text::STATUS_PINNED.to_owned(), theme.status_detail));
    }
    parts
}

/// The parts of the row that can go. `remove_next` gives the order of their removal.
struct Optional {
    grid: Vec<String>,
    selection: Option<String>,
    position: Option<String>,
    data: Option<String>,
    pool: Option<String>,
    schema: Option<String>,
    agent: Option<String>,
}

impl Optional {
    fn new(data: &StatusData) -> Self {
        Self {
            grid: data.grid.clone(),
            selection: (data.selected_characters > 0)
                .then(|| text::selected_characters(data.selected_characters)),
            position: data.position.map(|(row, column)| format!("{row}:{column}")),
            data: Some(text::data_usage(
                data.data.0.div_ceil(MIB),
                data.data.1 / MIB,
            )),
            pool: data.pool.map(|(busy, limit)| text::pool_usage(busy, limit)),
            schema: data.schema.map(printable),
            agent: data.agent.map(str::to_owned),
        }
    }

    fn usage(&self) -> Option<String> {
        let parts: Vec<&str> = [&self.pool, &self.data]
            .into_iter()
            .flatten()
            .map(String::as_str)
            .collect();
        (!parts.is_empty()).then(|| parts.join(SEPARATOR))
    }

    fn width(&self) -> usize {
        let part = |text: Option<&String>| text.map_or(0, |text| text.width() + GAP.len());
        part(self.position.as_ref())
            + part(self.schema.as_ref())
            + part(self.usage().as_ref())
            + part(self.agent.as_ref())
            + part(self.selection.as_ref())
            + part(self.grid_text().as_ref())
    }

    fn grid_text(&self) -> Option<String> {
        (!self.grid.is_empty()).then(|| self.grid.join(SEPARATOR))
    }

    /// Removes the next part. It returns false when no part remains. The parts about the
    /// grid only show for a selection or a special cell, so they stay longer than the
    /// position and the usage.
    fn remove_next(&mut self) -> bool {
        for part in [&mut self.position, &mut self.data, &mut self.pool] {
            if part.take().is_some() {
                return true;
            }
        }
        if self.grid.pop().is_some() {
            return true;
        }
        for part in [&mut self.schema, &mut self.selection, &mut self.agent] {
            if part.take().is_some() {
                return true;
            }
        }
        false
    }
}

/// Shortens a name to a width, with a mark at the end of a short name.
fn short_name(name: &str, room: usize) -> String {
    if name.width() <= room {
        return name.to_owned();
    }
    let (start, _) = fit(name, room.saturating_sub(1));
    format!("{start}…")
}

/// Draws the row. The state stays, and the name of the connection gives way to it.
pub fn draw_statusline(frame: &mut Frame, area: Rect, data: &StatusData, theme: &Theme) {
    frame.buffer_mut().set_style(area, theme.statusline);
    let (label, label_style) = panel_label(data.panel, theme);
    let label = format!(" {label} ");
    let state = state_parts(data, theme);
    let state_width: usize = state.iter().map(|(part, _)| part.width()).sum::<usize>()
        + SEPARATOR.width() * state.len().saturating_sub(1);
    let name = printable(data.connection);
    let width = usize::from(area.width);
    let fixed = label.width() + GAP.len() * 2 + state_width + 1;

    if let Some(full) = data.tree_name {
        let name = printable(full);
        let fixed = label.width() + GAP.len() + 1;
        let mut optional = Optional::new(data);
        optional.schema = None;
        while fixed + name.width() + optional.width() > width && optional.remove_next() {}
        let room = width.saturating_sub(fixed + optional.width());
        let left = vec![
            Span::styled(label, label_style),
            Span::raw(GAP),
            Span::raw(short_name(&name, room)),
        ];
        frame.render_widget(Paragraph::new(Line::from(left)), area);
        draw_right(frame, area, optional, theme);
        return;
    }
    let mut optional = Optional::new(data);
    while fixed + name.width().min(MIN_NAME) + optional.width() > width && optional.remove_next() {}
    let room = width.saturating_sub(fixed + optional.width());

    let mut left = vec![
        Span::styled(label, label_style),
        Span::raw(GAP),
        Span::raw(short_name(&name, room)),
    ];
    if let Some(schema) = optional.schema.take_if(|schema| !schema.is_empty()) {
        left.push(Span::raw(GAP));
        left.push(Span::styled(schema, theme.status_detail));
    }
    left.push(Span::raw(GAP));
    for (index, (part, style)) in state.into_iter().enumerate() {
        if index > 0 {
            left.push(Span::styled(SEPARATOR, theme.status_detail));
        }
        left.push(Span::styled(part, style));
    }
    frame.render_widget(Paragraph::new(Line::from(left)), area);
    draw_right(frame, area, optional, theme);
}

/// Draws the parts at the right end of the row.
fn draw_right(frame: &mut Frame, area: Rect, mut optional: Optional, theme: &Theme) {
    let mut right = Vec::new();
    if let Some(grid) = optional.grid_text() {
        right.push(Span::styled(grid, theme.status_detail));
        right.push(Span::raw(GAP));
    }
    if let Some(selection) = optional.selection.take() {
        right.push(Span::styled(selection, theme.status_detail));
        right.push(Span::raw(GAP));
    }
    if let Some(agent) = optional.agent.take() {
        right.push(Span::styled(agent, theme.status_warning));
        right.push(Span::raw(GAP));
    }
    if let Some(usage) = optional.usage() {
        right.push(Span::styled(usage, theme.status_detail));
    }
    if let Some(position) = optional.position {
        right.push(Span::raw(GAP));
        right.push(Span::raw(position));
    }
    right.push(Span::raw(" "));
    let used = u16::try_from(right.iter().map(Span::width).sum::<usize>()).unwrap_or(area.width);
    let start = area.right().saturating_sub(used).max(area.x);
    let place = Rect {
        x: start,
        width: area.right() - start,
        ..area
    };
    frame.render_widget(Paragraph::new(Line::from(right)), place);
}
