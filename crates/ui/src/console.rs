//! One console: the editor, its results, and its execution state.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crossterm::event::KeyEvent;

use crate::chart::ChartHint;
use crate::command_log::{CommandState, History};
use crate::connector::{Failure, StatementEnd, TransactionCommand, TransactionState};
use crate::editor::{KeyboardMode, MarkState, RunPlan, SqlEditor};
use crate::exec::{
    ConnectionId, ConsoleId, ExecEvent, ExecutionEnd, ExecutionId, ProgressSnapshot, ReadEnd,
    ReadLimit, ReadMeter, SinkEvent, StatementKey, StatementStatus,
};
use crate::grid::{Budget, Row};
use crate::input::Action;
use crate::plan::{Explain, plan_view};
pub use crate::result::{
    GridAction, GridSort, RangeBar, RangeFocus, ResultSource, ResultTab, SortRun,
};
use crate::script_file::ScriptFile;
use crate::ui::text;

mod events;
mod view;

pub use crate::message::{Message, MessageLevel};

/// How a run ended, for the mark of its tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunEnd {
    Done,
    Failed,
    Stopped,
}

impl RunEnd {
    /// Returns the end of a run. A refused execution did not start, so it has no end.
    fn of(end: ExecutionEnd) -> Option<Self> {
        match end {
            ExecutionEnd::Completed => Some(Self::Done),
            ExecutionEnd::Failed | ExecutionEnd::TimedOut | ExecutionEnd::ConnectionClosed => {
                Some(Self::Failed)
            }
            ExecutionEnd::Stopped | ExecutionEnd::CanceledBeforeStart => Some(Self::Stopped),
            ExecutionEnd::Refused => None,
        }
    }
}

/// The auto-refresh of one tab: the interval and the next moment it fires.
#[derive(Clone, Copy, Debug)]
pub struct AutoRefresh {
    pub every: Duration,
    pub next: Instant,
}

impl AutoRefresh {
    /// Arms the next repetition from `now`.
    pub fn new(every: Duration, now: Instant) -> Self {
        Self {
            every,
            next: now + every,
        }
    }

    /// True when the moment of the next repetition arrived.
    pub fn due(&self, now: Instant) -> bool {
        now >= self.next
    }

    /// Moves the next repetition after a fire.
    pub fn spent(&mut self, now: Instant) {
        self.next = now + self.every;
    }
}

/// The time and the end of the runs of one tab.
#[derive(Clone, Copy, Debug, Default)]
pub struct RunClock {
    started: Option<Instant>,
    /// The time of the last run.
    pub last: Option<Duration>,
    /// The end of the last run, until the user leaves the tab.
    pub end: Option<RunEnd>,
}

impl RunClock {
    /// Clears the last run. The time starts with the execution, so the wait for
    /// credentials does not count.
    pub fn wait(&mut self) {
        *self = Self::default();
    }

    pub fn start(&mut self) {
        *self = Self {
            started: Some(Instant::now()),
            ..Self::default()
        };
    }

    pub fn finish(&mut self, end: ExecutionEnd) {
        let Some(end) = RunEnd::of(end) else { return };
        self.end = Some(end);
        self.last = self.started.take().map(|started| started.elapsed());
    }

    /// Returns the time of the run in progress.
    pub fn elapsed(&self, now: Instant) -> Option<Duration> {
        self.started
            .map(|started| now.saturating_duration_since(started))
    }

    /// Returns true when a run of `limit` or more ended without a stop request. The user
    /// who asked for the stop is at the keyboard, so that run needs no bell.
    pub fn rings_after(&self, limit: Duration) -> bool {
        matches!(self.end, Some(RunEnd::Done | RunEnd::Failed))
            && self.last.is_some_and(|last| last >= limit)
    }

    /// The user saw the end of the run.
    pub fn seen(&mut self) {
        self.end = None;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Waiting,
    Running,
    Stopping,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Focus {
    #[default]
    Editor,
    Parameters,
    Results,
}

/// The next step after a commit or a rollback that a dialog asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterTransaction {
    Close,
    UseAutocommit,
    /// The console stays as it is, such as after the question of a production write.
    Stay,
}

/// What the application must do after an execution event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signal {
    ExecutionFinished {
        schema_changed: bool,
    },
    ConfirmClose,
    TransactionChanged,
    TransactionFailed(String),
    /// A production write changed more rows than its limit. Its transaction is open.
    RowLimitPassed {
        rows: u64,
        limit: u64,
    },
}

pub struct Console {
    pub id: ConsoleId,
    pub name: String,
    /// A console without a connection keeps its text, and it cannot run.
    pub connection: Option<ConnectionId>,
    /// The schema or database that each execution of this console applies.
    pub schema: Option<String>,
    /// The schema of the last execution. A new read of its statements needs this schema.
    ran_schema: Option<String>,
    pub editor: SqlEditor,
    pub parameters: crate::parameters::Panel,
    /// Immutable bindings of the last execution, for a full export reread.
    pub ran_parameters: Vec<crate::sql::parameters::Parameter>,
    /// The query that a click on a header ran with an order. Its grid shows the order.
    pub sort_run: Option<SortRun>,
    /// The files of the console. A console without a file keeps its text in memory.
    pub file: Option<ScriptFile>,
    /// The external `.sql` file that a linked console edits. The console writes it
    /// only on an explicit save, so it never enters the store.
    pub external: Option<crate::script_file::ExternalFile>,
    /// True after the user chose to close without the text that no file holds.
    pub discard_text: bool,
    /// The place of the tab in the order of opening.
    pub opened: u64,
    /// True for the empty console that stays after the last tab of a console closes.
    /// The application needs one console, and the tab row does not show this one.
    pub hidden: bool,
    /// The results in the order of their numbers. A run replaces only the tabs of the
    /// statements that it runs.
    pub results: Vec<ResultTab>,
    pub messages: History,
    /// The index of a result. The value `results.len()` selects **Messages**.
    pub active: usize,
    pub focus: Focus,
    pub phase: Phase,
    pub run: RunClock,
    pub transaction: TransactionState,
    /// The moment that the application first saw the open transaction.
    transaction_since: Option<Instant>,
    pub manual: bool,
    /// The warnings in `messages`. Each frame needs this number.
    warnings: usize,
    pub messages_scroll: usize,
    message_key: Option<StatementKey>,
    /// True while the close of this console waits for a step.
    pub closing: bool,
    pub pending_transaction: Option<(TransactionCommand, AfterTransaction)>,
    execution: Option<ExecutionId>,
    /// True while the result of `filling` receives rows.
    reading: bool,
    /// The place of the tab that receives the rows of the current execution.
    filling: Option<(usize, bool, usize)>,
    /// The place of the last tab that the current execution made.
    last_made: Option<(usize, bool, usize)>,
    /// The grids of each statement of the current execution.
    grids: Vec<usize>,
    /// The place in the editor text of each statement of the current execution.
    ordinals: Vec<usize>,
    /// True when a statement already reported the stop.
    stop_reported: bool,
    /// The auto-refresh of this console, armed by the user.
    pub auto_refresh: Option<AutoRefresh>,
    /// The statements of the last run, which an auto-refresh repeats.
    pub auto_snapshot: Option<Vec<String>>,
    /// The places in the editor text of the statements of `auto_snapshot`, so a
    /// repetition replaces the same tabs.
    pub auto_ordinals: Vec<usize>,
    /// The execution of the last auto-refresh, so a failure turns it off.
    pub auto_execution: Option<ExecutionId>,
    /// The plan that the current execution shows, in place of its statement.
    pub explain: Option<Explain>,
    /// True when a range result of PromQL or LogQL opens as a chart. The application
    /// gives it from the settings before each event.
    pub chart_auto_open: bool,
    /// True when the session stays open between executions of this console.
    pub pinned: bool,
    /// True when the `pinSessions` preference did not pin this console because the pool
    /// keeps one place free. The first run says so once.
    pub pin_missed: bool,
    /// True after the console said once that its session does not stay between runs.
    pub session_hinted: bool,
    /// The number of a result tab that opens as a chart whatever the setting says: the
    /// count of lines that the chart asked the server for.
    pub chart_number: Option<usize>,
    /// The chart choices of the tabs that a new run of their statement removed. A tab of
    /// the run with the same place and the same columns takes them back.
    kept_charts: Vec<KeptChart>,
    first_not_executed: Option<usize>,
    keep_marks: bool,
    statements: Vec<String>,
    transaction_before: TransactionState,
}

fn read_summary(rows: usize, limit: ReadLimit) -> String {
    match limit {
        ReadLimit::None => text::rows_read(rows),
        ReadLimit::RowCap => text::row_cap_reached(rows),
        ReadLimit::Budget => text::budget_reached(rows),
        ReadLimit::ValueTooLarge => text::value_too_large(rows),
    }
}

fn first_word(sql: &str) -> &str {
    sql.split(|c: char| !c.is_ascii_alphabetic())
        .find(|word| !word.is_empty())
        .unwrap_or("")
}

/// The choices of a tab that a new run removed: the chart, the column formats, and the
/// column layout.
struct KeptChart {
    place: (usize, bool, usize),
    columns: Vec<String>,
    spec: Option<crate::chart::ChartSpec>,
    /// True when the chart was on screen in place of the grid.
    shown: bool,
    /// The names of the series that the chart hid.
    hidden: Vec<String>,
    formats: sqln_core::grid::highlight::ColumnFormats,
    /// The hidden, moved, and frozen columns of the view.
    layout: sqln_core::grid::layout::ColumnLayout,
    /// The hashes of the rows, when an auto-refresh removed the tab.
    print: Option<sqln_exec::analysis::RefreshPrint>,
}

impl Console {
    pub fn new(id: ConsoleId, name: String, editor: SqlEditor) -> Self {
        Self {
            id,
            name,
            connection: None,
            schema: None,
            ran_schema: None,
            editor,
            parameters: crate::parameters::Panel::default(),
            ran_parameters: Vec::new(),
            sort_run: None,
            file: None,
            // The external `.sql` file that a linked console edits.
            external: None,
            discard_text: false,
            opened: 0,
            hidden: false,
            results: Vec::new(),
            messages: History::default(),
            active: 0,
            focus: Focus::Editor,
            phase: Phase::Idle,
            run: RunClock::default(),
            transaction: TransactionState::None,
            transaction_since: None,
            manual: false,
            warnings: 0,
            messages_scroll: 0,
            message_key: None,
            closing: false,
            pending_transaction: None,
            execution: None,
            reading: false,
            filling: None,
            last_made: None,
            grids: Vec::new(),
            ordinals: Vec::new(),
            stop_reported: false,
            auto_refresh: None,
            auto_snapshot: None,
            chart_auto_open: true,
            pinned: false,
            pin_missed: false,
            session_hinted: false,
            chart_number: None,
            kept_charts: Vec::new(),
            auto_ordinals: Vec::new(),
            auto_execution: None,
            explain: None,
            first_not_executed: None,
            keep_marks: false,
            statements: Vec::new(),
            transaction_before: TransactionState::None,
        }
    }

    pub fn is_busy(&self) -> bool {
        self.phase != Phase::Idle
    }

    /// Measures the speed of the read that runs, and writes its summary.
    pub fn sample_progress(&mut self, now: Instant) {
        if self.reading
            && let Some(result) = self.filling_mut()
        {
            result.sample_progress(now);
        }
    }

    pub fn in_transaction(&self) -> bool {
        matches!(
            self.transaction,
            TransactionState::Open | TransactionState::Failed
        )
    }

    /// Returns true when the console has a connection or a file. Without both, the
    /// console has nothing to run.
    pub fn can_run(&self) -> bool {
        self.connection.is_some() || self.file.is_some()
    }

    /// Sets the state of the transaction. The clock of an open transaction keeps its
    /// start when the transaction only changes from open to failed.
    pub fn set_transaction(&mut self, state: TransactionState) {
        self.transaction = state;
        let since = self.transaction_since.take();
        self.transaction_since = self
            .in_transaction()
            .then(|| since.unwrap_or_else(Instant::now));
    }

    /// Returns the time since the application first saw the open transaction.
    pub fn transaction_age(&self, now: Instant) -> Option<Duration> {
        self.transaction_since
            .map(|since| now.saturating_duration_since(since))
    }

    /// Returns the statement of a result, for a new read of its rows. A plan has none.
    pub fn statement_of<'a>(&self, result: &'a ResultTab) -> Option<&'a str> {
        (!result.explained && !result.source.sql.is_empty()).then_some(result.source.sql.as_str())
    }

    /// Returns the text of a statement of the current execution.
    pub fn statement_at(&self, key: &StatementKey) -> Option<&str> {
        if !self.is_current(key.execution) {
            return None;
        }
        self.statements.get(key.index).map(String::as_str)
    }

    /// Returns the steps of the plan that the statement of `key` made.
    pub fn plan_nodes_at(&self, key: &StatementKey) -> Option<&[crate::plan::PlanNode]> {
        let number = self.ordinals.get(key.index).copied().unwrap_or(key.index) + 1;
        self.results
            .iter()
            .find(|result| result.plan && result.number == number)
            .map(|result| result.plan_nodes.as_slice())
    }

    /// Adds a note of the application to Messages, such as the comparison of a run.
    pub fn note_profile(&mut self, level: MessageLevel, text: String) {
        self.push_message(level, text);
    }

    /// Returns the original statement of the plan on screen, not the current editor text.
    pub fn plan_statement(&self) -> Option<&str> {
        let result = self.results.get(self.active).filter(|result| result.plan)?;
        Some(result.source.sql.as_str())
    }

    /// Returns the result that receives the rows of the current execution.
    fn filling_mut(&mut self) -> Option<&mut ResultTab> {
        let place = self.filling?;
        let index = self.index_of(place)?;
        self.results.get_mut(index)
    }

    /// Returns the index of the tab at a place of the row.
    fn index_of(&self, place: (usize, bool, usize)) -> Option<usize> {
        let index = self
            .results
            .partition_point(|result| result.place() < place);
        self.results
            .get(index)
            .is_some_and(|result| result.place() == place)
            .then_some(index)
    }

    /// Removes the tabs of one statement number, and keeps the selected tab.
    ///
    /// The row is in the order of `place`, so the tabs of a number form one run.
    /// A new statement number has no run: the search ends before any tab is read.
    fn remove_group(&mut self, number: usize, explained: bool, budget: &Budget) {
        let first = self
            .results
            .partition_point(|result| result.place() < (number, explained, 0));
        let end = self
            .results
            .partition_point(|result| result.place() <= (number, explained, usize::MAX));
        let removed = end - first;
        if removed == 0 {
            return;
        }
        // Only an auto-refresh marks the cells that changed.
        let auto = self.auto_execution.is_some() && self.auto_execution == self.execution;
        for mut result in self.results.drain(first..end) {
            let print = auto.then(|| sqln_exec::analysis::RefreshPrint::of(&result.table, &[]));
            budget.release(result.table.bytes);
            // An open panel of the chart columns did not apply its change.
            result.close_chart_panel();
            let hidden = match &result.chart {
                Some(chart) => chart.hidden_names(),
                None => std::mem::take(&mut result.chart_hidden),
            };
            self.kept_charts.push(KeptChart {
                place: result.place(),
                columns: std::mem::take(&mut result.table.columns),
                spec: result.chart_spec,
                shown: result.chart.is_some(),
                hidden,
                formats: std::mem::take(&mut result.formats),
                layout: std::mem::take(&mut result.table.layout),
                print,
            });
        }
        // The selected tab keeps its place: the tabs before it leave, the ones after it do not.
        if first < self.active {
            self.active -= removed.min(self.active - first);
        }
        self.active = self.active.min(self.results.len());
    }

    /// Takes the choices that an earlier run of the same tab left: the chosen chart
    /// columns, the chart or the grid on screen, the hidden series, and the column
    /// formats. `None` when no earlier tab has the place.
    fn take_kept_chart(&mut self, place: (usize, bool, usize)) -> Option<KeptChart> {
        let index = self
            .kept_charts
            .iter()
            .position(|kept| kept.place == place)?;
        Some(self.kept_charts.swap_remove(index))
    }

    /// Shows the differences of two results in a new tab after the grids of statement
    /// `number`, and selects it. The rows hold `bytes` in the budget, and the tab owns them.
    pub fn show_diff(
        &mut self,
        number: usize,
        columns: Vec<String>,
        rows: Vec<Row>,
        bytes: usize,
        summary: String,
    ) {
        let part = self.next_part(number);
        let mut result = ResultTab::new(number, columns);
        result.part = part;
        result.diff = true;
        result.table.append(rows, bytes);
        result.summary = summary;
        self.active = self.insert_result(result);
    }

    /// Shows the keys of a JSON column in a new tab after the grids of statement
    /// `number`, and selects it. The rows hold `bytes` in the budget, and the tab owns
    /// them. The tab has no statement, so it does not run again.
    pub fn show_json(
        &mut self,
        number: usize,
        columns: Vec<String>,
        rows: Vec<Row>,
        bytes: usize,
        summary: String,
    ) {
        let part = self.next_part(number);
        let mut result = ResultTab::new(number, columns);
        result.part = part;
        result.json = true;
        result.table.append(rows, bytes);
        result.summary = summary;
        self.active = self.insert_result(result);
    }

    /// Returns the next free part of the grids of statement `number`.
    fn next_part(&self, number: usize) -> usize {
        self.results
            .iter()
            .filter(|result| result.number == number && !result.explained)
            .map(|result| result.part)
            .max()
            .unwrap_or(0)
            + 1
    }

    /// Adds the rows that another connection returned for the statement of grid `number`,
    /// in a new tab after the grids of that statement. The selected tab stays. The rows
    /// hold `bytes` in the budget, and the tab owns them.
    pub fn show_remote(
        &mut self,
        number: usize,
        connection: &str,
        columns: Vec<String>,
        rows: Vec<Row>,
        bytes: usize,
        summary: String,
    ) -> u64 {
        let part = self.next_part(number);
        let mut result = ResultTab::new(number, columns);
        result.part = part;
        result.remote = Some(connection.to_owned());
        result.table.append(rows, bytes);
        result.summary = summary;
        let generation = result.table.generation;
        self.insert_result(result);
        generation
    }

    /// Puts a tab at its place in the row, and keeps the selected tab.
    fn insert_result(&mut self, result: ResultTab) -> usize {
        let place = result.place();
        let index = self.results.partition_point(|other| other.place() < place);
        self.results.insert(index, result);
        if index <= self.active {
            self.active += 1;
        }
        index
    }

    /// Returns the bytes of the tabs that a run of `plan` replaces.
    fn replaced_bytes(&self, plan: &RunPlan, explained: bool) -> usize {
        let numbers: std::collections::HashSet<usize> = (0..plan.statements.len())
            .map(|index| plan.ordinal(index) + 1)
            .collect();
        self.results
            .iter()
            .filter(|result| result.explained == explained && numbers.contains(&result.number))
            .map(|result| result.table.bytes)
            .sum()
    }

    /// Returns true when the data budget has no room for a run of `plan`. The tabs that
    /// the run replaces leave the budget, so their bytes count as free.
    pub fn run_blocked(&self, plan: &RunPlan, explained: bool, budget: &Budget) -> bool {
        let limit = budget.limit();
        let free = limit
            .saturating_sub(budget.used())
            .saturating_add(self.replaced_bytes(plan, explained));
        free < (limit / 100).max(1)
    }

    pub fn showing_messages(&self) -> bool {
        self.active >= self.results.len()
    }

    /// Returns true when the result on screen shows the tree of a query plan.
    pub fn shows_plan(&self) -> bool {
        self.results
            .get(self.active)
            .is_some_and(|result| result.plan)
    }

    /// Accepts an execution. Optional retention keeps one complete result; other old results leave the budget.
    pub fn begin_execution(&mut self, execution: ExecutionId, plan: &RunPlan, budget: &Budget) {
        self.prepare_execution(Some(execution), plan, budget);
        self.run.start();
    }

    /// Accepts a request that waits for credentials, without assigning a database execution.
    pub fn await_credentials(&mut self, plan: &RunPlan, budget: &Budget) {
        self.prepare_execution(None, plan, budget);
        self.run.wait();
    }

    fn prepare_execution(
        &mut self,
        execution: Option<ExecutionId>,
        plan: &RunPlan,
        budget: &Budget,
    ) {
        // The tabs of other statements stay. Each statement replaces its own tab when
        // it ends or makes its first grid.
        let _ = budget;
        self.reset_message_context();
        self.filling = None;
        self.last_made = None;
        self.reading = false;
        self.grids = vec![0; plan.statements.len()];
        self.ordinals = (0..plan.statements.len())
            .map(|index| plan.ordinal(index))
            .collect();
        self.stop_reported = false;
        self.first_not_executed = None;
        self.execution = execution;
        self.statements.clone_from(&plan.statements);
        self.ran_schema.clone_from(&self.schema);
        self.phase = Phase::Waiting;
        self.keep_marks = plan.keeps_marks();
        self.editor.set_marks(plan);
    }

    /// Ends the results of the last connection. The text stays.
    pub fn clear_results(&mut self, budget: &Budget) {
        self.ran_parameters.clear();
        for result in self.results.drain(..) {
            budget.release(result.table.bytes);
        }
        self.reset_message_context();
        self.active = 0;
        self.filling = None;
        self.last_made = None;
        self.editor.clear_marks();
    }

    /// Returns the number of warnings in Messages.
    pub fn warnings(&self) -> usize {
        self.warnings
    }

    fn push_message(&mut self, level: MessageLevel, text: String) {
        self.warnings += usize::from(level == MessageLevel::Warning);
        self.messages.note(level, &text, self.message_key);
    }

    fn push_statement_message(&mut self, level: MessageLevel, text: String, state: CommandState) {
        self.messages
            .summarize(level, &text, self.message_key, state);
    }

    fn reset_message_context(&mut self) {
        self.warnings = 0;
        self.message_key = None;
    }

    /// Returns true while a continuous statement grows its result.
    pub fn is_live(&self) -> bool {
        self.phase != Phase::Idle
            && self
                .results
                .last()
                .is_some_and(|result| result.live.is_some())
    }

    /// Moves between the results and **Messages**.
    pub fn switch_tab(&mut self, forward: bool) {
        let count = self.results.len() + 1;
        let active = self.active.min(count - 1);
        self.active = (active + if forward { 1 } else { count - 1 }) % count;
    }

    pub fn can_close_result(&self) -> bool {
        self.active < self.results.len()
            && !(self.reading
                && self.filling.is_some()
                && self.filling == self.results.get(self.active).map(ResultTab::place))
    }

    /// Closes the active result and frees its budget. It returns false while the
    /// result receives rows.
    pub fn close_result(&mut self, budget: &Budget) -> bool {
        if self.active >= self.results.len() {
            return true;
        }
        if !self.can_close_result() {
            return false;
        }
        let result = self.results.remove(self.active);
        budget.release(result.table.bytes);
        true
    }
}
