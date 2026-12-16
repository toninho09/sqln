//! The catalog cache on disk: one private JSON file for each saved connection.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use super::connection::{Definition, Source};
use super::{Root, Scope, file};
use crate::connector::duckdb::DuckdbSource;
use crate::connector::sqlite::SqliteSource;
use crate::connector::target::Engine;
use sqln_core::catalog::Catalog;

const VERSION: u32 = 1;
const LIMIT_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct CacheFile {
    version: u32,
    key: String,
    catalog: Catalog,
}

pub fn catalog_dir(root: &Root) -> PathBuf {
    root.dir.join("catalog")
}

fn cache_file(root: &Root, scope: Scope, id: &str) -> PathBuf {
    let scope = match scope {
        Scope::Global => "global",
        Scope::Project => "project",
    };
    catalog_dir(root).join(format!("{scope}-{id}.json"))
}

/// Returns the size and the change time of a local database file, so a change by another
/// program makes the cached catalog a miss. The write-ahead log stays out: its file comes
/// and goes with each connection, which would make every start a miss. A missing file
/// gives `-`.
fn file_stamp(path: &Path) -> String {
    fs::metadata(path).map_or_else(
        |_| "-".to_owned(),
        |metadata| {
            let changed = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |time| time.as_nanos());
            format!("{}@{changed}", metadata.len())
        },
    )
}

/// Returns the identity of the definition that the catalog belongs to. `None` skips the
/// cache for sources whose catalog is data or that live only in memory. A local file
/// adds its stamp, so a schema changed by another program is read again.
pub fn key_of(definition: &Definition) -> Option<String> {
    let schemas = definition.schemas.join("\u{1f}");
    match definition.resolved_source() {
        Source::Sqlite(target) => match target.source {
            SqliteSource::File(path) => Some(format!(
                "sqlite:{}:{}:{schemas}",
                path.display(),
                file_stamp(&path)
            )),
            SqliteSource::Memory => None,
        },
        Source::Duckdb(target) => match target.source {
            DuckdbSource::File(path) | DuckdbSource::Data(path) => Some(format!(
                "duckdb:{}:{}:{schemas}",
                path.display(),
                file_stamp(&path)
            )),
            DuckdbSource::DataUrl(url) => Some(format!("duckdb-url:{}:{schemas}", url.label())),
            DuckdbSource::Memory => None,
        },
        Source::Network(target) => {
            if target.engine == Engine::Redis {
                return None;
            }
            Some(format!(
                "network:{}:{:?}:{}:{}:{:?}:{schemas}",
                target.engine.id(),
                target.address,
                target.user,
                target.database.as_deref().unwrap_or(""),
                target.tls,
            ))
        }
    }
}

pub fn load(root: &Root, scope: Scope, id: &str, definition: &Definition) -> Option<Catalog> {
    let key = key_of(definition)?;
    let path = cache_file(root, scope, id);
    let size = fs::metadata(&path).ok()?.len();
    if size > LIMIT_BYTES {
        let _ = fs::remove_file(&path);
        return None;
    }
    let text = fs::read_to_string(&path).ok()?;
    let Ok(file) = serde_json::from_str::<CacheFile>(&text) else {
        let _ = fs::remove_file(&path);
        return None;
    };
    if file.version != VERSION || file.key != key {
        return None;
    }
    if file.catalog.schemas.iter().any(|schema| schema.partial) {
        return None;
    }
    Some(file.catalog)
}

pub fn save(
    root: &Root,
    scope: Scope,
    id: &str,
    definition: &Definition,
    catalog: &Catalog,
) -> Result<(), String> {
    let Some(key) = key_of(definition) else {
        return Ok(());
    };
    if catalog.schemas.iter().any(|schema| schema.partial) {
        return Ok(());
    }
    let payload = CacheFile {
        version: VERSION,
        key,
        catalog: catalog.clone(),
    };
    let bytes = serde_json::to_vec(&payload).map_err(|error| error.to_string())?;
    fs::create_dir_all(catalog_dir(root)).map_err(|error| error.to_string())?;
    file::write_private_atomic(&cache_file(root, scope, id), &bytes, file::Expect::Any)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

pub fn remove(root: &Root, scope: Scope, id: &str) {
    let _ = fs::remove_file(cache_file(root, scope, id));
}

pub fn trim(root: &Root) {
    let dir = catalog_dir(root);
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let size = entry.metadata().map(|metadata| metadata.len()).unwrap_or(0);
        if size > LIMIT_BYTES {
            let _ = fs::remove_file(path);
        }
    }
}
