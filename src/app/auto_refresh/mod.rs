//! The auto-refresh of the tab on screen: a console repeats its last run, and a table
//! tab reads its page again.

use std::time::{Duration, Instant};

mod rules;

use self::rules::INTERVALS;
use super::App;
use crate::app::DialogAction;
use crate::console::AutoRefresh;
use crate::editor::RunPlan;
use crate::exec::{ExecEvent, ExecutionEnd, ExecutionId, RunOptions};
use crate::ui::text;

/// Returns true at the moment of a repetition, and moves the next one. A blocked tab
/// skips the moment, so a run longer than the interval leaves a pause before the next
/// run, and the main loop does not wake for the old moment.
fn take_moment(refresh: &mut Option<AutoRefresh>, now: Instant) -> bool {
    match refresh {
        Some(auto) if auto.due(now) => {
            auto.spent(now);
            true
        }
        _ => false,
    }
}

impl App {
    /// True when the tab on screen accepts an auto-refresh choice.
    pub(super) fn auto_refresh_available(&self) -> bool {
        if self.console_on_screen() {
            self.console().connection.is_some()
        } else {
            self.table_index().is_some()
        }
    }

    /// Opens the dialog that arms or disarms the auto-refresh of the tab on screen.
    pub(super) fn open_auto_refresh(&mut self) {
        let current = self.auto_seconds();
        // The first option keeps the current interval, so `Esc` changes nothing.
        let options: Vec<_> = std::iter::once((text::OPTION_CANCEL, DialogAction::Dismiss))
            .chain(INTERVALS.iter().map(|seconds| {
                (
                    text::auto_refresh_choice(*seconds),
                    DialogAction::AutoRefresh(*seconds),
                )
            }))
            .collect();
        self.show_dialog(
            text::AUTO_REFRESH_TITLE,
            text::auto_refresh_body(current),
            options,
        );
    }

    /// The interval of the tab on screen, or `None` when it is off.
    fn auto_seconds(&self) -> Option<u64> {
        let every = if self.console_on_screen() {
            self.console().auto_refresh.as_ref().map(|auto| auto.every)
        } else {
            self.table()
                .and_then(|tab| tab.auto_refresh.as_ref().map(|auto| auto.every))
        }?;
        Some(every.as_secs())
    }

    /// Applies the answer of the dialog to the tab on screen.
    pub(super) fn choose_auto_refresh(&mut self, seconds: Option<u64>) {
        let now = Instant::now();
        if self.console_on_screen() {
            let index = self.tabs.active;
            match seconds {
                None => self.tabs.consoles[index].auto_refresh = None,
                Some(seconds) => {
                    let console = &self.tabs.consoles[index];
                    let dialect = console.connection.and_then(|id| self.dialect_of(id));
                    let refusal = match (console.auto_snapshot.as_deref(), dialect) {
                        (None, _) => Some(text::AUTO_REFRESH_NEEDS_RUN),
                        (Some(_), None) => return,
                        (last_run, Some(dialect)) => rules::console_refusal(last_run, dialect)
                            .or_else(|| self.transaction_refusal(index)),
                    };
                    if let Some(reason) = refusal {
                        self.status = Some(reason.to_owned());
                        return;
                    }
                    self.tabs.consoles[index].auto_refresh =
                        Some(AutoRefresh::new(Duration::from_secs(seconds), now));
                }
            }
            return;
        }
        let Some(tab) = self.table_mut() else { return };
        match seconds {
            None => tab.auto_refresh = None,
            Some(seconds) => {
                tab.auto_refresh = Some(AutoRefresh::new(Duration::from_secs(seconds), now));
                self.read_refresh_key();
            }
        }
    }

    /// The moment of the next refresh of the tab on screen. An open modal or a blocked
    /// configuration skips the moment, and closing it takes a key that wakes the loop.
    pub(super) fn auto_refresh_due(&self) -> Option<Instant> {
        let blocked = self
            .config
            .persist
            .as_ref()
            .is_some_and(|persist| persist.error.is_some());
        if self.modal_is_open() || blocked {
            return None;
        }
        let auto = if self.console_on_screen() {
            self.tabs.consoles[self.tabs.active].auto_refresh
        } else {
            self.tabs.tables[self.table_index()?].auto_refresh
        };
        auto.map(|auto| auto.next)
    }

    /// One step of the main loop. It fires the due refresh of the tab on screen and
    /// returns true when the screen changed. A busy tab, an open modal, or a blocked
    /// configuration skips the moment in silence.
    pub(super) fn auto_refresh_tick(&mut self, now: Instant) -> bool {
        if self.modal_is_open() || self.config_blocked() {
            return false;
        }
        if self.console_on_screen() {
            self.console_auto_tick(now)
        } else {
            self.table_auto_tick(now)
        }
    }

    fn console_auto_tick(&mut self, now: Instant) -> bool {
        let index = self.tabs.active;
        let console = &mut self.tabs.consoles[index];
        let blocked = console.is_busy()
            || console.transaction == crate::connector::TransactionState::Unknown
            || console.auto_snapshot.is_none();
        if !take_moment(&mut console.auto_refresh, now) || blocked {
            return false;
        }
        if self.tabs.consoles[index]
            .connection
            .is_some_and(|id| !self.signed_in(id))
        {
            self.tabs.consoles[index].auto_refresh = None;
            self.status = Some(text::auto_refresh_stopped(Some(
                text::AUTO_REFRESH_NOT_READY,
            )));
            return true;
        }
        self.replay_last_run(index)
    }

    /// Returns the reason when the repetitions of a console would share one transaction.
    /// Its snapshot can stay the same, and its locks can stop other sessions.
    fn transaction_refusal(&self, index: usize) -> Option<&'static str> {
        let console = &self.tabs.consoles[index];
        let manual = console.manual
            && !self.agent.owns(console.id)
            && console
                .connection
                .is_some_and(|connection| self.has_transactions(connection));
        (manual || console.in_transaction()).then_some(text::AUTO_REFRESH_TRANSACTION)
    }

    /// Repeats the statements of the last run with the current parameter values.
    fn replay_last_run(&mut self, index: usize) -> bool {
        let Some(statements) = self.tabs.consoles[index].auto_snapshot.clone() else {
            return false;
        };
        let Some(connection) = self.tabs.consoles[index].connection else {
            return false;
        };
        let Some(dialect) = self.dialect_of(connection) else {
            return false;
        };
        // After the start, the user can run a write or open a transaction.
        let refusal = rules::console_refusal(Some(&statements), dialect)
            .or_else(|| self.transaction_refusal(index));
        if let Some(reason) = refusal {
            self.tabs.consoles[index].auto_refresh = None;
            self.status = Some(reason.to_owned());
            return true;
        }
        let console = &mut self.tabs.consoles[index];
        let Ok(parameters) = console.parameters.values(&statements, dialect) else {
            // A missing value waits for the user, so the moment leaves in silence.
            return false;
        };
        let manual = console.manual && !self.agent.owns(console.id);
        let schema = console.schema.clone();
        let console = console.id;
        let bound = parameters.clone();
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
            live: false,
            skip_audit: false,
            copy_input: None,
            row_limit: None,
            row_limit_unattended: false,
        };
        let plan = RunPlan {
            statements,
            ordinals: self.tabs.consoles[index].auto_ordinals.clone(),
            ..RunPlan::default()
        };
        let Some(manager) = &self.runtime.manager else {
            return false;
        };
        let execution = manager.run(console, plan.statements.clone(), options);
        let budget = self.runtime.budget.clone();
        self.tabs.consoles[index].auto_execution = Some(execution);
        self.tabs.consoles[index].begin_execution(execution, &plan, &budget);
        // A repetition is no plan, and a full export reread uses its parameters.
        self.tabs.consoles[index].explain = None;
        self.tabs.consoles[index].ran_parameters = bound;
        true
    }

    fn table_auto_tick(&mut self, now: Instant) -> bool {
        let Some(index) = self.table_index() else {
            return false;
        };
        let connection = self.tabs.tables[index].connection;
        let tab = &mut self.tabs.tables[index];
        let blocked = tab.is_busy() || !tab.result.edits.is_empty();
        if !take_moment(&mut tab.auto_refresh, now) || blocked {
            return false;
        }
        let Some(dialect) = self.dialect_of(connection) else {
            return false;
        };
        // A repetition does not ask for a sign-in. The request clears the grid, so this
        // check comes first.
        if !self.signed_in(connection) {
            self.tabs.tables[index].auto_refresh = None;
            self.status = Some(text::auto_refresh_stopped(Some(
                text::AUTO_REFRESH_NOT_READY,
            )));
            return true;
        }
        let budget = self.runtime.budget.clone();
        let request = self.tabs.tables[index].refresh_page(dialect, &budget);
        let fired = request.is_some();
        if fired {
            self.run_page_quietly(index, request);
            self.tabs.tables[index].auto_execution = self.tabs.tables[index].current_execution();
        }
        fired
    }

    /// Sends a page request of a table tab without the guards of a user action, because
    /// the conditions were checked before the request was built.
    fn run_page_quietly(&mut self, index: usize, request: Option<crate::table::PageRequest>) {
        let Some(request) = request else { return };
        let tab = &self.tabs.tables[index];
        let (console, connection) = (tab.id, tab.connection);
        self.authorize(
            connection,
            super::auth::Use::Page {
                console,
                connection,
                request,
            },
        );
    }

    /// Ends the auto-refresh of a tab when its execution did not complete. The marker
    /// of the execution always leaves, because the execution is over.
    pub(super) fn on_auto_execution_end(
        &mut self,
        event: &ExecEvent,
        id: crate::exec::ConsoleId,
        execution: Option<ExecutionId>,
    ) {
        let Some(ended) = execution else { return };
        let ExecEvent::ExecutionFinished {
            execution,
            end,
            message,
            ..
        } = event
        else {
            return;
        };
        if *execution != ended {
            return;
        }
        let disabled = if let Some(console) = self
            .tabs
            .consoles
            .iter_mut()
            .find(|console| console.id == id && console.auto_execution == Some(ended))
        {
            console.auto_execution = None;
            if *end != ExecutionEnd::Completed {
                console.auto_refresh = None;
                true
            } else {
                false
            }
        } else if let Some(tab) = self
            .tabs
            .tables
            .iter_mut()
            .find(|tab| tab.id == id && tab.auto_execution == Some(ended))
        {
            tab.auto_execution = None;
            if *end != ExecutionEnd::Completed {
                tab.auto_refresh = None;
                true
            } else {
                false
            }
        } else {
            return;
        };
        if disabled {
            self.status = Some(text::auto_refresh_stopped(message.as_deref()));
        }
    }
}
