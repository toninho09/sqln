//! Running SQL: runs, explanations, plans, formats, stops, and transactions.

use super::guard::short;
use super::{App, DialogAction, Overlay};
use crate::connector::{TransactionCommand, TransactionState};
use crate::console::{AfterTransaction, Focus, Phase};
use crate::editor::{FormatOutcome, RunPlan, RunRefusal, RunScope};
use crate::exec::{ConnectionId, ConsoleId, RunOptions};
use crate::grid::printable;
use crate::input::Action;
use crate::plan::Explain;
use crate::sql::{first_keyword, is_plain_read};
use crate::ui::text;
use crate::ui::wrap::WrappedText;

/// What a run starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RunTarget {
    Statements(RunScope),
    /// The plan of one statement. With `analyze`, the database also runs it.
    Plan {
        analyze: bool,
    },
}

/// A run that waits for a session to read the dialect of the server, such as the MySQL
/// mode `NO_BACKSLASH_ESCAPES`. The split and the checks of its text need that dialect.
pub(super) struct DialectWait {
    pub(super) connection: ConnectionId,
    pub(super) console: ConsoleId,
    target: RunTarget,
    ask: bool,
    /// The text, cursor, and selection of the run. A change during the wait cancels the
    /// run, so the statement that runs is the one that the user chose.
    point: RunPoint,
}

/// The revision of the text, the cursor, and the selection of an editor.
type RunPoint = (u64, edtui::Index2, Option<(edtui::Index2, edtui::Index2)>);

fn run_point(editor: &crate::editor::SqlEditor) -> RunPoint {
    (editor.revision(), editor.cursor(), editor.selection_range())
}

/// A statement that the interface wrote, with the text of the refusal of a statement
/// that needs a question.
pub(super) struct Written {
    pub(super) statement: String,
    pub(super) ordinal: usize,
    pub(super) parameters: Vec<crate::sql::parameters::Parameter>,
    pub(super) question: fn(&str) -> String,
}

impl App {
    pub(super) fn run(&mut self, target: RunTarget) {
        self.pending.copy_file.forget();
        let console = self.console();
        if console.connection.is_none() {
            if console.file.is_some() {
                // A script without a connection needs a choice before it runs.
                self.start_association();
            } else {
                self.status = Some(text::NO_CONNECTION.to_owned());
            }
            return;
        }
        if self.config_blocked() {
            return;
        }
        let console = self.console();
        if console.is_busy() {
            self.status = Some(text::EXECUTION_ACTIVE.to_owned());
            return;
        }
        if console.transaction == TransactionState::Unknown {
            let id = console.id;
            self.show_dialog(
                text::TITLE_UNKNOWN,
                text::BODY_UNKNOWN.to_owned(),
                vec![
                    (text::OPTION_CANCEL, DialogAction::Dismiss),
                    (text::OPTION_CONTINUE, DialogAction::RunAnyway(id, target)),
                ],
            );
            return;
        }
        self.start_run(self.tabs.active, target);
    }

    pub(super) fn start_run(&mut self, index: usize, target: RunTarget) {
        self.plan_and_run(index, target, true);
    }

    /// Runs after the answer to the question of `run_question`.
    pub(super) fn run_confirmed(&mut self, index: usize, target: RunTarget) {
        self.plan_and_run(index, target, false);
    }

    /// Runs the expression of a Prometheus or a Loki result again with the texts of its
    /// range bar. The new result replaces the tab of the same number. The editor and its
    /// marks do not change.
    pub(super) fn run_range(&mut self, index: usize, statement: String) {
        let console = &self.tabs.consoles[index];
        let Some(result) = console.results.get(console.active) else {
            return;
        };
        let ordinal = result.number.saturating_sub(1);
        self.run_expression(index, statement, ordinal);
    }

    /// Runs one PromQL or LogQL expression that the interface wrote, outside the editor.
    /// The result takes the tab of number `ordinal + 1`, and the editor and its marks do
    /// not change. It returns false when it refuses, with the reason in the status line.
    pub(super) fn run_expression(
        &mut self,
        index: usize,
        statement: String,
        ordinal: usize,
    ) -> bool {
        let Some(connection) = self.written_target(index) else {
            return false;
        };
        // The refusal names the language of the console, whether the text is not an
        // expression or it writes.
        let range = self
            .dialect_of(connection)
            .and_then(|dialect| crate::dialect::features(dialect).time_range());
        let (expression, refused) = match range {
            Some(range) => (range.is_expression(&statement), range.read_only_text()),
            None => (false, text::PROMETHEUS_RANGE_READ_ONLY),
        };
        if !expression {
            self.status = Some(refused.to_owned());
            return false;
        }
        let written = Written {
            statement,
            ordinal,
            parameters: Vec::new(),
            question: text::range_needs_question,
        };
        self.run_written(index, written)
    }

    /// Returns the connection of the console of `index` when a statement that the
    /// interface wrote can run now: the configuration is not blocked and no execution is
    /// in progress. It returns `None` when it refuses, with the reason in the status line.
    fn written_target(&mut self, index: usize) -> Option<ConnectionId> {
        let connection = self.tabs.consoles[index].connection?;
        if self.config_blocked() {
            return None;
        }
        let console = &self.tabs.consoles[index];
        if console.is_busy() {
            self.status = Some(text::EXECUTION_ACTIVE.to_owned());
            return None;
        }
        Some(connection)
    }

    /// Runs one statement that the interface wrote, outside the editor. The result takes
    /// the tab of number `ordinal + 1`, and the editor and its marks do not change. It
    /// returns false when it refuses, with the reason in the status line.
    pub(super) fn run_written(&mut self, index: usize, written: Written) -> bool {
        let Some(connection) = self.written_target(index) else {
            return false;
        };
        let console = &self.tabs.consoles[index];
        let plan = RunPlan {
            statements: vec![written.statement],
            ordinals: vec![written.ordinal],
            ..RunPlan::default()
        };
        // The statement runs at once, so a statement that needs a question goes back to
        // the console with the reason.
        if let Some(warning) = self.run_warning(connection, &plan) {
            self.status = Some((written.question)(&warning));
            return false;
        }
        if console.run_blocked(&plan, false, &self.runtime.budget) {
            self.status = Some(text::RUN_BUDGET_FULL.to_owned());
            return false;
        }
        let manual = console.manual && !self.agent.owns(console.id);
        let options = RunOptions {
            manual: manual && self.has_transactions(connection),
            schema: console.schema.clone(),
            only_schema: false,
            row_cap: None,
            export: None,
            stream: false,
            continue_on_error: false,
            hold_transaction: false,
            untimed: false,
            parameters: written.parameters,
            live: false,
            skip_audit: false,
            copy_input: None,
            row_limit: None,
            row_limit_unattended: false,
        };
        let revision = console.editor.revision();
        let console = console.id;
        self.authorize(
            connection,
            super::auth::Use::Run {
                console,
                connection,
                plan,
                options,
                revision,
                explain: None,
            },
        );
        true
    }

    /// Returns the plan that a target asks for. A plan needs a source with plans and one
    /// statement, and the error is the reason for the status line.
    pub(super) fn explain_of(
        &self,
        connection: ConnectionId,
        target: RunTarget,
        plan: &RunPlan,
    ) -> Result<Option<Explain>, &'static str> {
        let RunTarget::Plan { analyze } = target else {
            return Ok(None);
        };
        let dialect = self.connection(connection).map(|item| item.dialect);
        let explain = dialect.and_then(|dialect| Explain::new(dialect, analyze));
        let Some(explain) = explain else {
            // The source has a plan, but it cannot run the statement in it.
            let no_analyze = analyze && dialect.and_then(|d| Explain::new(d, false)).is_some();
            return Err(if no_analyze {
                text::PLAN_ANALYZE_REFUSED
            } else {
                text::PLAN_REFUSED
            });
        };
        match plan.statements.as_slice() {
            [statement]
                if first_keyword(statement, explain.dialect)
                    .is_some_and(|word| word.eq_ignore_ascii_case("EXPLAIN")) =>
            {
                Err(text::PLAN_HAS_EXPLAIN)
            }
            [_] => Ok(Some(explain)),
            _ => Err(text::PLAN_ONE_STATEMENT),
        }
    }

    /// Returns the question before a run. A plan does not run its statement, so it needs
    /// no question. A real run of a statement that can write always asks.
    pub(super) fn run_question(
        &self,
        connection: ConnectionId,
        target: RunTarget,
        plan: &RunPlan,
    ) -> Option<String> {
        if target == (RunTarget::Plan { analyze: false }) {
            return None;
        }
        let warning = self.run_warning(connection, plan);
        if target == RunTarget::Statements(RunScope::Subquery) {
            return Some(text::subquery_question(
                plan.rows[0] + 1,
                &short(&plan.statements[0]),
                warning.as_deref(),
            ));
        }
        let dialect = self.connection(connection)?.dialect;
        let statement = plan.statements.first()?;
        let writes = matches!(target, RunTarget::Plan { .. })
            && !is_plain_read(statement, dialect)
            && !self.is_read_only(connection);
        if !writes {
            return warning;
        }
        let details = warning.unwrap_or_else(|| short(statement));
        Some(format!("{}\n\n{details}", text::PLAN_ANALYZE_RUNS))
    }

    pub(super) fn plan_and_run(&mut self, index: usize, target: RunTarget, ask: bool) {
        if let Some(connection) = self.tabs.consoles[index].connection
            && !self.dialect_known(connection)
        {
            let console = &self.tabs.consoles[index];
            let wait = DialectWait {
                connection,
                console: console.id,
                target,
                ask,
                point: run_point(&console.editor),
            };
            self.authorize(
                connection,
                super::auth::Use::Dialect {
                    connection,
                    wait: Some(wait),
                },
            );
            return;
        }
        let scope = match target {
            RunTarget::Statements(scope) => scope,
            RunTarget::Plan { .. } => RunScope::Default,
        };
        let console = &mut self.tabs.consoles[index];
        match console.editor.plan_run(scope) {
            Ok(plan) => {
                let Some(connection) = console.connection else {
                    return;
                };
                let dialect = self.tabs.consoles[index].editor.dialect();
                let full_text = self.tabs.consoles[index].editor.text();
                self.tabs.consoles[index]
                    .parameters
                    .update_names(crate::sql::parameters::names(&full_text, dialect));
                let parameters = match self.tabs.consoles[index]
                    .parameters
                    .values(&plan.statements, dialect)
                {
                    Ok(parameters) => parameters,
                    Err(reason) => {
                        self.workspace.navigator_focused = false;
                        self.tabs.consoles[index].focus = Focus::Parameters;
                        self.status = Some(reason);
                        return;
                    }
                };
                if !parameters.is_empty()
                    && !self
                        .connection(connection)
                        .is_some_and(|item| item.capabilities.parameters)
                {
                    self.status =
                        Some("This connector does not support query parameters.".to_owned());
                    return;
                }
                let explain = match self.explain_of(connection, target, &plan) {
                    Ok(explain) => explain,
                    Err(reason) => {
                        self.status = Some(reason.to_owned());
                        return;
                    }
                };
                if self.tabs.consoles[index].run_blocked(
                    &plan,
                    explain.is_some(),
                    &self.runtime.budget,
                ) {
                    self.status = Some(text::RUN_BUDGET_FULL.to_owned());
                    return;
                }
                if ask && let Some(body) = self.run_question(connection, target, &plan) {
                    let id = self.tabs.consoles[index].id;
                    self.show_dialog(
                        text::TITLE_CONFIRM_RUN,
                        body,
                        vec![
                            (text::OPTION_CANCEL, DialogAction::Dismiss),
                            (text::OPTION_RUN, DialogAction::RunConfirmed(id, target)),
                        ],
                    );
                    return;
                }
                // The file of a COPY comes last: a refusal above does not ask for it.
                if self.copy_waits_for_file(index, &plan, target) {
                    return;
                }
                let console = &self.tabs.consoles[index];
                // An agent tab runs in Auto mode: an open transaction would block the agent.
                let manual = console.manual && !self.agent.owns(console.id);
                let schema = console.schema.clone();
                // A console can keep its manual mode when it moves to another source.
                let options = RunOptions {
                    manual: manual && self.has_transactions(connection),
                    schema,
                    only_schema: false,
                    row_cap: None,
                    export: None,
                    stream: false,
                    continue_on_error: false,
                    hold_transaction: false,
                    untimed: false,
                    parameters,
                    live: true,
                    skip_audit: false,
                    copy_input: self.pending.copy_file.take(console.id),
                    row_limit: self.production_row_limit(connection, &plan, manual),
                    row_limit_unattended: false,
                };
                let console = &self.tabs.consoles[index];
                let revision = console.editor.revision();
                let console = console.id;
                self.authorize(
                    connection,
                    super::auth::Use::Run {
                        console,
                        connection,
                        plan,
                        options,
                        revision,
                        explain,
                    },
                );
            }
            Err(RunRefusal::CursorOutside) => {
                self.status = Some(text::CURSOR_OUTSIDE.to_owned());
            }
            Err(RunRefusal::NoStatement) => self.status = Some(text::NO_STATEMENT.to_owned()),
            Err(RunRefusal::NoSubquery) => self.status = Some(text::NO_SUBQUERY.to_owned()),
        }
    }

    pub(super) fn show_sql_diagnostics(&mut self) {
        if !self.command_available(Action::SqlDiagnostics) {
            let message =
                if !self.console_on_screen() || self.console().editor.dialect().is_command_line() {
                    text::SYNTAX_UNAVAILABLE
                } else if self.console().editor.syntax_report().is_some() {
                    text::SYNTAX_CLEAN
                } else {
                    text::SYNTAX_WAITING
                };
            self.status = Some(message.into());
            return;
        }
        let Some(report) = self.console().editor.syntax_report() else {
            return;
        };
        let contents = text::syntax_details(report);
        self.console_mut().editor.close_suggestions();
        self.modals.overlay = Some(Overlay {
            _analysis_memory: None,
            _ai_memory: None,
            title: text::SYNTAX_TITLE.into(),
            contents: WrappedText::new(contents),
            footer: "Esc close | Up/Down scroll | Ctrl+C copy".into(),
            scroll: 0,
            dragging: false,
            other: None,
            showing_json: false,
            row: None,
            edit: None,
            open: None,
        });
    }

    pub(super) fn format_console(&mut self) {
        if !self.command_available(Action::FormatSql) {
            return;
        }
        let message = match self.console_mut().editor.format_sql() {
            Ok(FormatOutcome::Changed) => return,
            Ok(FormatOutcome::Unchanged) => text::FORMAT_UNCHANGED,
            Ok(FormatOutcome::Refused) => text::FORMAT_REFUSED,
            Err(RunRefusal::CursorOutside) => text::CURSOR_OUTSIDE,
            Err(RunRefusal::NoStatement) => text::NO_STATEMENT,
            Err(RunRefusal::NoSubquery) => text::NO_SUBQUERY,
        };
        self.status = Some(message.to_owned());
    }

    pub(super) fn comment_console(&mut self) {
        if self.command_available(Action::ToggleComment) {
            self.console_mut().editor.toggle_comment();
        }
    }

    pub(super) fn stop(&mut self, index: usize) -> bool {
        let id = self.tabs.consoles[index].id;
        if self.cancel_ai_explanation(id) {
            return true;
        }
        if self.cancel_agent_console(id) {
            if self.tabs.consoles[index].closing && !self.tabs.consoles[index].is_busy() {
                self.close_step(id);
            }
            return true;
        }
        if self.stop_export(id) {
            return true;
        }
        if self.cancel_auth_console(id) || self.cancel_dialect_wait(id) {
            if self.tabs.consoles[index].closing {
                self.close_step(id);
            }
            return true;
        }
        let console = &mut self.tabs.consoles[index];
        if console.is_busy()
            && let Some(manager) = &self.runtime.manager
        {
            manager.stop(console.id);
            console.phase = Phase::Stopping;
            return true;
        }
        false
    }

    /// Returns false until a session of the connection reads the part of the dialect that
    /// the server gives.
    pub(super) fn dialect_known(&self, connection: ConnectionId) -> bool {
        self.runtime
            .manager
            .as_ref()
            .is_none_or(|manager| manager.dialect_known(connection))
    }

    /// Opens a session that reads the dialect of the server. The console of the run waits
    /// until the answer.
    pub(super) fn start_dialect_read(
        &mut self,
        connection: ConnectionId,
        wait: Option<DialectWait>,
    ) {
        if let Some(wait) = wait {
            let Some(console) = self
                .console_by_id(wait.console)
                .filter(|console| console.connection == Some(connection))
            else {
                self.status = Some(text::DIALECT_READ_OTHER_CONNECTION.to_owned());
                return;
            };
            console.phase = Phase::Waiting;
            self.pending
                .dialects
                .retain(|item| item.console != wait.console);
            self.pending.dialects.push(wait);
            self.status = Some(text::DIALECT_READING.to_owned());
        }
        if let Some(manager) = &self.runtime.manager {
            manager.read_dialect(connection);
        }
    }

    /// Takes the dialect that the new session read, then plans and checks each run that
    /// waited for it.
    pub(super) fn on_dialect_read(
        &mut self,
        connection: ConnectionId,
        result: &Result<(), String>,
    ) {
        self.sync_dialect(connection);
        let known = self.dialect_known(connection);
        let (waits, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pending.dialects)
            .into_iter()
            .partition(|wait| wait.connection == connection);
        self.pending.dialects = kept;
        for wait in waits {
            let Some(index) = self.console_index(wait.console).filter(|index| {
                let console = &self.tabs.consoles[*index];
                console.connection == Some(connection) && console.phase == Phase::Waiting
            }) else {
                continue;
            };
            let console = &mut self.tabs.consoles[index];
            console.phase = Phase::Idle;
            match result {
                // A read that did not give the mode would start the wait again.
                Ok(()) if !known => {
                    self.status = Some(text::DIALECT_NOT_READ.to_owned());
                }
                Ok(()) if run_point(&console.editor) == wait.point => {
                    self.plan_and_run(index, wait.target, wait.ask);
                }
                Ok(()) => self.status = Some(text::DIALECT_READ_MOVED.to_owned()),
                Err(_) => {}
            }
        }
        match result {
            Ok(()) => {
                self.pending
                    .dialect_failures
                    .retain(|(item, _)| *item != connection);
            }
            Err(reason) => {
                let reason = printable(reason);
                self.status = Some(text::dialect_read_failed(&reason));
                // The next agent request of the connection gets the reason.
                self.pending
                    .dialect_failures
                    .retain(|(item, _)| *item != connection);
                self.pending.dialect_failures.push((connection, reason));
            }
        }
    }

    /// Stops the wait of a run for the dialect of the server. Returns false when the
    /// console has no such wait.
    fn cancel_dialect_wait(&mut self, console: ConsoleId) -> bool {
        let count = self.pending.dialects.len();
        self.pending.dialects.retain(|wait| wait.console != console);
        if self.pending.dialects.len() == count {
            return false;
        }
        if let Some(console) = self.console_by_id(console) {
            console.phase = Phase::Idle;
        }
        true
    }

    pub(super) fn transaction(&mut self, command: TransactionCommand) {
        let console = self.console();
        if console.is_busy() {
            self.status = Some(text::EXECUTION_ACTIVE.to_owned());
            return;
        }
        if !console.in_transaction() {
            self.status = Some(text::NO_TRANSACTION.to_owned());
            return;
        }
        if let Some(manager) = &self.runtime.manager {
            manager.transaction(console.id, command);
        }
    }

    pub(super) fn toggle_mode(&mut self) {
        let console = self.console_mut();
        if console.is_busy() {
            self.status = Some(text::EXECUTION_ACTIVE.to_owned());
            return;
        }
        if !console.manual {
            console.manual = true;
            return;
        }
        if !console.in_transaction() {
            console.manual = false;
            return;
        }
        let id = console.id;
        let after = AfterTransaction::UseAutocommit;
        let rollback = DialogAction::Transaction(id, TransactionCommand::Rollback, after);
        let commit = DialogAction::Transaction(id, TransactionCommand::Commit, after);
        self.show_dialog(
            text::TITLE_TRANSACTION,
            text::BODY_TRANSACTION_MODE.to_owned(),
            vec![
                (text::OPTION_CANCEL, DialogAction::Dismiss),
                (text::OPTION_ROLLBACK_AUTO, rollback),
                (text::OPTION_COMMIT_AUTO, commit),
            ],
        );
    }
}
