//! The scripts of the consoles. A console has a `<id>.sql` file with its text and a
//! `<id>.json` file with its identity, its name, and its connection.
//!
//! The scope of a connection decides where its consoles live.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use super::file::{self, Expect, FileLock, WriteError};
use super::{Root, Scope};

pub const VERSION: u32 = 1;
/// A thread costs more than a few files, so a small folder reads on one thread.
const MIN_SCRIPTS_PER_THREAD: usize = 128;
/// A read waits on the disk more than on the processor, so the threads can overlap
/// the reads of more than one per core.
const THREADS_PER_CORE: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptMeta {
    pub version: u32,
    pub id: String,
    pub name: String,
    pub connection_id: String,
    pub connection_scope: Scope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
}

impl ScriptMeta {
    pub fn new(id: String, name: String, connection_id: String, scope: Scope) -> Self {
        Self {
            version: VERSION,
            id,
            name,
            connection_id,
            connection_scope: scope,
            schema: None,
        }
    }
}

/// A script on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptEntry {
    pub meta: ScriptMeta,
    pub scope: Scope,
    /// The last change of the text.
    pub modified: Option<SystemTime>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
}

/// Returns the text with `\n` line ends, and the line end that the file used.
pub fn decode(text: &str) -> (String, LineEnding) {
    if text.contains("\r\n") {
        (text.replace("\r\n", "\n"), LineEnding::Crlf)
    } else {
        (text.to_owned(), LineEnding::Lf)
    }
}

pub fn encode(text: &str, ending: LineEnding) -> Cow<'_, str> {
    match ending {
        LineEnding::Lf => Cow::Borrowed(text),
        LineEnding::Crlf => Cow::Owned(text.replace('\n', "\r\n")),
    }
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn sql_file(root: &Root, id: &str) -> PathBuf {
    root.consoles_dir().join(format!("{id}.sql"))
}

fn meta_file(root: &Root, id: &str) -> PathBuf {
    root.consoles_dir().join(format!("{id}.json"))
}

/// Returns true when the text can be the name of a file of a script.
fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Reads the identity of a script. A file that cannot be read returns `None`.
fn read_entry(dir: &Path, scope: Scope, path: &Path) -> Option<ScriptEntry> {
    let meta: ScriptMeta = serde_json::from_slice(&read_meta(path).ok()?).ok()?;
    let stem = path.file_stem()?.to_str()?;
    if meta.id != stem || !is_safe_id(stem) {
        return None;
    }
    let modified = [dir.join(format!("{}.sql", meta.id)).as_path(), path]
        .iter()
        .find_map(|path| fs::metadata(path).and_then(|meta| meta.modified()).ok());
    Some(ScriptEntry {
        meta,
        scope,
        modified,
    })
}

/// Reads a metadata file. A metadata file is small, so a fixed first buffer saves the
/// size read of `fs::read`.
fn read_meta(path: &Path) -> io::Result<Vec<u8>> {
    let mut file = fs::File::open(path)?;
    let mut bytes = Vec::with_capacity(512);
    std::io::Read::read_to_end(&mut file, &mut bytes)?;
    Ok(bytes)
}

/// Lists the scripts of a folder, the newest first. A file that cannot be read stays out.
/// Each script needs its own file, so a large folder reads on several threads.
pub fn list(root: &Root, scope: Scope) -> Vec<ScriptEntry> {
    let Ok(entries) = fs::read_dir(root.consoles_dir()) else {
        return Vec::new();
    };
    let paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .collect();
    let cores = thread::available_parallelism().map_or(1, NonZero::get);
    let workers = cores * THREADS_PER_CORE;
    let share = paths.len().div_ceil(workers).max(MIN_SCRIPTS_PER_THREAD);
    let dir = root.consoles_dir();
    let mut scripts: Vec<ScriptEntry> = thread::scope(|threads| {
        let workers: Vec<_> = paths
            .chunks(share)
            .map(|part| {
                threads.spawn(|| {
                    let read = part.iter().filter_map(|path| read_entry(&dir, scope, path));
                    read.collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap_or_default())
            .collect()
    });
    scripts.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| a.meta.name.cmp(&b.meta.name))
    });
    scripts
}

/// A folder time this close to the time of the read can hide a later change on a file
/// system with coarse times, so the cache does not trust it.
const RACY_TIME: Duration = Duration::from_secs(2);

struct Listed {
    dir: PathBuf,
    modified: SystemTime,
    read_at: SystemTime,
    scripts: Vec<ScriptEntry>,
}

/// Keeps the last `list` of each scope. Each write of a script renames a file into the
/// folder, which changes the time of the folder, so an equal time means an equal list.
/// A check costs one `stat` instead of a read of every identity file.
#[derive(Default)]
pub struct ListCache {
    scopes: RefCell<HashMap<Scope, Listed>>,
}

impl ListCache {
    /// Lists the scripts of a folder, the newest first, as `list` does.
    pub fn list(&self, root: &Root, scope: Scope) -> Vec<ScriptEntry> {
        let dir = root.consoles_dir();
        let modified = fs::metadata(&dir).and_then(|meta| meta.modified()).ok();
        if let Some(modified) = modified
            && let Some(listed) = self.scopes.borrow().get(&scope)
            && listed.dir == dir
            && listed.modified == modified
            && listed
                .read_at
                .duration_since(modified)
                .is_ok_and(|age| age >= RACY_TIME)
        {
            return listed.scripts.clone();
        }
        let read_at = SystemTime::now();
        let scripts = list(root, scope);
        match modified {
            Some(modified) => {
                let listed = Listed {
                    dir,
                    modified,
                    read_at,
                    scripts: scripts.clone(),
                };
                self.scopes.borrow_mut().insert(scope, listed);
            }
            None => {
                self.scopes.borrow_mut().remove(&scope);
            }
        }
        scripts
    }
}

/// Writes the identity file of a script.
pub fn write_meta(root: &Root, meta: &ScriptMeta, expect: Expect) -> Result<(), String> {
    let mut text = serde_json::to_string_pretty(meta).map_err(|error| error.to_string())?;
    text.push('\n');
    file::write_atomic(&meta_file(root, &meta.id), text.as_bytes(), expect)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Gives a script a new name. The identity file must still be `expected`, so a change
/// by another program since the list was read is not overwritten.
pub fn rename(root: &Root, expected: &ScriptMeta, name: &str) -> Result<(), String> {
    const CHANGED: &str =
        "Another program changed the script. Open the list again, then rename it.";
    let path = meta_file(root, &expected.id);
    let bytes = read_meta(&path).map_err(|error| error.to_string())?;
    let current: ScriptMeta = serde_json::from_slice(&bytes).map_err(|_| CHANGED.to_owned())?;
    if &current != expected {
        return Err(CHANGED.to_owned());
    }
    let mut meta = current;
    meta.name = name.to_owned();
    write_meta(root, &meta, Expect::Hash(file::hash(&bytes))).map_err(|error| {
        if error == WriteError::Changed.to_string() {
            CHANGED.to_owned()
        } else {
            error
        }
    })
}

/// Creates the two files of a new script. It returns the hash of the text file.
/// A failed text write removes the new identity file, so no script stays without its
/// text and a later try finds the folder as it was.
pub fn create(root: &Root, meta: &ScriptMeta, text: &str) -> Result<u64, String> {
    write_meta(root, meta, Expect::Missing)?;
    file::write_atomic(&sql_file(root, &meta.id), text.as_bytes(), Expect::Missing).map_err(
        |error| {
            let _ = fs::remove_file(meta_file(root, &meta.id));
            error.to_string()
        },
    )
}

/// Writes the text file of a script. It returns the hash of the new content.
pub fn write_text(root: &Root, id: &str, text: &str, expect: Expect) -> Result<u64, WriteError> {
    file::write_atomic(&sql_file(root, id), text.as_bytes(), expect)
}

/// Reads the text file of a script, with the hash of its bytes.
pub fn read_text(root: &Root, id: &str) -> io::Result<(String, u64)> {
    file::read(&sql_file(root, id))
}

/// Returns the size and the time of the last change of the text file.
pub fn stat(root: &Root, id: &str) -> Option<(u64, SystemTime)> {
    let meta = fs::metadata(sql_file(root, id)).ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

/// Removes the two files of a script. A file that is already absent is not an error.
pub fn remove(root: &Root, id: &str) -> Result<(), String> {
    for path in [sql_file(root, id), meta_file(root, id)] {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    Ok(())
}

/// Takes the lock of a script. It returns `None` when another process holds it.
pub fn lock(root: &Root, id: &str) -> io::Result<Option<FileLock>> {
    file::try_lock(&root.locks_dir().join(format!("{id}.lock")))
}

/// Copies a script to another folder, checks the copy, and removes the original.
/// `meta` describes the script in its new place. A text file that cannot be read
/// keeps the original in its folder; only an absent text file moves as empty text.
/// A text that is not what `expect` names stays in its folder, so the editor does not
/// take the text of another program as its own.
pub fn move_to(
    from: &Root,
    to: &Root,
    meta: &ScriptMeta,
    expect: Expect,
) -> Result<u64, WriteError> {
    let text = match read_text(from, &meta.id) {
        Ok((_, hash)) if !matches!(expect, Expect::Any) && expect != Expect::Hash(hash) => {
            return Err(WriteError::Changed);
        }
        Ok((text, _)) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if matches!(expect, Expect::Hash(_)) {
                return Err(WriteError::Removed);
            }
            String::new()
        }
        Err(error) => {
            return Err(WriteError::Failed(format!(
                "SQLN cannot read the script, so it stays in its folder: {error}"
            )));
        }
    };
    let hash = create(to, meta, &text).map_err(WriteError::Failed)?;
    let copied = read_text(to, &meta.id);
    if !copied.is_ok_and(|(copy, copy_hash)| copy_hash == hash && copy == text) {
        // The original stays, so the copy leaves and a later try can create it again.
        let _ = remove(to, &meta.id);
        return Err(WriteError::Failed(
            "The copy of the script does not match the original.".to_owned(),
        ));
    }
    remove(from, &meta.id).map_err(WriteError::Failed)?;
    Ok(hash)
}
