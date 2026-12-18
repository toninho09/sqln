//! `snippets/<name>.sql`: the saved SQL texts of one scope. The global search lists them,
//! and an insert puts the text at the cursor of a console. A first line `-- text` is the
//! description of the snippet.

use std::fs;
use std::path::PathBuf;

use super::Root;
use super::file::{self, Expect, WriteError};
use crate::text;

/// A larger file is not a snippet: the list skips it.
pub const MOST_BYTES: u64 = 256 * 1024;
/// The longest name of a snippet, in bytes.
const MOST_NAME: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snippet {
    pub name: String,
    pub description: String,
    /// The text to insert, without the description line.
    pub text: String,
}

impl Root {
    /// The saved SQL texts, one file per snippet.
    pub fn snippets_dir(&self) -> PathBuf {
        self.dir.join("snippets")
    }
}

/// Returns true for a name of letters, digits, `-`, and `_`.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MOST_NAME
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// Splits the description line from the text of a file.
fn parse(name: &str, content: &str) -> Snippet {
    let (first, rest) = content.split_once('\n').unwrap_or((content, ""));
    let (description, text) = match first.trim_end().strip_prefix("--") {
        Some(description) => (description.trim().to_owned(), rest),
        None => (String::new(), content),
    };
    Snippet {
        name: name.to_owned(),
        description,
        text: text.trim_end().to_owned(),
    }
}

/// Reads the snippets of one scope, in name order. A file with an invalid name, a file
/// that is too large, and a file that is not UTF-8 are skipped.
fn load_root(root: &Root) -> Vec<Snippet> {
    let Ok(entries) = fs::read_dir(root.snippets_dir()) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    paths
        .iter()
        .filter(|path| path.extension().is_some_and(|extension| extension == "sql"))
        .filter(|path| {
            fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() <= MOST_BYTES)
        })
        .filter_map(|path| {
            let name = path.file_stem()?.to_str()?;
            if !valid_name(name) {
                return None;
            }
            let content = fs::read_to_string(path).ok()?;
            Some(parse(name, &content))
        })
        .collect()
}

/// Reads the snippets of the project and of the global folder, in name order. A project
/// snippet hides a global snippet with the same name.
pub fn load(project: Option<&Root>, global: Option<&Root>) -> Vec<Snippet> {
    let mut snippets = project.map(load_root).unwrap_or_default();
    let global = global.map(load_root).unwrap_or_default();
    snippets.extend(
        global
            .into_iter()
            .filter(|snippet| !snippets.iter().any(|own| own.name == snippet.name))
            .collect::<Vec<_>>(),
    );
    snippets.sort_by(|a, b| a.name.cmp(&b.name));
    snippets
}

/// Writes a new snippet. An invalid name and an existing file are refused: a save never
/// replaces a snippet.
pub fn save(root: &Root, name: &str, sql: &str) -> Result<PathBuf, String> {
    if !valid_name(name) {
        return Err(text::SNIPPET_BAD_NAME.to_owned());
    }
    let path = root.snippets_dir().join(format!("{name}.sql"));
    let mut content = String::from("--\n");
    content.push_str(sql.trim_end());
    content.push('\n');
    if content.len() as u64 > MOST_BYTES {
        return Err(text::snippet_too_large());
    }
    match file::write_atomic(&path, content.as_bytes(), Expect::Missing) {
        Ok(_) => Ok(path),
        Err(WriteError::Changed) => Err(text::snippet_exists(name)),
        Err(error) => Err(text::snippet_not_saved(&error.to_string())),
    }
}
