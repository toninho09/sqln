//! The admission of a script: the session lease, the refusal of a command that arrives during a run, and the statements that do not run.

use super::*;

impl ConsoleTask {
    pub(super) async fn acquire(
        &mut self,
        execution: ExecutionId,
        commands: &mut UnboundedReceiver<Command>,
    ) -> Option<Lease> {
        if let Some(mut lease) = self.held.take() {
            lease.session().set_trace_context(self.trace.clone());
            return Some(lease);
        }
        let pool = self.binding.pool.clone();
        let mut acquire = pin!(pool.acquire_traced(self.trace.clone()));
        loop {
            tokio::select! {
                () = self.cancellation.cancelled() => {
                    self.finish(execution, ExecutionEnd::CanceledBeforeStart, None).await;
                    return None;
                }
                result = &mut acquire => match result {
                    Ok(lease) => return Some(lease),
                    Err(error) => {
                        if let Some(refusal) = self.binding.refusal(&error) {
                            self.emit(refusal).await;
                        }
                        self.finish(execution, ExecutionEnd::Failed, Some(error.into())).await;
                        return None;
                    }
                },
                command = commands.recv() => match command {
                    None | Some(Command::Stop | Command::Close) => {
                        self.finish(execution, ExecutionEnd::CanceledBeforeStart, None).await;
                        return None;
                    }
                    Some(other) => self.refuse(other).await,
                },
            }
        }
    }

    /// Refuses a run that cannot start, and applies the limits of an agent run.
    /// Returns `None` after it reports the refusal.
    pub(super) async fn admit(
        &mut self,
        execution: ExecutionId,
        statements: &[String],
        live: bool,
        agent: Option<AgentRun>,
    ) -> Option<Admission> {
        if let Some(message) = continuous_refusal(statements, self.binding.pool.dialect(), live) {
            self.finish(execution, ExecutionEnd::Refused, Some(message.into()))
                .await;
            return None;
        }
        let Some(agent) = agent else {
            return Some(Admission {
                _hold: None,
                agent_run: false,
                agent_read_only: false,
            });
        };
        let hold = match agent.reservation {
            Ok(hold) => hold,
            Err(error) => {
                self.finish(execution, ExecutionEnd::Refused, Some(error.message.into()))
                    .await;
                return None;
            }
        };
        self.cancellation = agent.cancel;
        if self.held.is_some() || self.transaction != TransactionState::None {
            self.finish(
                execution,
                ExecutionEnd::Refused,
                Some(
                    "An agent cannot use an open or unknown transaction. Use its own console."
                        .into(),
                ),
            )
            .await;
            return None;
        }
        // The application validates agent SQL on a blocking worker before it queues the run.
        // Full access removes only this agent restriction, never the connection's own.
        self.settings.read_only |= agent.read_only;
        Some(Admission {
            _hold: Some(hold),
            agent_run: true,
            agent_read_only: agent.read_only,
        })
    }

    /// Reads the waiting commands. Each console accepts only one execution.
    pub(super) async fn stop_is_pending(
        &mut self,
        commands: &mut UnboundedReceiver<Command>,
    ) -> bool {
        let mut stop = self.cancellation.is_cancelled();
        while let Ok(command) = commands.try_recv() {
            match command {
                Command::Stop | Command::Close => stop = true,
                other => self.refuse(other).await,
            }
        }
        stop
    }

    pub(super) async fn refuse(&mut self, command: Command) {
        let console = self.console;
        match command {
            Command::Run(request) => {
                let message = "The console already has an execution.".to_owned();
                let execution = request.execution;
                self.finish(execution, ExecutionEnd::Refused, Some(message.into()))
                    .await;
            }
            Command::Edit { execution, .. } => {
                self.finish(
                    execution,
                    ExecutionEnd::Refused,
                    Some(crate::text::TABLE_BUSY.into()),
                )
                .await;
            }
            Command::Import(request) => {
                let message = "The console already has an execution.".to_owned();
                self.finish(
                    request.execution,
                    ExecutionEnd::Refused,
                    Some(message.into()),
                )
                .await;
            }
            Command::Transaction(..) => {
                let message = "The console has an execution in progress.".to_owned();
                let state = self.transaction;
                self.emit(ExecEvent::TransactionFailed {
                    console,
                    message,
                    state,
                })
                .await;
            }
            // The execution keeps the pool and the dialect that it started with.
            Command::Rebind(binding) => self.rebind = Some(binding),
            Command::Stop | Command::ConfirmClose(_) | Command::Close => {}
        }
    }

    pub(super) async fn emit_not_executed(&mut self, key: StatementKey) {
        let status = StatementStatus::NotExecuted;
        self.emit(ExecEvent::StatementFinished {
            key,
            status,
            end: None,
            error_offset: None,
            fix: None,
        })
        .await;
    }
}
