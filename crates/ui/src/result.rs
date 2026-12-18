//! A result grid with its cursor and its search. A console result and a table share it.

use sqln_core::cycle::next_choice;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::exec::{ProgressSnapshot, ReadLimit, ReadMeter};
use crate::grid::json::pretty;
use crate::grid::stats::SelectionStats;
use crate::grid::{
    Budget, GridView, Range, Reservation, ResultTable, Row, RowSearch, Value, printable, row_cost,
};
use crate::input::Action;
use crate::plan::PlanView;
use crate::ui::kit::measure::fit;
use crate::ui::text;
use crate::ui::wrap::Content;
use sqln_exec::analysis::sorted_rows;

/// The longest name of a column in the row window.
pub(crate) const ROW_NAME_WIDTH: usize = 32;
/// The longest value in the row window. `Enter` on the grid opens a whole value, and a
/// limit here keeps a key fast with a very large value.
const ROW_VALUE_WIDTH: usize = 4096;
/// The text between a name and its value.
pub(crate) const ROW_GAP: &str = " : ";

/// The statement that made a result, so a later read, export, or plan uses the text of
/// that run and not the current editor text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResultSource {
    pub sql: String,
    pub schema: Option<String>,
    pub parameters: Vec<crate::sql::parameters::Parameter>,
    /// True when the execution of this result held one statement.
    pub alone: bool,
}

/// The column and the direction of the order that a click on a header gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridSort {
    pub column: usize,
    pub descending: bool,
}

/// A run of a console query with the order of a click on a header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SortRun {
    /// The text that runs: `base` with the order, or `base` alone.
    pub sql: String,
    pub base: String,
    pub sort: Option<GridSort>,
}

pub struct ResultTab {
    /// The one-based place of the statement in the editor text when it ran. A new run
    /// of the same place replaces the tab.
    pub number: usize,
    /// The one-based grid of the statement. A statement can return several grids.
    pub part: usize,
    /// True when the result came from a plan request. A plan has its own tab.
    pub explained: bool,
    pub source: ResultSource,
    pub table: ResultTable,
    /// The database type of each column, as the connector gives it. Empty when the
    /// connector gives no types. Only the agent replies show them.
    pub column_types: Vec<Option<String>>,
    /// How many columns the connection hides in this result.
    pub masked: usize,
    pub edits: crate::data_edit::Edits,
    pub view: GridView,
    pub summary: String,
    pub search: Option<RowSearch>,
    /// The position of the statement of this result in its execution.
    pub statement: usize,
    /// What stopped the read at a limit.
    pub limit: ReadLimit,
    /// True when the execution ended before the last row: a stop, an error, or the time.
    pub cut_short: bool,
    /// True when the grid shows the tree of a plan.
    pub plan: bool,
    /// The steps of that plan, for the profile.
    pub plan_nodes: Vec<crate::plan::PlanNode>,
    /// True when the grid shows the differences of two results. The tab is a snapshot: a
    /// new run of its statement removes it.
    pub diff: bool,
    /// True when the rows came from the keys of a JSON column of another tab.
    pub json: bool,
    /// True when the rows come in pairs: each row of the source stays before its row in
    /// the target, as in a data compare. An order would separate the pairs.
    pub paired: bool,
    /// The name of the connection that ran the statement of this result, when it is not
    /// the connection of the console. The tab is a snapshot: a new run of its statement
    /// removes it.
    pub remote: Option<String>,
    /// The row cap of a live result. At the cap, the oldest rows leave the grid.
    pub live: Option<usize>,
    /// The rows of a live result that left the grid or never entered it.
    pub dropped: usize,
    /// The counts of a read that runs, from its connector.
    pub progress: Option<ReadMeter>,
    /// The last counts of a finished read with a meter, such as a Kafka read: the
    /// messages scanned and matched, and the reason that ended the read.
    pub read: Option<ProgressSnapshot>,
    /// The fields of a new read of a PromQL or a LogQL expression. Only the result of
    /// such an expression has one.
    pub range: Option<RangeBar>,
    /// What the connector knows of the chart of the result.
    pub chart_hint: Option<crate::chart::ChartHint>,
    /// The chart of the result. The tab shows it in place of the grid while it is set.
    pub chart: Option<crate::chart_view::ChartView>,
    /// The chart columns that the user chose. A new chart of the tab uses them.
    pub chart_spec: Option<crate::chart::ChartSpec>,
    /// The names of the series that the next chart of the tab hides. An earlier run of
    /// the same statement, or the chart that the grid replaced, gives them.
    pub chart_hidden: Vec<String>,
    /// The panel that chooses the chart columns, while it is open.
    pub chart_panel: Option<crate::chart_panel::ChartPanel>,
    /// The horizontal scroll bar of the last drawing of the grid. The grid shows it
    /// only while columns are out of view.
    pub column_bar: Option<crate::editor::Scrollbar>,
    /// The order that a click on a header gave. `None` keeps the order of the read.
    sort: Option<GridSort>,
    /// The place in the read of each loaded row. Empty while the rows have the order of
    /// the read.
    read_order: Vec<usize>,
    /// The statement without the `ORDER BY` of a sort in the database. The next click
    /// orders this statement.
    pub sort_base: Option<String>,
    /// The conditional formats of the columns, by column name. A new run of the same
    /// statement keeps them.
    pub formats: sqln_core::grid::highlight::ColumnFormats,
    /// The cells that the last auto-refresh changed. They show while the table keeps
    /// the generation of the refresh.
    pub refresh_marks: Option<sqln_exec::analysis::RefreshMarks>,
    /// The hashes of the rows of the earlier run, while an auto-refresh reads the new
    /// rows. The end of the read turns them into `refresh_marks`.
    pub refresh_print: Option<sqln_exec::analysis::RefreshPrint>,
    /// The numbers of the last selection, so a frame does not read the cells again.
    stats_cache: std::cell::RefCell<Option<(StatsKey, SelectionStats)>>,
}

/// The state that the numbers of a selection come from.
type StatsKey = (u64, usize, Range, sqln_core::grid::layout::ColumnLayout);

/// The fields of the range bar of a Prometheus or a Loki result. `Enter` runs the
/// expression again with the selected range, step, and limit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RangeBar {
    /// The range, such as `6h` or `A..B`. Empty uses the default window or Loki's `AT`.
    pub range: String,
    /// The step, such as `1m`. Empty lets the connector pick the step.
    pub step: String,
    /// The limit of the lines of a log query, such as `1000`. Empty lets the server pick
    /// the limit. `None` hides the field.
    pub limit: Option<String>,
    pub focus: RangeFocus,
    /// The dialect of the statement, which gives the grammar of the clause.
    pub dialect: crate::sql::Dialect,
}

/// The field of the range bar that has the focus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RangeFocus {
    #[default]
    None,
    Range,
    Step,
    Limit,
}

/// The action of a key in the results panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GridAction {
    None,
    Copy(String),
    OpenValue {
        title: String,
        text: ValueText,
        footer: String,
        /// The other form of the value, with its footer, and whether it is JSON.
        other: Option<(ValueText, String, bool)>,
    },
    /// The window of one row of the grid.
    OpenRow(usize),
    CloseResult,
    /// A text for the status line, such as the reason that refuses a layout change.
    Status(String),
}

/// The text of the value window. A binary value that is not text stays as bytes, so the
/// window reads only the rows on screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValueText {
    Text(String),
    Binary(Arc<[u8]>),
}

impl ValueText {
    /// Returns the number of characters of the complete text.
    fn chars(&self) -> usize {
        match self {
            Self::Text(text) => text.chars().count(),
            Self::Binary(bytes) => 2 + bytes.len() * 2,
        }
    }

    pub fn source(self) -> Content {
        match self {
            Self::Text(text) => Content::Text(text),
            Self::Binary(bytes) => Content::Hex(bytes),
        }
    }
}

/// The text of the window of one row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowWindow {
    pub title: String,
    pub text: String,
    pub footer: String,
    /// The columns before the values, for a value that takes more than one row.
    pub indent: usize,
}

/// Returns the text of the field of the range bar that has the focus.
fn range_field(bar: &mut RangeBar) -> &mut String {
    match bar.focus {
        RangeFocus::Step => &mut bar.step,
        RangeFocus::Limit => bar.limit.get_or_insert_with(String::new),
        RangeFocus::None | RangeFocus::Range => &mut bar.range,
    }
}

impl RangeBar {
    /// Returns the fields of the bar in the order of `Tab`. A bar without a limit field
    /// skips `Limit`.
    fn fields(&self) -> Vec<RangeFocus> {
        let mut fields = vec![RangeFocus::Range, RangeFocus::Step];
        if self.limit.is_some() {
            fields.push(RangeFocus::Limit);
        }
        fields
    }

    /// The clause of a read in the summary of its result, such as `over 1h · step 1m`
    /// or `over 1h · limit 100`. An empty text leaves its part out.
    pub fn summary(&self) -> String {
        match &self.limit {
            Some(limit) => text::loki_window(&self.range, &self.step, limit),
            None => text::prometheus_window(&self.range, &self.step),
        }
    }
}

impl ResultTab {
    pub fn new(number: usize, columns: Vec<String>) -> Self {
        Self {
            number,
            part: 1,
            explained: false,
            source: ResultSource::default(),
            table: ResultTable::new(columns),
            column_types: Vec::new(),
            masked: 0,
            edits: crate::data_edit::Edits::default(),
            view: GridView::default(),
            summary: String::new(),
            search: None,
            statement: 0,
            limit: ReadLimit::None,
            cut_short: false,
            plan: false,
            plan_nodes: Vec::new(),
            diff: false,
            json: false,
            paired: false,
            remote: None,
            live: None,
            dropped: 0,
            progress: None,
            read: None,
            range: None,
            chart_hint: None,
            chart: None,
            chart_spec: None,
            chart_hidden: Vec::new(),
            chart_panel: None,
            column_bar: None,
            sort: None,
            read_order: Vec::new(),
            sort_base: None,
            formats: Default::default(),
            refresh_marks: None,
            refresh_print: None,
            stats_cache: std::cell::RefCell::new(None),
        }
    }

    /// Returns the numbers of a selection of two or more cells, or `None` for a smaller
    /// selection.
    pub fn selection_stats(&self) -> Option<SelectionStats> {
        let range = self.view.selection(&self.table)?;
        if range.top == range.bottom && range.left == range.right {
            return None;
        }
        let key = (
            self.table.generation,
            self.table.rows.len(),
            range,
            self.table.layout.clone(),
        );
        if let Some((cached, stats)) = &*self.stats_cache.borrow()
            && *cached == key
        {
            return Some(*stats);
        }
        let stats = sqln_core::grid::stats::selection_stats(&self.table, range);
        *self.stats_cache.borrow_mut() = Some((key, stats));
        Some(stats)
    }

    /// Returns the order of the next click on the header of `column`: ascending, then
    /// descending, then the order of the read.
    pub fn next_sort(&self, column: usize) -> Option<GridSort> {
        match self.sort {
            Some(sort) if sort.column == column && !sort.descending => Some(GridSort {
                column,
                descending: true,
            }),
            Some(sort) if sort.column == column => None,
            _ => Some(GridSort {
                column,
                descending: false,
            }),
        }
    }

    /// Returns the reason that the loaded rows cannot change their order.
    pub fn sort_refusal(&self) -> Option<&'static str> {
        if self.plan {
            Some(text::SORT_PLAN)
        } else if self.diff {
            Some(text::SORT_DIFF)
        } else if self.paired {
            Some(text::SORT_PAIRED_ROWS)
        } else if self.live.is_some() {
            Some(text::SORT_LIVE)
        } else if !self.edits.is_empty() {
            Some(text::EDIT_RESOLVE)
        } else {
            None
        }
    }

    /// Orders the loaded rows as a click on the header of `column` does. The cursor and
    /// the search stay on their rows. It returns the reason of a refusal.
    pub fn sort_by_header(&mut self, column: usize) -> Result<(), &'static str> {
        if let Some(reason) = self.sort_refusal() {
            return Err(reason);
        }
        if column < self.table.columns.len() {
            self.set_sort(self.next_sort(column));
            self.apply_sort();
        }
        Ok(())
    }

    /// Orders the rows again after new rows came. Pending edits name rows by their
    /// place, so the rows stay in place and the order stops.
    pub fn sort_new_rows(&mut self) {
        if self.sort.is_none() {
            return;
        }
        if self.edits.is_empty() {
            self.apply_sort();
        } else {
            self.set_sort(None);
        }
    }

    /// Returns the order that a click on a header gave. `None` keeps the order of the read.
    pub fn sort(&self) -> Option<GridSort> {
        self.sort
    }

    /// Sets the order that the header shows. It does not move the rows.
    pub fn set_sort(&mut self, sort: Option<GridSort>) {
        self.sort = sort;
        self.table.set_sorted(sort.map(|sort| sort.column));
    }

    fn apply_sort(&mut self) {
        let count = self.table.rows.len();
        // The rows after the last order came last in the read.
        let mut tie = std::mem::take(&mut self.read_order);
        let known = tie.len();
        tie.extend(known..count);
        let order = match self.sort {
            Some(sort) => sorted_rows(&self.table, sort.column, sort.descending, &tie),
            None => {
                let mut order: Vec<usize> = (0..count).collect();
                order.sort_unstable_by_key(|&row| tie[row]);
                order
            }
        };
        // The new place of each old row.
        let mut place = vec![0; count];
        for (new, &old) in order.iter().enumerate() {
            place[old] = new;
        }
        // Each row goes directly to its new place. A sort of the places costs more time.
        let rows = std::mem::take(&mut self.table.rows);
        let mut placed = vec![Row::default(); count];
        for (old, row) in rows.into_iter().enumerate() {
            placed[place[old]] = row;
        }
        self.table.rows = placed;
        self.table.invalidate();
        // Without an order, the rows have the order of the read again.
        self.read_order = match self.sort {
            Some(_) => order.iter().map(|&old| tie[old]).collect(),
            None => Vec::new(),
        };
        if let Some(&row) = place.get(self.view.row) {
            self.view.row = row;
        }
        self.view.anchor = None;
        if let Some(search) = &self.search {
            let query = search.query().to_owned();
            let mut search = RowSearch::new((self.view.row, self.view.col));
            search.push_str(&query);
            self.search = Some(search);
        }
    }

    /// Shows the chart in place of the grid, or the grid in place of the chart.
    pub fn toggle_chart(&mut self) {
        self.chart = match self.chart.take() {
            // The grid keeps the names of the hidden series for the next chart.
            Some(chart) => {
                self.chart_hidden = chart.hidden_names();
                None
            }
            None => {
                let mut chart = self.new_chart();
                chart.hide_by_name(std::mem::take(&mut self.chart_hidden));
                Some(chart)
            }
        };
    }

    /// Shows the chart with chosen columns.
    pub fn show_chart(&mut self, spec: crate::chart::ChartSpec) {
        self.chart_spec = Some(spec.clone());
        self.chart_hidden.clear();
        self.chart = Some(crate::chart_view::ChartView::with_spec(
            &self.table,
            Ok(spec),
        ));
    }

    /// Shows the chart of the next chart type that fits the columns, and returns that
    /// type. The error explains why no other type fits.
    pub fn next_chart_kind(&mut self) -> Result<crate::chart::ChartKind, &'static str> {
        let current = self.chart_columns().ok_or(crate::text::CHART_NO_KIND)?;
        let next = current.next_kind(&self.table)?;
        let kind = next.kind;
        self.show_chart(next);
        Ok(kind)
    }

    /// Opens the panel of the chart columns over the chart. It starts from the columns
    /// in use.
    pub fn open_chart_panel(&mut self) {
        let draft = self.chart_columns().unwrap_or_default();
        self.chart_panel = Some(crate::chart_panel::ChartPanel::new(
            &self.table,
            draft,
            self.chart_spec.clone(),
        ));
        self.preview_chart();
    }

    /// Applies a key to the panel of the chart columns.
    pub fn on_chart_panel_key(&mut self, key: crate::chart_panel::PanelKey) {
        if let Some(panel) = &mut self.chart_panel {
            let step = panel.on_key(key);
            self.after_panel_step(step);
        }
    }

    /// Applies a click on a row of the panel of the chart columns.
    pub fn on_chart_panel_click(&mut self, row: crate::chart_panel::PanelRow) {
        if let Some(panel) = &mut self.chart_panel {
            let step = panel.on_click(row);
            self.after_panel_step(step);
        }
    }

    fn after_panel_step(&mut self, step: crate::chart_panel::PanelStep) {
        use crate::chart_panel::PanelStep;
        match step {
            PanelStep::Moved => {}
            PanelStep::Changed => self.preview_chart(),
            PanelStep::Apply => {
                let Some(panel) = &mut self.chart_panel else {
                    return;
                };
                match panel.check(&self.table) {
                    Ok(()) => {
                        let draft = panel.draft.clone();
                        self.chart_panel = None;
                        self.show_chart(draft);
                    }
                    Err(reason) => panel.reason = Some(reason),
                }
            }
            PanelStep::Cancel => self.close_chart_panel(),
        }
    }

    /// Closes the panel of the chart columns without its change.
    pub fn close_chart_panel(&mut self) {
        if let Some(panel) = self.chart_panel.take() {
            (self.chart, self.chart_spec) = panel.into_before(self.chart.take());
        }
    }

    /// Draws the draft of the panel in place of the chart. A draft that makes no chart
    /// keeps the chart on screen and shows its reason in the panel.
    /// The text of the first interval of the chart that the panel shows, when the chart
    /// joins the rows of a time X by interval.
    pub fn chart_first_interval(&self) -> Option<String> {
        let panel = self.chart_panel.as_ref()?;
        let chart = self.chart.as_ref()?;
        if chart.spec.as_ref().ok() != Some(&panel.draft) {
            return None;
        }
        let Some(Ok(data)) = chart.data() else {
            return None;
        };
        data.first_interval(panel.draft.bucket)
    }

    fn preview_chart(&mut self) {
        let Some(panel) = &mut self.chart_panel else {
            return;
        };
        let check = panel.check(&self.table);
        panel.reason = check.err();
        let shown = self
            .chart
            .as_ref()
            .is_some_and(|chart| chart.spec.as_ref().ok() == Some(&panel.draft));
        if shown {
            return;
        }
        let spec = match check {
            Ok(()) => Ok(panel.draft.clone()),
            Err(reason) if self.chart.is_none() => Err(reason),
            Err(_) => return,
        };
        panel.keep_before(self.chart.take());
        self.chart = Some(crate::chart_view::ChartView::with_spec(&self.table, spec));
    }

    fn new_chart(&self) -> crate::chart_view::ChartView {
        match &self.chart_spec {
            Some(spec) => crate::chart_view::ChartView::with_spec(&self.table, Ok(spec.clone())),
            None => crate::chart_view::ChartView::new(&self.table, self.chart_hint.as_ref()),
        }
    }

    /// The chart columns in use: the chosen ones, else the suggested ones.
    pub fn chart_columns(&self) -> Option<crate::chart::ChartSpec> {
        self.chart_spec
            .clone()
            .or_else(|| crate::chart::ChartSpec::detect(&self.table, self.chart_hint.as_ref()).ok())
    }

    /// Returns true when the chart has rows to read.
    pub fn chart_has_work(&self) -> bool {
        self.chart
            .as_ref()
            .is_some_and(|chart| chart.has_work(&self.table))
    }

    /// Reads the rows of the chart until the deadline.
    pub fn continue_chart(&mut self, budget: &Arc<crate::grid::Budget>, deadline: Instant) {
        if let Some(chart) = &mut self.chart {
            chart.step(&self.table, budget, deadline);
        }
    }

    /// Returns true when the cell of a difference tab changed between its two rows.
    pub fn diff_changed(&self, row: usize, column: usize) -> bool {
        self.diff && sqln_exec::analysis::changed_cell(&self.table, row, column)
    }

    /// Returns which columns show a mark before the value: a scale step, a changed
    /// cell, or a changed cell of the difference.
    pub fn lead_columns(&self) -> Vec<bool> {
        let count = self.table.columns.len();
        let mut leads = self.formats.scales(&self.table.columns);
        let merge = |leads: &mut Vec<bool>, other: Vec<bool>| {
            for (lead, flag) in leads.iter_mut().zip(other) {
                *lead |= flag;
            }
        };
        if let Some(marks) = &self.refresh_marks {
            merge(
                &mut leads,
                marks.changed_columns(self.table.generation, count),
            );
        }
        merge(&mut leads, self.edits.changed_columns(count));
        if self.diff {
            merge(
                &mut leads,
                sqln_exec::analysis::changed_columns(&self.table),
            );
        }
        leads
    }

    /// Returns true when the last auto-refresh changed the cell.
    pub fn refresh_changed(&self, row: usize, column: usize) -> bool {
        self.refresh_marks
            .as_ref()
            .is_some_and(|marks| marks.changed_cell(self.table.generation, row, column))
    }

    /// Returns true when the last auto-refresh added the row.
    pub fn refresh_added(&self, row: usize) -> bool {
        self.refresh_marks
            .as_ref()
            .is_some_and(|marks| marks.added_row(self.table.generation, row))
    }

    /// The summary of the last auto-refresh, while its marks show.
    pub fn refresh_summary(&self) -> Option<String> {
        let marks = self.refresh_marks.as_ref()?;
        if marks.generation != self.table.generation || marks.is_empty() {
            return None;
        }
        Some(text::refresh_changes(
            marks.changed,
            marks.added.len(),
            marks.removed,
        ))
    }

    /// Returns the name of the tab.
    pub fn label(&self) -> String {
        let prefix = if self.diff {
            Some(text::DIFF_TAB)
        } else if self.json {
            Some(text::JSON_TAB)
        } else if self.explained || self.plan {
            Some(text::PLAN_TAB)
        } else {
            self.remote.as_deref()
        };
        text::result_tab(self.number, self.part, prefix)
    }

    /// Returns the order of the tab in the row: by number, the grids of a statement in
    /// order, and its plan after them.
    pub fn place(&self) -> (usize, bool, usize) {
        (self.number, self.explained, self.part)
    }

    /// Writes the summary of a read that runs: the rows of a live result and the counts
    /// of the connector.
    pub fn show_progress(&mut self) {
        let counts = self
            .progress
            .as_ref()
            .map(|meter| (meter.snapshot(), meter.rate()));
        self.summary = match (self.live, counts) {
            (Some(_), None) => text::live_rows(self.table.rows.len(), self.dropped),
            (Some(_), Some((progress, rate))) => format!(
                "{}{}{}",
                text::live_rows(self.table.rows.len(), self.dropped),
                text::SUMMARY_GAP,
                text::kafka_progress(&progress, rate)
            ),
            (None, Some((progress, rate))) => text::kafka_reading(&progress, rate),
            (None, None) => return,
        };
    }

    /// Measures the speed of a read that runs, and writes its summary.
    pub fn sample_progress(&mut self, now: Instant) {
        if let Some(meter) = &mut self.progress {
            meter.sample(now);
            self.show_progress();
        }
    }

    /// Adds the rows of a live result. At the row cap or at a full budget, the oldest
    /// rows leave the grid. The cursor, the selection, and the search stay on their rows,
    /// and a cursor on the last row follows the new last row.
    pub fn append_live(&mut self, rows: Vec<Row>, cap: usize, budget: &Budget) {
        let follow = self.view.row + 1 >= self.table.rows.len();
        let mut front = 0;
        let mut kept = VecDeque::with_capacity(rows.len());
        let mut kept_bytes = 0;
        for row in rows {
            loop {
                let loaded = self.table.rows.len() - front + kept.len();
                if loaded < cap {
                    match budget.reserve(&row) {
                        Reservation::Accepted(cost) => {
                            kept.push_back(row);
                            kept_bytes += cost;
                            break;
                        }
                        Reservation::ValueTooLarge => {
                            self.dropped += 1;
                            break;
                        }
                        Reservation::BudgetReached => {}
                    }
                }
                let cost = if front < self.table.rows.len() {
                    front += 1;
                    row_cost(&self.table.rows[front - 1])
                } else if let Some(old) = kept.pop_front() {
                    let cost = row_cost(&old);
                    kept_bytes -= cost;
                    cost
                } else {
                    // The grid is empty, and the row still has no place.
                    self.dropped += 1;
                    break;
                };
                budget.release(cost);
                self.dropped += 1;
            }
        }
        self.table.drop_front(front);
        self.table.append(kept.into(), kept_bytes);
        let last = self.table.rows.len().saturating_sub(1);
        if follow {
            self.view.row = last;
        } else {
            self.view.row = self.view.row.saturating_sub(front);
        }
        self.view.top = self.view.top.saturating_sub(front);
        if let Some((row, _)) = &mut self.view.anchor {
            *row = row.saturating_sub(front);
        }
        if let Some(search) = &mut self.search {
            search.drop_front(front);
        }
        self.show_progress();
    }

    /// Replaces the text of the database with the tree of a plan. The new rows take a
    /// place in the budget first, so a full budget keeps the text.
    pub fn show_plan(&mut self, view: PlanView, budget: &Budget) -> bool {
        let mut bytes = 0;
        for row in &view.rows {
            match budget.reserve(row) {
                Reservation::Accepted(cost) => bytes += cost,
                Reservation::BudgetReached | Reservation::ValueTooLarge => {
                    budget.release(bytes);
                    return false;
                }
            }
        }
        budget.release(self.table.bytes);
        self.table = ResultTable::new(view.columns);
        self.table.append(view.rows, bytes);
        self.table.set_width(0, view.tree_width);
        self.view = GridView::default();
        self.summary = view.summary;
        self.plan = true;
        self.plan_nodes = view.nodes;
        true
    }

    /// Returns true when the grid holds each row of the result.
    pub fn is_complete(&self) -> bool {
        self.limit == ReadLimit::None && !self.cut_short
    }

    /// Returns the text of the window of a row: one line for each column.
    pub fn row_window(&self, row: usize) -> Option<RowWindow> {
        let values = self.table.rows.get(row)?;
        let names: Vec<(String, usize)> = self
            .table
            .columns
            .iter()
            .map(|name| fit(&printable(name), ROW_NAME_WIDTH))
            .collect();
        let width = names.iter().map(|(_, used)| *used).max().unwrap_or(0);
        let lines: Vec<String> = names
            .iter()
            .zip(values)
            .map(|((name, used), value)| {
                let free = width - used;
                let line = format!("{name}{:free$}{ROW_GAP}{}", "", row_value(value));
                // A time value shows its local time and its distance to now after it.
                match value {
                    Value::Text(value) => match sqln_core::time_text::time_info_now(value) {
                        Some(info) => format!(
                            "{line}{ROW_GAP}{}",
                            text::row_local_time(info.local.as_deref(), &info.relative)
                        ),
                        None => line,
                    },
                    _ => line,
                }
            })
            .collect();
        Some(RowWindow {
            title: text::row_title(row, self.table.rows.len()),
            footer: text::row_footer(lines.len()),
            text: lines.join("\n"),
            indent: width + ROW_GAP.len(),
        })
    }

    /// Returns true when the search has rows to read.
    pub fn search_has_work(&self) -> bool {
        self.search
            .as_ref()
            .is_some_and(|search| search.has_work(&self.table))
    }

    /// Continues the search until the deadline.
    pub fn continue_search(&mut self, deadline: Instant) {
        let Some(search) = &mut self.search else {
            return;
        };
        if let Some((row, col)) = search.scan(&self.table, deadline) {
            self.view.move_to(row, col, &self.table, false);
        }
    }

    /// Writes pasted text in the search bar. It returns false without a bar.
    pub fn paste_in_search(&mut self, text: &str) -> bool {
        match &mut self.search {
            Some(search) => {
                search.push_str(text);
                true
            }
            None => false,
        }
    }

    /// Returns true when a field of the range bar has the focus.
    pub fn range_focused(&self) -> bool {
        self.range
            .as_ref()
            .is_some_and(|bar| bar.focus != RangeFocus::None)
    }

    /// Gives the focus to a field of the range bar: `step` selects the step field.
    /// It returns false when the result has no range bar.
    pub fn focus_range(&mut self, step: bool) -> bool {
        let Some(bar) = &mut self.range else {
            return false;
        };
        bar.focus = if step {
            RangeFocus::Step
        } else {
            RangeFocus::Range
        };
        true
    }

    /// Builds a new statement from the range bar. An empty Loki range keeps the original
    /// `AT` time. An error names the bad value.
    pub fn range_statement(&self) -> Result<String, String> {
        let bar = self
            .range
            .as_ref()
            .ok_or_else(|| "This result has no range bar.".to_owned())?;
        let clause = crate::dialect::features(bar.dialect)
            .time_range()
            .ok_or_else(|| "This result has no range bar.".to_owned())?;
        let refused = clause.read_only_text();
        if !clause.is_expression(&self.source.sql) {
            return Err(refused.to_owned());
        }
        let (expression, window) = clause.expression(&self.source.sql)?;
        // Parentheses keep the expression in its language when it looks like a request
        // line.
        let mut statement = if clause.is_expression(&expression) {
            expression
        } else {
            format!("({expression}\n)")
        };
        let range = bar.range.trim();
        let at = match window {
            Some(crate::sql::window::Window::At(time)) if clause.keeps_at() && range.is_empty() => {
                crate::sql::window::rfc3339(time)
            }
            _ => String::new(),
        };
        let clauses = [
            ("OVER", range),
            ("AT", at.as_str()),
            ("STEP", bar.step.trim()),
            ("LIMIT", bar.limit.as_deref().unwrap_or_default().trim()),
        ];
        let mut separator = if crate::sql::tokenize(&statement, bar.dialect)
            .last()
            .is_some_and(|token| token.kind == crate::sql::TokenKind::Comment)
        {
            '\n'
        } else {
            ' '
        };
        for (clause, value) in clauses.into_iter().filter(|(_, value)| !value.is_empty()) {
            if value.contains(|c: char| c.is_whitespace() || c == '#') {
                return Err(format!(
                    "Enter one value for {clause}, without spaces or comments."
                ));
            }
            statement.push(separator);
            statement.push_str(clause);
            statement.push(' ');
            statement.push_str(value);
            separator = ' ';
        }
        clause.expression(&statement)?;
        if !clause.is_expression(&statement) {
            return Err(refused.to_owned());
        }
        Ok(statement)
    }

    /// Writes pasted text in the field of the range bar that has the focus. It returns
    /// false without a focused field.
    pub fn paste_in_range(&mut self, text: &str) -> bool {
        match &mut self.range {
            Some(bar) if bar.focus != RangeFocus::None => {
                range_field(bar).push_str(text);
                true
            }
            _ => false,
        }
    }

    /// Applies a key to the range bar. `Some` holds the statement of a new read that
    /// `Enter` asks for, or the reason that refuses it. `None` is a key for another
    /// part of the screen.
    pub fn on_range_key(&mut self, key: KeyEvent) -> Option<Result<String, String>> {
        let plain = (key.modifiers - KeyModifiers::SHIFT).is_empty();
        if !self.range_focused() {
            return None;
        }
        let bar = self.range.as_mut()?;
        match key.code {
            KeyCode::Enter => return Some(self.range_statement()),
            KeyCode::Tab | KeyCode::BackTab => {
                let forward = key.code == KeyCode::Tab;
                bar.focus = next_choice(&bar.fields(), bar.focus, forward);
            }
            KeyCode::Esc => bar.focus = RangeFocus::None,
            KeyCode::Backspace => {
                range_field(bar).pop();
            }
            KeyCode::Char(c) if plain => range_field(bar).push(c),
            _ => return None,
        }
        None
    }

    /// Applies a key to the search bar.
    pub fn on_search_key(&mut self, key: KeyEvent) {
        let Some(search) = &mut self.search else {
            return;
        };
        let cell = match key.code {
            KeyCode::Enter | KeyCode::Down => search.advance(true),
            KeyCode::Up => search.advance(false),
            KeyCode::Backspace => {
                search.pop();
                None
            }
            KeyCode::Esc => {
                self.search = None;
                None
            }
            KeyCode::Char(c) if (key.modifiers - KeyModifiers::SHIFT).is_empty() => {
                search.push_str(c.encode_utf8(&mut [0; 4]));
                None
            }
            _ => None,
        };
        if let Some((row, col)) = cell {
            self.view.move_to(row, col, &self.table, false);
        }
    }

    /// Applies an action of the grid region. `extend` moves the end of the selection.
    pub fn on_action(&mut self, action: Action, extend: bool, vim: bool) -> GridAction {
        if let Some(chart) = &mut self.chart {
            return match (action, chart.on_action(action)) {
                (Action::GridCloseResult, _) => GridAction::CloseResult,
                (_, crate::chart_view::ChartAction::Copy(text)) => GridAction::Copy(text),
                (_, crate::chart_view::ChartAction::None) => GridAction::None,
            };
        }
        let table = &mut self.table;
        let view = &mut self.view;
        let extend = extend || (vim && view.anchor.is_some());
        let last_row = table.rows.len().saturating_sub(1);
        let last_position = table.view_len().saturating_sub(1);
        match action {
            Action::GridFreezeColumns
            | Action::GridHideColumn
            | Action::GridShowColumns
            | Action::GridMoveColumnLeft
            | Action::GridMoveColumnRight => {
                return GridAction::Status(change_layout(action, table, view));
            }
            Action::GridFind => self.search = Some(RowSearch::new((view.row, view.col))),
            Action::GridNarrow => table.resize(view.col, -1),
            Action::GridWiden => table.resize(view.col, 1),
            Action::GridAutoWidth => table.reset_width(view.col),
            Action::GridCloseResult => return GridAction::CloseResult,
            Action::GridFirstRow => view.move_to(0, view.col, table, extend),
            Action::GridLastRow => view.move_to(last_row, view.col, table, extend),
            Action::GridFirstColumn => view.move_to_position(view.row, 0, table, extend),
            Action::GridLastColumn => {
                view.move_to_position(view.row, last_position, table, extend);
            }
            Action::GridUp => view.move_by(-1, 0, table, extend),
            Action::GridDown => view.move_by(1, 0, table, extend),
            Action::GridLeft => view.move_by(0, -1, table, extend),
            Action::GridRight => view.move_by(0, 1, table, extend),
            Action::GridPageUp => view.move_by(-20, 0, table, extend),
            Action::GridPageDown => view.move_by(20, 0, table, extend),
            Action::GridSelectAll => view.select_all(table),
            Action::GridCopy => return view.copy(table).map_or(GridAction::None, GridAction::Copy),
            Action::GridOpenValue => return open_value(table, view),
            Action::GridOpenRow if view.row < table.rows.len() => {
                return GridAction::OpenRow(view.row);
            }
            Action::GridClearSelection => view.anchor = None,
            Action::GridToggleSelection => view.toggle_selection(),
            _ => {}
        }
        GridAction::None
    }
}

/// Changes the column layout of the view at the cursor column and returns the status
/// text.
fn change_layout(action: Action, table: &mut ResultTable, view: &mut GridView) -> String {
    let columns = table.columns.len();
    let Some(position) = table.position_of(view.col) else {
        return String::new();
    };
    match action {
        Action::GridFreezeColumns => {
            if !table.layout.toggle_freeze(position, columns) {
                return text::FREEZE_LAST_COLUMN.to_owned();
            }
            match table.layout.frozen() {
                0 => text::COLUMNS_UNFROZEN.to_owned(),
                frozen => text::columns_frozen(frozen),
            }
        }
        Action::GridHideColumn => {
            if !table.layout.hide(position, columns) {
                return text::HIDE_LAST_COLUMN.to_owned();
            }
            let name = table.columns[view.col].clone();
            // The cursor goes to the column that takes the place of the hidden column.
            let next = position.min(table.view_len().saturating_sub(1));
            view.anchor = None;
            view.move_to_position(view.row, next, table, false);
            text::column_hidden(&name)
        }
        Action::GridShowColumns => {
            if table.layout.hidden(columns) == 0 {
                return text::NO_HIDDEN_COLUMNS.to_owned();
            }
            table.layout.show_all();
            text::COLUMNS_SHOWN.to_owned()
        }
        _ => {
            let step = if action == Action::GridMoveColumnLeft {
                -1
            } else {
                1
            };
            if table.layout.move_by(position, step, columns).is_none() {
                return text::MOVE_COLUMN_EDGE.to_owned();
            }
            // The cursor stays on its column, so the anchor of a selection goes away.
            view.anchor = None;
            String::new()
        }
    }
}

/// Returns the start of a value, with a mark when the value goes on.
fn row_value(value: Value<'_>) -> String {
    let shown = value.preview(ROW_VALUE_WIDTH + 1);
    let (start, _) = fit(&shown, ROW_VALUE_WIDTH);
    if start.len() < shown.len() {
        start + "…"
    } else {
        shown
    }
}

fn open_value(table: &ResultTable, view: &GridView) -> GridAction {
    let Some(value) = table.rows.get(view.row).and_then(|row| row.get(view.col)) else {
        return GridAction::None;
    };
    let column = table.columns.get(view.col).map_or("", String::as_str);
    // A binary value that is not text keeps its bytes, so the window does not make the
    // digits of a large value before it shows a row.
    let text = match value {
        Value::Binary(bytes) if bytes.text().is_none() => {
            ValueText::Binary(Arc::from(bytes.bytes()))
        }
        value => ValueText::Text(value.full_text()),
    };
    let chars = text.chars();
    let (footer_kind, other) = match (value, &text) {
        (Value::Binary(bytes), ValueText::Binary(_)) => {
            // The primary view is hex. The text view reads the bytes as UTF-8 with
            // printable characters.
            let shown = String::from_utf8_lossy(bytes.bytes())
                .chars()
                .map(crate::grid::printable_char)
                .collect::<String>();
            let chars = shown.chars().count();
            (
                text::VALUE_BINARY,
                Some((
                    ValueText::Text(shown),
                    text::value_footer(chars, text::VALUE_TEXT),
                    false,
                )),
            )
        }
        (Value::Binary(bytes), _) => {
            let hex = ValueText::Binary(Arc::from(bytes.bytes()));
            let chars = hex.chars();
            (
                text::VALUE_BINARY,
                Some((hex, text::value_footer(chars, text::VALUE_BINARY), false)),
            )
        }
        (_, _) => {
            // Only a value that shows as text can hold JSON.
            match (value, &text) {
                (Value::Text(_), ValueText::Text(contents)) => {
                    let json = pretty(contents).map(|json| {
                        (
                            ValueText::Text(json),
                            text::value_footer(chars, text::VALUE_JSON),
                            true,
                        )
                    });
                    let kind = if json.is_some() {
                        text::VALUE_JSON_ORIGINAL
                    } else {
                        text::VALUE_TEXT
                    };
                    (kind, json)
                }
                (Value::Number(_), _) => (text::VALUE_NUMBER, None),
                (Value::Null, _) => (text::VALUE_NULL, None),
                _ => (text::VALUE_BINARY, None),
            }
        }
    };
    GridAction::OpenValue {
        title: text::value_title(&printable(column), view.row),
        footer: text::value_footer(chars, footer_kind),
        text,
        other,
    }
}
