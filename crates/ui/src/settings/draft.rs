//! The fields of one scope before the save, and the checks of their text.

use super::*;

/// The autocomplete fields of one scope. The typed key stays in memory only.
#[derive(Clone)]
pub(super) struct AiDraft {
    /// True after an edit or when the scope already had a block. A save writes
    /// the fields only then.
    pub(super) touched: bool,
    pub(super) saved: Option<crate::ai::Preferences>,
    pub(super) enabled: Option<bool>,
    pub(super) inherit: bool,
    pub(super) provider: Provider,
    pub(super) model: LineInput,
    pub(super) endpoint: LineInput,
    pub(super) path: LineInput,
    pub(super) key: LineInput,
    pub(super) context: LineInput,
    pub(super) output: LineInput,
    pub(super) timeout: LineInput,
    pub(super) simultaneous: LineInput,
    pub(super) source: usize,
    /// The index of the reasoning effort in `Reasoning::ALL`.
    pub(super) reasoning: usize,
}

impl AiDraft {
    /// Builds the fields of one scope. A scope without its own provider shows the
    /// effective provider and inherits it.
    pub(super) fn of(
        preferences: Option<&crate::ai::Preferences>,
        effective: &crate::ai::Preferences,
    ) -> Self {
        let provider = preferences
            .and_then(|p| p.provider.clone())
            .or_else(|| effective.provider.clone())
            .unwrap_or_default();
        let source = match &provider.credential {
            Credential::None => 0,
            Credential::Vault { .. } => 1,
            Credential::File { .. } => 2,
        };
        let path = match &provider.credential {
            Credential::File { path } => path.as_str(),
            _ => "",
        };
        let reasoning = Reasoning::ALL
            .iter()
            .position(|value| *value == provider.reasoning_effort)
            .unwrap_or(0);
        Self {
            touched: preferences.is_some(),
            saved: preferences.cloned(),
            enabled: preferences.and_then(|p| p.enabled),
            inherit: preferences.is_none_or(|p| p.provider.is_none()),
            model: input(&provider.model),
            endpoint: input(&provider.base_url),
            path: input(path),
            key: LineInput::default(),
            context: input(&provider.context_window_tokens.to_string()),
            output: input(&provider.max_output_tokens.to_string()),
            timeout: input(&provider.timeout_seconds.to_string()),
            simultaneous: input(&effective.max_simultaneous().to_string()),
            provider,
            source,
            reasoning,
        }
    }
}

pub(super) fn input(text: &str) -> LineInput {
    let mut line = LineInput::default();
    line.set(text);
    line
}

/// True for every field of the Autocomplete section, except the test button.
pub(super) fn ai_owned(field: Field) -> bool {
    matches!(
        field,
        Field::AiEnabled
            | Field::AiProfile
            | Field::AiModel
            | Field::AiEndpoint
            | Field::AiSource
            | Field::AiPath
            | Field::AiKey
            | Field::AiContext
            | Field::AiOutput
            | Field::AiTimeout
            | Field::AiReasoning
            | Field::AiSimultaneous
    )
}

/// True while the focus sits on a field that takes any text.
pub(super) fn ai_text(field: Field) -> bool {
    matches!(
        field,
        Field::AiModel | Field::AiEndpoint | Field::AiPath | Field::AiKey
    )
}

/// The fields of one scope. An empty field removes the definition from the scope.
#[derive(Clone)]
pub(super) struct Draft {
    pub(super) keyboard: Option<KeyboardName>,
    pub(super) page_size: LineInput,
    pub(super) row_cap: LineInput,
    pub(super) max_scan: LineInput,
    pub(super) batch_messages: LineInput,
    pub(super) batch_bytes: LineInput,
    pub(super) cap_in_sql: Option<bool>,
    pub(super) budget: LineInput,
    pub(super) undo_limit: LineInput,
    pub(super) bell_after: LineInput,
    pub(super) production_row_limit: LineInput,
    pub(super) reopen_tabs: Option<bool>,
    pub(super) query_history: Option<bool>,
    pub(super) audit_production: Option<bool>,
    pub(super) format_json: Option<bool>,
    pub(super) chart_auto_open: Option<bool>,
    pub(super) show_system_commands: Option<bool>,
    pub(super) pin_sessions: Option<bool>,
    pub(super) suggestion_keys: Option<SuggestionKeys>,
    pub(super) theme: Option<ThemeName>,
    pub(super) explorer_side: Option<ExplorerSide>,
    pub(super) header_sort: Option<HeaderSort>,
    pub(super) chart_numbers: Option<crate::store::config::NumberFormat>,
    pub(super) mcp: Option<bool>,
    pub(super) mcp_default: Option<AgentDefault>,
    pub(super) mcp_max: Option<AgentAccess>,
    pub(super) mcp_remember: Option<bool>,
    pub(super) ai: AiDraft,
    pub(super) keymap: Option<Keymaps>,
}

/// Returns a size as the whole MiB of a field.
pub(super) fn mebibytes(bytes: Option<usize>) -> Option<usize> {
    bytes.map(|bytes| bytes.div_ceil(MEBIBYTE))
}

pub(super) fn number_text<T: ToString>(value: Option<T>) -> LineInput {
    let mut input = LineInput::default();
    input.set(&value.map_or_else(String::new, |value| value.to_string()));
    input
}

impl Draft {
    pub(super) fn of(preferences: &Preferences, global: &Preferences) -> Self {
        let effective = crate::ai::Preferences::resolve(
            global.ai_completion.as_ref(),
            preferences.ai_completion.as_ref(),
        );
        Self {
            keyboard: preferences.keyboard_mode,
            page_size: number_text(preferences.page_size),
            row_cap: number_text(preferences.row_cap),
            max_scan: number_text(preferences.max_scan),
            batch_messages: number_text(preferences.batch_messages),
            batch_bytes: number_text(preferences.batch_bytes),
            cap_in_sql: preferences.cap_in_sql,
            budget: number_text(mebibytes(preferences.grid_budget_bytes)),
            undo_limit: number_text(mebibytes(preferences.undo_limit_bytes)),
            bell_after: number_text(preferences.bell_after_seconds),
            production_row_limit: number_text(preferences.production_row_limit),
            reopen_tabs: preferences.reopen_tabs,
            query_history: preferences.query_history,
            audit_production: preferences.audit_production,
            format_json: preferences.format_json,
            chart_auto_open: preferences.chart_auto_open,
            show_system_commands: preferences.show_system_commands,
            pin_sessions: preferences.pin_sessions,
            suggestion_keys: preferences.suggestion_keys,
            theme: preferences.theme.clone(),
            explorer_side: preferences.explorer_side,
            header_sort: preferences.header_sort,
            chart_numbers: preferences.chart_numbers,
            mcp: preferences.mcp,
            mcp_default: preferences.mcp_default_access,
            mcp_max: preferences.mcp_max_access,
            mcp_remember: preferences.mcp_remember_clients,
            ai: AiDraft::of(preferences.ai_completion.as_ref(), &effective),
            keymap: preferences.keymap.clone(),
        }
    }
}

/// Returns the value after a choice among no value, `true`, and `false`.
pub(super) fn next_bool(value: Option<bool>, forward: bool) -> Option<bool> {
    next_choice(&[None, Some(true), Some(false)], value, forward)
}

pub(super) fn parse(input: &LineInput, name: &str) -> Result<Option<usize>, String> {
    let value = input.text().trim();
    if value.is_empty() {
        return Ok(None);
    }
    match value.parse::<usize>() {
        Ok(number) if number > 0 => Ok(Some(number)),
        _ => Err(text::settings_number(name)),
    }
}

/// Reads a size in MiB. A value that the user did not change keeps its exact bytes.
pub(super) fn parse_bytes(
    input: &LineInput,
    name: &str,
    current: Option<usize>,
) -> Result<Option<usize>, String> {
    let value = parse(input, name)?;
    if value == mebibytes(current) {
        return Ok(current);
    }
    value.map_or(Ok(None), |value| {
        let bytes = value.checked_mul(MEBIBYTE);
        bytes.map(Some).ok_or_else(|| text::settings_number(name))
    })
}

/// Reads a time in seconds. Here the value 0 has a meaning: it stops the bell.
pub(super) fn parse_seconds(input: &LineInput, name: &str) -> Result<Option<u64>, String> {
    parse_whole(input, || text::settings_seconds(name))
}

/// Reads a count of rows. Here the value 0 has a meaning: it turns the limit off.
pub(super) fn parse_row_limit(input: &LineInput, name: &str) -> Result<Option<u64>, String> {
    parse_whole(input, || text::settings_row_limit(name))
}

/// Reads a whole number that can be 0. An empty field keeps the inherited value.
fn parse_whole(input: &LineInput, refused: impl FnOnce() -> String) -> Result<Option<u64>, String> {
    let value = input.text().trim();
    if value.is_empty() {
        return Ok(None);
    }
    value.parse().map(Some).map_err(|_| refused())
}
