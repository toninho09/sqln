//! Commands shared by the palette, the panel page, and the hint row.

use super::{App, Screen};
use crate::console::Focus;
use crate::input::{Action, Grid, Region};
use crate::navigator::{Navigator, RowKind};
use crate::table::TableFocus;
use crate::ui::kit::measure::fit;
use crate::ui::text;
use crate::ui::which_key::KeyGroup;

impl App {
    pub(super) fn editor_has_focus(&self) -> bool {
        !self.workspace.navigator_focused
            && !self.home()
            && self.console_on_screen()
            && self.console().focus == Focus::Editor
    }

    pub(super) fn context_region(&self) -> Option<Region> {
        if self.workspace.navigator_focused {
            return Some(Region::Navigator);
        }
        if self.home() {
            return None;
        }
        if self.diagram_index().is_some() {
            return Some(Region::Diagram);
        }
        if self.review_active() && self.console().editor.review().is_some() {
            return Some(Region::Review);
        }
        if self.editor_has_focus() {
            return Some(Region::Editor);
        }
        if self
            .table()
            .is_some_and(|tab| tab.focus != TableFocus::Grid)
        {
            return None;
        }
        if self.console_on_screen() && self.console().focus == Focus::Parameters {
            return None;
        }
        Some(Region::Grid)
    }

    /// The explicit explorer page can act on its row from another panel.
    pub(super) fn navigator_command_available(&self, action: Action) -> bool {
        use Action::*;
        let row = self
            .workspace
            .navigator
            .current(&self.workspace.connections);
        let item = row
            .as_ref()
            .map(|row| &self.workspace.connections[row.connection]);
        let on_kind = |kind| row.as_ref().is_some_and(|row| row.kind == kind);
        let on_connection = on_kind(RowKind::Connection);
        let on_console = on_kind(RowKind::Console);
        let on_object = row
            .as_ref()
            .is_some_and(|row| matches!(row.kind, RowKind::Group(_) | RowKind::Object(_)));
        let filtered = self.workspace.navigator.is_filtered();
        let on_folder = on_kind(RowKind::Folder);
        let saved = item.is_some_and(|item| item.key().is_some());
        if on_folder {
            return match action {
                NavigatorExpand => row.as_ref().is_some_and(|row| {
                    !self
                        .workspace
                        .navigator
                        .is_open(row, &self.workspace.connections)
                }),
                NavigatorCollapse => row.as_ref().is_some_and(|row| {
                    self.workspace
                        .navigator
                        .is_open(row, &self.workspace.connections)
                }),
                NavigatorAdd | NavigatorScripts | NavigatorOpen | NavigatorEdit
                | NavigatorDelete | NavigatorMoveUp | NavigatorMoveDown | NavigatorCopyName => true,
                NavigatorFilter => !self.workspace.navigator.collapsed,
                NavigatorClearFilter => self.workspace.navigator.filter_input().is_some(),
                _ => false,
            };
        }
        match action {
            NavigatorAdd | NavigatorScripts => true,
            NavigatorMoveUp | NavigatorMoveDown | NavigatorMoveToFolder => on_connection && saved,
            NavigatorOpen => row.as_ref().is_some_and(|row| row.kind != RowKind::Column),
            NavigatorNewConsole | NavigatorRefresh | NavigatorCopyName => row.is_some(),
            NavigatorExpand
                if row
                    .as_ref()
                    .is_some_and(|row| matches!(row.kind, RowKind::More(_))) =>
            {
                true
            }
            NavigatorExpand => {
                !filtered
                    && row.as_ref().is_some_and(|row| {
                        Navigator::is_branch(row)
                            && !self
                                .workspace
                                .navigator
                                .is_open(row, &self.workspace.connections)
                    })
            }
            NavigatorCollapse => {
                !filtered
                    && row.as_ref().is_some_and(|row| {
                        self.workspace
                            .navigator
                            .is_open(row, &self.workspace.connections)
                            || !Navigator::is_branch(row)
                    })
            }
            NavigatorEdit => on_connection,
            NavigatorDelete => on_connection || on_console,
            NavigatorDisconnect => {
                on_connection && item.is_some_and(|item| self.can_disconnect(item.id))
            }
            NavigatorDeletePassword => {
                on_connection && item.is_some_and(|item| self.saved_identity(item).is_some())
            }
            NavigatorSessions => self.can_open_sessions(),
            NavigatorLocks => self.can_open_locks(),
            NavigatorQueries => self.can_open_row_monitor(crate::structure::Scope::Queries),
            NavigatorTableSizes => self.can_open_row_monitor(crate::structure::Scope::TableSizes),
            NavigatorUnusedIndexes => {
                self.can_open_row_monitor(crate::structure::Scope::UnusedIndexes)
            }
            NavigatorStatements => self.can_open_row_monitor(crate::structure::Scope::Statements),
            NavigatorStructure => {
                !on_console
                    && !on_kind(RowKind::Consoles)
                    && !on_kind(RowKind::Prefix)
                    && !on_object
                    && item.is_some_and(|item| crate::structure::has_structure(item.dialect))
            }
            NavigatorDiagram => self.can_open_diagram(),
            NavigatorCompare => self.can_compare_row(),
            NavigatorTableForm => self.can_open_table_form(),
            NavigatorGenerate => self.can_generate(),
            NavigatorImport => self.can_import_row(),
            NavigatorFilter => !self.workspace.navigator.collapsed,
            NavigatorClearFilter => self.workspace.navigator.filter_input().is_some(),
            _ => row.is_some(),
        }
    }

    pub(super) fn grid_command_available(&self, action: Action) -> bool {
        use Action::*;
        if matches!(
            action,
            GridProfile | GridChart | GridComparePrevious | GridCompareConnection
        ) {
            return self.analysis_available(action);
        }
        if matches!(
            action,
            GridView | ChartColumns | ChartKind | ChartShowAll | ChartServerCount
        ) {
            return self.chart_available(action);
        }
        if self.diagram_index().is_some() {
            return false;
        }
        if self.transfer_index().is_some() && !self.transfer_command_available(action) {
            return false;
        }
        if self.compare_index().is_some() && !self.compare_command_available(action) {
            return false;
        }
        // An action that only a compare has.
        if !action.on_grid(Grid::Console) && !action.on_grid(Grid::Table) {
            return self.compare_command_available(action);
        }
        let result = self.active_result();
        if result.is_some_and(|result| result.chart.is_some()) && !works_on_chart(action) {
            return false;
        }
        let rows = result.is_some_and(|result| !result.table.rows.is_empty());
        let columns = result.is_some_and(|result| !result.table.columns.is_empty());
        let tab = self.table();
        let pending = tab.is_some_and(|tab| !tab.result.edits.is_empty() || tab.edit_uncertain);
        if pending && waits_for_edits(action) {
            return false;
        }
        match action {
            GridEditCell | GridSetNull => self.can_edit_cell(),
            GridNewRow => self.new_row_refusal().is_none(),
            GridDeleteRow => self.delete_row_refusal().is_none(),
            GridRevertCell => self.can_edit_cell(),
            GridPaste => {
                self.can_edit_cell()
                    && self.table().is_some_and(|tab| {
                        tab.focus == crate::table::TableFocus::Grid && tab.result.search.is_none()
                    })
            }
            AutoRefresh => self.auto_refresh_available(),
            GridReviewEdits | GridSaveEdits => {
                pending && tab.is_some_and(|tab| !tab.is_busy() && !tab.edit_uncertain)
            }
            GridDiscardEdits => pending && tab.is_some_and(|tab| !tab.is_busy()),
            GridExport => self.can_export(),
            GridImport => self.can_import(),
            Transfer => self.can_transfer(),
            GridOpenValue if tab.is_some_and(|tab| tab.pending) => {
                tab.is_some_and(|tab| !tab.is_busy())
            }
            GridOpenValue | GridOpenRow | GridCopy | GridCopyAs | GridFormat | GridFind
            | GridSelectAll | GridToggleSelection => rows,
            GridFilterValue | GridExcludeValue => rows && self.value_filter_dialect().is_ok(),
            GridClearSelection => result.is_some_and(|result| result.view.anchor.is_some()),
            GridNarrow | GridWiden | GridAutoWidth => columns,
            GridFreezeColumns | GridHideColumn | GridMoveColumnLeft | GridMoveColumnRight => {
                result.is_some_and(|result| result.table.view_len() > 1)
            }
            GridExpandJson => self.json_expand_available(),
            GridShowColumns => result
                .is_some_and(|result| result.table.layout.hidden(result.table.columns.len()) > 0),
            GridCloseResult => {
                self.console_on_screen()
                    && !self.console().showing_messages()
                    && !self.has_export(self.console().id)
                    && self.console().can_close_result()
            }
            GridPreviousResult | GridNextResult => match tab {
                Some(tab) => {
                    !tab.is_busy()
                        && (tab.section().is_some()
                            || if action == GridPreviousResult {
                                tab.page() > 0
                            } else {
                                tab.page() + 1 < tab.loaded_pages() || tab.has_more
                            })
                }
                None => self.compare_index().is_none() && !self.console().results.is_empty(),
            },
            GridApply => tab.is_some_and(|tab| tab.filters && !tab.is_busy()),
            GridClearFilters => tab.is_some_and(|tab| {
                tab.filters
                    && !tab.is_busy()
                    && (!tab.filter.text().is_empty()
                        || !tab.order.text().is_empty()
                        || !tab.applied_filter().is_empty()
                        || !tab.applied_order().is_empty())
            }),
            GridFocusFilter | GridFocusOrder => {
                tab.is_some_and(|tab| tab.filters)
                    || (self.tabs.screen == Screen::Console && self.console().range_bar_shown())
            }
            GridSortColumn => rows && tab.is_some_and(|tab| tab.filters && !tab.is_busy()),
            GridLoadMore => tab.is_some_and(|tab| {
                tab.has_more && !tab.is_busy() && !tab.is_blocked(&self.runtime.budget)
            }),
            GridCountRows => tab.is_some_and(|tab| tab.filters && tab.has_more && !tab.is_busy()),
            GridStructure => tab.is_some_and(|tab| tab.filters),
            GridReload => {
                self.compare().is_some_and(|tab| !tab.is_busy())
                    || tab.is_some_and(|tab| !tab.filters && !tab.is_busy())
            }
            GridCancelQuery | GridEndSession => self.can_signal_session(),
            GridFollowKey | GridPeekKey => self.can_follow_key(),
            _ => rows,
        }
    }

    /// Lists functional actions in a stable order, with the common actions first.
    pub(super) fn context_commands(&self, region: Region) -> Vec<Action> {
        let mut actions: Vec<_> = Action::in_region(region)
            .filter(|action| action.is_command() && self.command_available(*action))
            .collect();
        actions.sort_by_key(|action| command_priority(*action));
        actions
    }

    pub(super) fn explorer_commands(&self) -> Vec<Action> {
        self.context_commands(Region::Navigator)
    }

    pub(super) fn command_label(&self, action: Action) -> &'static str {
        if action == Action::Run {
            return text::run_label(self.console().editor.selection_range().is_some());
        }
        if action == Action::RunScript {
            return text::MENU_SCRIPT;
        }
        if action == Action::RunSubquery {
            return text::MENU_SUBQUERY;
        }
        if action == Action::AgentDirect {
            return if self.agent.direct(self.console().id) {
                "Disable agent direct editing for this console"
            } else {
                "Enable agent direct editing for this console"
            };
        }
        use Action::*;
        if action == GridOpenValue && self.table().is_some_and(|tab| tab.pending) {
            return text::COMMAND_LOAD_GRID;
        }
        if action == NavigatorOpen
            && let Some(row) = self
                .workspace
                .navigator
                .current(&self.workspace.connections)
        {
            return match row.kind {
                RowKind::Connection | RowKind::Console => text::COMMAND_OPEN_CONSOLE,
                RowKind::Table | RowKind::View => text::COMMAND_OPEN_DATA,
                RowKind::Object(_) => text::COMMAND_OPEN_DDL,
                RowKind::More(_) => text::COMMAND_SHOW_MORE,
                _ => text::COMMAND_TOGGLE_ROW,
            };
        }
        if action.region() == Region::Navigator {
            let console = self
                .workspace
                .navigator
                .current(&self.workspace.connections)
                .is_some_and(|row| row.kind == RowKind::Console);
            match action {
                NavigatorRefresh if console => return text::MENU_RENAME_CONSOLE,
                NavigatorDelete if console => return text::MENU_REMOVE_CONSOLE,
                _ => {}
            }
        }
        if matches!(action, GridPreviousResult | GridNextResult) {
            return text::grid_action_text(
                action,
                self.table().is_some(),
                self.table().is_some_and(|tab| tab.section().is_some()),
            );
        }
        text::command_text(action)
    }

    pub(super) fn command_target(&self, action: Action) -> Option<String> {
        if action.region() == Region::Navigator
            && !matches!(action, Action::NavigatorAdd | Action::NavigatorScripts)
        {
            return self
                .workspace
                .navigator
                .current(&self.workspace.connections)
                .map(|row| {
                    fit(
                        &crate::grid::printable(row.name(&self.workspace.connections)),
                        48,
                    )
                    .0
                });
        }
        let target = if action.region() == Region::Grid || action == Action::CloseTab {
            if let Some(tab) = self.table() {
                tab.label()
            } else if let Some(tab) = self.diagram() {
                tab.label()
            } else if let Some(tab) = self.compare() {
                tab.label()
            } else if let Some(tab) = self.transfer() {
                tab.label()
            } else if action.region() == Region::Grid {
                text::command_result_target(&self.console().name, &self.active_result()?.label())
            } else {
                self.console().name.clone()
            }
        } else if matches!(
            action,
            Action::RenameConsole | Action::ChangeConnection | Action::ChooseSchema
        ) {
            self.console().name.clone()
        } else {
            return None;
        };
        Some(fit(&crate::grid::printable(&target), 48).0)
    }

    pub fn context_menu(&self) -> Vec<KeyGroup> {
        let Some(region) = self.context_region() else {
            return Vec::new();
        };
        if region == Region::Navigator {
            return self.explorer_menu();
        }
        let mut groups: Vec<KeyGroup> = Vec::new();
        for action in self.context_commands(region) {
            let Some(key) = self.shown_key(action) else {
                continue;
            };
            let title = command_group(action);
            let label =
                if action == Action::GridOpenValue && self.table().is_some_and(|tab| tab.pending) {
                    text::MENU_LOAD_GRID
                } else {
                    text::panel_command_text(action)
                };
            if let Some(group) = groups.iter_mut().find(|group| group.title == title) {
                group.keys.push((key, label));
            } else {
                groups.push(KeyGroup {
                    title,
                    keys: vec![(key, label)],
                });
            }
        }
        groups
    }

    pub(super) fn context_menu_title(&self) -> String {
        let panel = match self.context_region() {
            Some(Region::Editor) => text::REGION_EDITOR,
            Some(Region::Diagram) => text::REGION_DIAGRAM,
            Some(Region::Review) => text::REGION_REVIEW,
            _ if self.compare_index().is_some() => text::REGION_COMPARE,
            _ if self.transfer_index().is_some() => text::TITLE_TRANSFER,
            _ if self.table_index().is_some() => text::REGION_TABLE,
            _ => text::REGION_GRID,
        };
        let target = if let Some(tab) = self.table() {
            Some(tab.label())
        } else if self.editor_has_focus() {
            Some(self.console().name.clone())
        } else {
            self.command_target(Action::GridCopy)
        };
        match target {
            Some(target) => format!(
                " {} · {panel} · {} ",
                text::TITLE_PREFIX,
                fit(&crate::grid::printable(&target), 36).0
            ),
            None => format!(" {} · {panel} ", text::TITLE_PREFIX),
        }
    }

    pub(super) fn palette_actions(&self) -> Vec<Action> {
        use Action::*;
        let region = self.context_region();
        let mut actions: Vec<_> = region
            .map(|region| self.context_commands(region))
            .unwrap_or_default();
        // These commands do not depend on the row of the explorer.
        actions.extend([NavigatorAdd, NavigatorScripts]);
        if !self.workspace.navigator_focused {
            actions.extend([
                GridExport,
                GridImport,
                GridApply,
                GridClearFilters,
                AutoRefresh,
            ]);
        }
        actions.extend(Action::in_region(Region::Global).filter(|action| {
            *action != OpenPalette
                && self.fits_cursor(*action)
                && !matches!(
                    (region, action),
                    (
                        Some(Region::Navigator),
                        OpenDiagram
                            | OpenCompare
                            | OpenSessions
                            | OpenLocks
                            | OpenQueries
                            | OpenTableSizes
                            | OpenUnusedIndexes
                            | OpenStatements
                    ) | (Some(Region::Grid), FollowKey)
                )
        }));
        let mut kept = Vec::new();
        for action in actions {
            if self.command_available(action) && !kept.contains(&action) {
                kept.push(action);
            }
        }
        kept.sort_by_key(|action| {
            let first = match action {
                Stop | Commit | Rollback => 0,
                action
                    if Some(action.region()) == region
                        || (region == Some(Region::Editor)
                            && matches!(
                                action,
                                Run | RunScript
                                    | RunSubquery
                                    | Explain
                                    | ExplainAnalyze
                                    | FormatSql
                                    | SqlDiagnostics
                                    | ToggleComment
                                    | OpenHistory
                            )) =>
                {
                    1
                }
                _ => 2,
            };
            (first, command_priority(*action))
        });
        kept
    }
}

/// Returns true for an action that waits while a table has pending changes, because it
/// reads the rows again or it takes their values.
pub(super) fn waits_for_edits(action: Action) -> bool {
    use Action::*;
    matches!(
        action,
        GridCopy
            | GridCopyAs
            | GridExport
            | GridImport
            | Transfer
            | GridApply
            | GridClearFilters
            | GridSortColumn
            | GridLoadMore
            | GridPreviousResult
            | GridNextResult
            | GridReload
            | GridFollowKey
            | GridPeekKey
            | FollowKey
            | GridFilterValue
            | GridExcludeValue
    )
}

fn command_priority(action: Action) -> u8 {
    use Action::*;
    match action {
        Stop => 0,
        Commit => 1,
        Rollback => 2,
        NavigatorClearFilter | GridClearSelection => 3,
        Run | NavigatorOpen | DiagramOpen | CompareScript => 4,
        RunScript | RunSubquery | NavigatorNewConsole | DiagramStructure | CompareCopy => 5,
        GridEditCell | GridNewRow | GridDeleteRow | GridRevertCell | GridPaste => 5,
        GridSaveEdits | GridReviewEdits | GridDiscardEdits => 3,
        GridCopy | GridCopyAs => 6,
        Transfer => 5,
        GridOpenValue => 7,
        GridFind => 8,
        GridFocusFilter => 9,
        GridSortColumn => 10,
        GridOpenRow => 11,
        GridProfile
        | GridExpandJson
        | GridChart
        | GridFormat
        | GridComparePrevious
        | GridCompareConnection
        | GridView
        | ChartColumns
        | ChartKind
        | ChartShowAll
        | ChartServerCount => 14,
        GridFollowKey | GridPeekKey | GridFilterValue | GridExcludeValue => 12,
        GridLoadMore => 13,
        NavigatorStructure => 7,
        NavigatorExpand | NavigatorCollapse => 8,
        NavigatorRefresh => 9,
        NavigatorEdit => 10,
        NavigatorFilter => 11,
        NavigatorSessions
        | NavigatorLocks
        | NavigatorQueries
        | NavigatorTableSizes
        | NavigatorUnusedIndexes
        | NavigatorStatements => 12,
        NavigatorCopyName => 13,
        NavigatorMoveUp | NavigatorMoveDown | NavigatorMoveToFolder => 15,
        NavigatorGenerate => 14,
        EditorFind | EditorSuggestions | DiagramKeysOnly => 6,
        EditorSave => 30,
        EditorReplace | DiagramCopy => 7,
        EditorUndo | DiagramReload => 8,
        EditorRedo => 9,
        NavigatorDelete
        | NavigatorDeletePassword
        | NavigatorDisconnect
        | GridCancelQuery
        | GridEndSession => 100,
        _ => 50,
    }
}

fn command_group(action: Action) -> &'static str {
    use Action::*;
    match action {
        EditorSave | EditorFind | EditorReplace | EditorSuggestions => text::GROUP_CONSOLE,
        EditorUndo | EditorRedo | EditorSelectAll | EditorCopy | EditorCut | EditorPaste
        | GridSelectAll | GridToggleSelection | GridClearSelection | GridNarrow | GridWiden
        | GridAutoWidth | GridFreezeColumns | GridHideColumn | GridShowColumns
        | GridMoveColumnLeft | GridMoveColumnRight => text::GROUP_SELECTION_VIEW,
        GridProfile
        | GridExpandJson
        | GridChart
        | GridFormat
        | GridComparePrevious
        | GridCompareConnection
        | GridView
        | ChartColumns
        | ChartKind
        | ChartShowAll
        | ChartServerCount => text::GROUP_ANALYSIS,
        GridFocusFilter | GridFocusOrder | GridSortColumn | GridLoadMore | GridCountRows
        | GridPreviousResult | GridNextResult | GridReload | GridCancelQuery | GridEndSession => {
            text::GROUP_TABLE_RESULTS
        }
        action if action.region() == Region::Review => text::GROUP_REVIEW,
        _ => text::GROUP_ROW,
    }
}

/// True when a command of the grid region works while the result shows its chart. The
/// others act on cells that the chart hides. The range bar stays above the chart, so the
/// commands that focus its fields work too.
fn works_on_chart(action: Action) -> bool {
    use Action::*;
    matches!(
        action,
        GridUp
            | GridDown
            | GridLeft
            | GridRight
            | GridPageUp
            | GridPageDown
            | GridFirstColumn
            | GridLastColumn
            | GridOpenValue
            | GridToggleSelection
            | GridClearSelection
            | GridCopy
            | GridFocusFilter
            | GridFocusOrder
            | GridCloseResult
            | GridPreviousResult
            | GridNextResult
            | GridReload
            | GridCancelQuery
            | GridEndSession
            | GridExport
            | AutoRefresh
    )
}
