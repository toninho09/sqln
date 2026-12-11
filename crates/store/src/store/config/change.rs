//! Writing a change to the connections or the preferences of one scope.

use std::path::PathBuf;

use super::*;
use crate::store::choices::{ExportChoices, ImportChoices};
use crate::store::file::{self, Expect};
use crate::store::{Root, Scope};
use crate::text;

/// Why a change of the configuration file was not written. The text of each kind is the
/// text that the user reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeError {
    /// Another program changed the file, or the entry, after the values were read. The
    /// text tells what changed.
    Changed(String),
    /// The file of the project is a link to a file out of the project.
    OutsideProject,
    /// The change leaves the file invalid.
    Invalid(String),
    /// The lock, the read, or the write failed.
    Failed(String),
}

impl std::fmt::Display for ChangeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChangeError::OutsideProject => formatter.write_str(text::PROJECT_CONFIG_OUTSIDE),
            ChangeError::Changed(message)
            | ChangeError::Invalid(message)
            | ChangeError::Failed(message) => formatter.write_str(message),
        }
    }
}

impl From<ChangeError> for String {
    fn from(error: ChangeError) -> Self {
        error.to_string()
    }
}

impl From<file::WriteError> for ChangeError {
    fn from(error: file::WriteError) -> Self {
        match error {
            file::WriteError::Changed | file::WriteError::Removed => {
                ChangeError::Changed(error.to_string())
            }
            file::WriteError::Failed(message) => ChangeError::Failed(message),
        }
    }
}

/// A change of the connections of one file.
pub enum Change {
    Upsert(Box<ConnectionEntry>),
    Remove(String),
    /// The new order of the connections, each with its folder. The connections that the
    /// list does not name stay after them, in the order of the file. `base` holds the
    /// folders before the change: only a folder that differs from `base` changes, so a
    /// folder that another program changed stays.
    Arrange {
        order: Vec<(String, Option<String>)>,
        base: Vec<(String, Option<String>)>,
    },
}

/// Applies a change to the file of a scope. It reads the file again under a lock,
/// so that a change of another instance stays. It returns the hash of the new file.
pub fn change_connections(root: &Root, scope: Scope, change: Change) -> Result<u64, ChangeError> {
    change_file(root, scope, None, |config| {
        match change {
            Change::Upsert(entry) => {
                match config
                    .connections
                    .iter_mut()
                    .find(|item| item.id == entry.id)
                {
                    Some(item) => *item = *entry,
                    None => config.connections.push(*entry),
                }
            }
            Change::Remove(id) => config.connections.retain(|item| item.id != id),
            Change::Arrange { order, base } => arrange(&mut config.connections, &order, &base),
        }
        Ok(())
    })
}

/// Writes a change of a connection that started from `base`. Only the values that differ
/// from `base` change, so a value that another program changed stays. A value that both
/// changed, or an entry that another program removed, refuses the save. It returns the
/// hash of the new file and the entry that the file holds now.
pub fn merge_connection(
    root: &Root,
    scope: Scope,
    base: &ConnectionEntry,
    entry: &ConnectionEntry,
) -> Result<(u64, ConnectionEntry), ChangeError> {
    let refused = || ChangeError::Changed(text::CONNECTION_CHANGED_OUTSIDE.to_owned());
    let json = |entry: &ConnectionEntry| match serde_json::to_value(entry) {
        Ok(serde_json::Value::Object(map)) => Ok(map),
        _ => Err(refused()),
    };
    let mut written = None;
    let hash = change_file(root, scope, None, |config| {
        let item = config
            .connections
            .iter_mut()
            .find(|item| item.id == entry.id)
            .ok_or_else(refused)?;
        let mut merged = json(item)?;
        merge_values(&mut merged, &json(base)?, &json(entry)?).map_err(|()| refused())?;
        *item = serde_json::from_value(serde_json::Value::Object(merged))
            .map_err(|error| ChangeError::Invalid(error.to_string()))?;
        written = Some(item.clone());
        Ok(())
    })?;
    written.map(|entry| (hash, entry)).ok_or_else(refused)
}

type JsonMap = serde_json::Map<String, serde_json::Value>;

/// Puts into `file` each value of `new` that differs from `base`. A missing key is a
/// missing value. An object merges key by key. A value of `file` that differs from both
/// gives an error.
fn merge_values(file: &mut JsonMap, base: &JsonMap, new: &JsonMap) -> Result<(), ()> {
    let keys: std::collections::BTreeSet<&String> = base.keys().chain(new.keys()).collect();
    for key in keys {
        let (old, wanted) = (base.get(key), new.get(key));
        if old == wanted {
            continue;
        }
        if let (
            Some(serde_json::Value::Object(old)),
            Some(serde_json::Value::Object(wanted)),
            Some(serde_json::Value::Object(found)),
        ) = (old, wanted, file.get_mut(key))
        {
            merge_values(found, old, wanted)?;
            continue;
        }
        let found = file.get(key);
        if found != old && found != wanted {
            return Err(());
        }
        match wanted {
            Some(value) => file.insert(key.clone(), value.clone()),
            None => file.remove(key),
        };
    }
    Ok(())
}

/// Puts the named entries first, in the order of the list. An entry takes the folder of
/// the list only when that folder differs from `base`.
fn arrange(
    entries: &mut Vec<ConnectionEntry>,
    order: &[(String, Option<String>)],
    base: &[(String, Option<String>)],
) {
    let mut rest = std::mem::take(entries);
    for (id, folder) in order {
        if let Some(index) = rest.iter().position(|entry| entry.id == *id) {
            let mut entry = rest.remove(index);
            let moved = base
                .iter()
                .find(|(item, _)| item == id)
                .is_none_or(|(_, old)| old != folder);
            if moved {
                entry.folder.clone_from(folder);
            }
            entries.push(entry);
        }
    }
    entries.append(&mut rest);
}

/// Reads the preferences that the file of a scope declares.
pub fn preferences(root: &Root, scope: Scope) -> Result<Preferences, String> {
    preferences_and_hash(root, scope).map(|(preferences, _)| preferences)
}

/// Reads the preferences of a scope and the hash of its file. A missing file has no hash.
pub fn preferences_and_hash(
    root: &Root,
    scope: Scope,
) -> Result<(Preferences, Option<u64>), String> {
    let (hash, result) = read_scope(root, scope);
    result
        .map(|config| (config.preferences, hash))
        .map_err(|error| error.to_string())
}

/// Replaces the preferences of a scope. `known` is the hash of the file that the values
/// came from, so a change by another program is refused, not lost. It returns the hash
/// of the new file.
pub fn change_preferences(
    root: &Root,
    scope: Scope,
    preferences: Preferences,
    known: Option<u64>,
) -> Result<u64, ChangeError> {
    change_file(root, scope, Some(known), |config| {
        config.preferences = preferences;
        Ok(())
    })
}

/// Writes the choices of the import dialog. The other values of the file stay.
pub fn change_import(root: &Root, import: ImportChoices) -> Result<u64, ChangeError> {
    change_file(root, Scope::Global, None, |config| {
        config.preferences.import = Some(import);
        Ok(())
    })
}

/// Writes the choices of the export dialog. The other values of the file stay.
pub fn change_export(root: &Root, export: ExportChoices) -> Result<u64, ChangeError> {
    change_file(root, Scope::Global, None, |config| {
        config.preferences.export = Some(export);
        Ok(())
    })
}

/// Returns the path without links: the real path of the nearest folder that exists, with
/// the rest of the path after it.
fn real_path(path: &std::path::Path) -> PathBuf {
    path.ancestors()
        .find_map(|ancestor| {
            let real = std::fs::canonicalize(ancestor).ok()?;
            let rest = path.strip_prefix(ancestor).ok()?;
            Some(if rest.as_os_str().is_empty() {
                real
            } else {
                real.join(rest)
            })
        })
        .unwrap_or_else(|| path.to_owned())
}

/// Changes the file of a scope under its lock. With `known`, the file must still have
/// that hash.
fn change_file(
    root: &Root,
    scope: Scope,
    known: Option<Option<u64>>,
    change: impl FnOnce(&mut ConfigFile) -> Result<(), ChangeError>,
) -> Result<u64, ChangeError> {
    let failed = |error: &dyn std::fmt::Display| ChangeError::Failed(error.to_string());
    let _lock =
        file::lock(&root.locks_dir().join("config.lock")).map_err(|error| failed(&error))?;
    // The write replaces the target of a link, so the link stays, such as a link into a
    // folder of dotfiles.
    let path = real_path(&root.config_file());
    // A cloned project can hold a link to another file, so its save stays in the project.
    if scope == Scope::Project && !path.starts_with(real_path(&root.base)) {
        return Err(ChangeError::OutsideProject);
    }
    let (hash, result) = read_scope(root, scope);
    if known.is_some_and(|known| known != hash) {
        return Err(ChangeError::Changed(
            text::SETTINGS_CHANGED_OUTSIDE.to_owned(),
        ));
    }
    let mut config = result.map_err(|error| failed(&error))?;
    change(&mut config)?;
    validate(&config, scope).map_err(ChangeError::Invalid)?;
    let mut text = serde_json::to_string_pretty(&config).map_err(|error| failed(&error))?;
    text.push('\n');
    let expect = hash.map_or(Expect::Missing, Expect::Hash);
    Ok(file::write_private_atomic(&path, text.as_bytes(), expect)?)
}
