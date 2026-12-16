//! The execution of an import. A table tab has no manual transaction, so `transaction`
//! stays `None` here, and a `Stop` without an answer closes the connection. The database
//! then undoes the open work.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::mpsc::UnboundedReceiver;

use super::{
    AuditSource, Command, ConsoleTask, Delivery, ExecEvent, ExecutionEnd, ExecutionId,
    StatementKey, StatementStatus, context, statement_status,
};
use crate::connector::{ExecError, TransactionCommand, TransactionState};
use crate::exec::ImportRequest;
use crate::import::feed::{Feed, LotEnd, Pending};
use crate::import::{BadRow, ImportMode};
use crate::pool::Lease;
use crate::text;

type SharedFeed = Arc<Mutex<Feed>>;

/// The answer of the database to one `INSERT` or one `_bulk`.
enum Sent {
    /// The rows are in the table. `stop` holds a stop request that arrived meanwhile.
    /// `rejected` holds the rows of a `_bulk` that the server refused one by one: their
    /// place in the batch and the reason. The other rows are saved.
    Saved {
        rows: usize,
        stop: bool,
        rejected: Vec<(usize, String)>,
    },
    Refused(String),
    Stopped,
    /// The session is gone.
    Lost,
}

/// Where an import ended.
struct Outcome {
    end: ExecutionEnd,
    message: Option<String>,
}

impl Outcome {
    fn failed(message: String) -> Self {
        Self {
            end: ExecutionEnd::Failed,
            message: Some(message),
        }
    }

    fn stopped() -> Self {
        Self {
            end: ExecutionEnd::Stopped,
            message: None,
        }
    }

    /// A `_bulk` request without an answer. Its documents are not in a transaction, so
    /// the server can have saved a part of them.
    fn unknown_lot(end: ExecutionEnd, rows: &[Pending], reason: Option<&str>) -> Self {
        let (first, last) = lines_of(rows);
        let unknown = text::import_unknown_lot(first, last);
        let message = match reason {
            Some(reason) => format!("{} {unknown}", text::import_bad_lot(first, last, reason)),
            None => unknown,
        };
        Self {
            end,
            message: Some(message),
        }
    }

    fn lost() -> Self {
        Self {
            end: ExecutionEnd::ConnectionClosed,
            message: Some(text::IMPORT_LOST.to_owned()),
        }
    }
}

fn locked(feed: &SharedFeed) -> MutexGuard<'_, Feed> {
    feed.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs a step of the file on a thread that may block.
async fn on_file<T: Send + 'static>(
    feed: &SharedFeed,
    step: impl FnOnce(&mut Feed) -> T + Send + 'static,
) -> Result<T, String> {
    let feed = feed.clone();
    tokio::task::spawn_blocking(move || step(&mut locked(&feed)))
        .await
        .map_err(|_| text::IMPORT_TASK_FAILED.to_owned())
}

/// The first and the last line of a batch.
fn lines_of(rows: &[Pending]) -> (u64, u64) {
    let line = |row: Option<&Pending>| row.map_or(0, |row| row.line);
    (line(rows.first()), line(rows.last()))
}

impl ConsoleTask {
    /// Sends one statement. A lost session leaves `lease` empty.
    async fn send(
        &mut self,
        lease: &mut Option<Lease>,
        key: StatementKey,
        sql: &str,
        rows: usize,
        copy: Option<Arc<[u8]>>,
        commands: &mut UnboundedReceiver<Command>,
    ) -> Sent {
        let Some(active) = lease.as_mut() else {
            return Sent::Lost;
        };
        let delivery = Delivery {
            cap: self.settings.row_cap,
            export: None,
            stream: false,
            timed: false,
            capture: None,
            parameters: Vec::new(),
            live: false,
            audit: Some(AuditSource::Import),
            copy_input: copy.map(crate::sink::CopyInput::Bytes),
        };
        let (waited, reason) = self
            .run_statement(key, active, sql, delivery, commands)
            .await;
        let rejected = active.session().take_rejected();
        if waited.closes_session() {
            *lease = None;
        }
        let (status, end) = statement_status(waited, reason);
        match status {
            StatementStatus::Success => {
                let saved = end.and_then(|end| end.changed).map(usize::try_from);
                Sent::Saved {
                    // MySQL counts 2 for a row that an update changed, and a skipped row counts 0.
                    rows: saved
                        .and_then(Result::ok)
                        .map_or(rows, |changed| changed.min(rows)),
                    stop: reason.is_some(),
                    rejected,
                }
            }
            StatementStatus::Error(message) => Sent::Refused(message),
            StatementStatus::Unknown => Sent::Lost,
            _ => Sent::Stopped,
        }
    }

    /// Sends the rows of a failed batch one by one. It returns the end of the import.
    async fn retry_rows(
        &mut self,
        lease: &mut Option<Lease>,
        feed: &SharedFeed,
        key: &mut StatementKey,
        rows: Vec<Pending>,
        commands: &mut UnboundedReceiver<Command>,
    ) -> Option<Outcome> {
        let mut failed: Vec<BadRow> = Vec::new();
        let mut outcome = None;
        for row in rows {
            let sql = locked(feed).statement(std::slice::from_ref(&row));
            key.index += 1;
            match self.send(lease, *key, &sql, 1, None, commands).await {
                Sent::Saved { rows, stop, .. } => {
                    locked(feed).add_rows(rows);
                    if stop {
                        outcome = Some(Outcome::stopped());
                        break;
                    }
                }
                Sent::Refused(reason) => {
                    failed.push(BadRow {
                        line: row.line,
                        source: row.source,
                        reason,
                    });
                    let guard = locked(feed);
                    if guard.at_limit(failed.len()) {
                        outcome = Some(Outcome::failed(guard.limit_reason()));
                        break;
                    }
                }
                Sent::Stopped => {
                    outcome = Some(Outcome::stopped());
                    break;
                }
                Sent::Lost => {
                    outcome = Some(Outcome::lost());
                    break;
                }
            }
        }
        match on_file(feed, move |feed| feed.log_rows(&failed)).await {
            Ok(Ok(())) => outcome,
            Ok(Err(reason)) | Err(reason) => Some(Outcome::failed(reason)),
        }
    }

    /// Handles the rows of a `_bulk` that the server refused one by one. The log mode
    /// writes them to the log, and the other modes stop with their lines. A refusal at a
    /// place outside the batch names no line, so it stops each mode with the reason of
    /// the server. It returns the end of the import, or `None` to go on.
    async fn on_rejected(
        feed: &SharedFeed,
        mode: ImportMode,
        rows: &[Pending],
        rejected: Vec<(usize, String)>,
    ) -> Option<Outcome> {
        let mut outside = None;
        let mut bad = Vec::new();
        for (place, reason) in rejected {
            match rows.get(place) {
                Some(row) => bad.push(BadRow {
                    line: row.line,
                    source: row.source.clone(),
                    reason,
                }),
                None => {
                    outside.get_or_insert(reason);
                }
            }
        }
        let lot_failed = |reason: &str| {
            let (first, last) = lines_of(rows);
            Some(Outcome::failed(text::import_bad_lot(first, last, reason)))
        };
        if mode != ImportMode::LogErrors {
            return match bad.first() {
                Some(refused) => lot_failed(&text::import_bad_row(refused.line, &refused.reason)),
                None => lot_failed(&outside?),
            };
        }
        let count = bad.len();
        match on_file(feed, move |feed| feed.log_rows(&bad)).await {
            Ok(Ok(())) => {}
            Ok(Err(reason)) | Err(reason) => return Some(Outcome::failed(reason)),
        }
        if let Some(reason) = outside {
            return lot_failed(&reason);
        }
        let guard = locked(feed);
        (count > 0 && guard.at_limit(0)).then(|| Outcome::failed(guard.limit_reason()))
    }

    /// Creates the table of a new table import, inside the transaction when there is one.
    /// It returns the end of the import when the statement does not finish.
    async fn create_table(
        &mut self,
        lease: &mut Option<Lease>,
        sql: &str,
        execution: ExecutionId,
        commands: &mut UnboundedReceiver<Command>,
    ) -> Option<Outcome> {
        let key = StatementKey {
            console: self.console,
            execution,
            index: 0,
        };
        match self.send(lease, key, sql, 0, None, commands).await {
            Sent::Saved { stop, .. } => stop.then_some(Outcome::stopped()),
            Sent::Refused(reason) => Some(Outcome::failed(text::import_create_failed(&reason))),
            Sent::Stopped => Some(Outcome::stopped()),
            Sent::Lost => Some(Outcome::lost()),
        }
    }

    /// Sends the batches of the file. It returns the end of the import.
    async fn send_lots(
        &mut self,
        lease: &mut Option<Lease>,
        feed: &SharedFeed,
        (mode, documents): (ImportMode, bool),
        execution: ExecutionId,
        commands: &mut UnboundedReceiver<Command>,
    ) -> Outcome {
        let console = self.console;
        let mut key = StatementKey {
            console,
            execution,
            index: 0,
        };
        loop {
            if self.stop_is_pending(commands).await {
                return Outcome::stopped();
            }
            let lot = match on_file(feed, Feed::next_lot).await {
                Ok(lot) => lot,
                Err(reason) => return Outcome::failed(reason),
            };
            // A rollback removes all the rows, so they need no trip to the database.
            let useless = mode == ImportMode::AllOrNothing && matches!(lot.end, LotEnd::Stop(_));
            if !lot.rows.is_empty() && !useless {
                // A dialect that copies sends the batch as one `COPY`. A refused batch
                // goes row by row as an `INSERT`, as any other refused batch does.
                let (sql, copy) = {
                    let feed = locked(feed);
                    match feed.copy_batch(&lot.rows) {
                        Some((sql, data)) => (sql, Some(data)),
                        None => (feed.statement(&lot.rows), None),
                    }
                };
                key.index += 1;
                let count = lot.rows.len();
                match self.send(lease, key, &sql, count, copy, commands).await {
                    Sent::Saved {
                        rows,
                        stop,
                        rejected,
                    } => {
                        locked(feed).add_rows(rows);
                        if !rejected.is_empty()
                            && let Some(outcome) =
                                Self::on_rejected(feed, mode, &lot.rows, rejected).await
                        {
                            return outcome;
                        }
                        if stop {
                            return Outcome::stopped();
                        }
                    }
                    // A second request can save the documents of the first one again.
                    Sent::Refused(reason) if documents => {
                        return Outcome::unknown_lot(
                            ExecutionEnd::Failed,
                            &lot.rows,
                            Some(&reason),
                        );
                    }
                    Sent::Lost if documents => {
                        return Outcome::unknown_lot(
                            ExecutionEnd::ConnectionClosed,
                            &lot.rows,
                            None,
                        );
                    }
                    Sent::Stopped if documents => {
                        return Outcome::unknown_lot(ExecutionEnd::Stopped, &lot.rows, None);
                    }
                    Sent::Refused(_) if mode == ImportMode::LogErrors => {
                        let end = self
                            .retry_rows(lease, feed, &mut key, lot.rows, commands)
                            .await;
                        if let Some(outcome) = end {
                            return outcome;
                        }
                    }
                    Sent::Refused(reason) => {
                        let (first, last) = lines_of(&lot.rows);
                        return Outcome::failed(text::import_bad_lot(first, last, &reason));
                    }
                    Sent::Stopped => return Outcome::stopped(),
                    Sent::Lost => return Outcome::lost(),
                }
            }
            match lot.end {
                LotEnd::More => {}
                LotEnd::Done => {
                    return Outcome {
                        end: ExecutionEnd::Completed,
                        message: None,
                    };
                }
                LotEnd::Stop(reason) => return Outcome::failed(reason),
            }
        }
    }

    /// Ends the transaction of an import. It returns the reason of a failed commit.
    /// A failed rollback adds nothing to the first reason, and the session then closes.
    /// A database can end the transaction first: SQLite undoes it after an interrupt.
    async fn end_transaction(lease: &mut Option<Lease>, commit: bool) -> Result<(), ExecError> {
        let Some(active) = lease.as_mut() else {
            return Ok(());
        };
        let session = active.session();
        if commit {
            return session.control(TransactionCommand::Commit).await;
        }
        if session.transaction_state().await != TransactionState::None {
            let _ = session.control(TransactionCommand::Rollback).await;
        }
        Ok(())
    }

    /// Starts the transaction of an atomic import after `CREATE TABLE` on a dialect whose
    /// DDL commits.
    async fn begin_transaction(lease: &mut Option<Lease>) -> Option<Outcome> {
        let Some(active) = lease.as_mut() else {
            return Some(Outcome::lost());
        };
        active
            .session()
            .control(TransactionCommand::Begin)
            .await
            .err()
            .map(|error| Outcome::failed(error.message))
    }

    /// Prepares the session and opens the file.
    async fn open_import(
        &mut self,
        lease: &mut Lease,
        request: ImportRequest,
        begin: bool,
    ) -> Result<(SharedFeed, ImportMode), String> {
        let job = request.job;
        let mode = job.mode;
        let context = context(&self.settings, None, false);
        let session = lease.session();
        session
            .apply_context(&context)
            .await
            .map_err(|error| error.message)?;
        let opened = tokio::task::spawn_blocking(move || Feed::open(job)).await;
        let feed = opened.map_err(|_| text::IMPORT_TASK_FAILED.to_owned())??;
        if begin {
            lease
                .session()
                .control(TransactionCommand::Begin)
                .await
                .map_err(|error| error.message)?;
        }
        Ok((Arc::new(Mutex::new(feed)), mode))
    }

    /// Runs one import from the first batch to the end of its transaction.
    pub(super) async fn run_import(
        &mut self,
        mut request: ImportRequest,
        commands: &mut UnboundedReceiver<Command>,
    ) {
        let execution = request.execution;
        let console = self.console;
        let documents = request.job.target.documents();
        let create = request.job.create.take();
        let atomic = request.job.mode == ImportMode::AllOrNothing;
        let begin_after_create = atomic
            && create.is_some()
            && crate::dialect::features(request.job.target.dialect).ddl_commits();
        self.emit(ExecEvent::Queued { console, execution }).await;
        let Some(mut lease) = self.acquire(execution, commands).await else {
            return;
        };
        self.emit(ExecEvent::Started { console, execution }).await;
        let (feed, mode) = match self
            .open_import(&mut lease, request, atomic && !begin_after_create)
            .await
        {
            Ok(opened) => opened,
            Err(message) => {
                self.finish(execution, ExecutionEnd::Failed, Some(message.into()))
                    .await;
                drop_or_release(lease).await;
                return;
            }
        };
        let mut lease = Some(lease);
        let ended = match create {
            Some(sql) => match self
                .create_table(&mut lease, &sql, execution, commands)
                .await
            {
                Some(outcome) => Some(outcome),
                None if begin_after_create => Self::begin_transaction(&mut lease).await,
                None => None,
            },
            None => None,
        };
        let mut outcome = match ended {
            Some(outcome) => outcome,
            None => {
                self.send_lots(&mut lease, &feed, (mode, documents), execution, commands)
                    .await
            }
        };

        let complete = outcome.end == ExecutionEnd::Completed;
        if atomic {
            if let Err(error) = Self::end_transaction(&mut lease, complete).await {
                outcome = Outcome::failed(error.message);
            }
            if outcome.end != ExecutionEnd::Completed {
                locked(&feed).clear_rows();
            }
        }
        if let Some(lease) = lease {
            drop_or_release(lease).await;
        }
        let closed = on_file(&feed, Feed::close).await;
        if let (Ok(Err(reason)) | Err(reason), None) = (closed, &outcome.message) {
            outcome.message = Some(reason);
        }
        self.finish(execution, outcome.end, outcome.message.map(Into::into))
            .await;
    }
}

/// A table tab has no commit, so a session with an open transaction cannot stay. The
/// close of the connection undoes that transaction.
async fn drop_or_release(mut lease: Lease) {
    match lease.session().transaction_state().await {
        TransactionState::None => lease.release().await,
        _ => drop(lease),
    }
}
