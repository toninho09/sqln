//! The pages of a table tab: the filter, the sort, the count, and the stop.

use crate::app::App;
use crate::catalog::RelationRef;
use crate::console::Message;
use crate::exec::{ConnectionId, ConsoleId};
use crate::input::Action;
use crate::sql::Dialect;
use crate::sql::dialect::Language;
use crate::store::config::HeaderSort;
use crate::table::{PageRequest, TableTab};
use crate::ui::text;

impl App {
    /// Moves to the next or the previous section. A tab without sections moves a page.
    pub(super) fn step_table(&mut self, forward: bool) {
        let next = self.table().and_then(|tab| {
            let shown = tab.sections();
            (!shown.is_empty()).then(|| {
                let current = tab.section().unwrap_or(shown[0]);
                current.step(shown, forward)
            })
        });
        match next {
            Some(section) => self.show_section(section),
            None if forward => self.next_table_page(),
            None => self.previous_table_page(),
        }
    }

    /// Builds a tab with the features of its connection, at the end of the tab row.
    pub(in crate::app) fn new_table_tab(
        &mut self,
        id: ConsoleId,
        connection: ConnectionId,
        relation: RelationRef,
        view: bool,
    ) -> TableTab {
        let dialect = self.dialect_of(connection).unwrap_or(Dialect::Sqlite);
        let kafka = dialect.language() == Language::Kafka;
        let page_size = if kafka {
            crate::connector::kafka::TOPIC_TAB_MESSAGES
        } else {
            self.config.settings.page_size
        };
        let topic = kafka && relation.schema == crate::connector::kafka::TOPICS;
        let group = kafka && relation.schema == crate::connector::kafka::GROUPS;
        let mut tab = TableTab::new(id, connection, relation, view, dialect, page_size);
        tab.opened = self.next_tab_place();
        tab.filters = topic
            || self
                .connection(connection)
                .is_none_or(|item| item.capabilities.table_filters);
        tab.filter_only = topic;
        tab.kind_word = match (topic, group) {
            (true, _) => Some("topic"),
            (_, true) => Some("group"),
            _ => None,
        };
        tab
    }

    /// Sends a page to the task of the tab on screen.
    pub(super) fn run_page(&mut self, request: Option<PageRequest>) {
        if request.is_some() && self.config_blocked() {
            return;
        }
        let (Some(request), Some(index)) = (request, self.table_index()) else {
            return;
        };
        let tab = &self.tabs.tables[index];
        let (console, connection) = (tab.id, tab.connection);
        self.authorize(
            connection,
            super::super::auth::Use::Page {
                console,
                connection,
                request,
            },
        );
    }

    /// Returns the tab on screen and its dialect, when it can start a query.
    pub(super) fn ready_table(&mut self) -> Option<Dialect> {
        let tab = self.table()?;
        if tab.is_busy() {
            self.status = Some(text::TABLE_BUSY.to_owned());
            return None;
        }
        if self.pending_edit_guard() {
            return None;
        }
        let tab = self.table()?;
        self.dialect_of(tab.connection)
    }

    /// Returns the dialect of the table on screen, or the reason that its `WHERE` field
    /// cannot take the value of a cell.
    pub(in crate::app) fn value_filter_dialect(&self) -> Result<Dialect, &'static str> {
        let tab = self
            .table()
            .filter(|tab| tab.filters && tab.structure.is_none())
            .ok_or(text::VALUE_FILTER_REFUSED)?;
        let dialect = self
            .dialect_of(tab.connection)
            .ok_or(text::VALUE_FILTER_REFUSED)?;
        if dialect.language() == Language::Sql {
            Ok(dialect)
        } else {
            Err(text::VALUE_FILTER_NOT_SQL)
        }
    }

    /// Adds the value of the cell at the cursor to the `WHERE` field, and it reads the
    /// table again. With `exclude`, the table loses the rows with the value.
    pub(super) fn filter_by_value(&mut self, exclude: bool) {
        let dialect = match self.value_filter_dialect() {
            Ok(dialect) => dialect,
            Err(reason) => {
                self.status = Some(reason.to_owned());
                return;
            }
        };
        if self.ready_table().is_none() {
            return;
        }
        let Some(tab) = self.table_mut() else { return };
        match tab.value_filter(dialect, exclude) {
            Ok(filter) => {
                tab.filter.set(&filter);
                self.apply_table();
            }
            Err(reason) => self.status = Some(reason.to_owned()),
        }
    }

    /// Applies the fields: a new query from the first page.
    pub(in crate::app) fn apply_table(&mut self) {
        let Some(dialect) = self.ready_table() else {
            return;
        };
        let budget = &self.runtime.budget;
        let request = self
            .tabs
            .table_mut()
            .and_then(|tab| tab.apply(dialect, budget));
        self.run_page(request);
    }

    pub(in crate::app) fn reload_saved_table(&mut self) {
        let Some(dialect) = self.ready_table() else {
            return;
        };
        let budget = &self.runtime.budget;
        let request = self.tabs.table_mut().and_then(|tab| {
            tab.edit_reload = false;
            tab.reload(dialect, budget)
        });
        self.run_page(request);
    }

    pub(in crate::app) fn clear_table(&mut self) {
        let Some(dialect) = self.ready_table() else {
            return;
        };
        let budget = &self.runtime.budget;
        let request = self
            .tabs
            .table_mut()
            .and_then(|tab| tab.clear(dialect, budget));
        self.run_page(request);
    }

    /// Orders the table grid by a column. The click on a header and the `s` key do this.
    /// In the database mode, the table reads its first page again with `ORDER BY`.
    pub(in crate::app) fn sort_table(&mut self, column: usize) {
        let Some(dialect) = self.ready_table() else {
            return;
        };
        let memory = self.config.preferences.header_sort == HeaderSort::Memory;
        if memory || self.table().is_some_and(|tab| !tab.sorts_in_database()) {
            let Some(tab) = self.tabs.table_mut() else {
                return;
            };
            match tab.result.sort_by_header(column) {
                // Rows that the grid did not load do not take part in the order.
                Ok(()) if tab.filters && tab.has_more && tab.result.sort().is_some() => {
                    tab.message = Some(Message::info(text::SORT_LOADED_ROWS));
                }
                Ok(()) => {}
                Err(reason) => self.status = Some(reason.to_owned()),
            }
            return;
        }
        let budget = &self.runtime.budget;
        let request = self
            .tabs
            .table_mut()
            .and_then(|tab| tab.sort_by(column, dialect, budget));
        self.run_page(request);
    }

    pub(in crate::app) fn load_more(&mut self) {
        self.load_page(None);
    }

    /// Asks for the total of rows of the applied filter.
    pub(super) fn count_table(&mut self) {
        if !self.command_available(Action::GridCountRows) {
            return;
        }
        let Some(dialect) = self.ready_table() else {
            return;
        };
        let request = self.table().and_then(|tab| tab.count_request(dialect));
        self.run_page(request);
    }

    /// Asks for the next page. `show` is the page to show at the end of the load.
    pub(super) fn load_page(&mut self, show: Option<usize>) {
        let Some(dialect) = self.ready_table() else {
            return;
        };
        let Some(tab) = self.tabs.table_mut() else {
            return;
        };
        match tab.next_page(dialect, &self.runtime.budget) {
            Ok(request) => self.run_page(Some(PageRequest { show, ..request })),
            Err(reason) => self.status = Some(reason.to_owned()),
        }
    }

    /// Shows the page before the cursor. Its rows are on the grid.
    pub(in crate::app) fn previous_table_page(&mut self) {
        if self.pending_edit_guard() {
            return;
        }
        if let Some(tab) = self.table_mut() {
            tab.show_page(tab.page().saturating_sub(1));
        }
    }

    /// Shows the page after the cursor. A page that is not on the grid loads first.
    pub(in crate::app) fn next_table_page(&mut self) {
        if self.pending_edit_guard() {
            return;
        }
        let Some(tab) = self.table_mut() else { return };
        let page = tab.page() + 1;
        if page < tab.loaded_pages() {
            tab.show_page(page);
        } else {
            self.load_page(Some(page));
        }
    }

    pub(in crate::app) fn stop_table(&mut self) {
        let Some(index) = self.table_index() else {
            return;
        };
        if self.stop_export(self.tabs.tables[index].id) {
            return;
        }
        if self.cancel_auth_console(self.tabs.tables[index].id) {
            return;
        }
        let tab = &mut self.tabs.tables[index];
        if !tab.is_busy() {
            return;
        }
        if let Some(manager) = &self.runtime.manager {
            manager.stop(tab.id);
            tab.phase = crate::console::Phase::Stopping;
        }
    }
}
