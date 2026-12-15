//! Closing tabs: the question about open work, and the tabs that use a connection.

use super::*;
use crate::app::{App, DialogAction};
use crate::exec::{ConnectionId, ConsoleId};
use crate::tab_item::TabItem;
use crate::ui::text;

impl App {
    /// Closes a table tab, and its rows leave the budget. The load in progress stops. An
    /// export in progress asks first, as a running console does.
    pub(in crate::app) fn close_table(&mut self, index: usize) {
        self.close_or_ask(Tab::Table(index));
    }

    /// Closes a table or compare tab, or asks first about its work in progress.
    pub(in crate::app) fn close_or_ask(&mut self, tab: Tab) {
        if let Some(work) = self.open_work(tab) {
            self.ask_about_work(work, DialogAction::Dismiss);
            return;
        }
        match tab {
            Tab::Table(_) => self.close_item(tab, |app| &mut app.tabs.tables),
            Tab::Compare(_) => self.close_item(tab, |app| &mut app.tabs.compares),
            Tab::Transfer(_) => self.close_item(tab, |app| &mut app.tabs.transfers),
            Tab::Console(_) | Tab::Diagram(_) => {}
        }
    }

    /// Returns the work of a tab that a close asks about first.
    pub(super) fn open_work(&self, tab: Tab) -> Option<OpenWork> {
        let export = |ids: Vec<ConsoleId>, label: String| {
            let id = ids.into_iter().find(|id| self.is_exporting(*id))?;
            Some(OpenWork::Export(id, label))
        };
        match tab {
            Tab::Table(index) => {
                let table = self.tabs.tables.get(index)?;
                if !table.result.edits.is_empty() || table.edit_execution.is_some() {
                    return Some(OpenWork::Edits(index));
                }
                export(vec![table.id], table.label())
            }
            Tab::Compare(index) => {
                let compare = self.tabs.compares.get(index)?;
                export(compare.console_ids(), compare.label())
            }
            Tab::Console(index) => {
                let console = self.tabs.consoles.get(index)?;
                let open = console.is_busy() || console.in_transaction();
                open.then_some(OpenWork::Console(console.id))
            }
            Tab::Transfer(index) => {
                let transfer = self.tabs.transfers.get(index)?;
                export(transfer.console_ids(), transfer.label())
            }
            Tab::Diagram(_) => None,
        }
    }

    /// Returns the tab whose work a quit asks about first: the edits, then the exports,
    /// then the consoles. The hidden consoles count.
    pub(in crate::app) fn first_open_work(&self) -> Option<(Tab, OpenWork)> {
        let consoles = (0..self.tabs.consoles.len()).map(Tab::Console);
        let tables = (0..self.tabs.tables.len()).map(Tab::Table);
        let compares = (0..self.tabs.compares.len()).map(Tab::Compare);
        consoles
            .chain(tables)
            .chain(compares)
            .filter_map(|tab| Some((tab, self.open_work(tab)?)))
            .min_by_key(|(_, work)| work.rank())
    }

    /// Asks about the work of a tab. `cancel` is the first option of the question about
    /// an export.
    pub(in crate::app) fn ask_about_work(&mut self, work: OpenWork, cancel: DialogAction) {
        match work {
            OpenWork::Edits(index) => {
                self.edit_close_guard(index);
            }
            OpenWork::Export(id, label) => self.show_dialog(
                text::TITLE_RUNNING,
                text::console_question(&label, text::BODY_RUNNING),
                vec![
                    (text::OPTION_CANCEL, cancel),
                    (
                        text::OPTION_STOP_CLOSE,
                        DialogAction::CloseTabAfterExport(id),
                    ),
                ],
            ),
            OpenWork::Console(id) => self.close_step(id),
        }
    }

    /// Shows a tab, also a hidden console.
    pub(in crate::app) fn show_tab(&mut self, tab: Tab) {
        match tab {
            Tab::Table(index) => self.select_table(index),
            Tab::Console(index) => self.select_console(index),
            Tab::Diagram(index) => self.select_diagram(index),
            Tab::Compare(index) => self.select_compare(index),
            Tab::Transfer(index) => self.select_transfer(index),
        }
    }

    /// Closes a table or compare tab after the answer to the question of its export.
    pub(in crate::app) fn close_after_export(&mut self, id: ConsoleId) {
        if let Some(index) = self.tabs.compares.iter().position(|tab| tab.owns(id)) {
            self.close_item(Tab::Compare(index), |app| &mut app.tabs.compares);
            return;
        }
        let Some(index) = self.tabs.tables.iter().position(|tab| tab.id == id) else {
            return;
        };
        if !self.edit_close_guard(index) {
            self.close_item(Tab::Table(index), |app| &mut app.tabs.tables);
        }
    }

    /// Closes a tab that is not a console: its tasks stop, and its rows leave the
    /// budget. When the tab was on screen, the tab at the same place of the tab row
    /// takes the screen.
    pub(in crate::app) fn close_item<T: TabItem>(
        &mut self,
        tab: Tab,
        list: fn(&mut Self) -> &mut Vec<T>,
    ) {
        let index = match tab {
            Tab::Table(index)
            | Tab::Diagram(index)
            | Tab::Compare(index)
            | Tab::Transfer(index) => index,
            Tab::Console(_) => return,
        };
        if index >= list(self).len() {
            return;
        }
        let place = self.tab_order().iter().position(|item| *item == tab);
        let ids = list(self)[index].console_ids();
        self.cancel_agent_console(ids[0]);
        for id in &ids {
            self.background.exports.end_tab(*id);
            self.agent.forget_console(*id);
            self.cancel_auth_console(*id);
        }
        let mut item = list(self).remove(index);
        item.release(&self.runtime.budget);
        if let Some(manager) = &mut self.runtime.manager {
            for id in ids {
                manager.close_console(id);
            }
        }
        let active = match (tab, &mut self.tabs.screen) {
            (Tab::Table(_), Screen::Table(active))
            | (Tab::Diagram(_), Screen::Diagram(active))
            | (Tab::Compare(_), Screen::Compare(active))
            | (Tab::Transfer(_), Screen::Transfer(active)) => Some(active),
            _ => None,
        };
        match active {
            Some(active) if *active == index => {
                self.tabs.screen = Screen::Console;
                let order = self.tab_order();
                if order.is_empty() {
                    self.focus_navigator();
                } else if let Some(place) = place {
                    self.select_tab(place.min(order.len() - 1));
                }
            }
            Some(active) if *active > index => *active -= 1,
            _ => {}
        }
    }

    /// Closes the tabs that use a connection that the user removed.
    pub(in crate::app) fn close_tabs_using(&mut self, connection: ConnectionId) {
        for index in (0..self.tabs.tables.len()).rev() {
            if self.tabs.tables[index].uses(connection) {
                self.close_table(index);
            }
        }
        for index in (0..self.tabs.diagrams.len()).rev() {
            if self.tabs.diagrams[index].uses(connection) {
                self.close_diagram(index);
            }
        }
        for index in (0..self.tabs.transfers.len()).rev() {
            if self.tabs.transfers[index].uses(connection) {
                self.close_transfer(index);
            }
        }
        for index in (0..self.tabs.compares.len()).rev() {
            if self.tabs.compares[index].uses(connection) {
                self.close_compare(index);
            }
        }
    }
}
