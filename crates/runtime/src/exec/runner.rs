//! The task of one console. It runs scripts one statement at a time, and it keeps
//! the session between executions while a transaction stays open.

mod admission;
mod data_edit;
mod import;
mod statement;

use std::pin::pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::mpsc::{Sender, UnboundedReceiver};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

use super::{
    AgentRun, AuditSink, AuditSource, AuditStatus, Binding, Command, ConsoleId, ExecEvent,
    ExecutionEnd, ExecutionId, ResultSink, RunOptions, RunRequest, Settings, StatementKey,
    StatementStatus, StreamControl, context,
};
use crate::command_log::TraceContext;
use crate::connector::{
    ExecError, Failure, Fix, StatementEnd, TransactionCommand, TransactionState,
};
use crate::export::ExportWriter;
use crate::grid::Budget;
use crate::pool::Lease;
use crate::sql::{changes_rows, is_continuous, with_row_limit};

/// A delay that stays longer than any statement. It stands for "no time limit".
const NO_LIMIT: Duration = Duration::from_secs(60 * 60 * 24 * 365);

#[derive(Clone, Copy, PartialEq, Eq)]
enum StopReason {
    User,
    Timeout,
}

enum Waited {
    Finished {
        result: Result<StatementEnd, ExecError>,
        /// False when a cancel request can still reach this session.
        reusable: bool,
    },
    /// The connection closed before the statement answered.
    Closed,
}

impl Waited {
    /// Returns true when the session cannot run another statement. An error of the
    /// connection leaves the state of the session unknown, so the session closes.
    fn closes_session(&self) -> bool {
        match self {
            Waited::Closed => true,
            Waited::Finished { reusable, result } => {
                !reusable || result.as_ref().is_err_and(ExecError::closes_session)
            }
        }
    }
}

/// How one statement runs: the row cap, the file of an export, and the time limit.
/// What an admitted run keeps until its end.
struct Admission {
    /// The reservation of an agent run. Dropping it ends the reservation.
    _hold: Option<crate::agent::Hold>,
    agent_run: bool,
    agent_read_only: bool,
}

/// One statement ready to run.
struct Prepared {
    sink: ResultSink,
    /// The text with the added row limit or scan bound.
    sql: Option<String>,
    bound: Option<crate::sql::parameters::BoundSql>,
    time_limit: Option<Duration>,
    stream: bool,
    live: bool,
}

struct Delivery {
    cap: usize,
    export: Option<ExportWriter>,
    stream: bool,
    timed: bool,
    capture: Option<crate::sink::Capture>,
    parameters: Vec<crate::sql::parameters::Parameter>,
    /// True for a continuous statement: no time limit, a live result, and a stop that
    /// only the connector handles.
    live: bool,
    /// The source that the audit log records for this statement. `None` records nothing.
    audit: Option<AuditSource>,
    /// What a `COPY ... FROM STDIN` sends.
    copy_input: Option<crate::sink::CopyInput>,
}

pub struct ConsoleTask {
    console: ConsoleId,
    binding: Binding,
    /// The settings of the current execution. A saved change acts from the next one.
    settings: Settings,
    budget: Arc<Budget>,
    events: Sender<ExecEvent>,
    held: Option<Lease>,
    pinned: bool,
    transaction: TransactionState,
    trace: Option<TraceContext>,
    cancellation: tokio_util::sync::CancellationToken,
    stream_stopped: Option<Arc<StreamControl>>,
    /// A new binding that arrived during an execution. It acts from the next command.
    rebind: Option<Binding>,
}

impl ConsoleTask {
    pub fn new(
        console: ConsoleId,
        binding: Binding,
        budget: Arc<Budget>,
        events: Sender<ExecEvent>,
        stream_stopped: Option<Arc<StreamControl>>,
    ) -> Self {
        let settings = binding.settings().clone();
        Self {
            console,
            settings,
            binding,
            budget,
            events,
            stream_stopped,
            held: None,
            pinned: false,
            transaction: TransactionState::None,
            trace: None,
            cancellation: tokio_util::sync::CancellationToken::new(),
            rebind: None,
        }
    }

    pub async fn serve(mut self, mut commands: UnboundedReceiver<Command>) {
        while let Some(command) = commands.recv().await {
            if let Some(binding) = self.rebind.take() {
                self.binding = binding;
            }
            self.settings = self.binding.settings().clone();
            self.cancellation = tokio_util::sync::CancellationToken::new();
            match command {
                Command::Edit {
                    execution,
                    job,
                    trace,
                } => {
                    self.trace = trace;
                    self.run_edit(execution, job, &mut commands).await;
                }
                Command::Run(request) => self.run_script(request, &mut commands).await,
                Command::Import(request) => {
                    self.trace = None;
                    if let Some(lease) = &mut self.held {
                        lease.session().set_trace_context(None);
                    }
                    self.run_import(request, &mut commands).await;
                }
                Command::Transaction(command, trace) => {
                    self.trace = trace;
                    if let Some(lease) = &mut self.held {
                        lease.session().set_trace_context(self.trace.clone());
                    }
                    self.control(command).await;
                }
                Command::Rebind(binding) => self.binding = binding,
                Command::Pin(pinned) => {
                    self.pinned = pinned;
                    if !pinned
                        && self.transaction == TransactionState::None
                        && let Some(lease) = self.held.take()
                    {
                        lease.release().await;
                    }
                }
                Command::Release => {
                    self.pinned = false;
                    if self.transaction == TransactionState::None {
                        self.held = None;
                    }
                }
                Command::Stop | Command::ConfirmClose(_) => {}
                Command::Close => break,
            }
        }
    }

    // `&mut self` keeps these futures `Send`, because a session is not `Sync`.
    async fn emit(&mut self, event: ExecEvent) {
        let _ = self.events.send(event).await;
    }

    async fn set_transaction(&mut self, state: TransactionState) {
        if self.transaction != state {
            self.transaction = state;
            let console = self.console;
            self.emit(ExecEvent::TransactionChanged { console, state })
                .await;
        }
    }

    /// A lost connection without a transaction leaves no transaction to report.
    async fn observe_transaction(&mut self, state: TransactionState) {
        if state != TransactionState::Unknown || self.transaction != TransactionState::None {
            self.set_transaction(state).await;
        }
    }

    async fn finish(
        &mut self,
        execution: ExecutionId,
        end: ExecutionEnd,
        failure: Option<Failure>,
    ) {
        let console = self.console;
        let fix = failure.as_ref().and_then(|failure| failure.fix);
        self.emit(ExecEvent::ExecutionFinished {
            console,
            execution,
            end,
            message: failure.map(|failure| failure.message),
            fix,
        })
        .await;
    }

    async fn run_script(&mut self, request: RunRequest, commands: &mut UnboundedReceiver<Command>) {
        let RunRequest {
            agent,
            trace,
            execution,
            statements,
            options,
        } = request;
        let Some(admission) = self
            .admit(execution, &statements, options.live, agent)
            .await
        else {
            return;
        };
        self.trace = trace;
        let console = self.console;
        self.emit(ExecEvent::Queued { console, execution }).await;
        // The state of a closed session does not apply to the next session: an unknown
        // state ends the session, so the next run opens another one.
        let reserved = matches!(
            self.transaction,
            TransactionState::Open | TransactionState::Failed
        );
        if !reserved {
            // The interface leaves an unknown state only after an event.
            self.set_transaction(TransactionState::None).await;
        }
        let Some(lease) = self.acquire(execution, commands).await else {
            return;
        };
        // The row limit applies only to a transaction that this run opens.
        let row_limit = options
            .row_limit
            .filter(|_| self.transaction == TransactionState::None);
        let mut changed_rows: u64 = 0;
        self.emit(ExecEvent::Started { console, execution }).await;
        let Some(lease) = self
            .prepare_session(execution, lease, reserved, &options)
            .await
        else {
            return;
        };

        let cap = options.row_cap.unwrap_or(self.settings.row_cap);
        let export = options.export.clone();
        let mut end = ExecutionEnd::Completed;
        let mut lease = Some(lease);
        // A stop arrives once, so it stays for the remaining statements, also after an
        // error that `continue_on_error` passes.
        let mut stopped = false;
        // True when an unknown session state stops the script before its end.
        let mut state_lost = false;
        for (index, sql) in statements.iter().enumerate() {
            let key = StatementKey {
                console,
                execution,
                index,
            };
            stopped = stopped || self.stop_is_pending(commands).await;
            let stop_requested = stopped;
            let Some(active) = lease.as_mut().filter(|_| {
                !stop_requested
                    && (end == ExecutionEnd::Completed
                        || (options.continue_on_error && end == ExecutionEnd::Failed))
            }) else {
                if stop_requested && end == ExecutionEnd::Completed {
                    end = ExecutionEnd::Stopped;
                }
                self.emit_not_executed(key).await;
                continue;
            };

            self.emit(ExecEvent::StatementStarted { key }).await;
            let delivery = Delivery {
                cap,
                export: export.clone(),
                stream: options.stream,
                // An export ends with the user. It has no time limit.
                timed: export.is_none() && !options.untimed,
                capture: None,
                parameters: options.parameters.clone(),
                live: options.live && is_continuous(sql, self.binding.pool.dialect()),
                audit: (!options.skip_audit).then(|| {
                    script_source(
                        admission.agent_run,
                        options.stream,
                        self.settings.audit.as_ref(),
                    )
                }),
                copy_input: options.copy_input.clone().map(crate::sink::CopyInput::File),
            };
            let started = Instant::now();
            let (waited, reason) = self
                .run_statement(key, active, sql, delivery, commands)
                .await;
            let elapsed = started.elapsed();
            let closed = waited.closes_session();
            let (error_offset, fix) = match &waited {
                Waited::Finished {
                    result: Err(error), ..
                } => (error.offset, error.fix),
                _ => (None, None),
            };
            let (status, statement_end) = statement_status(waited, reason);
            if row_limit.is_some() && changes_rows(sql, self.binding.pool.dialect()) {
                let rows = statement_end.as_ref().map_or(0, |end| {
                    end.changed
                        .unwrap_or(u64::try_from(end.rows).unwrap_or(u64::MAX))
                });
                changed_rows = changed_rows.saturating_add(rows);
            }
            let fix = self.statement_fix(&status, fix, admission.agent_read_only);
            self.observe_session(&mut lease, closed).await;
            end = script_end(&status, reason, end);
            // Only an unknown state drops an open session after a statement that ended.
            if lease.is_none() && end == ExecutionEnd::Completed && index + 1 < statements.len() {
                end = ExecutionEnd::ConnectionClosed;
                state_lost = true;
            }
            let end_event = ExecEvent::StatementFinished {
                key,
                status,
                end: statement_end,
                error_offset,
                fix,
                elapsed,
            };
            self.emit(end_event).await;
        }

        let mut message: Option<Failure> =
            state_lost.then(|| Failure::from(crate::text::SESSION_STATE_LOST));
        // A failed transaction of PostgreSQL stays open until `ROLLBACK`, so it rolls back
        // with the run that failed.
        let mut passed = None;
        if let Some(limit) = row_limit
            && let Some(active) = lease.as_mut()
            && matches!(
                self.transaction,
                TransactionState::Open | TransactionState::Failed
            )
        {
            if end == ExecutionEnd::Completed && changed_rows > limit {
                if options.row_limit_unattended {
                    if let Err(error) = self
                        .session_control(active, TransactionCommand::Rollback)
                        .await
                    {
                        message = Some(error.into());
                    } else {
                        message = Some(Failure::from(crate::text::row_limit_rolled_back(
                            changed_rows,
                            limit,
                        )));
                    }
                    end = ExecutionEnd::Failed;
                } else {
                    passed = Some(limit);
                }
            } else {
                // At or under the limit, the run commits as in autocommit. After a failure
                // or a stop, nothing of the run stays.
                let command = if end == ExecutionEnd::Completed {
                    TransactionCommand::Commit
                } else {
                    TransactionCommand::Rollback
                };
                if let Err(error) = self.session_control(active, command).await {
                    message = Some(error.into());
                    end = ExecutionEnd::Failed;
                }
            }
        }
        // A noninteractive run cannot leave a transaction open, except the transaction
        // that waits for the answer of the production row limit. A batch that holds the
        // transaction ends it with its own COMMIT or ROLLBACK statement.
        if passed.is_none()
            && (admission.agent_run || (options.stream && !options.hold_transaction))
            && let Some(rolled_back) = self
                .roll_back_left_open(&mut lease, admission.agent_run)
                .await
        {
            message = Some(rolled_back);
            if end == ExecutionEnd::Completed {
                end = ExecutionEnd::Failed;
            }
        }
        if let Some(lease) = lease {
            self.keep_or_release(lease).await;
        }
        if let Some(limit) = passed {
            self.emit(ExecEvent::RowLimitPassed {
                console,
                rows: changed_rows,
                limit,
            })
            .await;
        }
        if let Some(export) = export {
            // The sync can take time, and this task shares its thread with other consoles.
            let _ = tokio::task::spawn_blocking(move || export.seal()).await;
        }
        self.finish(execution, end, message).await;
    }

    /// Applies the context to a new session, and opens the transaction of a manual run.
    /// Returns `None` after it reports the failure.
    async fn prepare_session(
        &mut self,
        execution: ExecutionId,
        mut lease: Lease,
        reserved: bool,
        options: &RunOptions,
    ) -> Option<Lease> {
        // A reserved session has this context, and a failed transaction refuses `SET`.
        let context = context(&self.settings, options.schema.clone(), options.only_schema);
        if !reserved && let Err(error) = lease.session().apply_context(&context).await {
            self.finish(execution, ExecutionEnd::Failed, Some(error.into()))
                .await;
            self.keep_or_release(lease).await;
            return None;
        }
        let own = options.manual || options.row_limit.is_some();
        if own && self.transaction == TransactionState::None {
            if let Err(error) = lease.session().control(TransactionCommand::Begin).await {
                self.finish(execution, ExecutionEnd::Failed, Some(error.into()))
                    .await;
                self.keep_or_release(lease).await;
                return None;
            }
            self.set_transaction(TransactionState::Open).await;
        }
        Some(lease)
    }

    /// Reads the transaction state after a statement. A closed session or an unknown
    /// state drops the lease.
    async fn observe_session(&mut self, lease: &mut Option<Lease>, closed: bool) {
        if closed {
            *lease = None;
            if self.transaction != TransactionState::None {
                self.set_transaction(TransactionState::Unknown).await;
            }
        } else if let Some(active) = lease.as_mut() {
            active.session().set_trace_context(self.trace.clone());
            let state = active.session().transaction_state().await;
            self.observe_transaction(state).await;
            if state == TransactionState::Unknown {
                *lease = None;
            }
        }
    }

    /// Rolls back a transaction that a noninteractive run left open. Returns the message
    /// of the run when a transaction was open.
    async fn roll_back_left_open(
        &mut self,
        lease: &mut Option<Lease>,
        agent_run: bool,
    ) -> Option<Failure> {
        let active = lease.as_mut()?;
        if active.session().transaction_state().await == TransactionState::None {
            return None;
        }
        if active
            .session()
            .control(TransactionCommand::Rollback)
            .await
            .is_err()
        {
            // Closing the session ends its transaction.
            *lease = None;
            self.observe_transaction(TransactionState::None).await;
        }
        Some(Failure::from(if agent_run {
            crate::text::AGENT_ROLLED_BACK
        } else {
            "The statement leaves an open transaction. SQLN rolls it back."
        }))
    }

    /// Sends `COMMIT` or `ROLLBACK` on a session, and records it in the audit log.
    async fn session_control(
        &mut self,
        lease: &mut Lease,
        command: TransactionCommand,
    ) -> Result<(), ExecError> {
        let started = Instant::now();
        let result = lease.session().control(command).await;
        if let Some(sink) = self.settings.audit.as_ref() {
            let status = if result.is_ok() {
                AuditStatus::Ok
            } else {
                AuditStatus::Error
            };
            sink.record(
                AuditSource::Interface,
                crate::connector::worker::control_sql(command),
                status,
                None,
                started.elapsed(),
            );
        }
        result
    }

    /// Applies a commit or a rollback on the session of the open transaction.
    async fn control(&mut self, command: TransactionCommand) {
        let console = self.console;
        let Some(mut lease) = self.held.take() else {
            let message = "No transaction is open.".to_owned();
            let state = self.transaction;
            self.emit(ExecEvent::TransactionFailed {
                console,
                message,
                state,
            })
            .await;
            return;
        };
        let result = self.session_control(&mut lease, command).await;
        // The failure goes before the new state, and it carries that state. A failed
        // `COMMIT` can end the transaction, and the end alone would look like a success
        // to a waiting close.
        if let Err(error) = result {
            let state = lease.session().transaction_state().await;
            self.emit(ExecEvent::TransactionFailed {
                console,
                message: error.message,
                state,
            })
            .await;
        }
        self.keep_or_release(lease).await;
    }
}

/// Waits for a cancel request that is on its way. A late request must not reach the
/// next statement, so a session with an open request cannot run again.
async fn settle(request: Option<JoinHandle<Result<(), String>>>, limit: Duration) -> bool {
    let Some(mut request) = request else {
        return true;
    };
    let settled = timeout(limit, &mut request).await.is_ok();
    if !settled {
        request.abort();
    }
    settled
}

/// Returns the reason to refuse a run with a continuous statement: it must be the last
/// statement, and only a console accepts it.
/// The end of a script after one statement.
fn script_end(
    status: &StatementStatus,
    reason: Option<StopReason>,
    end: ExecutionEnd,
) -> ExecutionEnd {
    match (status, reason) {
        (StatementStatus::Unknown, _) => ExecutionEnd::ConnectionClosed,
        (StatementStatus::Error(_), _) => ExecutionEnd::Failed,
        (StatementStatus::Timeout, _) => ExecutionEnd::TimedOut,
        (StatementStatus::Stopped, _) | (_, Some(StopReason::User)) => ExecutionEnd::Stopped,
        (_, Some(StopReason::Timeout)) => ExecutionEnd::TimedOut,
        _ => end,
    }
}

fn continuous_refusal(
    statements: &[String],
    dialect: crate::sql::Dialect,
    live: bool,
) -> Option<&'static str> {
    let position = statements
        .iter()
        .position(|sql| is_continuous(sql, dialect))?;
    if !live {
        Some(crate::text::CONTINUOUS_CONSOLE_ONLY)
    } else if position + 1 < statements.len() {
        Some(crate::text::CONTINUOUS_NOT_LAST)
    } else {
        None
    }
}

/// The source of a statement of a script, for the audit log.
fn script_source(agent: bool, batch: bool, sink: Option<&AuditSink>) -> AuditSource {
    if agent {
        AuditSource::Agent
    } else if batch {
        sink.map_or(AuditSource::Batch, AuditSink::batch_source)
    } else {
        AuditSource::Interface
    }
}

fn statement_status(
    waited: Waited,
    reason: Option<StopReason>,
) -> (StatementStatus, Option<StatementEnd>) {
    match (waited, reason) {
        (Waited::Closed, _) => (StatementStatus::Unknown, None),
        (
            Waited::Finished {
                result: Ok(end), ..
            },
            _,
        ) => (StatementStatus::Success, Some(end)),
        (Waited::Finished { result: Err(_), .. }, Some(StopReason::User)) => {
            (StatementStatus::Stopped, None)
        }
        (Waited::Finished { result: Err(_), .. }, Some(StopReason::Timeout)) => {
            (StatementStatus::Timeout, None)
        }
        (
            Waited::Finished {
                result: Err(error), ..
            },
            None,
        ) => (StatementStatus::Error(error.message), None),
    }
}
