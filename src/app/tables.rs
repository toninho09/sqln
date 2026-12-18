//! Table tabs: opening, paging, the filter bar, and their place in the tab row.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{App, FRAMES_PER_PICTURE};
use crate::catalog::RelationRef;
use crate::compare_tab::CompareTab;
use crate::console::Console;
use crate::diagram_tab::DiagramTab;
use crate::exec::{ConnectionId, ConsoleId};
use crate::input::Action;
use crate::navigator::{Row, RowKind};
use crate::sql::Dialect;
use crate::structure::SessionSignal;
use crate::tab_item::{TabItem, item_view};
use crate::table::{TableFocus, TableTab};
use crate::transfer_tab::TransferTab;
use crate::ui::{TabView, main_tab_label, run_badge};

mod close;
mod follow;
mod paging;
mod structure;
mod visits;

/// One tab of the tab row, with its index in the list of its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tab {
    Console(usize),
    Table(usize),
    Diagram(usize),
    Compare(usize),
    Transfer(usize),
}

/// The tab on screen. `Console` shows the active console.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Screen {
    #[default]
    Console,
    Table(usize),
    Diagram(usize),
    Compare(usize),
    Transfer(usize),
}

/// The tabs and the tab on screen. The tab row mixes the kinds in the order of opening.
#[derive(Default)]
pub(super) struct Tabs {
    pub(super) consoles: Vec<Console>,
    /// The console that the console commands use. A table tab can be on screen.
    pub(super) active: usize,
    /// The table tabs.
    pub(super) tables: Vec<TableTab>,
    /// The diagram tabs.
    pub(super) diagrams: Vec<DiagramTab>,
    /// The compare tabs.
    pub(super) compares: Vec<CompareTab>,
    /// The transfer tabs.
    pub(super) transfers: Vec<TransferTab>,
    /// The tab on screen.
    pub(super) screen: Screen,
    /// The count of opened tabs.
    pub(super) opened: u64,
    /// The back and forward lists of the tabs on screen.
    pub(super) visits: visits::Visits,
}

impl Tabs {
    /// Returns the table tab on screen.
    pub(super) fn table_mut(&mut self) -> Option<&mut TableTab> {
        self.table_index().map(|index| &mut self.tables[index])
    }

    pub(super) fn console_index(&self, id: ConsoleId) -> Option<usize> {
        self.consoles.iter().position(|console| console.id == id)
    }

    pub(super) fn console_by_id(&mut self, id: ConsoleId) -> Option<&mut Console> {
        self.consoles.iter_mut().find(|console| console.id == id)
    }

    /// Returns the next place in the order of opening.
    pub(super) fn next_place(&mut self) -> u64 {
        self.opened += 1;
        self.opened
    }

    /// Returns the index of the table tab on screen.
    pub(super) fn table_index(&self) -> Option<usize> {
        match self.screen {
            Screen::Table(index) => Some(index),
            _ => None,
        }
    }

    /// Returns the index of the diagram tab on screen.
    pub(super) fn diagram_index(&self) -> Option<usize> {
        match self.screen {
            Screen::Diagram(index) => Some(index),
            _ => None,
        }
    }

    /// Returns the index of the compare tab on screen.
    pub(super) fn compare_index(&self) -> Option<usize> {
        match self.screen {
            Screen::Compare(index) => Some(index),
            _ => None,
        }
    }

    pub(super) fn transfer_index(&self) -> Option<usize> {
        match self.screen {
            Screen::Transfer(index) => Some(index),
            _ => None,
        }
    }

    /// Returns the tab on screen when it is not a console.
    pub(super) fn screen_item_mut(&mut self) -> Option<&mut dyn TabItem> {
        match self.screen {
            Screen::Table(index) => Some(&mut self.tables[index]),
            Screen::Diagram(index) => Some(&mut self.diagrams[index]),
            Screen::Compare(index) => Some(&mut self.compares[index]),
            Screen::Transfer(index) => Some(&mut self.transfers[index]),
            Screen::Console => None,
        }
    }

    /// Lists the visible tabs with their places in the order of opening.
    fn opened_order(&self) -> Vec<(u64, Tab)> {
        let consoles = self
            .consoles
            .iter()
            .enumerate()
            .filter(|(_, console)| !console.hidden);
        let consoles = consoles.map(|(index, console)| (console.opened, Tab::Console(index)));
        consoles
            .chain(opened(&self.tables, Tab::Table))
            .chain(opened(&self.diagrams, Tab::Diagram))
            .chain(opened(&self.compares, Tab::Compare))
            .chain(opened(&self.transfers, Tab::Transfer))
            .collect()
    }
}

/// Work in progress that a close of its tab must answer first.
pub(super) enum OpenWork {
    /// Edits of a table tab that are not applied, or that run.
    Edits(usize),
    /// An export that writes the rows of the tab, with the label of the tab.
    Export(ConsoleId, String),
    /// A statement that runs, or an open transaction, in a console.
    Console(ConsoleId),
}

impl OpenWork {
    /// The order of the questions of a quit.
    fn rank(&self) -> u8 {
        match self {
            Self::Edits(_) => 0,
            Self::Export(..) => 1,
            Self::Console(_) => 2,
        }
    }
}

impl App {
    pub fn tables(&self) -> &[TableTab] {
        &self.tabs.tables
    }

    /// Returns the table tab on screen.
    pub fn table(&self) -> Option<&TableTab> {
        self.table_index().map(|index| &self.tabs.tables[index])
    }

    pub(super) fn table_mut(&mut self) -> Option<&mut TableTab> {
        self.tabs.table_mut()
    }

    pub(super) fn table_index(&self) -> Option<usize> {
        self.tabs.table_index()
    }

    pub(super) fn diagram_index(&self) -> Option<usize> {
        self.tabs.diagram_index()
    }

    pub(super) fn compare_index(&self) -> Option<usize> {
        self.tabs.compare_index()
    }

    pub(super) fn screen_item_mut(&mut self) -> Option<&mut dyn TabItem> {
        self.tabs.screen_item_mut()
    }

    /// Lists the tab row in the order of opening. Consoles and tables stay in one row.
    pub(super) fn tab_order(&self) -> Vec<Tab> {
        let mut order = self.tabs.opened_order();
        // Agent tabs come last, in the order of opening.
        order.sort_by_key(|(opened, tab)| (self.agent_tab(*tab), *opened));
        order.into_iter().map(|(_, tab)| tab).collect()
    }

    /// Returns true for the console tab of an agent.
    fn agent_tab(&self, tab: Tab) -> bool {
        matches!(tab, Tab::Console(index) if self.agent.owns(self.tabs.consoles[index].id))
    }

    /// Lists the tabs of the tab row, with the state of their runs.
    pub(super) fn tab_views(&self) -> Vec<TabView> {
        let view = |tab| {
            let (label, phase, run) = match tab {
                Tab::Console(index) => {
                    let console = &self.tabs.consoles[index];
                    let revision = console.editor.revision();
                    let unsaved = console
                        .file
                        .as_ref()
                        .is_some_and(|file| file.trouble.is_some())
                        || console.external.as_ref().is_some_and(|external| {
                            external.trouble.is_some() || external.is_dirty(revision)
                        });
                    let name =
                        self.agent
                            .console_label(&self.tabs.consoles, console.id, &console.name);
                    let label = main_tab_label(self.view.theme.icons.console, &name, unsaved);
                    (label, console.phase, &console.run)
                }
                Tab::Table(index) => item_view(&self.tabs.tables[index], &self.view.theme),
                Tab::Diagram(index) => item_view(&self.tabs.diagrams[index], &self.view.theme),
                Tab::Compare(index) => item_view(&self.tabs.compares[index], &self.view.theme),
                Tab::Transfer(index) => item_view(&self.tabs.transfers[index], &self.view.theme),
            };
            let picture = self.time.run_frame / FRAMES_PER_PICTURE;
            TabView {
                label,
                badge: run_badge(phase, run, self.time.now, picture, &self.view.theme),
                right: self.agent_tab(tab),
            }
        };
        self.tab_order().into_iter().map(view).collect()
    }

    /// Returns the position of the tab on screen in the tab row.
    pub(super) fn active_tab(&self) -> usize {
        let active = match self.tabs.screen {
            Screen::Compare(index) => Tab::Compare(index),
            Screen::Transfer(index) => Tab::Transfer(index),
            Screen::Diagram(index) => Tab::Diagram(index),
            Screen::Table(index) => Tab::Table(index),
            Screen::Console => Tab::Console(self.tabs.active),
        };
        self.tab_order()
            .iter()
            .position(|tab| *tab == active)
            .unwrap_or(0)
    }

    pub(super) fn select_tab(&mut self, index: usize) {
        match self.tab_order().get(index) {
            Some(Tab::Table(table)) => self.select_table(*table),
            Some(Tab::Console(console)) => self.select_console(*console),
            Some(Tab::Diagram(diagram)) => self.select_diagram(*diagram),
            Some(Tab::Compare(compare)) => self.select_compare(*compare),
            Some(Tab::Transfer(transfer)) => self.select_transfer(*transfer),
            None => {}
        }
    }

    /// Closes a tab of the row, with the questions of the key. The tab on screen stays
    /// when another tab closes.
    pub(super) fn close_tab(&mut self, index: usize) {
        self.console_mut().editor.close_suggestions();
        match self.tab_order().get(index) {
            Some(Tab::Table(table)) => self.close_table(*table),
            Some(Tab::Console(console)) => self.close_step(self.tabs.consoles[*console].id),
            Some(Tab::Diagram(diagram)) => self.close_diagram(*diagram),
            Some(Tab::Compare(compare)) => self.close_compare(*compare),
            Some(Tab::Transfer(transfer)) => self.close_transfer(*transfer),
            None => {}
        }
    }

    pub(super) fn select_table(&mut self, index: usize) {
        if index < self.tabs.tables.len() {
            self.console_mut().editor.close_suggestions();
            if self.table_index() != Some(index) {
                self.leave_tab();
            }
            self.tabs.screen = Screen::Table(index);
            if self.tabs.tables[index].pending {
                if self.tabs.tables[index].edit_reload {
                    self.reload_saved_table();
                } else {
                    self.apply_table();
                }
            }
        }
    }

    pub(super) fn switch_tab(&mut self, forward: bool) {
        let count = self.tab_order().len();
        let next = (self.active_tab() + if forward { 1 } else { count - 1 }) % count;
        self.select_tab(next);
    }

    pub(super) fn dialect_of(&self, connection: ConnectionId) -> Option<Dialect> {
        self.connection(connection).map(|item| item.dialect)
    }

    /// Opens the table of a navigator row. A table that is open only gets the focus.
    pub(super) fn open_table(&mut self, row: &Row) {
        if self.config_blocked() {
            return;
        }
        let Some(relation) = row.relation_ref(&self.workspace.connections) else {
            return;
        };
        let connection = self.workspace.connections[row.connection].id;
        self.open_relation(connection, relation, row.kind == RowKind::View, None);
    }

    /// Opens the table tab of a relation. A table that is open only gets the focus. With a
    /// filter, the tab reads the rows of that filter; an open tab must be idle.
    pub(super) fn open_relation(
        &mut self,
        connection: ConnectionId,
        relation: RelationRef,
        view: bool,
        filter: Option<String>,
    ) {
        if let Some(index) = self
            .tabs
            .tables
            .iter()
            .position(|tab| tab.is(connection, &relation))
        {
            // A restored tab reads its rows when it gets the focus, so the filter goes
            // first and that one read uses it.
            let tab = &mut self.tabs.tables[index];
            let first_read = tab.pending && !tab.edit_reload;
            if first_read && let Some(filter) = &filter {
                tab.filter.set(filter);
                tab.focus = TableFocus::Grid;
            }
            self.select_table(index);
            self.workspace.navigator_focused = false;
            let Some(filter) = filter.filter(|_| !first_read) else {
                return;
            };
            if self.ready_table().is_none() {
                return;
            }
            if let Some(tab) = self.table_mut() {
                tab.filter.set(&filter);
                tab.focus = TableFocus::Grid;
            }
            self.apply_table();
            return;
        }
        let Some(id) = self
            .runtime
            .manager
            .as_mut()
            .and_then(|manager| manager.open_console(connection))
        else {
            return;
        };
        let mut tab = self.new_table_tab(id, connection, relation, view);
        if let Some(filter) = filter {
            tab.filter.set(&filter);
        }
        self.tabs.tables.push(tab);
        let index = self.tabs.tables.len() - 1;
        self.select_table(index);
        self.workspace.navigator_focused = false;
        self.apply_table();
    }

    /// Applies an action to the tab on screen. It returns false for an action that
    /// the console and the table share.
    pub(super) fn perform_on_table(&mut self, action: Action) -> bool {
        match action {
            // A table has no script, no transaction, and no schema choice.
            Action::Run
            | Action::RunScript
            | Action::RunSubquery
            | Action::Explain
            | Action::ExplainAnalyze
            | Action::ToggleMode
            | Action::Commit
            | Action::Rollback
            | Action::ChooseSchema
            | Action::RenameConsole
            | Action::ChangeConnection
            | Action::GridCloseResult => {}
            Action::GridEditCell => self.edit_cell(false),
            Action::GridSetNull => self.edit_cell(true),
            Action::GridNewRow => self.new_row(),
            Action::GridDeleteRow => self.toggle_delete_row(),
            Action::GridRevertCell => self.revert_cell(),
            Action::GridPaste => self.paste_grid_from_clipboard(),
            Action::GridReviewEdits | Action::GridSaveEdits => self.review_edits(),
            Action::GridDiscardEdits => self.confirm_discard_edits(),
            Action::GridApply => self.apply_table(),
            Action::GridClearFilters => self.clear_table(),
            Action::GridPreviousResult => self.step_table(false),
            Action::GridNextResult => self.step_table(true),
            Action::GridStructure => self.open_table_structure(),
            Action::GridReload if self.table().is_some_and(|tab| !tab.filters) => {
                self.apply_table();
            }
            Action::GridFollowKey | Action::FollowKey => self.follow_key(),
            Action::GridPeekKey => self.peek_key(),
            Action::GridFilterValue => self.filter_by_value(false),
            Action::GridExcludeValue => self.filter_by_value(true),
            Action::GridCancelQuery => self.ask_session_signal(SessionSignal::CancelQuery),
            Action::GridEndSession => self.ask_session_signal(SessionSignal::EndSession),
            Action::Stop => self.stop_table(),
            Action::CloseTab => {
                if let Some(index) = self.table_index() {
                    self.close_table(index);
                }
            }
            Action::FocusUp | Action::GridFocusFilter => self.focus_table(TableFocus::Filter),
            Action::GridFocusOrder => self.focus_table(TableFocus::Order),
            Action::FocusDown => self.focus_table(TableFocus::Grid),
            Action::GridSortColumn => {
                let column = self.table().map(|tab| tab.result.view.col);
                if let Some(column) = column {
                    self.sort_table(column);
                }
            }
            Action::GridLoadMore => self.load_more(),
            Action::GridCountRows => self.count_table(),
            Action::GridOpenValue if self.table().is_some_and(|tab| tab.pending) => {
                self.apply_table()
            }
            _ => return false,
        }
        true
    }

    pub(super) fn focus_table(&mut self, focus: TableFocus) {
        self.workspace.navigator_focused = false;
        if let Some(tab) = self.table_mut() {
            tab.list = None;
            tab.focus = match focus {
                _ if !tab.filters => TableFocus::Grid,
                TableFocus::Order if tab.filter_only => TableFocus::Filter,
                focus => focus,
            };
        }
    }

    /// Handles a key for the open list of the filter bar. It returns false when other
    /// handlers must act.
    pub(super) fn on_table_list_key(&mut self, key: KeyEvent) -> bool {
        let keys = self.config.preferences.suggestion_keys;
        !self.workspace.navigator_focused
            && self
                .table_mut()
                .is_some_and(|tab| tab.on_list_key(key, keys))
    }

    /// Applies a key to the text of the filter bar or to the search of the grid.
    pub(super) fn on_table_text_key(&mut self, key: KeyEvent) {
        let Some(tab) = self.table_mut() else { return };
        if tab.focus == TableFocus::Grid {
            tab.result.on_search_key(key);
            return;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Enter => self.apply_table(),
            KeyCode::Esc => self.focus_table(TableFocus::Grid),
            KeyCode::Tab | KeyCode::BackTab => tab.switch_field(),
            KeyCode::Char(' ') if ctrl => self.edit_table_field(None),
            _ => self.edit_table_field(Some(key)),
        }
    }

    /// Edits the focused field, or it opens the list when there is no key.
    fn edit_table_field(&mut self, key: Option<KeyEvent>) {
        let Some(index) = self.table_index() else {
            return;
        };
        let connection = self.tabs.tables[index].connection;
        let Some(dialect) = self.dialect_of(connection) else {
            return;
        };
        let catalog = self.workspace.catalog(connection);
        let tab = &mut self.tabs.tables[index];
        let missing = match key {
            Some(key) => tab.on_field_key(key, dialect, catalog),
            None => tab.open_list(dialect, catalog),
        };
        self.request_relation_columns(connection, missing);
    }

    fn request_relation_columns(&mut self, connection: ConnectionId, relations: Vec<RelationRef>) {
        for relation in relations {
            self.request_columns(connection, relation);
        }
    }

    /// Gives the new catalog to the open lists of the table tabs of a connection.
    pub(super) fn refresh_tables(&mut self, connection: ConnectionId) {
        let Some(dialect) = self.dialect_of(connection) else {
            return;
        };
        for index in 0..self.tabs.tables.len() {
            if self.tabs.tables[index].connection != connection {
                continue;
            }
            let catalog = self.workspace.catalog(connection);
            let missing = self.tabs.tables[index].refresh_list(dialect, catalog);
            self.request_relation_columns(connection, missing);
        }
    }
}

/// Lists the tabs of one kind with their places in the order of opening.
fn opened<T: TabItem>(items: &[T], tab: fn(usize) -> Tab) -> impl Iterator<Item = (u64, Tab)> {
    items
        .iter()
        .enumerate()
        .map(move |(index, item)| (item.opened(), tab(index)))
}
