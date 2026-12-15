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
}
