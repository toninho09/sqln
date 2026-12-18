//! The settings dialog. It edits the preferences of one scope and writes nothing
//! before the save.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use sqln_core::cycle::{dialog_stops, next_choice, next_optional};

use crate::ai::{Credential, Provider, Reasoning};
use crate::editor::DEFAULT_UNDO_LIMIT;
use crate::input::SuggestionKeys;

pub mod shortcuts;
pub mod themes;
use crate::line_input::LineInput;
use crate::store::Scope;
use crate::store::config::{
    AgentAccess, AgentDefault, DEFAULT_AUDIT_PRODUCTION, DEFAULT_BELL_AFTER_SECONDS,
    DEFAULT_CAP_IN_SQL, DEFAULT_CHART_AUTO_OPEN, DEFAULT_FORMAT_JSON, DEFAULT_MCP,
    DEFAULT_MCP_REMEMBER_CLIENTS, DEFAULT_PIN_SESSIONS, DEFAULT_PRODUCTION_ROW_LIMIT,
    DEFAULT_QUERY_HISTORY, DEFAULT_REOPEN_TABS, DEFAULT_SHOW_SYSTEM_COMMANDS, ExplorerSide,
    HeaderSort, KeyboardName, Keymaps, NumberFormat, Preferences, ThemeName,
};
use crate::ui::text;
use crate::ui::theme::ThemeCatalog;
use shortcuts::Shortcuts;
use std::collections::HashSet;
use themes::Themes;

mod fields;
pub use self::fields::*;
mod draft;
use draft::*;

const MEBIBYTE: usize = 1024 * 1024;

pub enum SettingsRequest {
    AiTest,
    None,
    Cancel,
    Save,
}

pub struct SettingsForm {
    pub focus: Field,
    /// The index of the open section in `SECTIONS`.
    pub section: usize,
    pub scope: Scope,
    pub note: Option<String>,
    /// True while a vault write or a connection test runs.
    pub ai_busy: bool,
    pub shortcuts: Shortcuts,
    pub themes: Themes,
    global: Preferences,
    project: Option<Preferences>,
    global_draft: Draft,
    project_draft: Option<Draft>,
}

impl SettingsForm {
    /// Opens on the project when one exists, as the connection form does. The focus
    /// starts on the sidebar.
    pub fn new(global: Preferences, project: Option<Preferences>) -> Self {
        Self::with_themes(global, project, ThemeCatalog::default(), HashSet::new())
    }

    /// Opens with the custom themes of both scopes, and the ids that a connection
    /// uses, so a theme in use cannot go away.
    pub fn with_themes(
        global: Preferences,
        project: Option<Preferences>,
        custom: ThemeCatalog,
        used: HashSet<String>,
    ) -> Self {
        let scope = if project.is_some() {
            Scope::Project
        } else {
            Scope::Global
        };
        Self {
            focus: Field::Sections,
            section: 0,
            scope,
            note: None,
            ai_busy: false,
            shortcuts: Shortcuts::new(
                project
                    .as_ref()
                    .and_then(|p| p.keyboard_mode)
                    .or(global.keyboard_mode),
            ),
            themes: Themes::new(custom, used),
            global_draft: Draft::of(&global, &global),
            project_draft: project.as_ref().map(|p| Draft::of(p, &global)),
            global,
            project,
        }
    }

    fn draft(&self) -> &Draft {
        match (self.scope, &self.project_draft) {
            (Scope::Project, Some(draft)) => draft,
            _ => &self.global_draft,
        }
    }

    fn draft_mut(&mut self) -> &mut Draft {
        match (self.scope, &mut self.project_draft) {
            (Scope::Project, Some(draft)) => draft,
            _ => &mut self.global_draft,
        }
    }

    pub fn has_project(&self) -> bool {
        self.project.is_some()
    }

    pub fn keyboard(&self) -> Option<KeyboardName> {
        self.draft().keyboard
    }

    pub fn reopen_tabs(&self) -> Option<bool> {
        self.draft().reopen_tabs
    }

    pub fn query_history(&self) -> Option<bool> {
        self.draft().query_history
    }

    pub fn audit_production(&self) -> Option<bool> {
        self.draft().audit_production
    }

    pub fn format_json(&self) -> Option<bool> {
        self.draft().format_json
    }

    pub fn chart_auto_open(&self) -> Option<bool> {
        self.draft().chart_auto_open
    }

    pub fn show_system_commands(&self) -> Option<bool> {
        self.draft().show_system_commands
    }

    pub fn pin_sessions(&self) -> Option<bool> {
        self.draft().pin_sessions
    }

    pub fn cap_in_sql(&self) -> Option<bool> {
        self.draft().cap_in_sql
    }

    pub fn suggestion_keys(&self) -> Option<SuggestionKeys> {
        self.draft().suggestion_keys
    }

    pub fn explorer_side(&self) -> Option<ExplorerSide> {
        self.draft().explorer_side
    }

    pub fn header_sort(&self) -> Option<HeaderSort> {
        self.draft().header_sort
    }

    pub fn chart_numbers(&self) -> Option<NumberFormat> {
        self.draft().chart_numbers
    }

    pub fn theme(&self) -> Option<ThemeName> {
        self.draft().theme.clone()
    }

    pub fn mcp(&self) -> Option<bool> {
        self.draft().mcp
    }

    pub fn mcp_default(&self) -> Option<AgentDefault> {
        self.draft().mcp_default
    }

    pub fn mcp_max(&self) -> Option<AgentAccess> {
        self.draft().mcp_max
    }

    pub fn mcp_remember(&self) -> Option<bool> {
        self.draft().mcp_remember
    }

    /// Returns the theme that a save of this scope gives. A project value has priority
    /// over a global value.
    pub fn saved_theme(&self) -> Option<ThemeName> {
        let draft = self.draft().theme.clone();
        match (self.scope, &self.project) {
            (Scope::Project, _) => draft.or_else(|| self.global.theme.clone()),
            (Scope::Global, Some(project)) => project.theme.clone().or(draft),
            (Scope::Global, None) => draft,
        }
    }

    /// Returns the field of a number, with the cursor position.
    pub fn input(&self, field: Field) -> Option<&LineInput> {
        let draft = self.draft();
        match field {
            Field::PageSize => Some(&draft.page_size),
            Field::RowCap => Some(&draft.row_cap),
            Field::MaxScan => Some(&draft.max_scan),
            Field::BatchMessages => Some(&draft.batch_messages),
            Field::BatchBytes => Some(&draft.batch_bytes),
            Field::Budget => Some(&draft.budget),
            Field::UndoLimit => Some(&draft.undo_limit),
            Field::BellAfter => Some(&draft.bell_after),
            Field::ProductionRowLimit => Some(&draft.production_row_limit),
            Field::AiModel => Some(&draft.ai.model),
            Field::AiEndpoint => Some(&draft.ai.endpoint),
            Field::AiPath => Some(&draft.ai.path),
            Field::AiKey => Some(&draft.ai.key),
            Field::AiContext => Some(&draft.ai.context),
            Field::AiOutput => Some(&draft.ai.output),
            Field::AiTimeout => Some(&draft.ai.timeout),
            Field::AiSimultaneous => Some(&draft.ai.simultaneous),
            Field::ThemeName => self.themes.editor().map(|editor| &editor.name),
            Field::ThemeColors => self
                .themes
                .editor()
                .map(|editor| &editor.hexes[editor.cursor]),
            _ => None,
        }
    }

    fn input_mut(&mut self) -> Option<&mut LineInput> {
        let field = self.focus;
        match field {
            Field::ThemeName => return self.themes.editor_mut().map(|editor| &mut editor.name),
            Field::ThemeColors => {
                return self
                    .themes
                    .editor_mut()
                    .map(|editor| &mut editor.hexes[editor.cursor]);
            }
            _ => {}
        }
        let draft = self.draft_mut();
        match field {
            Field::PageSize => Some(&mut draft.page_size),
            Field::RowCap => Some(&mut draft.row_cap),
            Field::MaxScan => Some(&mut draft.max_scan),
            Field::BatchMessages => Some(&mut draft.batch_messages),
            Field::BatchBytes => Some(&mut draft.batch_bytes),
            Field::Budget => Some(&mut draft.budget),
            Field::UndoLimit => Some(&mut draft.undo_limit),
            Field::BellAfter => Some(&mut draft.bell_after),
            Field::ProductionRowLimit => Some(&mut draft.production_row_limit),
            Field::AiModel => Some(&mut draft.ai.model),
            Field::AiEndpoint => Some(&mut draft.ai.endpoint),
            Field::AiPath => Some(&mut draft.ai.path),
            Field::AiKey => Some(&mut draft.ai.key),
            Field::AiContext => Some(&mut draft.ai.context),
            Field::AiOutput => Some(&mut draft.ai.output),
            Field::AiTimeout => Some(&mut draft.ai.timeout),
            Field::AiSimultaneous => Some(&mut draft.ai.simultaneous),
            _ => None,
        }
    }

    /// Returns the text for a value that this scope does not declare.
    pub fn inherited(&self, field: Field) -> String {
        let from_global = self.scope == Scope::Project;
        let global = &self.global;
        let value = match field {
            Field::Keyboard => global.keyboard_mode.map(text::keyboard_name),
            Field::PageSize => global.page_size.map(|value| value.to_string()),
            Field::RowCap => global.row_cap.map(|value| value.to_string()),
            Field::MaxScan => global.max_scan.map(|value| value.to_string()),
            Field::BatchMessages => global.batch_messages.map(|value| value.to_string()),
            Field::BatchBytes => global.batch_bytes.map(|value| value.to_string()),
            Field::CapInSql => global
                .cap_in_sql
                .map(|value| text::on_off(value).to_owned()),
            Field::Budget => mebibytes(global.grid_budget_bytes).map(|value| value.to_string()),
            Field::UndoLimit => mebibytes(global.undo_limit_bytes).map(|value| value.to_string()),
            Field::BellAfter => global.bell_after_seconds.map(|value| value.to_string()),
            Field::ProductionRowLimit => global.production_row_limit.map(|value| value.to_string()),
            Field::ReopenTabs => global
                .reopen_tabs
                .map(|value| text::on_off(value).to_owned()),
            Field::QueryHistory => global
                .query_history
                .map(|value| text::on_off(value).to_owned()),
            Field::AuditProduction => global
                .audit_production
                .map(|value| text::on_off(value).to_owned()),
            Field::ShowSystemCommands => global
                .show_system_commands
                .map(|value| text::on_off(value).to_owned()),
            Field::PinSessions => global
                .pin_sessions
                .map(|value| text::on_off(value).to_owned()),
            Field::FormatJson => global
                .format_json
                .map(|value| text::on_off(value).to_owned()),
            Field::ChartAutoOpen => global
                .chart_auto_open
                .map(|value| text::on_off(value).to_owned()),
            Field::SuggestionKeys => global
                .suggestion_keys
                .map(|keys| text::suggestion_keys_name(keys).to_owned()),
            Field::Theme => global
                .theme
                .as_ref()
                .map(|name| text::theme_label(name, &self.themes.view())),
            Field::ExplorerSide => global
                .explorer_side
                .map(|side| text::explorer_side_name(side).to_owned()),
            Field::HeaderSort => global
                .header_sort
                .map(|sort| text::header_sort_name(sort).to_owned()),
            Field::ChartNumbers => global
                .chart_numbers
                .map(|format| text::chart_number_format(format).to_owned()),
            Field::Mcp => global.mcp.map(|value| text::on_off(value).to_owned()),
            Field::McpDefault => global
                .mcp_default_access
                .map(|value| text::agent_default_name(value).to_owned()),
            Field::McpMax => global
                .mcp_max_access
                .map(|value| text::agent_access_name(value).to_owned()),
            Field::McpRemember => global
                .mcp_remember_clients
                .map(|value| text::on_off(value).to_owned()),
            Field::AiEnabled => global
                .ai_completion
                .as_ref()
                .and_then(|p| p.enabled)
                .map(|value| text::on_off(value).to_owned()),
            _ => None,
        };
        match (from_global, value) {
            (true, Some(value)) => text::from_global(&value),
            _ if field == Field::ReopenTabs => {
                text::default_value(text::on_off(DEFAULT_REOPEN_TABS))
            }
            _ if field == Field::QueryHistory => {
                text::default_value(text::on_off(DEFAULT_QUERY_HISTORY))
            }
            _ if field == Field::AuditProduction => {
                text::default_value(text::on_off(DEFAULT_AUDIT_PRODUCTION))
            }
            _ if field == Field::ShowSystemCommands => {
                text::default_value(text::on_off(DEFAULT_SHOW_SYSTEM_COMMANDS))
            }
            _ if field == Field::PinSessions => {
                text::default_value(text::on_off(DEFAULT_PIN_SESSIONS))
            }
            _ if field == Field::FormatJson => {
                text::default_value(text::on_off(DEFAULT_FORMAT_JSON))
            }
            _ if field == Field::ChartAutoOpen => {
                text::default_value(text::on_off(DEFAULT_CHART_AUTO_OPEN))
            }
            _ if field == Field::CapInSql => text::default_value(text::on_off(DEFAULT_CAP_IN_SQL)),
            _ if field == Field::BellAfter => {
                text::default_value(&DEFAULT_BELL_AFTER_SECONDS.to_string())
            }
            _ if field == Field::ProductionRowLimit => {
                text::default_value(&DEFAULT_PRODUCTION_ROW_LIMIT.to_string())
            }
            _ if field == Field::SuggestionKeys => {
                text::default_value(text::suggestion_keys_name(SuggestionKeys::default()))
            }
            _ if field == Field::UndoLimit => {
                text::default_value(&(DEFAULT_UNDO_LIMIT / MEBIBYTE).to_string())
            }
            _ if field == Field::Theme => {
                text::default_value(text::theme_name(&ThemeName::default()))
            }
            _ if field == Field::ExplorerSide => {
                text::default_value(text::explorer_side_name(ExplorerSide::default()))
            }
            _ if field == Field::HeaderSort => {
                text::default_value(text::header_sort_name(HeaderSort::default()))
            }
            _ if field == Field::ChartNumbers => {
                text::default_value(text::chart_number_format(NumberFormat::default()))
            }
            _ if field == Field::Mcp => text::default_value(text::on_off(DEFAULT_MCP)),
            _ if field == Field::McpDefault => {
                text::default_value(text::agent_default_name(AgentDefault::default()))
            }
            _ if field == Field::McpMax => {
                text::default_value(text::agent_access_name(AgentAccess::default()))
            }
            _ if field == Field::McpRemember => {
                text::default_value(text::on_off(DEFAULT_MCP_REMEMBER_CLIENTS))
            }
            _ if field == Field::AiEnabled => text::default_value(text::on_off(false)),
            _ => text::VALUE_DEFAULT.to_owned(),
        }
    }

    /// Returns the places of the focus, in the order of `Tab`. The fields of the closed
    /// sections are not in the list.
    fn stops(&self) -> Vec<Field> {
        if self.themes.is_editing() {
            return self.theme_stops().to_vec();
        }
        let lead =
            std::iter::once(Field::Sections).chain(self.has_project().then_some(Field::Scope));
        let fields = SECTIONS[self.section].fields;
        let fields = if fields.contains(&Field::ShortcutCommands) {
            self.shortcut_stops()
        } else if fields.contains(&Field::Themes) {
            self.theme_stops()
        } else {
            fields
        };
        dialog_stops(lead, fields.iter().copied(), [Field::Save, Field::Cancel])
    }

    fn move_focus(&mut self, forward: bool) {
        self.focus = next_choice(&self.stops(), self.focus, forward);
    }

    /// `Up` and `Down` open another section from the sidebar, and move the focus elsewhere.
    fn step(&mut self, forward: bool) {
        if self.focus == Field::Sections {
            let order: Vec<usize> = (0..SECTIONS.len()).collect();
            self.section = next_choice(&order, self.section, forward);
            self.shortcuts.editing = false;
            self.themes.cancel();
        } else {
            self.move_focus(forward);
        }
    }

    /// The scope and the choices change with the side keys.
    fn change(&mut self, forward: bool) {
        match self.focus {
            Field::Scope if self.has_project() => {
                self.scope = match self.scope {
                    Scope::Global => Scope::Project,
                    Scope::Project => Scope::Global,
                };
            }
            Field::Keyboard => {
                let order = [
                    None,
                    Some(KeyboardName::Conventional),
                    Some(KeyboardName::Vim),
                ];
                self.draft_mut().keyboard = next_choice(&order, self.draft().keyboard, forward);
            }
            Field::ReopenTabs => {
                self.draft_mut().reopen_tabs = next_bool(self.draft().reopen_tabs, forward);
            }
            Field::QueryHistory => {
                self.draft_mut().query_history = next_bool(self.draft().query_history, forward);
            }
            Field::AuditProduction => {
                self.draft_mut().audit_production =
                    next_bool(self.draft().audit_production, forward);
            }
            Field::ShowSystemCommands => {
                self.draft_mut().show_system_commands =
                    next_bool(self.draft().show_system_commands, forward);
            }
            Field::PinSessions => {
                self.draft_mut().pin_sessions = next_bool(self.draft().pin_sessions, forward);
            }
            Field::FormatJson => {
                self.draft_mut().format_json = next_bool(self.draft().format_json, forward);
            }
            Field::ChartAutoOpen => {
                self.draft_mut().chart_auto_open = next_bool(self.draft().chart_auto_open, forward);
            }
            Field::CapInSql => {
                self.draft_mut().cap_in_sql = next_bool(self.draft().cap_in_sql, forward);
            }
            Field::SuggestionKeys => {
                let order = [
                    None,
                    Some(SuggestionKeys::Tab),
                    Some(SuggestionKeys::Enter),
                    Some(SuggestionKeys::Both),
                ];
                self.draft_mut().suggestion_keys =
                    next_choice(&order, self.draft().suggestion_keys, forward);
            }
            Field::ExplorerSide => {
                let order = [None, Some(ExplorerSide::Left), Some(ExplorerSide::Right)];
                self.draft_mut().explorer_side =
                    next_choice(&order, self.draft().explorer_side, forward);
            }
            Field::HeaderSort => {
                let order = [None, Some(HeaderSort::Memory), Some(HeaderSort::Database)];
                self.draft_mut().header_sort =
                    next_choice(&order, self.draft().header_sort, forward);
            }
            Field::ChartNumbers => {
                let order = [
                    None,
                    Some(NumberFormat::ThinSpace),
                    Some(NumberFormat::Comma),
                    Some(NumberFormat::Dot),
                    Some(NumberFormat::Plain),
                ];
                self.draft_mut().chart_numbers =
                    next_choice(&order, self.draft().chart_numbers, forward);
            }
            Field::Theme => {
                let choices = self.themes.choices();
                self.draft_mut().theme =
                    next_optional(&choices, self.draft().theme.clone(), forward);
            }
            Field::ThemeBase => {
                self.themes.change_base(forward);
            }
            Field::Mcp => {
                self.draft_mut().mcp = next_bool(self.draft().mcp, forward);
            }
            Field::McpDefault => {
                self.draft_mut().mcp_default =
                    next_optional(&AgentDefault::ALL, self.draft().mcp_default, forward);
            }
            Field::McpMax => {
                self.draft_mut().mcp_max =
                    next_optional(&AgentAccess::ALL, self.draft().mcp_max, forward);
            }
            Field::McpRemember => {
                self.draft_mut().mcp_remember = next_bool(self.draft().mcp_remember, forward);
            }
            Field::AiEnabled => {
                self.draft_mut().ai.enabled = next_bool(self.draft().ai.enabled, forward);
                self.draft_mut().ai.touched = true;
            }
            Field::AiProfile => {
                let inherit = self.draft().ai.inherit;
                self.draft_mut().ai.inherit = !inherit;
                self.draft_mut().ai.touched = true;
            }
            Field::AiSource => {
                let source = self.draft().ai.source;
                self.draft_mut().ai.source = next_choice(&[0, 1, 2], source, forward);
                self.draft_mut().ai.inherit = false;
                self.draft_mut().ai.touched = true;
            }
            Field::AiReasoning => {
                let reasoning = self.draft().ai.reasoning;
                self.draft_mut().ai.reasoning = next_choice(&[0, 1, 2, 3, 4], reasoning, forward);
                self.draft_mut().ai.inherit = false;
                self.draft_mut().ai.touched = true;
            }
            _ => {}
        }
    }

    /// True while the focus sits on a field of the theme editor that takes text.
    fn theme_text(&self) -> bool {
        matches!(self.focus, Field::ThemeName | Field::ThemeColors)
    }

    pub fn paste(&mut self, value: &str) {
        if self.ai_busy {
            return;
        }
        if ai_text(self.focus) {
            self.draft_mut().ai.inherit = false;
            self.draft_mut().ai.touched = true;
            if let Some(input) = self.input_mut() {
                input.insert(value);
            }
            return;
        }
        if self.focus == Field::ThemeName
            && let Some(input) = self.input_mut()
        {
            input.insert(value);
            return;
        }
        if self.focus == Field::ThemeColors {
            let hex: String = value
                .chars()
                .filter(|c| c.is_ascii_hexdigit() || *c == '#')
                .collect();
            if let Some(input) = self.input_mut() {
                input.insert(&hex);
                self.themes.after_edit();
            }
            return;
        }
        let digits: String = value.chars().filter(char::is_ascii_digit).collect();
        if let Some(input) = self.input_mut() {
            input.insert(&digits);
        }
    }

    /// Moves the cursor of the focused text to a character. The mouse uses this.
    pub fn set_cursor(&mut self, chars: usize) {
        if let Some(input) = self.input_mut() {
            input.set_cursor(chars);
        }
    }

    /// Puts the focus on one field. The mouse uses this.
    pub fn focus_on(&mut self, field: Field) {
        if !self.shortcuts.is_recording()
            || matches!(field, Field::ShortcutOk | Field::ShortcutCancel)
        {
            self.focus = field;
        }
    }

    /// Opens the section of a field and puts the focus on the field. The palette uses this.
    pub fn open_field(&mut self, field: Field) {
        if let Some(section) = SECTIONS
            .iter()
            .position(|section| section.fields.contains(&field))
        {
            self.open_section(section);
            self.focus_on(field);
        }
    }

    /// Opens one section and puts the focus on the sidebar. The mouse uses this.
    pub fn open_section(&mut self, section: usize) {
        if self.shortcuts.is_recording() || self.themes.is_editing() {
            if self.themes.is_editing() {
                self.note = Some(text::THEME_EDITOR_OPEN.to_owned());
            }
            return;
        }
        self.section = section;
        self.shortcuts.editing = false;
        self.themes.cancel();
        self.focus = Field::Sections;
    }

    /// Acts on a click: a choice changes, a button runs.
    pub fn press(&mut self) -> SettingsRequest {
        if self.shortcut_press() {
            return SettingsRequest::None;
        }
        if self.ai_busy {
            return SettingsRequest::None;
        }
        if self.theme_press() {
            return SettingsRequest::None;
        }
        match self.focus {
            Field::AiTest => SettingsRequest::AiTest,
            Field::Save => SettingsRequest::Save,
            Field::Cancel => SettingsRequest::Cancel,
            field if self.input(field).is_none() => {
                self.change(true);
                SettingsRequest::None
            }
            _ => SettingsRequest::None,
        }
    }

    /// `Ctrl+S` presses Save from each field. An open theme edit has no Save button, so
    /// the key refuses there.
    fn save_key(&mut self) -> SettingsRequest {
        if self.ai_busy {
            return SettingsRequest::None;
        }
        if self.themes.is_editing() {
            self.note = Some(text::SETTINGS_SAVE_THEME_OPEN.to_owned());
            return SettingsRequest::None;
        }
        SettingsRequest::Save
    }

    pub fn on_key(&mut self, key: KeyEvent, vim: bool) -> SettingsRequest {
        if self.shortcuts.is_recording() {
            self.record_shortcut(key);
            return SettingsRequest::None;
        }
        self.note = None;
        if key.code == KeyCode::Char('s') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return self.save_key();
        }
        if self.shortcut_key(key, vim) {
            return SettingsRequest::None;
        }
        if self.theme_key(key, vim) {
            return SettingsRequest::None;
        }
        // While a vault write or a test runs, only the close works.
        if self.ai_busy && key.code != KeyCode::Esc {
            return SettingsRequest::None;
        }
        match key.code {
            KeyCode::Esc => return SettingsRequest::Cancel,
            KeyCode::Tab => self.move_focus(true),
            KeyCode::BackTab => self.move_focus(false),
            KeyCode::Down => self.step(true),
            KeyCode::Up => self.step(false),
            KeyCode::Char('j') if vim && !ai_text(self.focus) && !self.theme_text() => {
                self.step(true)
            }
            KeyCode::Char('k') if vim && !ai_text(self.focus) && !self.theme_text() => {
                self.step(false)
            }
            KeyCode::Enter if self.focus == Field::AiTest => return SettingsRequest::AiTest,
            KeyCode::Enter if self.focus == Field::Save => return SettingsRequest::Save,
            KeyCode::Enter if self.focus == Field::Cancel => return SettingsRequest::Cancel,
            KeyCode::Enter => self.move_focus(true),
            KeyCode::Left if self.input(self.focus).is_none() => self.change(false),
            KeyCode::Right if self.input(self.focus).is_none() => self.change(true),
            KeyCode::Char('h') if vim && self.input(self.focus).is_none() => self.change(false),
            KeyCode::Char('l') if vim && self.input(self.focus).is_none() => self.change(true),
            KeyCode::Char(c)
                if !c.is_ascii_digit() && !ai_text(self.focus) && !self.theme_text() => {}
            _ => {
                // An edit of a provider field makes the block custom.
                if ai_owned(self.focus) {
                    self.draft_mut().ai.touched = true;
                }
                if ai_text(self.focus) {
                    self.draft_mut().ai.inherit = false;
                }
                if let Some(input) = self.input_mut() {
                    input.on_key(key);
                }
                self.themes.after_edit();
            }
        }
        SettingsRequest::None
    }

    pub fn ai_enabled(&self) -> Option<bool> {
        self.draft().ai.enabled
    }

    pub fn ai_inherit(&self) -> bool {
        self.draft().ai.inherit
    }

    pub fn ai_source(&self) -> usize {
        self.draft().ai.source
    }

    /// Returns the index of the reasoning effort in `Reasoning::ALL`.
    pub fn ai_reasoning(&self) -> usize {
        self.draft().ai.reasoning
    }

    /// Returns the masked key text, or the place of the saved key.
    pub fn ai_key(&self) -> String {
        let ai = &self.draft().ai;
        if ai.key.text().is_empty() {
            if matches!(ai.provider.credential, Credential::Vault { .. }) {
                "(saved key)".into()
            } else {
                String::new()
            }
        } else {
            "*".repeat(ai.key.text().chars().count().min(24))
        }
    }

    /// Returns the typed key before it reaches the vault.
    pub fn ai_key_text(&self) -> &str {
        self.draft().ai.key.text()
    }

    /// Returns the typed key when a save must write it to the system vault.
    pub fn ai_new_key(&self) -> Option<String> {
        let ai = &self.draft().ai;
        if ai.source == 1 && !ai.inherit && !ai.key.text().is_empty() {
            Some(ai.key.text().to_owned())
        } else {
            None
        }
    }

    /// Builds the autocomplete preferences of the draft. Editing contacts no provider.
    pub fn ai_preferences(&self) -> Result<crate::ai::Preferences, String> {
        let ai = &self.draft().ai;
        if ai.key.text().len() > 65536 {
            return Err("The API key exceeds 64 KiB. Supply only the key.".into());
        }
        let simultaneous: u8 = ai
            .simultaneous
            .text()
            .parse()
            .map_err(|_| "Set a count from 1 to 9.")?;
        if !(1..=9).contains(&simultaneous) {
            return Err("Set a count from 1 to 9.".into());
        }
        if ai.inherit {
            return Ok(crate::ai::Preferences {
                enabled: ai.enabled,
                max_simultaneous: Some(simultaneous),
                provider: None,
            });
        }
        let mut provider = ai.provider.clone();
        provider.model = ai.model.text().to_owned();
        provider.base_url = ai.endpoint.text().to_owned();
        provider.context_window_tokens = ai
            .context
            .text()
            .parse()
            .map_err(|_| "Set a valid context size.")?;
        provider.max_output_tokens = ai
            .output
            .text()
            .parse()
            .map_err(|_| "Set a valid output size.")?;
        provider.timeout_seconds = ai
            .timeout
            .text()
            .parse()
            .map_err(|_| "Set a valid timeout.")?;
        provider.reasoning_effort = Reasoning::ALL
            .get(ai.reasoning)
            .copied()
            .unwrap_or(Reasoning::Off);
        provider.credential = match ai.source {
            0 => Credential::None,
            2 => Credential::File {
                path: ai.path.text().to_owned(),
            },
            _ => {
                if !ai.key.text().is_empty() {
                    Credential::Vault {
                        id: uuid::Uuid::new_v4().to_string(),
                        endpoint: provider.endpoint()?,
                    }
                } else {
                    match &provider.credential {
                        Credential::Vault { .. } => provider.credential.clone(),
                        _ => return Err("Insert a key for the system vault.".into()),
                    }
                }
            }
        };
        provider.validate()?;
        Ok(crate::ai::Preferences {
            enabled: ai.enabled,
            max_simultaneous: Some(simultaneous),
            provider: Some(provider),
        })
    }

    /// Returns the provider that a connection test uses.
    pub fn ai_test_provider(&self) -> Result<Provider, String> {
        self.ai_preferences()?
            .provider
            .or_else(|| Some(self.draft().ai.provider.clone()))
            .ok_or_else(|| "Configure a provider before testing.".into())
    }

    /// Replaces the autocomplete fields with one saved block.
    pub fn set_ai_preferences(&mut self, preferences: crate::ai::Preferences) {
        let global = self.global.ai_completion.clone();
        let effective = crate::ai::Preferences::resolve(global.as_ref(), Some(&preferences));
        self.draft_mut().ai = AiDraft::of(Some(&preferences), &effective);
        self.draft_mut().ai.touched = true;
    }

    pub fn preferences(&self) -> Result<Preferences, String> {
        let draft = self.draft();
        if self.themes.is_editing() {
            return Err(text::THEME_EDITOR_OPEN.to_owned());
        }
        let base = match (self.scope, &self.project) {
            (Scope::Project, Some(project)) => project,
            _ => &self.global,
        };
        let mut preferences = base.clone();
        preferences.keyboard_mode = draft.keyboard;
        preferences.reopen_tabs = draft.reopen_tabs;
        preferences.query_history = draft.query_history;
        preferences.audit_production = draft.audit_production;
        preferences.format_json = draft.format_json;
        preferences.chart_auto_open = draft.chart_auto_open;
        preferences.show_system_commands = draft.show_system_commands;
        preferences.pin_sessions = draft.pin_sessions;
        preferences.cap_in_sql = draft.cap_in_sql;
        preferences.suggestion_keys = draft.suggestion_keys;
        preferences.theme = draft.theme.clone();
        preferences.explorer_side = draft.explorer_side;
        preferences.header_sort = draft.header_sort;
        preferences.chart_numbers = draft.chart_numbers;
        preferences.mcp = draft.mcp;
        preferences.mcp_default_access = draft.mcp_default;
        preferences.mcp_max_access = draft.mcp_max;
        preferences.mcp_remember_clients = draft.mcp_remember;
        preferences.ai_completion = if draft.ai.touched {
            Some(self.ai_preferences()?)
        } else {
            draft.ai.saved.clone()
        };
        preferences.keymap = draft.keymap.clone();
        self.validate_shortcuts(&preferences)?;
        preferences.page_size = parse(&draft.page_size, text::FIELD_PAGE_SIZE)?;
        preferences.row_cap = parse(&draft.row_cap, text::FIELD_ROW_CAP)?;
        preferences.max_scan = parse(&draft.max_scan, text::FIELD_SETTINGS_MAX_SCAN)?
            .map(|scan| u64::try_from(scan).unwrap_or(u64::MAX));
        preferences.batch_messages =
            parse(&draft.batch_messages, text::FIELD_SETTINGS_BATCH_MESSAGES)?
                .map(|count| u64::try_from(count).unwrap_or(u64::MAX));
        preferences.batch_bytes = parse(&draft.batch_bytes, text::FIELD_SETTINGS_BATCH_BYTES)?
            .map(|bytes| u64::try_from(bytes).unwrap_or(u64::MAX));
        preferences.bell_after_seconds = parse_seconds(&draft.bell_after, text::FIELD_BELL_AFTER)?;
        preferences.production_row_limit = parse_row_limit(
            &draft.production_row_limit,
            text::FIELD_PRODUCTION_ROW_LIMIT,
        )?;
        preferences.grid_budget_bytes =
            parse_bytes(&draft.budget, text::FIELD_BUDGET, base.grid_budget_bytes)?;
        preferences.undo_limit_bytes = parse_bytes(
            &draft.undo_limit,
            text::FIELD_UNDO_LIMIT,
            base.undo_limit_bytes,
        )?;
        Ok(preferences)
    }
}
