//! The profile of each statement: its time and its plan, one JSON line for each run,
//! in the global folder. The text is the fingerprint of the statement, so the file
//! holds no value. Several instances use this file, so a write only adds text at its
//! end, and `trim` replaces the file at the start.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};

use serde::{Deserialize, Serialize};

use super::Root;
use super::file::{self, Expect};

const MEBIBYTE: usize = 1024 * 1024;
/// A larger file goes down to `KEPT_BYTES` at the next start.
const FILE_LIMIT: usize = 2 * MEBIBYTE;
const KEPT_BYTES: usize = MEBIBYTE;
/// The profile reads at most this many bytes from the end of the file.
const READ_LIMIT: u64 = FILE_LIMIT as u64;

/// One step of a plan, without its numbers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub depth: usize,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// The seconds since the Unix epoch.
    pub at: u64,
    /// The stable ID of the connection.
    pub connection: String,
    /// The hash of the fingerprint of the statement.
    pub fingerprint: String,
    /// The fingerprint, which holds no value.
    pub text: String,
    /// The milliseconds that the statement took.
    pub ms: u64,
    /// The plan that the run showed, for a plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<Vec<Step>>,
}

/// Adds the line of an entry to `lines`.
pub fn push_line(lines: &mut Vec<u8>, entry: &Entry) {
    // A plain struct of text and numbers always has a JSON form.
    if serde_json::to_writer(&mut *lines, entry).is_ok() {
        lines.push(b'\n');
    }
}

/// Writes whole lines at the end of the file, in one write.
pub fn append(root: &Root, lines: &[u8]) -> io::Result<()> {
    file::open_private_append(&root.profile_file())?.write_all(lines)
}

/// Returns the last run of each statement and the last run with a plan of each
/// statement, by connection and fingerprint. A line that does not read stays out.
pub fn load_last(root: &Root) -> HashMap<(String, String), Last> {
    let mut last: HashMap<(String, String), Last> = HashMap::new();
    let Ok(mut file) = fs::File::open(root.profile_file()) else {
        return last;
    };
    // The file grows while the session runs, so this reads only its end.
    let size = file.metadata().map_or(0, |metadata| metadata.len());
    if file
        .seek(SeekFrom::Start(size.saturating_sub(READ_LIMIT)))
        .is_err()
    {
        return last;
    }
    let mut bytes = Vec::new();
    if file.read_to_end(&mut bytes).is_err() {
        return last;
    }
    for line in String::from_utf8_lossy(&bytes).lines() {
        let Ok(entry) = serde_json::from_str::<Entry>(line) else {
            continue;
        };
        let slot = last
            .entry((entry.connection.clone(), entry.fingerprint.clone()))
            .or_default();
        if entry.plan.is_some() {
            slot.plan = Some(entry.clone());
        } else {
            slot.run = Some(entry);
        }
    }
    last
}

/// Returns up to the newest `limit` entries of one connection, in file order.
pub fn load_runs(root: &Root, connection: &str, limit: usize) -> Vec<Entry> {
    let mut entries = Vec::new();
    let Ok(mut file) = fs::File::open(root.profile_file()) else {
        return entries;
    };
    let size = file.metadata().map_or(0, |metadata| metadata.len());
    if file
        .seek(SeekFrom::Start(size.saturating_sub(READ_LIMIT)))
        .is_err()
    {
        return entries;
    }
    let mut bytes = Vec::new();
    if file.read_to_end(&mut bytes).is_err() {
        return entries;
    }
    for line in String::from_utf8_lossy(&bytes).lines() {
        let Ok(entry) = serde_json::from_str::<Entry>(line) else {
            continue;
        };
        if entry.connection == connection {
            entries.push(entry);
        }
    }
    if entries.len() > limit {
        entries.drain(..entries.len() - limit);
    }
    entries
}

/// The last runs of one statement.
#[derive(Clone, Debug, Default)]
pub struct Last {
    /// The last run of the statement itself.
    pub run: Option<Entry>,
    /// The last plan of the statement.
    pub plan: Option<Entry>,
}

/// Keeps the newest lines of a file above the limit. Another instance can hold the
/// lock, and then this start leaves the file as it is.
pub fn trim(root: &Root) -> io::Result<()> {
    let path = root.profile_file();
    let size = fs::metadata(&path).map_or(0, |metadata| metadata.len());
    if size <= FILE_LIMIT as u64 {
        return Ok(());
    }
    let Some(_lock) = file::try_lock(&root.locks_dir().join("profiles.lock"))? else {
        return Ok(());
    };
    let bytes = fs::read(&path)?;
    let start = bytes.len().saturating_sub(KEPT_BYTES);
    let line = bytes[start..].iter().position(|byte| *byte == b'\n');
    let start = start + line.map_or(0, |at| at + 1);
    file::write_private_atomic(&path, &bytes[start..], Expect::Any)
        .map_err(|error| io::Error::other(error.to_string()))?;
    Ok(())
}
