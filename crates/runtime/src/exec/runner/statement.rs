//! One statement of a script: its preparation, its execution with the stop and the timeout, and the release of the session.

use super::*;

impl ConsoleTask {
    /// Returns the fix of a statement end. A fix of a read-only refusal depends on its
    /// source: the setting of the connection, the database, or the read policy of an
    /// agent, which the user does not change in the connection.
    pub(super) fn statement_fix(
        &self,
        status: &StatementStatus,
        fix: Option<Fix>,
        agent_read_only: bool,
    ) -> Option<Fix> {
        match (status, fix) {
            (StatementStatus::Timeout, _) => Some(Fix::SqlTimeout),
            (StatementStatus::Error(_), Some(Fix::ReadOnly)) if agent_read_only => None,
            (StatementStatus::Error(_), Some(Fix::ReadOnly))
                if !self.binding.settings().read_only =>
            {
                Some(Fix::ServerReadOnly)
            }
            (StatementStatus::Error(_), fix) => fix,
            _ => None,
        }
    }

    /// Builds the sink of one statement, and adds the row limit, the scan bound, and the
    /// parameters to its text.
    pub(super) async fn prepare_statement(
        &mut self,
        key: StatementKey,
        sql: &str,
        delivery: Delivery,
    ) -> Result<Prepared, ExecError> {
        let Delivery {
            cap,
            export,
            stream,
            timed,
            capture,
            parameters,
            live,
            copy_input,
            ..
        } = delivery;
        if self.settings.mask.is_some()
            && crate::sql::copy_stdio(sql, self.binding.pool.dialect())
                .is_some_and(|copy| copy.direction == crate::sql::CopyDirection::Out)
        {
            return Err(ExecError::new(crate::text::COPY_MASKED));
        }
        let mut sink = ResultSink::new(key, self.events.clone(), self.budget.clone(), cap);
        sink.stream(stream);
        sink.mask(self.settings.mask.clone());
        if let Some(mask) = &self.settings.mask {
            sink.mask_derived(crate::sql::derived_columns(
                sql,
                self.binding.pool.dialect(),
                mask,
            ));
        }
        sink.copy_from(copy_input);
        if live {
            sink.live();
        }
        let time_limit = self.settings.sql_timeout.filter(|_| timed && !live);
        // The row after the cap proves that the result has more rows. An export has no cap.
        let rows = cap.saturating_add(1);
        let limited = (!stream
            && capture.is_none()
            && self.settings.cap_in_sql
            && export.is_none()
            && cap < usize::MAX)
            .then(|| with_row_limit(sql, self.binding.pool.dialect(), rows))
            .flatten();
        // A Kafka read without `SCAN` would examine the whole topic. An export and a batch
        // read everything on purpose, as they also skip the row cap. Only one rewrite runs,
        // so the scan bound is computed only when the row cap added none.
        let scan = self.settings.max_scan;
        let scanned =
            (limited.is_none() && !stream && capture.is_none() && export.is_none() && !live)
                .then(|| {
                    crate::dialect::features(self.binding.pool.dialect()).default_bound(sql, scan)
                })
                .flatten();
        if let Some(capture) = capture {
            sink.capture_to(capture);
        }
        if let Some(export) = export {
            sink.export_to(export);
        }
        if limited.is_some() {
            self.emit(ExecEvent::LimitAdded { key, rows }).await;
        }
        if scanned.is_some() {
            self.emit(ExecEvent::ScanAdded { key, scan }).await;
        }
        let rewritten = limited.or(scanned);
        let text = rewritten.as_deref().unwrap_or(sql);
        let bound = if parameters.is_empty() {
            None
        } else {
            let dialect = self.binding.pool.dialect();
            Some(crate::sql::parameters::bind(text, dialect, &parameters).map_err(ExecError::new)?)
        };
        Ok(Prepared {
            sink,
            sql: rewritten,
            bound,
            time_limit,
            stream,
            live,
        })
    }

    /// Runs one statement, and records its end in the audit log when the connection
    /// has one and the statement has a source. The send does not wait for the file.
    pub(super) async fn run_statement(
        &mut self,
        key: StatementKey,
        lease: &mut Lease,
        sql: &str,
        delivery: Delivery,
        commands: &mut UnboundedReceiver<Command>,
    ) -> (Waited, Option<StopReason>) {
        let source = delivery.audit;
        let started = Instant::now();
        let (waited, reason) = self
            .wait_statement(key, lease, sql, delivery, commands)
            .await;
        if let (Some(source), Some(sink)) = (source, self.settings.audit.as_ref()) {
            let (status, rows) = audit_outcome(&waited, reason);
            sink.record(source, sql, status, rows, started.elapsed());
        }
        (waited, reason)
    }

    /// Waits for one statement, with its time limit and the stop request.
    /// The `run` future stays active after a cancellation, so the session reads the answer.
    async fn wait_statement(
        &mut self,
        key: StatementKey,
        lease: &mut Lease,
        sql: &str,
        delivery: Delivery,
        commands: &mut UnboundedReceiver<Command>,
    ) -> (Waited, Option<StopReason>) {
        let Prepared {
            sink,
            sql: rewritten,
            bound,
            time_limit,
            stream,
            live,
        } = match self.prepare_statement(key, sql, delivery).await {
            Ok(prepared) => prepared,
            Err(error) => {
                let result = Err(error);
                return (
                    Waited::Finished {
                        result,
                        reusable: true,
                    },
                    None,
                );
            }
        };
        // An error in the added clause points to the end of the text of the user.
        let user_end = sql.len();
        let sql = rewritten.as_deref().unwrap_or(sql);
        let stopping = sink.stop_token();
        let session = lease.session();
        let trace = self.trace.as_ref().map(|trace| {
            let mut trace = trace.clone();
            trace.key = Some(key);
            trace.user = true;
            trace
        });
        session.set_trace_context(trace);
        let canceller = session.canceller();
        let stream_stopped = self.stream_stopped.clone().filter(|_| stream);
        if let Some(control) = &stream_stopped {
            control.start(time_limit);
        }
        let cancel = || {
            stopping.cancel();
            if let Some(stopped) = &stream_stopped {
                stopped.stop();
            }
            let canceller = canceller.clone();
            // A continuous statement waits for the stop token and ends by itself.
            tokio::spawn(async move {
                if live {
                    Ok(())
                } else {
                    canceller.cancel().await
                }
            })
        };

        let mut run = if let Some(bound) = &bound {
            session.run_parameters(&bound.sql, &bound.parameters, sink)
        } else {
            session.run(sql, sink)
        };
        let settings = self.settings.clone();
        let mut limit = pin!(sleep(time_limit.unwrap_or(NO_LIMIT)));
        let mut grace = pin!(sleep(NO_LIMIT));
        let mut reason = None;
        let mut asked = false;
        // True after "Keep waiting". The next stop of the user asks again.
        let mut declined = false;
        let mut inbox_open = true;
        let mut request: Option<JoinHandle<Result<(), String>>> = None;

        loop {
            tokio::select! {
                result = &mut run => {
                    let reusable = settle(request, settings.stop_grace).await;
                    let result = result.map_err(|mut error| {
                        error.offset = error.offset.map(|offset| {
                            bound.as_ref().map_or(offset, |bound| bound.source_offset(offset)).min(user_end)
                        });
                        error
                    });
                    return (Waited::Finished { result, reusable }, reason);
                }
                sent = async {
                    // The guard skips this branch without a request.
                    match request.as_mut() {
                        Some(request) => request.await,
                        None => std::future::pending().await,
                    }
                },
                    if request.is_some() =>
                {
                    request = None;
                    // Without the request, the statement has no reason to stop soon.
                    if !matches!(sent, Ok(Ok(()))) {
                        grace.as_mut().reset(tokio::time::Instant::now());
                    }
                }
                () = self.cancellation.cancelled(), if reason.is_none() => {
                    reason = Some(StopReason::User);
                    request = Some(cancel());
                    grace.as_mut().reset(tokio::time::Instant::now() + settings.stop_grace);
                }
                () = &mut limit, if reason.is_none() && time_limit.is_some() => {
                    reason = Some(StopReason::Timeout);
                    request = Some(cancel());
                    grace.as_mut().reset(tokio::time::Instant::now() + settings.stop_grace);
                }
                () = &mut grace, if reason.is_some() && !asked => {
                    if self.transaction == TransactionState::None {
                        return (Waited::Closed, reason);
                    }
                    asked = true;
                    let (console, execution) = (key.console, key.execution);
                    self.emit(ExecEvent::ConfirmClose { console, execution }).await;
                }
                command = commands.recv(), if inbox_open => match command {
                    // An answer counts only after this statement asked: the dialog of
                    // an earlier statement of the console must not close this one.
                    Some(Command::ConfirmClose(true)) if asked => {
                        return (Waited::Closed, reason);
                    }
                    Some(Command::ConfirmClose(false)) if asked => declined = true,
                    Some(Command::ConfirmClose(_)) => {}
                    Some(Command::Stop | Command::Close) | None => {
                        inbox_open = command.is_some();
                        if reason.is_none() {
                            reason = Some(StopReason::User);
                            request = Some(cancel());
                            grace.as_mut().reset(tokio::time::Instant::now() + settings.stop_grace);
                        } else if declined && command.is_some() {
                            declined = false;
                            let (console, execution) = (key.console, key.execution);
                            self.emit(ExecEvent::ConfirmClose { console, execution }).await;
                        }
                    }
                    Some(other) => self.refuse(other).await,
                },
            }
        }
    }

    pub(super) async fn keep_or_release(&mut self, mut lease: Lease) {
        let state = lease.session().transaction_state().await;
        self.observe_transaction(state).await;
        match state {
            TransactionState::None if self.pinned => self.held = Some(lease),
            TransactionState::None => lease.release().await,
            TransactionState::Open | TransactionState::Failed => self.held = Some(lease),
            TransactionState::Unknown => drop(lease),
        }
    }
}

/// How a statement ended, for the audit log, and the rows that it returned or changed.
/// The text of a database error stays out.
fn audit_outcome(waited: &Waited, reason: Option<StopReason>) -> (AuditStatus, Option<u64>) {
    match (waited, reason) {
        (
            Waited::Finished {
                result: Ok(end), ..
            },
            _,
        ) => (
            AuditStatus::Ok,
            end.changed.or_else(|| u64::try_from(end.rows).ok()),
        ),
        (_, Some(_)) => (AuditStatus::Cancelled, None),
        _ => (AuditStatus::Error, None),
    }
}
