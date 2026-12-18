//! Reading the files of each scope and combining them into one configuration.

use std::collections::HashMap;

use super::*;
use crate::input::{KeyboardMode, Keymap};
use crate::store::connection::Source;
use crate::store::file;
use crate::store::{Root, Scope, Store};
use crate::text;

/// Reads one file. A missing file is an empty configuration.
pub(super) fn read_scope(
    root: &Root,
    scope: Scope,
) -> (Option<u64>, Result<ConfigFile, ConfigError>) {
    let path = root.config_file();
    let error = |message: String| ConfigError {
        file: path.clone(),
        message,
    };
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(read) if read.kind() == std::io::ErrorKind::NotFound => {
            return (None, Ok(ConfigFile::empty()));
        }
        Err(_) => return (None, Err(error("The file cannot be read.".to_owned()))),
    };
    let hash = Some(file::hash(&bytes));
    let parsed = serde_json::from_slice::<ConfigFile>(&bytes)
        .map_err(|failure| describe(&failure))
        .and_then(|config| validate(&config, scope).map(|()| config))
        .map_err(error);
    (hash, parsed)
}

fn keymap_overrides(preferences: &Preferences, mode: KeyboardMode) -> HashMap<String, Vec<String>> {
    let keymaps = preferences.keymap.clone().unwrap_or_default();
    let section = if mode == KeyboardMode::Vim {
        keymaps.vim
    } else {
        keymaps.conventional
    };
    section.into_iter().collect()
}

fn combined_overrides(
    global: &Preferences,
    project: Option<&Preferences>,
    mode: KeyboardMode,
) -> HashMap<String, Vec<String>> {
    let mut overrides = keymap_overrides(global, mode);
    if let Some(project) = project {
        overrides.extend(keymap_overrides(project, mode));
    }
    overrides
}

/// Checks both modes before the settings dialog writes a file.
pub fn validate_keymaps(global: &Preferences, project: Option<&Preferences>) -> Result<(), String> {
    for (mode, name) in [
        (KeyboardMode::Conventional, "Conventional"),
        (KeyboardMode::Vim, "Vim"),
    ] {
        for (scope, preferences) in [("Global", Some(global)), ("Project", project)] {
            if let Some(preferences) = preferences {
                Keymap::with_overrides(mode, &keymap_overrides(preferences, mode))
                    .map_err(|message| format!("{name} {scope}: {message}"))?;
            }
        }
        Keymap::with_overrides(mode, &combined_overrides(global, project, mode))
            .map_err(|message| format!("{name} Global + Project: {message}"))?;
    }
    Ok(())
}

fn keyboard_of(preferences: &Preferences) -> Option<KeyboardMode> {
    preferences.keyboard_mode.map(|name| match name {
        KeyboardName::Conventional => KeyboardMode::Conventional,
        KeyboardName::Vim => KeyboardMode::Vim,
    })
}

/// Finds the saved connection with a name. The case of the name has no effect, and a
/// scope limits the search. The error is the reason that the user reads.
pub fn find_connection<'a>(
    config: &'a Config,
    name: &str,
    scope: Option<Scope>,
) -> Result<&'a Stored, &'static str> {
    let name = name.to_lowercase();
    let mut matches = config.connections.iter().filter(|stored| {
        stored.definition.name.to_lowercase() == name
            && scope.is_none_or(|scope| scope == stored.scope)
    });
    let stored = matches.next().ok_or(text::CONNECTION_NOT_FOUND)?;
    if matches.next().is_some() {
        return Err(text::CONNECTION_AMBIGUOUS);
    }
    Ok(stored)
}

/// Loads both scopes. The project declares only the values that it changes.
pub fn load(store: &Store) -> Loaded {
    let mut hashes = Vec::new();
    let mut files = Vec::new();
    for (scope, root) in store.scopes() {
        let (hash, result) = read_scope(root, scope);
        hashes.push((scope, hash));
        files.push((scope, root, result));
    }
    let config = combine(files);
    Loaded { hashes, config }
}

fn combine(
    files: Vec<(Scope, &Root, Result<ConfigFile, ConfigError>)>,
) -> Result<Config, ConfigError> {
    let mut parsed = Vec::new();
    for (scope, root, result) in files {
        parsed.push((scope, root, result?));
    }
    let global = &parsed[0].2.preferences;
    let project = parsed.get(1).map(|(_, _, file)| &file.preferences);
    // The project value wins over the global value.
    macro_rules! layered {
        ($field:ident) => {
            project
                .and_then(|preferences| preferences.$field)
                .or(global.$field)
        };
    }
    let keyboard = project
        .and_then(keyboard_of)
        .or_else(|| keyboard_of(global))
        .unwrap_or(KeyboardMode::Conventional);
    // Each file must hold a valid map alone, so that the error names its file.
    for (_, root, file) in &parsed {
        Keymap::with_overrides(keyboard, &keymap_overrides(&file.preferences, keyboard)).map_err(
            |message| ConfigError {
                file: root.config_file(),
                message,
            },
        )?;
    }
    let overrides = combined_overrides(global, project, keyboard);
    let last_file = parsed
        .last()
        .map(|(_, root, _)| root.config_file())
        .unwrap_or_default();
    let keymap = Keymap::with_overrides(keyboard, &overrides).map_err(|message| ConfigError {
        file: last_file,
        message,
    })?;
    // The batch of a Kafka connection that sets none of it comes from the preferences.
    let batch_messages = layered!(batch_messages);
    let batch_bytes = layered!(batch_bytes);
    let connections = parsed
        .iter()
        .flat_map(|(scope, root, file)| {
            file.connections.iter().map(|entry| {
                let mut definition = to_definition(entry, root.base.clone());
                if let Source::Network(target) = &mut definition.source {
                    target.kafka.batch_messages = target.kafka.batch_messages.or(batch_messages);
                    target.kafka.batch_bytes = target.kafka.batch_bytes.or(batch_bytes);
                }
                Stored {
                    scope: *scope,
                    id: entry.id.clone(),
                    definition,
                    credential: entry.credential,
                }
            })
        })
        .collect();
    Ok(Config {
        ai_completion: super::super::ai::Preferences::resolve(
            global.ai_completion.as_ref(),
            project.and_then(|p| p.ai_completion.as_ref()),
        ),
        keyboard,
        page_size: layered!(page_size),
        row_cap: layered!(row_cap),
        max_scan: layered!(max_scan),
        batch_messages,
        batch_bytes,
        cap_in_sql: layered!(cap_in_sql).unwrap_or(DEFAULT_CAP_IN_SQL),
        budget_bytes: layered!(grid_budget_bytes),
        undo_limit_bytes: layered!(undo_limit_bytes).unwrap_or(DEFAULT_UNDO_LIMIT),
        keymap,
        theme: project
            .and_then(|preferences| preferences.theme.clone())
            .or_else(|| global.theme.clone()),
        icons: layered!(icons),
        explorer_side: layered!(explorer_side).unwrap_or_default(),
        reopen_tabs: layered!(reopen_tabs).unwrap_or(DEFAULT_REOPEN_TABS),
        query_history: layered!(query_history).unwrap_or(DEFAULT_QUERY_HISTORY),
        audit_production: layered!(audit_production).unwrap_or(DEFAULT_AUDIT_PRODUCTION),
        format_json: layered!(format_json).unwrap_or(DEFAULT_FORMAT_JSON),
        chart_auto_open: layered!(chart_auto_open).unwrap_or(DEFAULT_CHART_AUTO_OPEN),
        show_system_commands: layered!(show_system_commands)
            .unwrap_or(DEFAULT_SHOW_SYSTEM_COMMANDS),
        pin_sessions: layered!(pin_sessions).unwrap_or(DEFAULT_PIN_SESSIONS),
        header_sort: layered!(header_sort).unwrap_or_default(),
        chart_numbers: layered!(chart_numbers).unwrap_or_default(),
        bell_after_seconds: layered!(bell_after_seconds).unwrap_or(DEFAULT_BELL_AFTER_SECONDS),
        production_row_limit: layered!(production_row_limit)
            .unwrap_or(DEFAULT_PRODUCTION_ROW_LIMIT),
        suggestion_keys: layered!(suggestion_keys).unwrap_or_default(),
        agent: AgentSettings {
            enabled: layered!(mcp).unwrap_or(DEFAULT_MCP),
            default_access: layered!(mcp_default_access).unwrap_or_default(),
            max_access: layered!(mcp_max_access).unwrap_or_default(),
            remember_clients: layered!(mcp_remember_clients)
                .unwrap_or(DEFAULT_MCP_REMEMBER_CLIENTS),
        },
        export: global.export.clone().unwrap_or_default(),
        import: global.import.clone().unwrap_or_default(),
        connections,
    })
}
