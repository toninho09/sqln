//! Execution signals, and the questions of a close and of the application exit.

use std::time::Duration;

use super::{App, DialogAction, Screen};
use crate::connector::{TransactionCommand, TransactionState};
use crate::console::{AfterTransaction, Signal};
use crate::exec::ConsoleId;
use crate::grid::printable;
use crate::store::config::DEFAULT_BELL_AFTER_SECONDS;
use crate::ui::text;

impl App {
    pub(super) fn on_signal(&mut self, id: ConsoleId, signal: Signal) {
        match signal {
            Signal::ExecutionFinished { schema_changed } => {
                self.note_long_run(id);
                if schema_changed
                    && let Some(connection) =
                        self.console_by_id(id).and_then(|item| item.connection)
                {
                    self.reload_catalog(connection);
                }
                if self
                    .console_by_id(id)
                    .is_some_and(|console| console.closing)
                {
                    self.close_step(id);
                }
            }
            Signal::ConfirmClose => {
                let name = self.console_name(id);
                self.show_dialog(
                    text::TITLE_NO_ANSWER,
                    text::console_question(&name, text::BODY_NO_ANSWER),
                    vec![
                        (text::OPTION_KEEP_WAITING, DialogAction::KeepWaiting(id)),
                        (
                            text::OPTION_CLOSE_CONNECTION,
                            DialogAction::CloseConnection(id),
                        ),
                    ],
                );
            }
            Signal::TransactionChanged => self.on_transaction_changed(id),
            Signal::TransactionFailed(message) => self.on_transaction_failed(id, &message),
            Signal::RowLimitPassed { rows, limit } => {
                let after = AfterTransaction::Stay;
                let rollback = DialogAction::Transaction(id, TransactionCommand::Rollback, after);
                let commit = DialogAction::Transaction(id, TransactionCommand::Commit, after);
                let name = self.console_connection_name(id);
                // The first option is the answer of Esc, and it keeps the database as it was.
                self.show_dialog(
                    text::TITLE_ROW_LIMIT,
                    text::row_limit_passed(&name, rows, limit),
                    vec![
                        (text::OPTION_ROLLBACK, rollback),
                        (text::OPTION_COMMIT, commit),
                    ],
                );
            }
        }
    }

    /// Asks for the bell when the run of a tab took the time of the option.
    pub(super) fn note_long_run(&mut self, id: ConsoleId) {
        let seconds = self
            .config
            .persist
            .as_ref()
            .map_or(DEFAULT_BELL_AFTER_SECONDS, |item| item.bell_after_seconds);
        let long = self
            .tab_run(id)
            .is_some_and(|(_, run)| run.rings_after(Duration::from_secs(seconds)));
        self.view.notice.bell |= seconds > 0 && long;
    }

    /// Returns the name of the connection of a console, without control characters.
    fn console_connection_name(&mut self, id: ConsoleId) -> String {
        let connection = self
            .console_by_id(id)
            .and_then(|console| console.connection);
        connection
            .and_then(|connection| self.connection(connection))
            .map_or_else(String::new, |item| printable(item.plain_name()))
    }

    fn console_name(&mut self, id: ConsoleId) -> String {
        self.console_by_id(id)
            .map_or_else(String::new, |console| console.name.clone())
    }

    fn on_transaction_changed(&mut self, id: ConsoleId) {
        let Some(console) = self.console_by_id(id) else {
            return;
        };
        if console.transaction != TransactionState::None {
            return;
        }
        let Some((command, after)) = console.pending_transaction.take() else {
            return;
        };
        match after {
            AfterTransaction::Close => self.close_step(id),
            AfterTransaction::UseAutocommit => console.manual = false,
            AfterTransaction::Stay => {}
        }
        if command == TransactionCommand::Rollback
            && let Some(job) = self.agent_job_for_transaction(id)
        {
            self.fail_agent_job(&job, text::AGENT_ROW_LIMIT_ROLLED_BACK);
        }
    }

    /// The console stays open. A new attempt needs an explicit action on the same session.
    fn on_transaction_failed(&mut self, id: ConsoleId, message: &str) {
        let Some(console) = self.console_by_id(id) else {
            return;
        };
        let Some((command, after)) = console.pending_transaction.take() else {
            self.status = Some(text::transaction_failed(message));
            return;
        };
        console.closing = false;
        let failure = text::transaction_failed(message);
        // A command that ended the transaction leaves nothing to try again.
        let (title, body, options) = match console.transaction {
            TransactionState::Open | TransactionState::Failed => (
                text::TITLE_TRANSACTION,
                failure,
                vec![
                    (text::OPTION_CANCEL, DialogAction::CancelClose(id)),
                    (
                        text::OPTION_RETRY,
                        DialogAction::Transaction(id, command, after),
                    ),
                ],
            ),
            TransactionState::None => (
                text::TITLE_TRANSACTION_ENDED,
                format!("{failure}\n{}", text::DATABASE_ENDED_TRANSACTION),
                vec![(text::OPTION_CANCEL, DialogAction::CancelClose(id))],
            ),
            TransactionState::Unknown => (
                text::TITLE_UNKNOWN,
                format!("{failure}\n{}", text::BODY_UNKNOWN),
                vec![(text::OPTION_CANCEL, DialogAction::CancelClose(id))],
            ),
        };
        self.show_dialog(title, body, options);
    }

    /// Asks the next question of a close. It runs again after each answer.
    pub(super) fn close_step(&mut self, id: ConsoleId) {
        // The last agent tab of a connected session closes only with a revocation.
        if !self.exiting
            && let Some(session) = self.last_agent_tab(id)
        {
            self.show_dialog(
                text::AGENT_CLOSE_TITLE,
                text::agent_close_body(&self.agent.client(&session)),
                vec![
                    (text::OPTION_CANCEL, DialogAction::Dismiss),
                    (text::AGENT_CLOSE_REVOKE, DialogAction::AgentCloseRevoke(id)),
                ],
            );
            return;
        }
        let Some(console) = self.console_by_id(id) else {
            return;
        };
        let name = console.name.clone();
        if console.is_busy() {
            if console.closing {
                // The stop waits for the database. After "Keep waiting", a new stop
                // asks again whether to close the connection.
                if let Some(index) = self.console_index(id) {
                    self.stop(index);
                }
                return;
            }
            self.show_dialog(
                text::TITLE_RUNNING,
                text::console_question(&name, text::BODY_RUNNING),
                vec![
                    (text::OPTION_CANCEL, DialogAction::CancelClose(id)),
                    (text::OPTION_STOP_CLOSE, DialogAction::StopAndClose(id)),
                ],
            );
            return;
        }
        if console.in_transaction() {
            console.closing = false;
            let after = AfterTransaction::Close;
            let rollback = DialogAction::Transaction(id, TransactionCommand::Rollback, after);
            let commit = DialogAction::Transaction(id, TransactionCommand::Commit, after);
            self.show_dialog(
                text::TITLE_TRANSACTION,
                text::console_question(&name, text::BODY_TRANSACTION_CLOSE),
                vec![
                    (text::OPTION_CANCEL, DialogAction::CancelClose(id)),
                    (text::OPTION_ROLLBACK_CLOSE, rollback),
                    (text::OPTION_COMMIT_CLOSE, commit),
                ],
            );
            return;
        }
        console.closing = false;
        let Some(index) = self.console_index(id) else {
            return;
        };
        if !self.flush_console(index) {
            return;
        }
        if self.exiting {
            self.exit_step();
        } else {
            self.remove_console(id);
        }
    }

    pub(super) fn remove_console(&mut self, id: ConsoleId) {
        self.cancel_agent_console(id);
        self.agent.forget_console(id);
        let Some(index) = self.console_index(id) else {
            return;
        };
        // A hidden console keeps the rule that the application has one console, and no
        // tab appears for it. Without a table or a diagram, the home screen appears.
        let last = self
            .tabs
            .consoles
            .iter()
            .filter(|console| !console.hidden)
            .count()
            == 1;
        let replaced = last && !self.tabs.consoles[index].hidden;
        if replaced {
            self.keep_hidden_console();
        }
        self.save_editor_states(Some(index));
        let console = self.tabs.consoles.remove(index);
        for result in &console.results {
            self.runtime.budget.release(result.table.bytes);
        }
        if let Some(manager) = &mut self.runtime.manager {
            manager.close_console(console.id);
        }
        if self.tabs.active > index || self.tabs.active == self.tabs.consoles.len() {
            self.tabs.active = self.tabs.active.saturating_sub(1);
        }
        if replaced && self.console_on_screen() {
            if !self.tabs.tables.is_empty() {
                self.tabs.screen = Screen::Table(0);
            } else if !self.tabs.diagrams.is_empty() {
                self.tabs.screen = Screen::Diagram(0);
            } else if !self.tabs.compares.is_empty() {
                self.tabs.screen = Screen::Compare(0);
            } else {
                self.focus_navigator();
            }
        }
        // A connected session keeps one agent tab.
        self.ensure_agent_tabs();
        self.refresh_tree_consoles();
    }

    /// Adds the empty console that stays out of the tab row, once.
    fn keep_hidden_console(&mut self) {
        if self.tabs.consoles.iter().any(|console| console.hidden) {
            return;
        }
        let dialect = self.workspace.fallback_dialect;
        let mut console = self.unbound_console(dialect);
        console.hidden = true;
        self.tabs.consoles.push(console);
    }

    /// The exit asks about each console in order, and it applies each answer at once.
    pub(super) fn request_exit(&mut self) {
        self.exiting = true;
        self.exit_step();
    }

    pub(super) fn continue_exit(&mut self) {
        self.exit_step();
    }

    fn exit_step(&mut self) {
        // The question of an export holds rows. The quit goes on after its answer.
        if self.background.exports.asks() {
            return;
        }
        let Some((tab, work)) = self.first_open_work() else {
            if self.flush_all() {
                self.background.exports.end_all();
                self.quit = true;
            }
            return;
        };
        self.show_tab(tab);
        self.ask_about_work(work, DialogAction::CancelExit);
    }

    pub(super) fn on_dialog_action(&mut self, action: DialogAction) {
        match action {
            DialogAction::AiFormRetry => self.ai_form_retry(),
            DialogAction::AiFormSession => self.ai_form_session(),
            DialogAction::AiAllow(id) => self.ai_allow(id),
            DialogAction::AiCancel(id) => self.cancel_ai_id(id),
            DialogAction::AiRetry(id) => self.ai_retry(id),
            DialogAction::AiSession(id) => self.ai_session(id),
            DialogAction::AgentAccess(session, grant) => {
                self.agent_access_decision(&session, grant)
            }
            DialogAction::AgentRevoke(session) => self.agent_revoke(&session),
            DialogAction::AgentDirect(console) => self.allow_agent_direct(console),
            DialogAction::AgentForget(client) => self.agent_forget(&client),
            DialogAction::AgentStopTask(job) => self.stop_agent_task(&job),
            DialogAction::AgentCloseRevoke(console) => {
                if let Some(session) = self.last_agent_tab(console) {
                    self.agent_revoke(&session);
                }
                self.close_step(console);
            }
            DialogAction::AgentRun(job, run) => self.agent_run_decision(&job, run),
            DialogAction::SqlFileCancel => self.pending.sql_file = None,
            DialogAction::SqlFileCopy => {
                self.accept_sql_file(false);
            }
            DialogAction::SqlFileLinked => {
                self.accept_sql_file(true);
            }
            DialogAction::SqlFileRun => {
                if self.accept_sql_file(false) {
                    self.run(super::run_sql::RunTarget::Statements(
                        crate::editor::RunScope::Script,
                    ));
                }
            }
            DialogAction::SqlFileReload(console) => self.reload_external(console),
            DialogAction::SqlFileOverwrite(console) => self.overwrite_external(console),
            DialogAction::SqlFileWriteClose(console) => self.write_close_external(console),
            DialogAction::SqlFileDiscardClose(console) => self.discard_close_external(console),
            DialogAction::Dismiss => {}
            DialogAction::CancelUrlFile => self.cancel_url_file(),
            DialogAction::AllowPlainTls(connection, pool) => self.allow_plain_tls(connection, pool),
            DialogAction::CancelPlainTls => {
                self.status = Some(crate::ui::text::PLAIN_TLS_CANCELED.to_owned());
            }
            DialogAction::CancelClose(id) => {
                self.cancel_save_close(id);
                self.exiting = false;
                if let Some(console) = self.console_by_id(id) {
                    console.closing = false;
                }
            }
            DialogAction::CreateDatabase => self.create_database(),
            DialogAction::DownloadExtension => self.download_extension(),
            DialogAction::CopyUrl => self.copy_url_file(false),
            DialogAction::CopyUrlConfirmed => self.copy_url_file(true),
            DialogAction::CreateFormFile => self.create_form_file(),
            DialogAction::StopAndClose(id) => {
                if let Some(index) = self.console_index(id) {
                    self.tabs.consoles[index].closing = true;
                    self.stop(index);
                }
            }
            DialogAction::Transaction(id, command, after) => {
                let Some(console) = self.console_by_id(id) else {
                    return;
                };
                console.pending_transaction = Some((command, after));
                if after == AfterTransaction::Close {
                    console.closing = true;
                }
                if let Some(manager) = &self.runtime.manager {
                    manager.transaction(id, command);
                }
            }
            DialogAction::KeepWaiting(id) => self.confirm_close(id, false),
            DialogAction::CloseConnection(id) => self.confirm_close(id, true),
            DialogAction::RunAnyway(id, target) => {
                if let Some(index) = self.console_index(id) {
                    self.tabs.consoles[index].set_transaction(TransactionState::None);
                    self.start_run(index, target);
                }
            }
            DialogAction::RunConfirmed(id, target) => {
                if let Some(index) = self.console_index(id) {
                    self.run_confirmed(index, target);
                }
            }
            DialogAction::TransferRunNow(index) => self.run_transfer_now(index),
            DialogAction::AutoRefresh(seconds) => self.choose_auto_refresh(seconds),
            DialogAction::RemoveConnection(connection) => self.remove_connection(connection),
            DialogAction::Ungroup(folder) => self.ungroup(&folder),
            DialogAction::CreateProject => self.create_project(),
            DialogAction::ReloadConfig => self.reload_config(),
            DialogAction::IgnoreConfigChange => self.ignore_config_change(),
            DialogAction::DiscardAndClose(id) => {
                if let Some(console) = self.console_by_id(id) {
                    console.discard_text = true;
                }
                self.close_step(id);
            }
            DialogAction::DeleteScript(scope, id) => self.delete_script(scope, &id),
            DialogAction::Associate(console, connection) => self.associate(console, connection),
            DialogAction::DeletePassword(identity) => self.delete_password(identity),
            DialogAction::ExportReplace => self.start_export(true),
            DialogAction::ImportConfirmed => self.start_import(),
            DialogAction::ApplyEdits(id) => self.apply_edits(id),
            DialogAction::ReviewEdits(id) => {
                if let Some(index) = self.tabs.tables.iter().position(|tab| tab.id == id) {
                    self.select_table(index);
                    self.review_edits();
                }
            }
            DialogAction::DiscardEdits(id) => self.discard_edits(id),
            DialogAction::CancelEdits(id) => self.cancel_edits(id),
            DialogAction::SessionSignal(id, signal, session) => {
                self.send_session_signal(id, signal, session);
            }
            DialogAction::CloseTabAfterExport(id) => {
                self.close_after_export(id);
                if self.exiting {
                    self.exit_step();
                }
            }
            DialogAction::CancelExit => self.exiting = false,
            DialogAction::ExportKeep(id) => self.keep_export(id),
            DialogAction::ExportReplacePart(id) => self.replace_with_export(id),
            DialogAction::ExportDelete(id) => self.delete_export(id),
            action @ (DialogAction::AuthCancel(_)
            | DialogAction::AuthConfirm(_)
            | DialogAction::AuthRetry(_)
            | DialogAction::AuthSession(_)
            | DialogAction::AuthPlain(_)
            | DialogAction::AuthMigrate(_)
            | DialogAction::AuthRemovePlain(_)) => self.auth_dialog(action),
        }
    }

    fn confirm_close(&self, id: ConsoleId, close: bool) {
        if let Some(manager) = &self.runtime.manager {
            manager.confirm_close(id, close);
        }
    }
}
