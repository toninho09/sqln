//! Keys, in the priority of `docs/KEYMAP.md`, and the actions of the shell.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::commands::waits_for_edits;
use super::run_sql::RunTarget;
use super::{App, Overlay, Screen};
use crate::connector::TransactionCommand;
use crate::console::{Focus, GridAction};
use crate::diagram_tab::DiagramTab;
use crate::editor::{KeyboardMode, RunScope};
use crate::input::{Action, Chord, Lookup, Region};
use crate::store::config::ExplorerSide;
use crate::table::TableFocus;
use crate::ui::text;
use crate::ui::wrap::WrappedText;

mod chain;

impl App {
    pub(super) fn vim(&self) -> bool {
        self.config.preferences.keyboard == KeyboardMode::Vim
    }

    /// Returns the panel that receives keys, without a text field.
    pub(super) fn panel(&self) -> Option<Region> {
        if self.workspace.navigator_focused {
            return (!self.workspace.navigator.filter_is_editing()).then_some(Region::Navigator);
        }
        if let Some(tab) = self.diagram() {
            return (!tab.is_searching()).then_some(Region::Diagram);
        }
        if let Some(tab) = self.compare() {
            return tab.result.search.is_none().then_some(Region::Grid);
        }
        if let Some(tab) = self.transfer() {
            return tab.result.search.is_none().then_some(Region::Grid);
        }
        if let Some(tab) = self.table() {
            let in_grid = tab.focus == TableFocus::Grid && tab.result.search.is_none();
            return in_grid.then_some(Region::Grid);
        }
        let console = self.console();
        (console.focus == Focus::Results && !console.search_is_open()).then_some(Region::Grid)
    }

    /// Returns true when the grid of the tab on screen has the focus.
    pub(super) fn grid_has_focus(&self) -> bool {
        if self.workspace.navigator_focused || self.diagram_index().is_some() {
            return false;
        }
        if self.compare_index().is_some() || self.transfer_index().is_some() {
            return true;
        }
        match self.table() {
            Some(tab) => tab.focus == TableFocus::Grid,
            None => self.console().focus == Focus::Results,
        }
    }

    /// Applies a key to the parameter fields. Field navigation and plain text stay in
    /// the fields; other keys keep their global bindings.
    fn on_parameters_key(&mut self, key: KeyEvent, chord: Chord) {
        let plain = (key.modifiers - KeyModifiers::SHIFT).is_empty();
        if key.code == KeyCode::Esc {
            self.console_mut().focus = Focus::Editor;
            return;
        }
        // Field navigation and plain text must not trigger global navigation bindings.
        if plain
            && matches!(
                key.code,
                KeyCode::Char(_)
                    | KeyCode::Tab
                    | KeyCode::Enter
                    | KeyCode::Left
                    | KeyCode::Right
                    | KeyCode::Up
                    | KeyCode::Down
                    | KeyCode::Home
                    | KeyCode::End
                    | KeyCode::PageUp
                    | KeyCode::PageDown
                    | KeyCode::Backspace
                    | KeyCode::Delete
            )
            || key.code == KeyCode::BackTab
        {
            self.console_mut().parameters.on_key(key);
            return;
        }
        if !self.on_chord(Region::Global, chord) {
            self.console_mut().parameters.on_key(key);
        }
    }

    /// Applies a key to a field of the range bar. Other keys keep their global bindings.
    fn on_range_bar_key(&mut self, key: KeyEvent, chord: Chord) {
        let plain = (key.modifiers - KeyModifiers::SHIFT).is_empty();
        let field_key = plain
            && matches!(
                key.code,
                KeyCode::Char(_)
                    | KeyCode::Enter
                    | KeyCode::Tab
                    | KeyCode::Esc
                    | KeyCode::Backspace
            )
            || key.code == KeyCode::BackTab;
        if field_key || !self.on_chord(Region::Global, chord) {
            self.on_range_key(key);
        }
    }

    /// Sends a key without a binding to the text field of the focus.
    fn on_unbound_key(&mut self, key: KeyEvent, chord: Chord, panel: Option<Region>) {
        match panel {
            Some(Region::Grid) => self.on_shifted_grid_key(chord),
            // A search that `Enter` kept has no text field, so `Esc` closes it.
            Some(Region::Diagram) if key.code == KeyCode::Esc => {
                if let Some(tab) = self.diagram_mut()
                    && tab.search.is_some()
                {
                    tab.close_search();
                }
            }
            Some(_) => {}
            None if self.workspace.navigator_focused => self.on_tree_filter_key(key),
            None if self.diagram().is_some_and(DiagramTab::is_searching) => {
                self.on_diagram_search_key(key);
            }
            // The home screen has no text field.
            None if self.home() => {}
            None if self.compare_index().is_some() => {
                if let Some(tab) = self.compare_mut() {
                    tab.result.on_search_key(key);
                }
            }
            None if self.table_index().is_some() => self.on_table_text_key(key),
            None if self.console().focus == Focus::Results => self.console_mut().on_search_key(key),
            None => self.on_editor_key(key),
        }
    }

    /// Applies a key to the range bar of the active Prometheus result. `Enter` starts a
    /// new read with the texts of the bar, and a bad value shows its reason.
    fn on_range_key(&mut self, key: KeyEvent) {
        match self.console_mut().on_range_key(key) {
            Some(Ok(statement)) => {
                let index = self.tabs.active;
                self.run_range(index, statement);
            }
            Some(Err(reason)) => self.status = Some(reason),
            None => {}
        }
    }

    /// During text input, a character is always text.
    /// `Alt+Left` and `Alt+Right` move by word in a text field, so they do not go back
    /// or forward there.
    fn is_text_key(&self, key: KeyEvent, panel: Option<Region>) -> bool {
        let plain = (key.modifiers - KeyModifiers::SHIFT).is_empty();
        let word_move = key.modifiers == KeyModifiers::ALT
            && matches!(key.code, KeyCode::Left | KeyCode::Right);
        panel.is_none()
            && ((plain && matches!(key.code, KeyCode::Char(_))) || (word_move && !self.home()))
    }

    /// Returns true when the region has a meaning for the key.
    fn on_chord(&mut self, region: Region, chord: Chord) -> bool {
        match self.config.keymap.lookup(region, chord) {
            Lookup::Action(action) => {
                if region == Region::Editor
                    && self.vim()
                    && self.console().editor.is_inserting()
                    && action == Action::EditorRedo
                {
                    self.console_mut().editor.close_suggestions();
                } else {
                    self.perform(action, false);
                }
                true
            }
            Lookup::Sequence => {
                self.input.pending_key = Some((region, vec![chord]));
                true
            }
            Lookup::None => false,
        }
    }

    /// Runs a panel command. A key without a command closes the page.
    fn on_command_page_key(&mut self, region: Region, chord: Chord) {
        if region != Region::Navigator && self.context_region() != Some(region) {
            return;
        }
        if chord == Chord::ESC {
            return;
        }
        match self.config.keymap.lookup(region, chord) {
            Lookup::Action(action) if self.context_commands(region).contains(&action) => {
                self.perform(action, false)
            }
            Lookup::Sequence
                if self.context_commands(region).iter().any(|action| {
                    self.config.keymap.keys(*action).iter().any(|key| {
                        key.split_whitespace()
                            .next()
                            .and_then(|key| Chord::parse(key).ok())
                            == Some(chord)
                    })
                }) =>
            {
                self.input.pending_key = Some((region, vec![chord]))
            }
            _ => {}
        }
    }

    fn on_sequence(&mut self, region: Region, keys: Vec<Chord>) {
        if !matches!(region, Region::Global | Region::Navigator)
            && self.context_region() != Some(region)
        {
            return;
        }
        if keys.last() == Some(&Chord::ESC) {
            return;
        }
        let mut found = self.config.keymap.sequence(region, &keys);
        if found == Lookup::None && region != Region::Global {
            found = self.config.keymap.sequence(Region::Global, &keys);
        }
        match found {
            Lookup::Action(action)
                if region == Region::Global || self.command_available(action) =>
            {
                self.perform(action, false)
            }
            Lookup::Action(_) => {}
            Lookup::Sequence => self.input.pending_key = Some((region, keys)),
            Lookup::None => {}
        }
    }

    pub(super) fn pending_prefix(&self) -> bool {
        self.input
            .pending_key
            .as_ref()
            .is_some_and(|(_, keys)| keys.len() == 1 && keys[0].is_prefix())
    }

    fn open_command_page(&mut self, region: Option<Region>) {
        self.console_mut().editor.close_suggestions();
        if let Some(tab) = self.table_mut() {
            tab.list = None;
        }
        self.input.command_page = region;
    }

    fn perform_editor_command(&mut self, action: Action) {
        if !self.editor_has_focus() {
            return;
        }
        self.ensure_active_catalog();
        let index = self.tabs.active;
        let connection = self.catalog_for(index);
        let console = &mut self.tabs.consoles[index];
        let catalog = self
            .workspace
            .editor_catalog(connection, console.connection);
        console.editor.on_command(action, catalog);
        self.request_missing_columns(index);
    }

    /// Shift changes a move of the grid into a selection.
    fn on_shifted_grid_key(&mut self, chord: Chord) {
        let Some(plain) = chord.without_shift() else {
            return;
        };
        if let Lookup::Action(action) = self.config.keymap.lookup(Region::Grid, plain)
            && action.extends_selection()
        {
            self.perform(action, true);
        }
    }

    fn on_editor_key(&mut self, key: KeyEvent) {
        self.ensure_active_catalog();
        let index = self.tabs.active;
        let connection = self.catalog_for(index);
        // The catalog and the console are separate parts of the application.
        let console = &mut self.tabs.consoles[index];
        let catalog = self
            .workspace
            .editor_catalog(connection, console.connection);
        console.editor.on_key(key, catalog);
        self.request_missing_columns(index);
    }

    pub(super) fn perform(&mut self, action: Action, extend: bool) {
        if action.region() == Region::Review {
            self.perform_review(action);
            return;
        }
        if self.perform_before_screen(action) {
            return;
        }
        let done = match self.tabs.screen {
            Screen::Diagram(_) => self.perform_on_diagram(action),
            Screen::Compare(_) => self.perform_on_compare(action),
            Screen::Transfer(_) => self.perform_on_transfer(action),
            Screen::Table(_) => self.perform_on_table(action),
            Screen::Console => false,
        };
        if done {
            return;
        }
        self.perform_on_console(action, extend);
    }

    /// Applies the refusals and the commands that act before the screen. Returns true
    /// when the action needs nothing more.
    fn perform_before_screen(&mut self, action: Action) -> bool {
        if self.review_blocks(action) {
            self.refuse_review_edit();
            return true;
        }
        if self
            .table()
            .is_some_and(|tab| !tab.result.edits.is_empty() || tab.edit_uncertain)
            && waits_for_edits(action)
            && self.pending_edit_guard()
        {
            return true;
        }
        if self.home() && !self.home_allows(action) {
            return true;
        }
        if matches!(
            action,
            Action::GridProfile
                | Action::GridChart
                | Action::GridComparePrevious
                | Action::GridCompareConnection
        ) {
            self.perform_analysis(action);
            return true;
        }
        if action == Action::GridExpandJson {
            self.expand_json_column();
            return true;
        }
        if matches!(
            action,
            Action::GridView
                | Action::ChartColumns
                | Action::ChartKind
                | Action::ChartShowAll
                | Action::ChartServerCount
        ) {
            self.perform_chart(action);
            return true;
        }
        if action == Action::Stop
            && self.workspace.navigator_focused
            && let Some(connection) = self.url_copy_at_focus()
        {
            self.stop_url_copy(connection);
            return true;
        }
        false
    }

    /// Runs an action of the console screen, or of the regions that every screen shares.
    fn perform_on_console(&mut self, action: Action, extend: bool) {
        match action {
            Action::EditorAiComplete => self.start_ai_with(None),
            Action::EditorAiCompleteRequest => self.open_ai_request(),
            Action::AiExplainError => self.start_ai_explain_error(),
            Action::AiExplainPlan => self.start_ai_explain_plan(),
            Action::EditorAiAccept => self.decide_ghost(true),
            Action::EditorAiReject => self.decide_ghost(false),
            Action::EditorAiCancel => self.cancel_ai(),
            Action::AgentSessions => self.open_agent_sessions(),
            Action::AgentReview => self.open_agent_proposals(),
            Action::AgentDirect => self.toggle_agent_direct(),
            Action::AgentStop => self.stop_agent_tasks(),
            Action::AgentSqlToConsole => self.agent_sql_to_console(),
            Action::AgentSqlClear => self.agent_sql_clear(),
            Action::AutoRefresh => self.open_auto_refresh(),
            Action::AgentSession => self.open_tab_agent_session(),
            Action::AgentTasks => self.open_agent_tasks(),
            Action::Run => self.run(RunTarget::Statements(RunScope::Default)),
            Action::RunScript => self.run(RunTarget::Statements(RunScope::Script)),
            Action::RunSubquery => {
                if self.command_available(action) {
                    self.run(RunTarget::Statements(RunScope::Subquery));
                } else {
                    self.status = Some(text::SUBQUERY_UNAVAILABLE.to_owned());
                }
            }
            Action::Explain => self.run(RunTarget::Plan { analyze: false }),
            Action::ExplainAnalyze => self.run(RunTarget::Plan { analyze: true }),
            Action::FormatSql => self.format_console(),
            Action::SqlDiagnostics => self.show_sql_diagnostics(),
            Action::FocusParameters => self.focus_parameters(),
            Action::ToggleParameters => self.toggle_parameters(),
            Action::ToggleComment => self.comment_console(),
            Action::ToggleSessionPin => self.toggle_pin(),
            Action::OpenHistory => self.open_history(),
            Action::OpenObject => self.open_object(super::objects::ObjectIntent::Open),
            Action::WhereUsed => self.open_object(super::objects::ObjectIntent::Usages),
            Action::PeekObject => self.open_object(super::objects::ObjectIntent::Peek),
            Action::OpenStatementRuns => self.open_statement_runs(),
            Action::OpenSessions => self.open_sessions(),
            Action::OpenLocks => self.open_locks(),
            Action::OpenQueries => self.open_monitor(crate::structure::Scope::Queries),
            Action::OpenTableSizes => self.open_monitor(crate::structure::Scope::TableSizes),
            Action::OpenUnusedIndexes => self.open_monitor(crate::structure::Scope::UnusedIndexes),
            Action::OpenStatements => self.open_monitor(crate::structure::Scope::Statements),
            Action::OpenSqlFile => self.start_open_sql_file(),
            Action::InsertSnippet => self.open_snippet_search(),
            Action::SaveSnippet => self.open_save_snippet(),
            Action::OpenDiagram => self.open_diagram_here(),
            Action::OpenCompare => self.open_compare_here(),
            // A table tab follows the key before this match.
            Action::FollowKey => self.status = Some(text::FOLLOW_REFUSED.to_owned()),
            Action::ExplorerCommands => self.open_command_page(Some(Region::Navigator)),
            Action::ContextCommands => self.open_command_page(self.context_region()),
            Action::EditorSave => self.save_now(),
            action if action.region() == Region::Editor => self.perform_editor_command(action),
            Action::Stop => {
                if !self.stop(self.tabs.active)
                    && let Some(connection) = self.url_copy_at_focus()
                {
                    self.stop_url_copy(connection);
                }
            }
            Action::ToggleMode => self.toggle_mode(),
            Action::Commit => self.transaction(TransactionCommand::Commit),
            Action::Rollback => self.transaction(TransactionCommand::Rollback),
            Action::Help => self.open_keys(),
            Action::OpenPalette => self.open_palette(),
            Action::GlobalSearch => self.open_search(),
            Action::CloseTab => self.close_step(self.console().id),
            Action::Quit => self.request_exit(),
            Action::NextTab => self.switch_tab(true),
            Action::PreviousTab => self.switch_tab(false),
            Action::NavigateBack => self.navigate(false),
            Action::NavigateForward => self.navigate(true),
            Action::ToggleNavigator => self.toggle_navigator(),
            Action::ChooseSchema => self.open_picker(),
            Action::ReloadConfig => self.reload_config(),
            Action::RenameConsole => self.start_rename(),
            Action::ChangeConnection => self.start_connection_change(),
            Action::OpenSettings => self.open_settings(),
            Action::GridExport => {
                if self.chart_shown() {
                    self.open_chart_save();
                } else {
                    self.open_export();
                }
            }
            Action::GridImport => self.open_import(),
            Action::Transfer => self.open_transfer(),
            Action::GridCopyAs => self.open_copy_as(),
            Action::GridFormat => self.open_column_format(),
            // A table tab takes the value before this match.
            Action::GridFilterValue | Action::GridExcludeValue => {
                self.status = Some(text::VALUE_FILTER_REFUSED.to_owned());
            }
            Action::FocusLeft | Action::FocusRight if action == self.explorer_entry() => {
                self.focus_navigator();
            }
            Action::FocusLeft | Action::FocusRight => self.workspace.navigator_focused = false,
            Action::FocusUp => self.focus_console(Focus::Editor),
            Action::FocusDown => self.focus_console(Focus::Results),
            Action::NavigatorUp
            | Action::NavigatorDown
            | Action::NavigatorCollapse
            | Action::NavigatorExpand
            | Action::NavigatorOpen
            | Action::NavigatorNewConsole
            | Action::NavigatorRefresh
            | Action::NavigatorDisconnect
            | Action::NavigatorEdit
            | Action::NavigatorDelete
            | Action::NavigatorAdd
            | Action::NavigatorScripts
            | Action::NavigatorDeletePassword
            | Action::NavigatorStructure
            | Action::NavigatorDiagram
            | Action::NavigatorCompare
            | Action::NavigatorTableForm
            | Action::NavigatorSessions
            | Action::NavigatorLocks
            | Action::NavigatorQueries
            | Action::NavigatorTableSizes
            | Action::NavigatorUnusedIndexes
            | Action::NavigatorStatements
            | Action::NavigatorGenerate
            | Action::NavigatorImport
            | Action::NavigatorCopyName
            | Action::NavigatorMoveUp
            | Action::NavigatorMoveDown
            | Action::NavigatorMoveToFolder
            | Action::NavigatorFilter
            | Action::NavigatorClearFilter => self.on_navigator_action(action),
            _ => self.on_grid_action(action, extend),
        }
    }

    fn focus_parameters(&mut self) {
        self.workspace.navigator_focused = false;
        let console = self.console_mut();
        console.parameters.collapsed = false;
        console.editor.close_suggestions();
        console.focus = Focus::Parameters;
    }

    fn toggle_parameters(&mut self) {
        let console = self.console_mut();
        console.parameters.collapsed = !console.parameters.collapsed;
        if console.parameters.collapsed && console.focus == Focus::Parameters {
            console.focus = Focus::Editor;
        }
    }

    fn on_grid_action(&mut self, action: Action, extend: bool) {
        let budget = self.runtime.budget.clone();
        let vim = self.vim();
        let outcome = match self.tabs.screen {
            Screen::Compare(index) => self.tabs.compares[index]
                .result
                .on_action(action, extend, vim),
            Screen::Transfer(index) => self.tabs.transfers[index]
                .result
                .on_action(action, extend, vim),
            Screen::Table(index) => self.tabs.tables[index]
                .result
                .on_action(action, extend, vim),
            Screen::Console | Screen::Diagram(_) => {
                self.console_mut().on_results_action(action, extend)
            }
        };
        let cell = self.table().map(|tab| super::CellRef {
            console: tab.id,
            row: tab.result.view.row,
            col: tab.result.view.col,
        });
        let editable = self.can_edit_cell();
        match outcome {
            GridAction::None => {}
            GridAction::Copy(tsv) => self.copy(&tsv),
            GridAction::OpenValue {
                title,
                text,
                footer,
                other,
            } => {
                let formatted = self
                    .config
                    .persist
                    .as_ref()
                    .is_none_or(|item| item.format_json);
                let has_json = other.as_ref().is_some_and(|item| item.2);
                let (contents, footer, other, showing_json) = match other {
                    Some((form, form_footer, true)) if formatted => (
                        WrappedText::from_source(form.source()),
                        form_footer,
                        Some((text.source(), footer, false)),
                        true,
                    ),
                    Some((form, form_footer, true)) => (
                        WrappedText::from_source(text.source()),
                        footer,
                        Some((form.source(), form_footer, true)),
                        false,
                    ),
                    Some((form, form_footer, false)) => (
                        WrappedText::from_source(text.source()),
                        footer,
                        Some((form.source(), form_footer, false)),
                        false,
                    ),
                    None => (WrappedText::from_source(text.source()), footer, None, false),
                };
                let mut contents = contents;
                if has_json {
                    contents.highlight_json();
                }
                self.modals.overlay = Some(Overlay {
                    _analysis_memory: None,
                    _ai_memory: None,
                    title,
                    contents,
                    footer,
                    scroll: 0,
                    dragging: false,
                    other,
                    showing_json,
                    row: None,
                    edit: cell.filter(|_| editable),
                    open: None,
                });
            }
            GridAction::OpenRow(row) => self.show_row(row, 0),
            GridAction::CloseResult => {
                let held = self.has_export(self.console().id);
                if held || !self.console_mut().close_result(&budget) {
                    self.status = Some(text::RESULT_READING.to_owned());
                }
            }
            GridAction::Status(status) if status.is_empty() => {}
            GridAction::Status(status) => self.status = Some(status),
        }
    }

    /// Opens the window of a row of the grid on screen.
    fn show_row(&mut self, row: usize, scroll: usize) {
        let window = self.active_result().and_then(|item| item.row_window(row));
        let Some(window) = window else { return };
        let edit = if self.can_edit_cell() {
            self.table().map(|tab| super::CellRef {
                console: tab.id,
                row,
                col: tab.result.view.col,
            })
        } else {
            None
        };
        self.modals.overlay = Some(Overlay {
            _analysis_memory: None,
            _ai_memory: None,
            title: window.title,
            contents: WrappedText::with_indent(window.text, window.indent),
            footer: window.footer,
            scroll,
            dragging: false,
            other: None,
            showing_json: false,
            row: Some(row),
            edit,
            open: None,
        });
    }

    /// Shows the row before or after the row of the window. It stops at the loaded rows,
    /// and the cursor of the grid goes with it. The window keeps its scroll, so that
    /// the same columns stay in sight.
    pub(super) fn step_row_window(&mut self, forward: bool) {
        let Some((row, scroll)) = self
            .modals
            .overlay
            .as_ref()
            .and_then(|overlay| Some((overlay.row?, overlay.scroll)))
        else {
            return;
        };
        let next = if forward {
            row + 1
        } else {
            row.saturating_sub(1)
        };
        let result = match self.tabs.screen {
            Screen::Compare(index) => Some(&mut self.tabs.compares[index].result),
            Screen::Transfer(index) => Some(&mut self.tabs.transfers[index].result),
            Screen::Table(index) => Some(&mut self.tabs.tables[index].result),
            Screen::Console | Screen::Diagram(_) => {
                let console = &mut self.tabs.consoles[self.tabs.active];
                console.results.get_mut(console.active)
            }
        };
        let Some(result) = result.filter(|item| next != row && next < item.table.rows.len()) else {
            return;
        };
        result
            .view
            .move_to(next, result.view.col, &result.table, false);
        self.show_row(next, scroll);
    }

    pub(super) fn focus_navigator(&mut self) {
        if !self.workspace.navigator.collapsed {
            self.console_mut().editor.close_suggestions();
            self.workspace.navigator_focused = true;
        }
    }

    fn focus_console(&mut self, focus: Focus) {
        self.workspace.navigator_focused = false;
        let console = self.console_mut();
        if focus == Focus::Results {
            console.editor.close_suggestions();
        }
        console.focus = focus;
    }

    /// Returns the focus key toward the side of the explorer. The other focus key
    /// leaves the explorer.
    pub(super) fn explorer_entry(&self) -> Action {
        match self.config.preferences.explorer_side {
            ExplorerSide::Left => Action::FocusLeft,
            ExplorerSide::Right => Action::FocusRight,
        }
    }

    /// Returns true for an action that acts on the home screen: a command of the
    /// explorer, the focus key toward the explorer, or a command that needs no tab.
    pub(super) fn home_allows(&self, action: Action) -> bool {
        action == self.explorer_entry()
            || (action == Action::Stop && self.url_copy_at_focus().is_some())
            || home_allows(action)
    }

    fn toggle_navigator(&mut self) {
        self.workspace.navigator.collapsed = !self.workspace.navigator.collapsed;
        if self.workspace.navigator.collapsed {
            self.workspace.navigator_focused = false;
        } else if self.home() {
            self.focus_navigator();
        }
    }

    /// The user saw the end of the run of the tab on screen, so its mark goes.
    pub(super) fn leave_tab(&mut self) {
        match self.screen_item_mut() {
            Some(tab) => tab.run_mut().seen(),
            None => self.console_mut().run.seen(),
        }
    }

    pub(super) fn select_console(&mut self, index: usize) {
        if index < self.tabs.consoles.len() {
            self.console_mut().editor.close_suggestions();
            if !self.console_on_screen() || self.tabs.active != index {
                self.leave_tab();
            }
            self.tabs.active = index;
            self.tabs.screen = Screen::Console;
            self.sync_command_history();
        }
    }

    pub(super) fn continue_overlay_search(&mut self, deadline: std::time::Instant) {
        if let Some(overlay) = &mut self.modals.overlay
            && let Some(row) = overlay.contents.continue_search(deadline)
        {
            overlay.scroll = row;
        }
    }

    pub(super) fn copy(&mut self, text: &str) {
        use crate::clipboard::CopyOutcome;
        let outcome = self.clipboard.borrow_mut().copy(text);
        self.status = Some(
            match outcome {
                CopyOutcome::Copied => text::COPIED,
                CopyOutcome::SentToTerminal => text::COPY_SENT_TO_TERMINAL,
                CopyOutcome::Failed => text::COPY_FAILED,
            }
            .to_owned(),
        );
    }
}

/// Returns true for a command of the explorer, or a command that needs no tab.
fn home_allows(action: Action) -> bool {
    if matches!(action, Action::AgentSessions | Action::AgentStop) {
        return true;
    }
    use Action::*;
    action.region() == Region::Navigator
        || matches!(
            action,
            Help | OpenPalette
                | GlobalSearch
                | NavigateBack
                | NavigateForward
                | Quit
                | ToggleNavigator
                | ReloadConfig
                | OpenSettings
                | ExplorerCommands
                | ContextCommands
                | OpenSessions
                | OpenLocks
                | OpenQueries
                | OpenTableSizes
                | OpenUnusedIndexes
                | OpenStatements
                | OpenDiagram
                | OpenCompare
                | OpenSqlFile
        )
}
