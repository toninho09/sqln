//! The types of the executions: events, ends, options, and requests. `sqln-runtime`
//! runs them.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::catalog::{Catalog, ColumnNote, ForeignKey, RelationRef};
use crate::command_log::{LogEvent, TraceContext, TraceEvent};
use crate::connector::duckdb::Extension;
use crate::connector::{ConnectError, Failure, Fix, StatementEnd, TransactionState};
use crate::export::ExportWriter;
use crate::import::ImportJob;
pub use crate::progress::{ProgressSnapshot, ReadEnd, ReadMeter, ReadProgress, percent};
pub use crate::sink::{
    ConnectionId, ConsoleId, ExecutionId, Flow, ReadLimit, ResultSink, SinkEvent, SinkMessage,
    StatementKey,
};
pub use crate::store::audit::{AuditSink, Source as AuditSource, Status as AuditStatus};
pub use crate::store::connection::Settings;

/// How a statement ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatementStatus {
    Success,
    Error(String),
    NotExecuted,
    Stopped,
    Timeout,
    /// The connection closed before the answer, so the effect is unknown.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecutionEnd {
    Completed,
    Failed,
    Stopped,
    TimedOut,
    /// The execution stopped while it waited for a connection.
    CanceledBeforeStart,
    ConnectionClosed,
    /// The console already has an execution, so this one did not start.
    Refused,
}

#[derive(Debug)]
pub enum ExecEvent {
    AgentMetadata {
        job: String,
        result: Result<AgentMetadata, Failure>,
    },
    EditFinished {
        console: ConsoleId,
        execution: ExecutionId,
        result: Result<crate::data_edit::Outcome, crate::data_edit::Failure>,
    },
    CommandLog {
        target: u64,
        event: LogEvent,
    },
    Queued {
        console: ConsoleId,
        execution: ExecutionId,
    },
    Started {
        console: ConsoleId,
        execution: ExecutionId,
    },
    StatementStarted {
        key: StatementKey,
    },
    /// What a connector sends about the results of a statement.
    Sink(SinkEvent),
    /// The database received the statement with `LIMIT rows` at its end.
    LimitAdded {
        key: StatementKey,
        rows: usize,
    },
    /// The Kafka read received `SCAN scan` at its end, because it had no `SCAN`.
    ScanAdded {
        key: StatementKey,
        scan: u64,
    },
    StatementFinished {
        key: StatementKey,
        status: StatementStatus,
        end: Option<StatementEnd>,
        /// Byte offset of an error in the statement, when the database reports it.
        error_offset: Option<usize>,
        /// The configuration that can correct an error of the statement.
        fix: Option<Fix>,
        /// The time from the start of the statement to its answer.
        elapsed: Duration,
    },
    /// A statement did not answer, and closing the connection loses an open transaction.
    ConfirmClose {
        console: ConsoleId,
        execution: ExecutionId,
    },
    ExecutionFinished {
        console: ConsoleId,
        execution: ExecutionId,
        end: ExecutionEnd,
        message: Option<String>,
        /// The configuration that can correct the failure of `message`.
        fix: Option<Fix>,
    },
    TransactionChanged {
        console: ConsoleId,
        state: TransactionState,
    },
    /// A production write changed more rows than its limit. Its transaction stays open.
    RowLimitPassed {
        console: ConsoleId,
        rows: u64,
        limit: u64,
    },
    /// `state` is the transaction state after the failure. A failed `COMMIT` can end
    /// the transaction, and then nothing is left to try again.
    TransactionFailed {
        console: ConsoleId,
        message: String,
        state: TransactionState,
    },
    /// `read` is the number that the caller gave to `load_catalog`.
    CatalogLoaded {
        connection: ConnectionId,
        read: u64,
        catalog: Result<Catalog, String>,
    },
    ColumnsLoaded {
        connection: ConnectionId,
        relation: RelationRef,
        columns: Result<Vec<String>, String>,
        /// Empty, or one note for each column.
        notes: Vec<ColumnNote>,
        foreign_keys: Vec<ForeignKey>,
        /// The keys of other tables that reach the relation.
        referencing: Vec<ForeignKey>,
        /// The comment of the relation in the database.
        comment: Option<String>,
    },
    /// A session of the connection opened for `read_dialect`, or the reason why it did not.
    DialectRead {
        connection: ConnectionId,
        result: Result<(), String>,
    },
    /// A test of a connection ended. A test that reads the schema names holds them.
    ConnectionTested {
        test: u64,
        result: Result<Option<Vec<String>>, ConnectError>,
    },
    /// The database refused the password of a new session of this pool.
    PasswordRefused {
        connection: ConnectionId,
        pool: u64,
    },
    /// The remote server of the connection has no TLS, and the user has not accepted a
    /// connection without TLS. Nothing went without TLS.
    PlainTlsOffered {
        connection: ConnectionId,
        pool: u64,
    },
    /// A session of the connection needs an extension of DuckDB that the computer did
    /// not install. Nothing downloaded it. `size` is the size of the file when the server
    /// of an `http` or `https` URL tells it.
    ExtensionMissing {
        connection: ConnectionId,
        pool: u64,
        extension: Extension,
        /// The URL without its user information.
        url: String,
        size: Option<u64>,
    },
    /// A copy of the file at a URL of the connection grows.
    UrlCopyProgress {
        connection: ConnectionId,
        pool: u64,
        /// The attempt that the interface gave to the copy.
        copy: u64,
        bytes: u64,
        total: Option<u64>,
    },
    /// A copy of the file at a URL of the connection ended. `Ok` holds the path of the
    /// copy.
    UrlCopied {
        connection: ConnectionId,
        pool: u64,
        /// The attempt that the interface gave to the copy.
        copy: u64,
        result: Result<std::path::PathBuf, String>,
    },
    /// The idle sessions of a connection closed.
    Disconnected {
        connection: ConnectionId,
        pool: u64,
    },
    /// Idle sessions of a connection reached the idle limit and closed.
    IdleClosed {
        connection: ConnectionId,
    },
}

impl From<SinkEvent> for ExecEvent {
    fn from(event: SinkEvent) -> Self {
        ExecEvent::Sink(event)
    }
}

impl From<TraceEvent> for ExecEvent {
    fn from(TraceEvent { target, event }: TraceEvent) -> Self {
        ExecEvent::CommandLog { target, event }
    }
}

impl SinkMessage for ExecEvent {
    fn unsent_bytes(&self) -> usize {
        match self {
            ExecEvent::Sink(SinkEvent::Rows { bytes, .. }) => *bytes,
            _ => 0,
        }
    }
}

impl ExecEvent {
    /// The end of a statement without an error offset, a fix, or a measured time: the
    /// statement that did not run, and the ends that a test makes.
    pub fn statement_ended(
        key: StatementKey,
        status: StatementStatus,
        end: Option<StatementEnd>,
    ) -> Self {
        ExecEvent::StatementFinished {
            key,
            status,
            end,
            error_offset: None,
            fix: None,
            elapsed: Duration::ZERO,
        }
    }

    /// Returns the console of the event.
    pub fn console(&self) -> Option<ConsoleId> {
        match self {
            ExecEvent::EditFinished { console, .. }
            | ExecEvent::Queued { console, .. }
            | ExecEvent::Started { console, .. }
            | ExecEvent::ConfirmClose { console, .. }
            | ExecEvent::ExecutionFinished { console, .. }
            | ExecEvent::TransactionChanged { console, .. }
            | ExecEvent::RowLimitPassed { console, .. }
            | ExecEvent::TransactionFailed { console, .. } => Some(*console),
            ExecEvent::StatementStarted { key }
            | ExecEvent::LimitAdded { key, .. }
            | ExecEvent::ScanAdded { key, .. }
            | ExecEvent::StatementFinished { key, .. } => Some(key.console),
            ExecEvent::Sink(event) => Some(event.key().console),
            ExecEvent::AgentMetadata { .. }
            | ExecEvent::CommandLog { .. }
            | ExecEvent::CatalogLoaded { .. }
            | ExecEvent::PasswordRefused { .. }
            | ExecEvent::PlainTlsOffered { .. }
            | ExecEvent::ExtensionMissing { .. }
            | ExecEvent::UrlCopyProgress { .. }
            | ExecEvent::UrlCopied { .. }
            | ExecEvent::ColumnsLoaded { .. }
            | ExecEvent::ConnectionTested { .. }
            | ExecEvent::DialectRead { .. }
            | ExecEvent::Disconnected { .. }
            | ExecEvent::IdleClosed { .. } => None,
        }
    }
}

impl ExecEvent {
    /// Returns the execution of the event.
    pub fn execution(&self) -> Option<ExecutionId> {
        match self {
            ExecEvent::EditFinished { execution, .. }
            | ExecEvent::Queued { execution, .. }
            | ExecEvent::Started { execution, .. }
            | ExecEvent::ConfirmClose { execution, .. }
            | ExecEvent::ExecutionFinished { execution, .. } => Some(*execution),
            ExecEvent::StatementStarted { key }
            | ExecEvent::LimitAdded { key, .. }
            | ExecEvent::ScanAdded { key, .. }
            | ExecEvent::StatementFinished { key, .. } => Some(key.execution),
            ExecEvent::Sink(event) => Some(event.key().execution),
            _ => None,
        }
    }
}

/// The parameters of one execution.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunOptions {
    /// True opens a transaction before the first statement, when none is open.
    pub manual: bool,
    /// The schema or database that the console selected.
    pub schema: Option<String>,
    /// True keeps only `schema` in the `search_path` of PostgreSQL. The compare needs it,
    /// so the database writes the names of other schemas with their schema.
    pub only_schema: bool,
    /// A row cap for this execution. Without a value, the setting of the connection applies.
    pub row_cap: Option<usize>,
    /// The file of an export. The rows go there, and the time limit does not apply.
    pub export: Option<ExportWriter>,
    /// True sends rows with backpressure, without the grid cap or storage budget.
    pub stream: bool,
    /// True keeps running after a statement error, so a batch script reports every
    /// failure. A timeout, a stop, or a closed connection still ends the run.
    pub continue_on_error: bool,
    /// True leaves a transaction open at the end of the run. A batch that commits
    /// or rolls back with its own statements uses this, because the streaming end
    /// check would otherwise roll the transaction back.
    pub hold_transaction: bool,
    /// True for a read that ends with the user, as an export does: the time limit does
    /// not apply.
    pub untimed: bool,
    /// Values captured when the user requests this execution.
    pub parameters: Vec<crate::sql::parameters::Parameter>,
    /// True accepts a continuous statement at the end of the run. It has no time limit
    /// and grows its result until the user stops it. Only a console sets this.
    pub live: bool,
    /// True keeps the statements of this run out of the audit log, for plans and
    /// internal reads.
    pub skip_audit: bool,
    /// The file that a `COPY ... FROM STDIN` of the script sends to the server.
    pub copy_input: Option<std::path::PathBuf>,
    /// The row limit of a production write. The run opens its own transaction, and when
    /// its row changes are above the limit, the transaction stays open for Commit or
    /// Rollback. At or under the limit, or after a failure, the run ends the transaction.
    pub row_limit: Option<u64>,
    /// True when no user answers the limit question, as in `--execute`: above the limit,
    /// the run rolls back and fails.
    pub row_limit_unattended: bool,
}

/// Shares cancellation and the SQL deadline with the streaming output.
#[derive(Default)]
pub struct StreamControl {
    stopped: AtomicBool,
    deadline: Mutex<Option<Instant>>,
}

impl StreamControl {
    pub fn start(&self, timeout: Option<Duration>) {
        *self.deadline.lock().unwrap_or_else(PoisonError::into_inner) =
            timeout.and_then(|timeout| Instant::now().checked_add(timeout));
        self.stopped.store(false, Ordering::Relaxed);
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    /// The deadline stays active until the consumer finishes its output.
    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
            || self
                .deadline
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_some_and(|deadline| Instant::now() >= deadline)
    }
}

pub struct AgentRun {
    pub reservation: Result<crate::agent::Hold, crate::agent::Error>,
    pub cancel: tokio_util::sync::CancellationToken,
    /// False only for a session with full access. A read-only connection stays read-only.
    pub read_only: bool,
}

#[derive(Debug)]
pub enum AgentMetadata {
    Catalog(Catalog),
    /// The field paths of a Kafka topic, with a note for each path.
    Fields(Vec<String>, Vec<ColumnNote>),
}

/// What an agent metadata read reads.
pub enum MetadataRead {
    /// The catalog of these schemas. An empty list reads all schemas.
    Catalog(Vec<String>),
    /// The field paths of one Kafka topic.
    Fields(String),
}

pub struct RunRequest {
    pub agent: Option<AgentRun>,
    pub trace: Option<TraceContext>,
    pub execution: ExecutionId,
    pub statements: Vec<String>,
    pub options: RunOptions,
}

pub struct ImportRequest {
    pub execution: ExecutionId,
    pub job: ImportJob,
}
