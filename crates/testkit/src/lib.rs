//! Shared helpers for the integration tests of the workspace crates: key events,
//! temporary paths, a temporary folder that removes itself (`TempDir`), a fixed catalog, a fake connector (`mock`), an editor fixture
//! (`editor`), a fake HTTP server (`http`), the waits for an event (`events`), the
//! result of an execution (`run`), the contract of a stop before the start (`stop`), a result sink and its readers (`sink`),
//! `install_languages` for a test that reads the rules of MongoDB, Elasticsearch, Loki, or
//! Prometheus without an `App`, and a stand-in for the command before a connection.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failure.

#[cfg(feature = "events")]
mod events;
#[cfg(feature = "editor")]
mod fixture;
mod forward;
#[cfg(feature = "http")]
pub mod http;
#[cfg(feature = "mock")]
pub mod mock;
#[cfg(feature = "run")]
mod run;
#[cfg(feature = "sink")]
pub mod sink;
#[cfg(feature = "stop")]
pub mod stop;

#[cfg(feature = "events")]
pub use events::{next_event, wait_event};
#[cfg(feature = "editor")]
pub use fixture::Fixture;
pub use forward::forwarding_command;
#[cfg(feature = "run")]
pub use run::{Run, texts};

use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use sqln_core::catalog::{Catalog, Columns, Relation, RelationKind, Schema};

/// Gives `sqln-sql` the rules of the languages that live in their own crates. It calls the
/// same `install` as `sqln_connector::connector::install_languages`, which an `App` or a
/// connector calls. A test that reads those rules without them calls this; until then no
/// text is a known read. A second call does nothing.
pub fn install_languages() {
    sqln_lang::install();
}

/// A fixed catalog for a test without a database.
pub fn sample_catalog() -> Catalog {
    let relation = |name: &str, kind, columns: &[&str]| Relation {
        name: name.to_owned(),
        kind,
        columns: Columns::Loaded(columns.iter().map(|column| (*column).to_owned()).collect()),
        foreign_keys: Vec::new(),
        referencing: Vec::new(),
        notes: Vec::new(),
        comment: None,
    };
    Catalog {
        schemas: vec![
            Schema {
                name: "public".to_owned(),
                relations: vec![
                    relation(
                        "users",
                        RelationKind::Table,
                        &["id", "name", "email", "created_at"],
                    ),
                    relation(
                        "orders",
                        RelationKind::Table,
                        &["id", "user_id", "total", "status"],
                    ),
                    relation("active_users", RelationKind::View, &["id", "name"]),
                    relation(
                        "Order Items",
                        RelationKind::Table,
                        &["order_id", "sku", "quantity"],
                    ),
                ],
                partial: false,
                objects: Vec::new(),
            },
            Schema {
                name: "sales".to_owned(),
                relations: vec![relation(
                    "invoices",
                    RelationKind::Table,
                    &["number", "due_date"],
                )],
                partial: false,
                objects: Vec::new(),
            },
        ],
        current_schema: Some("public".to_owned()),
    }
}

pub fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

pub fn shift(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::SHIFT)
}

pub fn alt(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::ALT)
}

pub fn ctrl(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
}

/// A mouse event without modifiers at a terminal cell.
pub fn mouse(kind: MouseEventKind, column: u16, row: u16) -> Event {
    Event::Mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

/// The cell of the start of `needle` on the last row of a drawn screen that holds it.
/// The screen text has one symbol per cell, so a wide character comes with a space
/// after it, and the column counts characters. The last row skips an echo of the same
/// text in the editor above a result.
pub fn cell_of(screen: &str, needle: &str) -> (u16, u16) {
    screen
        .lines()
        .enumerate()
        .filter_map(|(row, line)| {
            let at = line.find(needle)?;
            let column = line[..at].chars().count();
            Some((u16::try_from(column).unwrap(), u16::try_from(row).unwrap()))
        })
        .last()
        .unwrap_or_else(|| panic!("{needle:?} is on the screen:\n{screen}"))
}

/// Returns the column and the row of `needle` on the first row of a screen text where it
/// follows `label`, as `cell_of` counts them. Forms use it to find a value by its label.
pub fn cell_in_row(screen: &str, label: &str, needle: &str) -> (u16, u16) {
    screen
        .lines()
        .enumerate()
        .find_map(|(row, line)| {
            let start = line.find(label)?;
            let at = start + line[start..].find(needle)?;
            let column = line[..at].chars().count();
            Some((u16::try_from(column).unwrap(), u16::try_from(row).unwrap()))
        })
        .unwrap_or_else(|| panic!("no {label:?} … {needle:?} on the screen:\n{screen}"))
}

/// Returns the rows of a drawn buffer, each without its trailing spaces.
#[cfg(feature = "screen")]
pub fn buffer_rows(buffer: &ratatui::buffer::Buffer) -> Vec<String> {
    let width = usize::from(buffer.area.width).max(1);
    buffer
        .content
        .chunks(width)
        .map(|row| {
            let text: String = row.iter().map(|cell| cell.symbol()).collect();
            text.trim_end().to_owned()
        })
        .collect()
}

/// Returns the text of a drawn buffer: its rows without trailing spaces, one per line.
#[cfg(feature = "screen")]
pub fn buffer_text(buffer: &ratatui::buffer::Buffer) -> String {
    buffer_rows(buffer).join("\n")
}

/// Returns the path of a database of one test. The file may exist.
///
/// The macro reads `CARGO_TARGET_TMPDIR` and `module_path!()` where it is called.
/// Each root module of a test binary has its own folder, such as `sqln/ai` for
/// `sqln::ai::context`, so a test keeps its paths when it moves to another file of
/// that module. The names of one root module must differ.
#[macro_export]
macro_rules! temp_db_path {
    ($name:expr) => {
        $crate::db_path_in(env!("CARGO_TARGET_TMPDIR"), module_path!(), $name)
    };
}

/// Returns a path for a database of one test. The file does not exist.
#[macro_export]
macro_rules! temp_db {
    ($name:expr) => {
        $crate::db_in(env!("CARGO_TARGET_TMPDIR"), module_path!(), $name)
    };
}

/// Returns an empty folder that belongs to one test.
#[macro_export]
macro_rules! temp_dir {
    ($name:expr) => {
        $crate::dir_in(env!("CARGO_TARGET_TMPDIR"), module_path!(), $name)
    };
}

/// A folder that belongs to one test. The drop removes it, so the test leaves no files.
/// It needs no `CARGO_TARGET_TMPDIR`, so a unit test can use it too.
pub struct TempDir(PathBuf);

impl TempDir {
    /// Creates an empty folder with a name that no other test or process uses.
    pub fn new(name: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let process = std::process::id();
        let path = std::env::temp_dir().join(format!("sqln-test-{name}-{process}-{number}"));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Deref for TempDir {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[doc(hidden)]
pub fn db_path_in(tmp: &str, module: &str, name: &str) -> PathBuf {
    module_dir(tmp, module).join(format!("{name}.db"))
}

#[doc(hidden)]
pub fn db_in(tmp: &str, module: &str, name: &str) -> PathBuf {
    let path = db_path_in(tmp, module, name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    for suffix in ["", "-journal", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
    path
}

#[doc(hidden)]
pub fn dir_in(tmp: &str, module: &str, name: &str) -> PathBuf {
    let path = module_dir(tmp, module).join(format!("dir-{name}"));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

/// Returns the folder of the root module of a test, such as `sqln/app` for
/// `sqln::app::tabs`: the crate and the first module.
fn module_dir(tmp: &str, module: &str) -> PathBuf {
    module
        .split("::")
        .take(2)
        .fold(PathBuf::from(tmp), |path, part| path.join(part))
}
