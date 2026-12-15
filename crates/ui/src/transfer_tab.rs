//! A transfer tab: the read of the source rows and the target definition, the preview
//! grid, the script, and the run of the transfer in one transaction of the target.

use crate::catalog::RelationRef;
use crate::compare::schema::{self, Table};
use crate::console::{Message, MessageLevel, Phase, RunClock};
use crate::exec::{
    ConsoleId, ExecEvent, ExecutionEnd, ExecutionId, ReadLimit, SinkEvent, StatementStatus,
};
use crate::grid::{Budget, Reservation, Row};
use crate::result::ResultTab;
use crate::sql::Dialect;
use crate::text;
use crate::transfer::{Mode, Plan};

pub struct TransferRead {
    pub id: ConsoleId,
    pub connection: crate::exec::ConnectionId,
    pub name: String,
    pub dialect: Dialect,
    pub schema: String,
    pub table: Option<String>,
    pub query: String,
    pub execution: Option<ExecutionId>,
    pub columns: Vec<String>,
    pub rows: Vec<Row>,
    pub end: Option<ExecutionEnd>,
    pub limit: ReadLimit,
    pub bytes: usize,
}

impl TransferRead {
    pub fn started(&mut self, execution: ExecutionId) {
        self.execution = Some(execution);
        self.end = None;
    }
}

pub struct LoadedSource {
    pub columns: Vec<String>,
    pub rows: Vec<Row>,
    /// The bytes that the budget holds for these rows.
    pub bytes: usize,
}

pub struct TransferTab {
    /// True for a tab created by an assistant session.
    pub agent: bool,
    /// The place of the tab in the order of opening.
    pub opened: u64,
    pub source_name: String,
    pub target_name: String,
    pub source_place: String,
    pub target_place: String,
    pub source: Option<TransferRead>,
    pub target: TransferRead,
    pub loaded: Option<LoadedSource>,
    pub mode: Mode,
    /// The columns of the upsert key that the user named; empty takes the primary key.
    pub key: Vec<String>,
    pub phase: Phase,
    pub run: RunClock,
    pub message: Option<Message>,
    pub result: ResultTab,
    pub script: String,
    pub statements: Vec<String>,
    pub rows: usize,
    pub batches: usize,
    pub done: bool,
    /// The relation of the target, for the script after a reread.
    pub relation: RelationRef,
    plan: Option<Plan>,
    /// The execution of the transfer itself, on the target console.
    run_execution: Option<ExecutionId>,
    /// The bytes that the sink holds for the reads in progress.
    read_bytes: usize,
}

impl TransferTab {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        opened: u64,
        source_name: String,
        target_name: String,
        source_place: String,
        target_place: String,
        source: Option<TransferRead>,
        target: TransferRead,
        relation: RelationRef,
        mode: Mode,
    ) -> Self {
        Self {
            agent: false,
            opened,
            source_name,
            target_name,
            source_place,
            target_place,
            source,
            target,
            loaded: None,
            mode,
            key: Vec::new(),
            phase: Phase::Idle,
            run: RunClock::default(),
            message: None,
            result: ResultTab::new(1, Vec::new()),
            script: String::new(),
            statements: Vec::new(),
            rows: 0,
            batches: 0,
            done: false,
            relation,
            plan: None,
            run_execution: None,
            read_bytes: 0,
        }
    }

    /// Loads the rows of a console result as the source of the transfer.
    pub fn with_loaded(
        &mut self,
        columns: Vec<String>,
        rows: Vec<Row>,
        budget: &Budget,
    ) -> Result<(), String> {
        let mut bytes = 0;
        for row in &rows {
            match budget.reserve(row) {
                Reservation::Accepted(cost) => bytes += cost,
                Reservation::BudgetReached | Reservation::ValueTooLarge => {
                    budget.release(bytes);
                    return Err(text::TRANSFER_BUDGET.to_owned());
                }
            }
        }
        self.loaded = Some(LoadedSource {
            columns,
            rows,
            bytes,
        });
        Ok(())
    }

    pub fn owns(&self, id: ConsoleId) -> bool {
        self.target.id == id || self.source.as_ref().is_some_and(|read| read.id == id)
    }

    pub fn label(&self) -> String {
        text::transfer_label(&self.target_name)
    }

    pub fn title(&self) -> String {
        text::transfer_title(&self.source_place, &self.target_place)
    }

    pub fn is_busy(&self) -> bool {
        self.phase != Phase::Idle
    }

    pub fn uses(&self, connection: crate::exec::ConnectionId) -> bool {
        self.target.connection == connection
            || self
                .source
                .as_ref()
                .is_some_and(|read| read.connection == connection)
    }

    pub fn console_ids(&self) -> Vec<ConsoleId> {
        let mut ids = vec![self.target.id];
        if let Some(source) = &self.source {
            ids.push(source.id);
        }
        ids
    }

    /// Drops the rows of a previous preview and read, and arms the next read.
    pub fn begin(&mut self, budget: &Budget) {
        budget.release(std::mem::take(&mut self.result.table.bytes));
        self.result = ResultTab::new(1, Vec::new());
        if let Some(source) = &mut self.source {
            budget.release(std::mem::take(&mut source.bytes));
            source.rows.clear();
            source.columns.clear();
            source.execution = None;
            source.end = None;
            source.limit = ReadLimit::None;
        }
        budget.release(std::mem::take(&mut self.target.bytes));
        self.target.rows.clear();
        self.target.columns.clear();
        self.target.execution = None;
        self.target.end = None;
        self.target.limit = ReadLimit::None;
        budget.release(std::mem::take(&mut self.read_bytes));
        if let Some(loaded) = &mut self.loaded {
            budget.release(std::mem::take(&mut loaded.bytes));
        }
        self.script.clear();
        self.statements.clear();
        self.plan = None;
        self.done = false;
        self.message = None;
        self.rows = 0;
        self.batches = 0;
        self.phase = Phase::Waiting;
        self.run_execution = None;
        self.run.start();
    }

    fn read_of(&self, execution: ExecutionId) -> Option<bool> {
        if self.target.execution == Some(execution) {
            return Some(false);
        }
        if self
            .source
            .as_ref()
            .is_some_and(|read| read.execution == Some(execution))
        {
            return Some(true);
        }
        None
    }

    pub fn started(&mut self, id: ConsoleId, execution: ExecutionId) {
        if self.target.id == id {
            self.target.started(execution);
        }
        if let Some(source) = &mut self.source
            && source.id == id
        {
            source.started(execution);
        }
    }

    pub fn started_run(&mut self, execution: ExecutionId) {
        self.run_execution = Some(execution);
        self.phase = Phase::Running;
        self.message = None;
        self.run.start();
    }

    pub fn on_event(&mut self, event: ExecEvent, budget: &Budget) {
        if let Some(run) = self.run_execution {
            if event.execution() != Some(run) {
                if let ExecEvent::Sink(SinkEvent::Rows { bytes, .. }) = &event {
                    budget.release(*bytes);
                }
                return;
            }
            match event {
                ExecEvent::Started { .. } => self.phase = Phase::Running,
                ExecEvent::StatementFinished {
                    status: StatementStatus::Error(message),
                    ..
                } => self.message = Some(Message::error(message)),
                ExecEvent::ExecutionFinished { end, message, .. } => {
                    self.run_execution = None;
                    self.phase = Phase::Idle;
                    self.run.finish(end);
                    if end == ExecutionEnd::Completed && self.message.is_none() {
                        self.message = Some(Message::info(text::TRANSFER_DONE));
                    } else if let Some(message) = message.filter(|_| end == ExecutionEnd::Failed) {
                        self.message.get_or_insert(Message::error(message));
                    }
                }
                _ => {}
            }
            return;
        }
        let Some(source) = self.read_of(event.execution().unwrap_or(0)) else {
            if let ExecEvent::Sink(SinkEvent::Rows { bytes, .. }) = &event {
                budget.release(*bytes);
            }
            return;
        };
        match event {
            ExecEvent::Started { .. } => {
                if self.phase == Phase::Waiting {
                    self.phase = Phase::Running;
                }
            }
            ExecEvent::Sink(SinkEvent::Columns { columns, .. }) => {
                if source {
                    if let Some(read) = &mut self.source {
                        read.columns = columns;
                    }
                } else {
                    self.target.columns = columns;
                }
            }
            ExecEvent::Sink(SinkEvent::Rows { rows, bytes, .. }) => {
                self.read_bytes += bytes;
                if source {
                    if let Some(read) = &mut self.source {
                        read.rows.extend(rows);
                    }
                } else {
                    self.target.rows.extend(rows);
                }
            }
            ExecEvent::Sink(SinkEvent::ResultDone { limit, .. }) if limit != ReadLimit::None => {
                if source {
                    if let Some(read) = &mut self.source {
                        read.limit = limit;
                    }
                } else {
                    self.target.limit = limit;
                }
            }
            ExecEvent::StatementFinished {
                status: StatementStatus::Error(message),
                ..
            } => {
                self.message.get_or_insert_with(|| Message::error(message));
            }
            ExecEvent::ExecutionFinished {
                execution: _,
                end,
                message,
                ..
            } => {
                if source {
                    if let Some(read) = &mut self.source {
                        read.end = Some(end);
                        read.execution = None;
                    }
                } else {
                    self.target.end = Some(end);
                    self.target.execution = None;
                }
                if let Some(text) = message.filter(|_| end == ExecutionEnd::Failed) {
                    self.message.get_or_insert_with(|| Message::error(text));
                }
                let both = self.source.as_ref().is_none_or(|read| read.end.is_some())
                    && self.target.end.is_some();
                if both {
                    self.finish(budget);
                }
            }
            _ => {}
        }
    }

    /// Ends a read that never started, as a refused password does.
    pub fn canceled(&mut self, id: ConsoleId, budget: &Budget) {
        if self.target.id == id && self.target.end.is_none() {
            self.target.end = Some(ExecutionEnd::CanceledBeforeStart);
            self.target.execution = None;
        }
        if let Some(source) = &mut self.source
            && source.id == id
            && source.end.is_none()
        {
            source.end = Some(ExecutionEnd::CanceledBeforeStart);
            source.execution = None;
        }
        let both =
            self.source.as_ref().is_none_or(|read| read.end.is_some()) && self.target.end.is_some();
        if both && self.phase != Phase::Idle {
            self.finish(budget);
        }
    }

    fn finish(&mut self, budget: &Budget) {
        self.phase = Phase::Idle;
        self.run.finish(ExecutionEnd::Completed);
        let source_end = self.source.as_ref().and_then(|read| read.end);
        let target_end = self.target.end;
        let failed = [source_end, target_end]
            .into_iter()
            .flatten()
            .find(|end| *end != ExecutionEnd::Completed);
        if let Some(end) = failed {
            let reason = match end {
                ExecutionEnd::Stopped => text::TRANSFER_STOPPED,
                ExecutionEnd::TimedOut => text::TRANSFER_TIMED_OUT,
                ExecutionEnd::CanceledBeforeStart => text::TRANSFER_CANCELED,
                ExecutionEnd::ConnectionClosed => text::TRANSFER_CLOSED,
                _ => text::TRANSFER_TARGET_READ,
            };
            self.message
                .get_or_insert_with(|| Message::error(reason.to_owned()));
        } else if let Some(limit) = self
            .source
            .as_ref()
            .map_or(self.target.limit, |read| read.limit)
            .nonzero()
            .or_else(|| self.target.limit.nonzero())
        {
            let reason = if limit == ReadLimit::Budget {
                text::TRANSFER_BUDGET
            } else {
                text::TRANSFER_LIMITED
            };
            self.message
                .get_or_insert_with(|| Message::error(reason.to_owned()));
        }
        budget.release(std::mem::take(&mut self.read_bytes));
        if self
            .message
            .as_ref()
            .is_some_and(|message| message.level == MessageLevel::Error)
        {
            self.release_rows(budget);
            self.finish_failure();
            return;
        }
        let target_rows = std::mem::take(&mut self.target.rows);
        let row_alias = target_rows
            .first()
            .and_then(|row| row.text(10))
            .is_some_and(|version| crate::transfer::reads_row_alias(&version));
        // An older read has no column of the unique indexes, so its key stays unchecked.
        let unique =
            (self.target.columns.len() > 11).then(|| crate::transfer::unique_keys(&target_rows));
        let model = schema::build(
            self.target.dialect,
            &self.target.schema,
            std::slice::from_ref(&target_rows),
        );
        if let Some(table) = self.target.table_name() {
            if let Some(table) = model.tables.get(&table).cloned() {
                self.build(table, row_alias, unique.as_deref(), budget);
            } else {
                self.finish_failure_message(text::TRANSFER_TARGET_READ, budget);
            }
        } else {
            self.finish_failure_message(text::TRANSFER_TARGET_READ, budget);
        }
    }

    fn finish_failure(&mut self) {
        self.done = false;
        self.plan = None;
        self.script.clear();
        self.statements.clear();
    }

    fn finish_failure_message(&mut self, reason: &str, budget: &Budget) {
        self.message = Some(Message::error(reason.to_owned()));
        self.release_rows(budget);
        self.finish_failure();
    }

    fn build(
        &mut self,
        table: Table,
        row_alias: bool,
        unique: Option<&[Vec<String>]>,
        budget: &Budget,
    ) {
        let (columns, rows) = if let Some(read) = &mut self.source {
            (read.columns.clone(), std::mem::take(&mut read.rows))
        } else if let Some(loaded) = &mut self.loaded {
            (loaded.columns.clone(), std::mem::take(&mut loaded.rows))
        } else {
            self.finish_failure_message(text::TRANSFER_REFUSED, budget);
            return;
        };
        let plan = match crate::transfer::plan(
            &columns,
            &table,
            self.mode,
            &self.key,
            self.target.dialect,
        ) {
            Ok(plan) => crate::transfer::Plan { row_alias, ..plan },
            Err(reason) => {
                self.finish_failure_message(&reason, budget);
                return;
            }
        };
        if let Some(reason) =
            unique.and_then(|unique| crate::transfer::key_refusal(&plan, &table.primary, unique))
        {
            self.finish_failure_message(&reason, budget);
            return;
        }
        let script =
            match crate::transfer::script_plan(&self.relation, &plan, &rows, self.target.dialect) {
                Ok(script) => script,
                Err(reason) => {
                    self.finish_failure_message(&reason, budget);
                    return;
                }
            };
        if let Some(loaded) = &mut self.loaded {
            budget.release(std::mem::take(&mut loaded.bytes));
        }
        let mut bytes = 0;
        for row in &rows {
            match budget.reserve(row) {
                Reservation::Accepted(cost) => bytes += cost,
                Reservation::BudgetReached | Reservation::ValueTooLarge => {
                    budget.release(bytes);
                    self.finish_failure_message(text::TRANSFER_BUDGET, budget);
                    return;
                }
            }
        }
        let mut kept = Vec::with_capacity(rows.len());
        for row in rows {
            kept.push(row);
        }
        self.result = ResultTab::new(1, columns);
        self.result.table.append(kept, bytes);
        self.result.summary =
            text::transfer_summary(script.rows, script.batches, self.mode.label());
        if let Some(form) = crate::transfer::upsert_form(&plan, self.target.dialect) {
            self.result.summary = format!("{} · {form}", self.result.summary);
        }
        self.rows = script.rows;
        self.batches = script.batches;
        self.script = script.text();
        self.statements = script.statements;
        self.plan = Some(plan);
        self.done = true;
    }

    pub fn release(&mut self, budget: &Budget) {
        self.release_rows(budget);
        budget.release(std::mem::take(&mut self.result.table.bytes));
        if let Some(loaded) = &mut self.loaded {
            budget.release(std::mem::take(&mut loaded.bytes));
        }
    }

    fn release_rows(&mut self, budget: &Budget) {
        if let Some(source) = &mut self.source {
            budget.release(std::mem::take(&mut source.bytes));
            source.rows.clear();
        }
        budget.release(std::mem::take(&mut self.target.bytes));
        self.target.rows.clear();
        budget.release(std::mem::take(&mut self.read_bytes));
    }

    pub fn statement_plan(&self) -> Option<crate::editor::RunPlan> {
        if !self.done || self.statements.is_empty() {
            return None;
        }
        Some(crate::editor::RunPlan {
            statements: self.statements.clone(),
            ordinals: (0..self.statements.len()).collect(),
            ..crate::editor::RunPlan::default()
        })
    }
}

trait ReadLimitExt {
    fn nonzero(self) -> Option<ReadLimit>;
}

impl ReadLimitExt for ReadLimit {
    fn nonzero(self) -> Option<ReadLimit> {
        (self != ReadLimit::None).then_some(self)
    }
}

impl TransferRead {
    pub fn table_name(&self) -> Option<String> {
        self.table.clone()
    }
}
