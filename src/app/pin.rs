//! The session pin of a console: keeping its session open between executions.

use crate::connector::TransactionState;
use crate::ui::text;

use super::App;

impl App {
    /// The reason the pin of the console on screen does not change.
    fn pin_refusal(&self) -> Option<&'static str> {
        if !self.console_on_screen() || self.home() {
            return Some(text::PIN_NO_CONSOLE);
        }
        let console = self.console();
        let Some(connection) = console.connection else {
            return Some(text::PIN_NO_CONSOLE);
        };
        if console.is_busy() || console.transaction != TransactionState::None {
            return Some(text::PIN_BUSY);
        }
        self.runtime
            .manager
            .as_ref()
            .is_none_or(|manager| manager.usage(connection).1 <= 1)
            .then_some(text::PIN_LIMIT)
    }

    pub(super) fn pin_available(&self) -> bool {
        self.pin_refusal().is_none()
    }

    pub(super) fn toggle_pin(&mut self) {
        if self.config_blocked() {
            return;
        }
        if let Some(reason) = self.pin_refusal() {
            self.status = Some(reason.to_owned());
            return;
        }
        let console = self.console();
        let id = console.id;
        let pinned = !console.pinned;
        if let Some(console) = self.tabs.console_by_id(id) {
            console.pinned = pinned;
        }
        if let Some(manager) = &self.runtime.manager {
            manager.set_pinned(id, pinned);
        }
        self.status = Some(if pinned { text::PINNED } else { text::UNPINNED }.to_owned());
    }

    /// Pins the console at `index` when the `pinSessions` preference asks for it, after it
    /// receives a connection. The preference leaves one place of the pool free for the
    /// other work of the connection, such as table tabs, so a console beyond that runs on
    /// the pool and its first run says why. An agent tab never pins by default.
    pub(super) fn pin_by_default(&mut self, index: usize) {
        if !self.config.preferences.pin_sessions {
            return;
        }
        let console = &self.tabs.consoles[index];
        let (Some(connection), false) = (console.connection, console.pinned) else {
            return;
        };
        if self.agent.owns(console.id) {
            return;
        }
        let Some(manager) = &self.runtime.manager else {
            return;
        };
        let limit = manager.usage(connection).1;
        let pinned = self
            .tabs
            .consoles
            .iter()
            .filter(|other| other.connection == Some(connection) && other.pinned)
            .count();
        let id = console.id;
        if pinned + 1 < limit {
            manager.set_pinned(id, true);
            self.tabs.consoles[index].pinned = true;
            self.tabs.consoles[index].pin_missed = false;
        } else {
            self.tabs.consoles[index].pin_missed = limit > 1;
        }
    }

    /// Says once, at the first run of a console, that the preference did not pin it.
    /// Returns true when it said it, so a second note of the same run waits.
    pub(super) fn note_missed_pin(&mut self, index: usize) -> bool {
        let console = &mut self.tabs.consoles[index];
        if console.pin_missed && !console.pinned {
            console.pin_missed = false;
            self.status = Some(text::PIN_DEFAULT_FULL.to_owned());
            return true;
        }
        false
    }

    /// Says once for each console that a session setting of a run does not reach the
    /// next run: the console is not pinned, it holds no transaction, and the connection
    /// has no startup SQL. A source of one session keeps its state, so it never says it.
    pub(super) fn note_lost_session(&mut self, index: usize, statements: &[String], manual: bool) {
        let console = &self.tabs.consoles[index];
        let Some(connection) = console.connection.and_then(|id| self.connection(id)) else {
            return;
        };
        if console.session_hinted
            || console.pinned
            || manual
            || console.in_transaction()
            || !connection.capabilities.startup_sql
            || connection.capabilities.single_session
            || connection
                .definition()
                .is_some_and(|definition| definition.startup_sql.is_some())
        {
            return;
        }
        let dialect = console.editor.dialect();
        if statements
            .iter()
            .any(|sql| crate::sql::keeps_session_state(sql, dialect))
        {
            self.tabs.consoles[index].session_hinted = true;
            self.status = Some(text::SESSION_STATE_HINT.to_owned());
        }
    }
}
