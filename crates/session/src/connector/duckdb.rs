//! The target of a DuckDB connection: where the database lives.

use std::path::{Path, PathBuf};

/// Where a DuckDB database lives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DuckdbSource {
    File(PathBuf),
    /// A data file. The connector opens one database in memory with a view of the file.
    Data(PathBuf),
    /// One database in memory. It lives while the pool holds its only session, and a
    /// disconnect or the end of the application loses it.
    Memory,
}

impl DuckdbSource {
    /// Reads a path: a data file gets a view, and any other path is a database file.
    pub fn of(path: PathBuf) -> Self {
        if DataFormat::of(&path).is_some() {
            Self::Data(path)
        } else {
            Self::File(path)
        }
    }
}

/// The format of a data file, from the suffix of its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataFormat {
    Csv,
    Tsv,
    Json,
    Parquet,
}

impl DataFormat {
    pub fn of(path: &Path) -> Option<Self> {
        let suffix = path.extension()?.to_str()?.to_ascii_lowercase();
        match suffix.as_str() {
            "csv" => Some(Self::Csv),
            "tsv" => Some(Self::Tsv),
            "json" | "jsonl" | "ndjson" => Some(Self::Json),
            "parquet" => Some(Self::Parquet),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DuckdbTarget {
    pub source: DuckdbSource,
    pub allow_create: bool,
    /// The only way to make a DuckDB connection read-only. The engine applies it when the
    /// database opens, and a session cannot change it later.
    pub read_only: bool,
}

impl DuckdbTarget {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            source: DuckdbSource::of(path.into()),
            allow_create: false,
            read_only: false,
        }
    }

    pub fn in_memory() -> Self {
        Self {
            source: DuckdbSource::Memory,
            allow_create: false,
            read_only: false,
        }
    }

    /// True when the database lives in memory: also the view of a data file.
    pub fn is_memory(&self) -> bool {
        !matches!(self.source, DuckdbSource::File(_))
    }

    /// The path of the file of the source. A database in memory has the `:memory:` text,
    /// which never reaches the driver.
    pub fn path(&self) -> &Path {
        match &self.source {
            DuckdbSource::File(path) | DuckdbSource::Data(path) => path,
            DuckdbSource::Memory => Path::new(":memory:"),
        }
    }

    /// True when the file of the source exists. A database in memory has no file.
    pub fn source_exists(&self) -> bool {
        matches!(&self.source, DuckdbSource::File(path) if path.exists())
    }

    /// The text of the place of the source.
    pub fn file_display(&self) -> String {
        match &self.source {
            DuckdbSource::File(path) | DuckdbSource::Data(path) => path.display().to_string(),
            DuckdbSource::Memory => ":memory:".to_owned(),
        }
    }
}

/// Reads the text of a DuckDB file field. An empty text and `:memory:` open one database
/// in memory.
pub fn file_source(text: &str) -> DuckdbSource {
    let text = text.trim();
    if text.is_empty() || text.eq_ignore_ascii_case(":memory:") {
        DuckdbSource::Memory
    } else {
        DuckdbSource::of(PathBuf::from(text))
    }
}
