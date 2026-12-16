//! Opening the database: the file, the data files, the views, and the extensions.

use std::path::Path;

use duckdb::{AccessMode, Config, Connection};

use super::*;
use crate::ConnectError;
use crate::sql::{Dialect, quote_identifier, quote_literal};

/// Opens the one database of a connector. Every session clones this connection, so all
/// of them share one instance: a second `Connection::open` of the same file would make an
/// isolated instance, and a write of one would not reach the other.
pub(super) fn open(target: &DuckdbTarget) -> Result<Connection, ConnectError> {
    let mode = if target.read_only {
        AccessMode::ReadOnly
    } else {
        AccessMode::ReadWrite
    };
    let config = Config::default()
        .access_mode(mode)
        .map_err(|error| ConnectError::new(error.to_string()))?;
    match &target.source {
        DuckdbSource::File(path) => {
            // The driver creates a missing file, so the permission must come first.
            if !path.exists() && !target.allow_create {
                return Err(ConnectError::new(format!(
                    "The DuckDB file does not exist: {}",
                    path.display()
                )));
            }
            Connection::open_with_flags(path, config)
                .map_err(|error| ConnectError::new(error.to_string()))
        }
        DuckdbSource::Memory => Connection::open_in_memory_with_flags(config)
            .map_err(|error| ConnectError::new(error.to_string())),
        DuckdbSource::Data(_) | DuckdbSource::DataUrl(_) => open_data(target),
    }
}

/// The data file of a view: the text that DuckDB reads, the base of the name of the view,
/// and the format. A URL also carries its extension and its credentials.
struct DataFile<'a> {
    pub(super) text: String,
    base: String,
    pub(super) format: DataFormat,
    compression: Option<Compression>,
    url: Option<&'a DataUrl>,
    pub(super) storage: Option<&'a Storage>,
}

/// Opens one database in memory with a view of a data file. DuckDB cannot open a database
/// in memory read-only, so the sessions of a read-only connection refuse the changes.
fn open_data(target: &DuckdbTarget) -> Result<Connection, ConnectError> {
    let file = match &target.source {
        DuckdbSource::Data(path) => data_file(path),
        DuckdbSource::DataUrl(url) => Ok(DataFile {
            text: url.url.clone(),
            base: url.stem(),
            format: url.format(),
            compression: DataFormat::compression(Path::new(url.file_name())),
            url: Some(url),
            storage: target.storage.as_ref(),
        }),
        DuckdbSource::File(_) | DuckdbSource::Memory => {
            return Err(ConnectError::new("The source is not a data file."));
        }
    }?;
    if file.format == DataFormat::Parquet && file.compression.is_some() {
        return Err(ConnectError::new(
            "DuckDB cannot read Parquet inside a .gz or .zst file. Remove the outer compression, then open the .parquet file.",
        ));
    }
    let failed = |error: duckdb::Error| ConnectError::new(error.to_string());
    let connection = Connection::open_in_memory().map_err(failed)?;
    if let Some(url) = file.url {
        load_extension(&connection, url)?;
        if let Some(auth) = url.basic_auth() {
            let header = quote_literal(auth.expose(), Dialect::DuckDb);
            let scope = quote_literal(&url.url, Dialect::DuckDb);
            connection.execute_batch(&format!(
                "CREATE SECRET (TYPE http, EXTRA_HTTP_HEADERS MAP {{'Authorization': {header}}}, SCOPE {scope})"
            )).map_err(|_| ConnectError::new("DuckDB cannot set the HTTP credentials. Check the URL."))?;
        }
        let storage = file.storage.filter(|_| url.scheme.is_bucket());
        if let Some(reason) = storage.and_then(|storage| url.extension().refusal(storage)) {
            return Err(ConnectError::new(reason));
        }
        let settings = storage
            .map(|storage| url.extension().settings(storage))
            .unwrap_or_default();
        for (name, value) in settings {
            let value = quote_literal(&value, Dialect::DuckDb);
            connection
                .execute_batch(&format!("SET {name} = {value}"))
                .map_err(|_| {
                    ConnectError::new(format!(
                        "DuckDB cannot set {name}. Check the storage settings."
                    ))
                })?;
        }
    }
    let many = file.url.is_some_and(DataUrl::is_glob);
    let read = read_function(file.format, &file.text, file.compression, many);
    let name = quote_identifier(&view_name(&file.base), Dialect::DuckDb);
    connection
        .execute_batch(&format!("CREATE VIEW {name} AS SELECT * FROM {read}"))
        .map_err(failed)?;
    Ok(connection)
}

/// Reads the path of a data file of this computer, and refuses what DuckDB would read
/// as another file than the one that the user gave.
fn data_file(path: &Path) -> Result<DataFile<'static>, ConnectError> {
    let refused = |reason: &str| ConnectError::new(format!("{reason}: {}", path.display()));
    if !path.is_file() {
        return Err(refused("The data file does not exist"));
    }
    let text = path
        .to_str()
        .ok_or_else(|| refused("The path of the data file is not UTF-8"))?;
    // DuckDB reads these characters as a pattern, so the view could read another file.
    if text.contains(['*', '?', '[']) {
        return Err(refused(
            "DuckDB reads *, ?, and [ in a path as a pattern. Rename the file or its folder",
        ));
    }
    Ok(DataFile {
        text: text.to_owned(),
        base: DataFormat::stem(path).unwrap_or_default(),
        format: DataFormat::of(path).unwrap_or(DataFormat::Csv),
        compression: DataFormat::compression(path),
        url: None,
        storage: None,
    })
}

/// The function of DuckDB that reads a data file. DuckDB reads a `.gz` or `.zst` suffix
/// of the name by itself.
///
/// `many` is true for a pattern: the files can differ in their columns, so the view joins
/// them by name, and a column that a file lacks reads as `NULL`.
fn read_function(
    format: DataFormat,
    text: &str,
    compression: Option<Compression>,
    many: bool,
) -> String {
    let file = quote_literal(text, Dialect::DuckDb);
    let codec = match compression {
        Some(Compression::Gzip) => ", compression = 'gzip'",
        Some(Compression::Zstd) => ", compression = 'zstd'",
        None => "",
    };
    let union = if many { ", union_by_name = true" } else { "" };
    match format {
        DataFormat::Parquet => format!("read_parquet({file}{union})"),
        DataFormat::Json => format!("read_json({file}{codec}{union})"),
        DataFormat::Tsv => format!("read_csv({file}{codec}, delim = '\t'{union})"),
        DataFormat::Csv => format!("read_csv({file}{codec}{union})"),
    }
}

/// Loads the extension of DuckDB that reads the URL. The connection fails when the
/// computer did not install the extension: the application asks the user first, and
/// nothing downloads the extension without that answer.
fn load_extension(connection: &Connection, url: &DataUrl) -> Result<(), ConnectError> {
    let extension = url.extension();
    let name = extension.name();
    let (installed, loaded) = extension_state(connection, name)?;
    if !installed {
        return Err(ConnectError::missing_extension(extension, &url.url)
            .extension_source(crate::connector::target::Secret::new(url.text())));
    }
    if !loaded {
        connection
            .execute_batch(&format!("LOAD {name}"))
            .map_err(|error| ConnectError::new(error.to_string()))?;
    }
    Ok(())
}

/// Returns `installed` and `loaded` for an extension of DuckDB.
pub(super) fn extension_state(
    connection: &Connection,
    name: &str,
) -> Result<(bool, bool), ConnectError> {
    let failed = |error: duckdb::Error| ConnectError::new(error.to_string());
    let mut statement = connection
        .prepare("SELECT installed, loaded FROM duckdb_extensions() WHERE extension_name = ?")
        .map_err(failed)?;
    let mut rows = statement.query([name]).map_err(failed)?;
    match rows.next().map_err(failed)? {
        Some(row) => {
            let installed: bool = row.get(0).map_err(failed)?;
            let loaded: bool = row.get(1).map_err(failed)?;
            Ok((installed, loaded))
        }
        None => Ok((false, false)),
    }
}

/// Installs an extension of DuckDB in the folder of the user, from extensions.duckdb.org.
/// A new connection loads it. A failure says why, and changes nothing.
pub fn install_extension(extension: Extension) -> Result<(), ConnectError> {
    let failed = |error: duckdb::Error| ConnectError::new(error.to_string());
    let connection = Connection::open_in_memory().map_err(failed)?;
    connection
        .execute_batch(&format!("INSTALL {}", extension.name()))
        .map_err(failed)
}

/// True when the computer installed the extension of DuckDB.
pub fn extension_installed(extension: Extension) -> Result<bool, ConnectError> {
    let connection =
        Connection::open_in_memory().map_err(|error| ConnectError::new(error.to_string()))?;
    extension_state(&connection, extension.name()).map(|(installed, _)| installed)
}

/// Returns the name of the view of a data file: the name of the file without its suffix,
/// with `_` for each character that a plain name cannot hold.
pub(super) fn view_name(base: &str) -> String {
    let name: String = base
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    match name.chars().next() {
        None => "data".to_owned(),
        Some(first) if first.is_numeric() => format!("t_{name}"),
        Some(_) => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_view_name_loses_the_suffixes_and_keeps_only_plain_characters() {
        assert_eq!(view_name("vendas"), "vendas");
        assert_eq!(view_name("a b"), "a_b");
        assert_eq!(view_name("1a"), "t_1a");
        assert_eq!(view_name(""), "data");
        assert_eq!(view_name("数据"), "数据");
    }

    #[test]
    fn a_pattern_reads_every_file_and_fills_the_missing_columns_with_null() {
        let dir = std::env::temp_dir().join(format!("sqln-glob-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.csv"), "id,v\n1,x\n").unwrap();
        std::fs::write(dir.join("b.csv"), "id,w\n2,y\n").unwrap();
        let connection = Connection::open_in_memory().unwrap();
        let pattern = format!("{}/*.csv", dir.display());
        let read = read_function(DataFormat::Csv, &pattern, None, true);
        let rows: i64 = connection
            .query_row(&format!("SELECT count(*) FROM {read}"), [], |row| {
                row.get(0)
            })
            .unwrap();
        let columns: i64 = connection
            .query_row(
                &format!("SELECT count(*) FROM (DESCRIBE SELECT * FROM {read})"),
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!((rows, columns), (2, 3));
        assert!(
            read_function(DataFormat::Csv, "a.csv", None, false)
                .find("union")
                .is_none()
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
