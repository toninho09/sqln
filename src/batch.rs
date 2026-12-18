//! The commands without the terminal interface: `--execute`, `describe`,
//! `connections test`, and `watch`.

mod auth;
mod check;
mod describe;
#[cfg(unix)]
mod output;
mod url;
mod watch;

use std::io::{self, BufWriter, IsTerminal, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::sync::mpsc::{Receiver, error::TryRecvError};

pub use check::test_connection;
pub use describe::{Describe, describe};
pub use watch::{Condition, WHEN_USAGE, Watch, watch};

use crate::connection::{Definition, Source};
use crate::connector::Failure;
use crate::connector::duckdb::{DuckdbTarget, file_source as duckdb_source};
use crate::connector::sqlite::{SqliteTarget, file_source as sqlite_source};
use crate::connector::target::{ConnectionOptions, OpenTarget, open_target};
use crate::exec::{
    ConnectionId, ConsoleId, ExecEvent, ExecutionEnd, Manager, RunOptions, Settings, SinkEvent,
    StatementStatus, StreamControl,
};
use crate::export::{Encoder, ExportFormat, ExportOptions};
use crate::grid::{Budget, Row, printable};
use crate::sql::{self, Dialect};
use crate::store::audit::{AuditWriter, Source as AuditSource};
use crate::store::{Scope, Store, config};

/// The largest script that `--execute -` reads from standard input.
const STDIN_LIMIT: usize = 10 * 1024 * 1024;
/// The time between two checks of a signal while a command waits for one answer.
const SIGNAL_CHECK: Duration = Duration::from_millis(10);
const STOPPED: &str = "The execution stops after a signal. Output can be incomplete.";
const EXECUTOR_CLOSED: &str = "The executor closed before completion.";

/// What a command without the interface needs to reach one database.
pub struct Access {
    pub store: Store,
    pub target: Option<String>,
    pub connection: Option<String>,
    pub scope: Option<Scope>,
    pub password_file: Option<PathBuf>,
    /// The keys of the bucket of a data file on the network.
    pub storage_key: Option<String>,
    pub storage_key_file: Option<PathBuf>,
    pub storage_region: Option<String>,
    pub storage_endpoint: Option<String>,
    /// The connection options of the flags. A saved connection takes only `read_only`.
    pub connection_options: ConnectionOptions,
}

/// The options of `--execute`.
pub struct Options {
    pub access: Access,
    pub sql: String,
    /// `None` keeps standard output empty; row counts go to the error stream.
    pub output: Option<ExportFormat>,
    /// True runs the whole script in one transaction that rolls back on failure.
    pub single_transaction: bool,
    /// True keeps running after a failed instruction.
    pub continue_on_error: bool,
    pub yes: bool,
}

#[derive(Debug)]
pub struct Error {
    pub message: String,
    pub usage: bool,
    /// The line that tells which configuration can correct the failure.
    pub hint: Option<String>,
}

impl Error {
    fn usage(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            usage: true,
            hint: None,
        }
    }

    fn failed(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            usage: false,
            hint: None,
        }
    }
}

impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        Self {
            hint: failure.hint(),
            message: failure.message,
            usage: false,
        }
    }
}

/// Reports a final failure without waiting for a full error stream on Unix.
pub fn report_error(message: &str) {
    report_failure(message, None);
}

/// Reports a final failure and, on the next line, the hint of its fix.
pub fn report_failure(message: &str, hint: Option<&str>) {
    let mut message = format!("sqln: {}\n", printable(message));
    if let Some(hint) = hint {
        message.push_str(&format!("sqln: {}\n", printable(hint)));
    }
    #[cfg(unix)]
    output::report_error(message.as_bytes());
    #[cfg(not(unix))]
    let _ = io::stderr().write_all(message.as_bytes());
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::failed(format!("I/O failed: {error}"))
    }
}

/// Resolves a target without opening a database or asking for credentials.
fn resolve(access: &Access) -> Result<(Definition, Option<config::Stored>, u64), Error> {
    let config = config::load(&access.store)
        .config
        .map_err(|error| Error::failed(error.to_string()))?;
    let row_limit = config.production_row_limit;
    let flags = access.connection_options.clone();
    if let Some(name) = &access.connection {
        let stored = config::find_connection(&config, name, access.scope).map_err(Error::usage)?;
        let mut definition = stored.definition.clone();
        definition.apply(&flags).map_err(Error::usage)?;
        return Ok((definition, Some(stored.clone()), row_limit));
    }
    let target = access
        .target
        .as_deref()
        .ok_or_else(|| Error::usage("Give a target or --connection <name>."))?;
    let (mut definition, connection_options) = match open_target(target).map_err(Error::usage)? {
        OpenTarget::File(path) => (
            Definition::sqlite(SqliteTarget {
                source: sqlite_source(&path.to_string_lossy()),
                ..SqliteTarget::new(path)
            }),
            flags,
        ),
        OpenTarget::Duckdb(text) => (
            Definition::duckdb(DuckdbTarget {
                source: duckdb_source(&text).map_err(Error::usage)?,
                allow_create: false,
                read_only: false,
                storage: None,
            }),
            flags,
        ),
        OpenTarget::Network { target, options } => (
            Definition::new(target.label(), Source::Network(*target)),
            flags.merge(options).map_err(Error::usage)?,
        ),
    };
    if connection_options.max_scan.is_some() {
        return Err(Error::usage(
            "Max scan has no effect with --execute or describe, because they read all messages.",
        ));
    }
    definition
        .apply(&connection_options)
        .map_err(Error::usage)?;
    Ok((definition, None, row_limit))
}

fn allow_create(definition: &mut Definition, yes: bool) -> Result<(), Error> {
    let missing = match definition.resolved_source() {
        Source::Sqlite(target) if !target.is_memory() && !target.source_exists() => {
            Some(target.path().to_owned())
        }
        Source::Duckdb(target) if !target.is_memory() && !target.source_exists() => {
            Some(target.path().to_owned())
        }
        _ => None,
    };
    if let Some(path) = missing {
        if definition.read_only {
            return Err(Error::failed(crate::ui::text::READ_ONLY_NO_FILE));
        }
        if !yes {
            auth::confirm(
                &format!(
                    "Create database {}?",
                    printable(&path.display().to_string())
                ),
                "Use --yes to authorize database creation.",
            )?;
        }
        match &mut definition.source {
            Source::Sqlite(target) => target.allow_create = true,
            Source::Duckdb(target) => target.allow_create = true,
            _ => {}
        }
    }
    Ok(())
}

/// Reads the SQL of `--execute -` from standard input.
/// The read happens before SQLN resolves a connection, so a password question
/// never comes before an input failure.
pub fn read_standard_input() -> Result<String, Error> {
    if io::stdin().is_terminal() {
        return Err(Error::usage(
            "--execute - needs SQL on standard input, not an interactive terminal.",
        ));
    }
    let mut bytes = Vec::new();
    let mut limited = io::stdin().take(STDIN_LIMIT as u64 + 1);
    if let Err(error) = limited.read_to_end(&mut bytes) {
        return Err(Error::failed(format!(
            "Standard input cannot be read: {error}"
        )));
    }
    if bytes.len() > STDIN_LIMIT {
        return Err(Error::usage(format!(
            "--execute - input exceeds {} MiB.",
            STDIN_LIMIT / (1024 * 1024)
        )));
    }
    String::from_utf8(bytes).map_err(|_| Error::failed("Standard input is not valid UTF-8."))
}

fn dialect_of(definition: &Definition) -> Dialect {
    match &definition.source {
        Source::Sqlite(_) => Dialect::Sqlite,
        Source::Duckdb(_) => Dialect::DuckDb,
        Source::Network(target) => target.engine.dialect(),
    }
}

/// Reports the first failed write of an audit writer, once.
fn warn_audit_writer(audit: Option<&AuditWriter>, warned: &AtomicBool) {
    if let Some(message) = audit.and_then(AuditWriter::take_error)
        && !warned.swap(true, Ordering::Relaxed)
    {
        report_error(&crate::ui::text::audit_failed(&message));
    }
}

/// The executor of one command. A signal stops its work.
struct Executor {
    manager: Manager,
    events: Receiver<ExecEvent>,
    signals: Signals,
    stream_stopped: Arc<StreamControl>,
    /// The writer of the audit log of the production connections. Its drop writes
    /// what is queued, so it must outlive the manager.
    audit: Option<AuditWriter>,
    audit_source: AuditSource,
    audit_warned: AtomicBool,
}

impl Executor {
    fn new() -> Result<Self, Error> {
        let signals = Signals::new()?;
        let budget = Arc::new(Budget::new(Settings::default().budget_bytes));
        let stream_stopped = Arc::new(StreamControl::default());
        let (manager, events) = Manager::new_streaming(budget, stream_stopped.clone())?;
        Ok(Self {
            manager,
            events,
            signals,
            stream_stopped,
            audit: None,
            audit_source: AuditSource::Batch,
            audit_warned: AtomicBool::new(false),
        })
    }

    /// Reports the first failed write of the audit log, once.
    fn warn_audit(&self) {
        warn_audit_writer(self.audit.as_ref(), &self.audit_warned);
    }

    /// Stops the runtime, flushes the audit log, and reports the first failed write once.
    fn shutdown(self) {
        let Self {
            manager,
            audit,
            audit_warned,
            ..
        } = self;
        manager.shutdown();
        if let Some(writer) = &audit {
            writer.flush();
        }
        warn_audit_writer(audit.as_ref(), &audit_warned);
    }

    /// Turns on the audit log of production connections when the configuration asks
    /// for it. A configuration that does not read leaves it off: `resolve` reports it.
    fn audit(&mut self, store: &Store, source: AuditSource) {
        self.audit_source = source;
        if config::load(store)
            .config
            .is_ok_and(|config| config.audit_production)
        {
            self.audit = Some(AuditWriter::start(&store.global));
        }
    }

    /// Adds the pool of a connection. A command reads all rows of each result.
    fn add(&mut self, definition: &Definition, read_only: bool) -> ConnectionId {
        let settings = definition.settings(&Settings {
            read_only,
            row_cap: usize::MAX,
            cap_in_sql: false,
            audit: self
                .audit
                .as_ref()
                .map(|writer| writer.sink().for_batch(self.audit_source)),
            ..Settings::default()
        });
        self.manager
            .add_connection(crate::connector::open(definition), settings)
    }

    /// Reads the part of the dialect that the server gives, such as the MySQL mode
    /// `NO_BACKSLASH_ESCAPES`, with a session that stays idle for the run. It returns
    /// `None` when the dialect needs no read.
    fn server_dialect(&mut self, connection: ConnectionId) -> Result<Option<Dialect>, Error> {
        if self.manager.dialect_known(connection) {
            return Ok(None);
        }
        self.manager.read_dialect(connection);
        let result = self.answer(|event| match event {
            ExecEvent::DialectRead {
                connection: read,
                result,
            } if read == connection => Some(result),
            _ => None,
        })?;
        result.map_err(|reason| {
            Error::failed(crate::ui::text::dialect_read_failed(&printable(&reason)))
        })?;
        Ok(self.manager.dialect(connection))
    }

    /// Opens a console that a signal stops.
    fn console(&mut self, connection: ConnectionId) -> Result<ConsoleId, Error> {
        let Some(console) = self.manager.open_console(connection) else {
            return Err(Error::failed(
                "The batch connection did not open a console.",
            ));
        };
        self.manager
            .stop_when(console, self.signals.stopped.clone());
        Ok(console)
    }

    /// Waits for the answer of a read outside a console. A signal ends the wait.
    fn answer<T>(&mut self, mut take: impl FnMut(ExecEvent) -> Option<T>) -> Result<T, Error> {
        loop {
            if self.signals.stopped.load(Ordering::Relaxed) {
                return Err(Error::failed(STOPPED));
            }
            match self.events.try_recv() {
                Ok(event) => {
                    if let Some(answer) = take(event) {
                        return Ok(answer);
                    }
                }
                Err(TryRecvError::Empty) => std::thread::sleep(SIGNAL_CHECK),
                Err(TryRecvError::Disconnected) => return Err(Error::failed(EXECUTOR_CLOSED)),
            }
        }
    }
}

/// Runs without restoring or changing consoles, workspace, or export preferences.
pub fn run(options: Options) -> Result<(), Error> {
    let (mut definition, stored, configured_limit) = resolve(&options.access)?;
    let mut dialect = dialect_of(&definition);
    let statements = split(&options.sql, dialect)?;
    if options.single_transaction && dialect.is_command_line() {
        return Err(Error::usage(
            crate::ui::text::SINGLE_TRANSACTION_UNSUPPORTED,
        ));
    }
    let risk = confirm_risk(&statements, dialect, &definition, options.yes)?;
    allow_create(&mut definition, options.yes)?;
    auth::authenticate(&mut definition, stored.as_ref(), &options.access)?;
    let _copy = url::prepare(
        &mut definition,
        stored.as_ref(),
        &options.access,
        options.yes,
    )?;

    let mut executor = Executor::new()?;
    executor.audit(&options.access.store, AuditSource::Batch);
    let connection = executor.add(&definition, false);
    // `--yes` also accepts a connection without TLS to a remote server without TLS.
    if options.yes {
        executor.manager.allow_plain_tls(connection);
    }
    let statements = match executor.server_dialect(connection) {
        Ok(None) => statements,
        Ok(Some(server)) => {
            // The mode of the server can change the split and the checks of the text.
            dialect = server;
            let again = split(&options.sql, server)?;
            let changed = again != statements;
            let read = run_risk(&again, server, &definition);
            if changed || read != risk {
                confirm_risk(&again, server, &definition, options.yes)?;
            }
            again
        }
        Err(error) => {
            executor.manager.remove_connection(connection);
            executor.manager.shutdown();
            return Err(error);
        }
    };
    let transactions = crate::connector::open(&definition)
        .capabilities()
        .transactions;
    let row_limit = sql::production_row_limit(
        &statements,
        dialect,
        configured_limit,
        definition.production,
        transactions,
        definition.read_only,
        false,
    );
    let changes: Vec<bool> = statements
        .iter()
        .map(|sql| sql::changes_rows(sql, dialect))
        .collect();
    let console = executor.console(connection)?;
    let result = {
        let mut sinks = Sinks::new(
            options.output,
            &executor.signals.stopped,
            &executor.stream_stopped,
        )?;
        let mut context = Drain {
            manager: &executor.manager,
            events: &mut executor.events,
            console,
            stopped: &executor.signals.stopped,
        };
        crate::log::event("batch started");
        execute(
            &mut context,
            &statements,
            &changes,
            &options,
            row_limit,
            &mut sinks,
        )
    };
    executor.manager.close_console(console);
    executor.manager.remove_connection(connection);
    executor.shutdown();
    result
}

/// Splits the script into its instructions. A script without one is a usage error.
fn split(sql: &str, dialect: Dialect) -> Result<Vec<String>, Error> {
    let statements: Vec<String> = sql::split(sql, dialect)
        .iter()
        .map(|statement| statement.text(sql).to_owned())
        .collect();
    if statements.is_empty() {
        return Err(Error::usage(
            "--execute needs SQL: the text has no instruction.",
        ));
    }
    Ok(statements)
}

fn run_risk(
    statements: &[String],
    dialect: Dialect,
    definition: &Definition,
) -> Option<sql::RunRisk> {
    sql::run_risk(
        statements,
        dialect,
        definition.read_only,
        definition.production,
    )
}

/// Asks before a script that changes a production connection. `--yes` authorizes it.
/// It returns the risk that it found.
fn confirm_risk(
    statements: &[String],
    dialect: Dialect,
    definition: &Definition,
    yes: bool,
) -> Result<Option<sql::RunRisk>, Error> {
    let risk = run_risk(statements, dialect, definition);
    if !yes && let Some(risk) = &risk {
        let first: String = printable(&statements[risk.first])
            .chars()
            .take(200)
            .collect();
        auth::confirm(
            &format!(
                "Connection: {}\nProduction changes: {}. Statements without WHERE: {}.\n{}\nExecute?",
                printable(&definition.name),
                risk.changes,
                risk.no_where,
                first
            ),
            "Use --yes to authorize this execution.",
        )?;
    }
    Ok(risk)
}

/// The shared context of the drained executions of one invocation.
struct Drain<'a> {
    manager: &'a Manager,
    events: &'a mut tokio::sync::mpsc::Receiver<ExecEvent>,
    console: u64,
    stopped: &'a AtomicBool,
}

/// Runs the script and, with `--single-transaction`, the statement that ends the
/// transaction.
fn execute(
    context: &mut Drain<'_>,
    statements: &[String],
    changes: &[bool],
    options: &Options,
    row_limit: Option<u64>,
    sinks: &mut Sinks<'_>,
) -> Result<(), Error> {
    let execution = context.manager.run(
        context.console,
        statements.to_vec(),
        RunOptions {
            stream: true,
            manual: options.single_transaction,
            hold_transaction: options.single_transaction,
            continue_on_error: options.continue_on_error,
            row_limit: if options.single_transaction {
                None
            } else {
                row_limit
            },
            row_limit_unattended: !options.single_transaction,
            ..RunOptions::default()
        },
    );
    let mut summary = drain(
        context,
        execution,
        true,
        options.continue_on_error,
        Some(changes),
        sinks,
    )?;
    if summary.signal {
        return Err(Error::failed(STOPPED));
    }
    if !options.single_transaction {
        return finish(&summary, statements.len(), options.continue_on_error, sinks);
    }
    // Flush the result before COMMIT so an output failure can still roll back.
    if !summary.failed()
        && let Err(error) = sinks.finish()
    {
        summary.fail_output(error);
    }
    let over_limit = row_limit.filter(|limit| summary.changed_rows > *limit);
    // The transaction stays open on the held session. End it with one statement.
    let (close_sql, kind) = if summary.failed() || over_limit.is_some() {
        ("ROLLBACK", "rollback")
    } else {
        ("COMMIT", "commit")
    };
    let closing_execution = context.manager.run(
        context.console,
        vec![close_sql.to_owned()],
        RunOptions {
            stream: true,
            ..RunOptions::default()
        },
    );
    let closing = drain(context, closing_execution, false, false, None, sinks)?;
    if summary.failed() {
        return finish(&summary, statements.len(), options.continue_on_error, sinks);
    }
    if closing.failed() {
        return Err(Error::failed(format!(
            "The {kind} failed: {}",
            explain(&closing, 1, false)
        )));
    }
    if let Some(limit) = over_limit {
        return Err(Error::failed(crate::ui::text::row_limit_rolled_back(
            summary.changed_rows,
            limit,
        )));
    }
    Ok(())
}

/// Writes the final bytes and turns a failed summary into the report error.
fn finish(
    summary: &Summary,
    total: usize,
    continue_on_error: bool,
    sinks: &mut Sinks<'_>,
) -> Result<(), Error> {
    if summary.failed() {
        return Err(explain(summary, total, continue_on_error).into());
    }
    sinks.finish()?;
    Ok(())
}

/// One text line that explains a failed run, and the fix of its cause.
fn explain(summary: &Summary, total: usize, continue_on_error: bool) -> Failure {
    if let Some(output) = &summary.output_failed {
        return output.clone().into();
    }
    if let Some(failure) = &summary.run_message {
        return failure.clone();
    }
    if !summary.failures.is_empty() {
        if continue_on_error {
            let message = format!(
                "{} of {} instructions failed.",
                summary.failures.len(),
                total
            );
            return message.into();
        }
        let (index, failure) = &summary.failures[0];
        // Zero marks a read without numbers, such as a section of `describe`, so its
        // message carries no number.
        if *index == 0 {
            return failure.clone();
        }
        return Failure::new(format!("[{index}] {}", failure.message), failure.fix);
    }
    format!("The execution did not complete: {:?}.", summary.end).into()
}

/// What one execution reported.
#[derive(Default)]
struct Summary {
    end: Option<ExecutionEnd>,
    run_message: Option<Failure>,
    /// The rows changed by the write statements of the run.
    changed_rows: u64,
    /// Instruction failures: the one-based number of the instruction for the user
    /// script, zero for a read without numbers, and the failure.
    failures: Vec<(usize, Failure)>,
    output_failed: Option<String>,
    signal: bool,
}

impl Summary {
    /// Stores the first output failure and returns true for that failure.
    fn fail_output(&mut self, error: io::Error) -> bool {
        let first = self.output_failed.is_none();
        self.output_failed
            .get_or_insert_with(|| format!("Output failed: {error}. Output can be incomplete."));
        first
    }

    fn failed(&self) -> bool {
        self.end != Some(ExecutionEnd::Completed)
            || self.run_message.is_some()
            || !self.failures.is_empty()
            || self.output_failed.is_some()
    }
}

/// Reads the events of one execution until it ends.
///
/// `numbered` marks the run of the user script: its reports carry instruction
/// numbers. The closing statement of a transaction runs without numbers.
fn drain(
    context: &mut Drain<'_>,
    execution: u64,
    numbered: bool,
    continue_on_error: bool,
    changes: Option<&[bool]>,
    sinks: &mut Sinks<'_>,
) -> Result<Summary, Error> {
    let manager = context.manager;
    let console = context.console;
    let mut summary = Summary::default();
    let mut stopping = false;
    loop {
        if context.stopped.load(Ordering::Relaxed) && !stopping {
            manager.stop(console);
            stopping = true;
            summary.signal = true;
        }
        let event = match context.events.blocking_recv() {
            Some(event) => event,
            None => {
                return Err(Error::failed(EXECUTOR_CLOSED));
            }
        };
        if event.console() != Some(console) || event.execution().is_some_and(|id| id != execution) {
            continue;
        }
        let written = match event {
            ExecEvent::Sink(SinkEvent::Columns { columns, .. }) => sinks.start_set(&columns),
            ExecEvent::Sink(SinkEvent::Rows { key, rows, .. }) => sinks.rows(key.index, &rows),
            ExecEvent::Sink(SinkEvent::ResultDone { key, rows, .. }) => {
                sinks.returned(usize::from(numbered) * (key.index + 1), rows)
            }
            ExecEvent::Sink(SinkEvent::Notice { text, .. }) => sinks.notice(&text),
            ExecEvent::StatementFinished {
                key,
                status,
                end,
                fix,
                ..
            } => {
                let index = usize::from(numbered) * (key.index + 1);
                match status {
                    StatementStatus::Success => {
                        if numbered
                            && changes
                                .is_some_and(|flags| flags.get(key.index).copied().unwrap_or(false))
                        {
                            let count = end.as_ref().map_or(0, |end| {
                                end.changed
                                    .unwrap_or(u64::try_from(end.rows).unwrap_or(u64::MAX))
                            });
                            summary.changed_rows = summary.changed_rows.saturating_add(count);
                        }
                        if numbered
                            && !end.is_some_and(|end| end.has_columns)
                            && let Some(changed) = end.and_then(|end| end.changed)
                        {
                            sinks.affected(index, changed)
                        } else {
                            Ok(())
                        }
                    }
                    StatementStatus::Error(message) => {
                        let failure = Failure::new(message, fix);
                        summary.failures.push((index, failure.clone()));
                        if continue_on_error {
                            sinks.failure_line(index, &failure)
                        } else {
                            Ok(())
                        }
                    }
                    other => {
                        let message = format!("The statement did not complete: {other:?}.");
                        summary.failures.push((index, Failure::new(message, fix)));
                        Ok(())
                    }
                }
            }
            ExecEvent::ConfirmClose { .. } => {
                // Batch execution has no transaction that can continue after the
                // process ends. A dropped session rolls back on the server.
                manager.confirm_close(console, true);
                Ok(())
            }
            ExecEvent::ExecutionFinished {
                end, message, fix, ..
            } => {
                summary.end = Some(end);
                summary.run_message = message.map(|message| Failure::new(message, fix));
                return Ok(summary);
            }
            _ => Ok(()),
        };
        if let Err(error) = written
            && summary.fail_output(error)
            && !stopping
        {
            manager.stop(console);
            stopping = true;
        }
    }
}

/// The writers of one invocation: the error stream and the optional result encoder.
/// The encoder drops first: its last flush runs while the output is still non-blocking.
/// Standard output is not seekable. No format of `--output` seeks, so the encoder
/// never calls this method.
struct SeekStdout<W>(W);

impl<W: Write> Write for SeekStdout<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

impl<W: Write> Seek for SeekStdout<W> {
    fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "standard output is not seekable",
        ))
    }
}

struct Sinks<'a> {
    encoder: Option<Encoder<SeekStdout<StdoutSink<'a>>>>,
    errors: ErrorsSink<'a>,
    /// True when at least one result set arrived. Without a set, standard output
    /// stays empty: no format writes its empty form.
    started: bool,
    /// The rows of each statement of a read whose text SQLN writes, such as a DDL.
    kept: Option<Vec<Vec<Row>>>,
    /// The counter of `sqln watch`, which keeps no row.
    collector: Option<watch::Collector>,
}

#[cfg(unix)]
type ErrorsSink<'a> = output::Output<'a>;
#[cfg(not(unix))]
type ErrorsSink<'a> = io::Stderr;

#[cfg(unix)]
type StdoutSink<'a> = BufWriter<output::Output<'a>>;
#[cfg(not(unix))]
type StdoutSink<'a> = BufWriter<io::Stdout>;

impl<'a> Sinks<'a> {
    fn new(
        format: Option<ExportFormat>,
        stopped: &'a AtomicBool,
        stream_stopped: &'a StreamControl,
    ) -> io::Result<Self> {
        #[cfg(unix)]
        let errors = output::Output::new(io::stderr(), stopped, stream_stopped)?;
        #[cfg(not(unix))]
        let errors = io::stderr();
        let encoder = match format {
            Some(format) => Some(Encoder::new(
                SeekStdout(stdout_sink(stopped, stream_stopped)?),
                ExportOptions {
                    format,
                    ..ExportOptions::default()
                },
            )),
            None => None,
        };
        Ok(Self {
            errors,
            encoder,
            started: false,
            kept: None,
            collector: None,
        })
    }

    /// Starts one result set. Without `--output`, the set only counts at its end.
    fn start_set(&mut self, columns: &[String]) -> io::Result<()> {
        self.started = true;
        if let Some(collector) = &mut self.collector {
            collector.start_set(columns);
        }
        match &mut self.encoder {
            Some(encoder) => encoder.start_set(columns),
            None => Ok(()),
        }
    }

    fn rows(&mut self, statement: usize, rows: &[Row]) -> io::Result<()> {
        if let Some(collector) = &mut self.collector {
            collector.rows(rows);
        }
        if let Some(kept) = &mut self.kept {
            if kept.len() <= statement {
                kept.resize_with(statement + 1, Vec::new);
            }
            kept[statement].extend_from_slice(rows);
        }
        match &mut self.encoder {
            Some(encoder) => rows.iter().try_for_each(|row| encoder.row(row.cells())),
            None => Ok(()),
        }
    }

    /// Reports the rows of one set when standard output stays empty.
    /// A zero index marks the closing statement of a transaction, which reports nothing.
    fn returned(&mut self, index: usize, rows: usize) -> io::Result<()> {
        if self.encoder.is_none() && index > 0 {
            writeln!(self.errors, "sqln: [{index}] {rows} rows returned.")
        } else {
            Ok(())
        }
    }

    fn notice(&mut self, text: &str) -> io::Result<()> {
        writeln!(self.errors, "sqln: {}", printable(text))
    }

    fn affected(&mut self, index: usize, changed: u64) -> io::Result<()> {
        writeln!(self.errors, "sqln: [{index}] {changed} rows affected.")
    }

    /// Writes a failure, and the hint of its fix on the next line.
    fn failure_line(&mut self, index: usize, failure: &Failure) -> io::Result<()> {
        writeln!(
            self.errors,
            "sqln: [{index}] {}",
            printable(&failure.message)
        )?;
        match failure.hint() {
            Some(hint) => writeln!(self.errors, "sqln: [{index}] {}", printable(&hint)),
            None => Ok(()),
        }
    }

    /// Ends the last set and sends the waiting bytes. Without a set, the writer
    /// sends nothing, so a script of writes leaves standard output empty.
    fn finish(&mut self) -> io::Result<()> {
        let Some(encoder) = self.encoder.as_mut().filter(|_| self.started) else {
            return Ok(());
        };
        encoder.finish()?;
        for warning in encoder.warnings() {
            writeln!(self.errors, "sqln: {warning}")?;
        }
        Ok(())
    }
}

fn stdout_sink<'a>(
    stopped: &'a AtomicBool,
    stream_stopped: &'a StreamControl,
) -> io::Result<StdoutSink<'a>> {
    #[cfg(unix)]
    return Ok(BufWriter::new(output::Output::new(
        io::stdout(),
        stopped,
        stream_stopped,
    )?));
    #[cfg(not(unix))]
    {
        let _ = (stopped, stream_stopped);
        Ok(BufWriter::new(io::stdout()))
    }
}

struct Signals {
    stopped: Arc<AtomicBool>,
    #[cfg(unix)]
    registrations: Vec<signal_hook::SigId>,
}

impl Signals {
    fn new() -> io::Result<Self> {
        let stopped = Arc::new(AtomicBool::new(false));
        #[cfg(unix)]
        {
            let mut signals = Self {
                stopped,
                registrations: Vec::new(),
            };
            for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
                signals.registrations.push(signal_hook::flag::register(
                    signal,
                    signals.stopped.clone(),
                )?);
            }
            Ok(signals)
        }
        #[cfg(not(unix))]
        {
            Ok(Self { stopped })
        }
    }
}

#[cfg(unix)]
impl Drop for Signals {
    fn drop(&mut self) {
        for id in self.registrations.drain(..) {
            signal_hook::low_level::unregister(id);
        }
    }
}
