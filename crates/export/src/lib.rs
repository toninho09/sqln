//! Writes rows to a file. `Encoder` holds the formats, and `ExportWriter` owns the
//! temporary file that the rows go to.

pub(crate) use sqln_core::{clipboard, grid, sink, text};
pub(crate) use sqln_sql::sql;
pub(crate) use sqln_store::store;

use std::borrow::Cow;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufWriter, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

mod copy;
mod markdown;
mod parquet;
#[cfg(test)]
mod tests;
mod xlsx;

pub use copy::{Copied, CopyFormat, copy_text};

use crate::clipboard::base64;
use crate::grid::{Value, delimited_text, hex, push_cell};
use crate::sql::literal::{is_number, plain_binary_literal};
use crate::sql::{Dialect, quote_identifier, quote_literal};
use crate::store::file;

pub use crate::store::choices::{Delimiter, ExportChoices, ExportFormat, NullText};

const BOM: &[u8] = "\u{feff}".as_bytes();
/// The bytes that wait in memory. A write to the file costs more than some bytes.
const WRITE_BUFFER: usize = 256 * 1024;

/// How one file is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportOptions {
    pub format: ExportFormat,
    pub header: bool,
    /// An ASCII character.
    pub delimiter: u8,
    pub null: &'static str,
    pub bom: bool,
    /// The rows of one `INSERT`.
    pub batch: usize,
    /// The target of `INSERT`, as the statement writes it.
    pub table: String,
    pub dialect: Dialect,
    /// The type name of each column, when the result knows it.
    pub types: Vec<Option<String>>,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            format: ExportFormat::default(),
            header: true,
            delimiter: Delimiter::default().symbol(),
            null: NullText::default().text(),
            bom: false,
            batch: 1,
            table: String::new(),
            dialect: Dialect::Sqlite,
            types: Vec::new(),
        }
    }
}

#[expect(clippy::expect_used, reason = "a string always has a JSON form")]
fn json_string(text: &str) -> String {
    serde_json::to_string(text).expect("a string always has a JSON form")
}

/// Returns true for text that JSON and SQL can both read as a number.
fn write_json_value(out: &mut impl Write, value: Value<'_>) -> io::Result<()> {
    match value {
        Value::Null => out.write_all(b"null"),
        Value::Number(text) if is_number(text) => out.write_all(text.as_bytes()),
        Value::Text(text) | Value::Number(text) => Ok(serde_json::to_writer(out, text)?),
        Value::Binary(bytes) => Ok(serde_json::to_writer(out, &base64(&bytes))?),
    }
}

fn sql_value(value: Value<'_>, dialect: Dialect) -> Cow<'_, str> {
    match value {
        Value::Null => "NULL".into(),
        Value::Number(text) if is_number(text) => text.into(),
        Value::Text(text) | Value::Number(text) => quote_literal(text, dialect).into(),
        Value::Binary(bytes) => {
            let digits = hex(&bytes);
            plain_binary_literal(digits.trim_start_matches("0x"), dialect).into()
        }
    }
}

/// Gives each column a name of its own: `id`, then `id_2`.
fn unique_names(columns: &[String]) -> Vec<String> {
    let mut used = HashSet::new();
    columns
        .iter()
        .map(|name| {
            let mut unique = name.clone();
            let mut number = 1;
            while !used.insert(unique.clone()) {
                number += 1;
                unique = format!("{name}_{number}");
            }
            unique
        })
        .collect()
}

fn closed() -> io::Error {
    io::Error::other("the export writer is closed")
}

enum Sink<W: Write + Seek + Send> {
    /// The formats that write row by row.
    Stream(W),
    Parquet(Option<Box<parquet::ParquetSink<W>>>),
    Xlsx(Option<Box<xlsx::XlsxSink<W>>>),
    Closed,
}

/// Writes one result in one format. The rows go out as they arrive, so the size of a
/// file does not change the memory that the encoder uses.
pub struct Encoder<W: Write + Seek + Send> {
    sink: Sink<W>,
    options: ExportOptions,
    /// The JSON keys, already in JSON form.
    keys: Vec<String>,
    /// The start of each `INSERT`.
    insert: String,
    started: bool,
    /// The rows in the JSON array, or in the open `INSERT`.
    open_rows: usize,
    /// The text of one delimited row. It keeps its memory from row to row.
    line: String,
    /// The changes that the format made to the rows, known after `finish`.
    warnings: Vec<String>,
}

impl<W: Write + Seek + Send> Encoder<W> {
    pub fn new(out: W, options: ExportOptions) -> Self {
        Self {
            sink: Sink::Stream(out),
            options,
            keys: Vec::new(),
            insert: String::new(),
            started: false,
            open_rows: 0,
            line: String::new(),
            warnings: Vec::new(),
        }
    }

    /// The changes that the format made to the rows, such as the XLSX cells cut to the
    /// size of an Excel cell. It is complete after `finish`.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    fn delimiter(&self) -> u8 {
        if self.options.format == ExportFormat::Tsv {
            b'\t'
        } else {
            self.options.delimiter
        }
    }

    fn is_delimited(&self) -> bool {
        matches!(self.options.format, ExportFormat::Csv | ExportFormat::Tsv)
    }

    /// Writes what comes before the rows. A second result of a statement adds nothing.
    pub fn start(&mut self, columns: &[String]) -> io::Result<()> {
        if self.started {
            return Ok(());
        }
        self.begin_set(columns, true)
    }

    /// Closes the open set and starts a new one with new columns. Batch output
    /// calls this once per result set, so a script writes every set in order.
    /// The BOM goes only before the first set.
    pub fn start_set(&mut self, columns: &[String]) -> io::Result<()> {
        if std::mem::replace(&mut self.started, true) {
            if matches!(
                self.options.format,
                ExportFormat::Parquet | ExportFormat::Xlsx
            ) {
                return Err(io::Error::other("this format writes only one result set"));
            }
            self.close_set()?;
            if self.options.format == ExportFormat::Markdown {
                let Encoder { sink, .. } = self;
                let Sink::Stream(out) = sink else {
                    return Err(closed());
                };
                out.write_all(b"\n")?;
            }
            self.begin_set(columns, false)
        } else {
            self.begin_set(columns, true)
        }
    }

    /// Writes the start of one set: the header line and the format state.
    fn begin_set(&mut self, columns: &[String], bom: bool) -> io::Result<()> {
        self.started = true;
        if self.is_delimited() {
            let Encoder { sink, options, .. } = self;
            let Sink::Stream(out) = sink else {
                return Err(closed());
            };
            if bom && options.bom {
                out.write_all(BOM)?;
            }
            if options.header {
                let null = options.null;
                let delimiter = match options.format {
                    ExportFormat::Tsv => b'\t',
                    _ => options.delimiter,
                };
                let names: Vec<String> = columns
                    .iter()
                    .map(|name| delimited_text(name, delimiter, null))
                    .collect();
                let line = names.join(&char::from(delimiter).to_string());
                writeln!(out, "{line}")?;
            }
        }
        match self.options.format {
            ExportFormat::Json | ExportFormat::JsonLines => {
                let names = unique_names(columns);
                self.keys = names.iter().map(|name| json_string(name)).collect();
            }
            ExportFormat::SqlInsert => {
                let dialect = self.options.dialect;
                let names: Vec<String> = columns
                    .iter()
                    .map(|name| quote_identifier(name, dialect))
                    .collect();
                let names = names.join(", ");
                self.insert = format!("INSERT INTO {} ({names}) VALUES", self.options.table);
            }
            ExportFormat::Markdown => {
                if self.options.header {
                    let Encoder { sink, .. } = self;
                    let Sink::Stream(out) = sink else {
                        return Err(closed());
                    };
                    markdown::header(out, columns)?;
                }
            }
            ExportFormat::Parquet => {
                let columns = columns.to_vec();
                let writer = match std::mem::replace(&mut self.sink, Sink::Closed) {
                    Sink::Stream(writer) => writer,
                    _ => return Err(closed()),
                };
                self.sink = Sink::Parquet(Some(Box::new(parquet::ParquetSink::new(
                    writer,
                    &columns,
                    &self.options.types,
                ))));
            }
            ExportFormat::Xlsx => {
                let columns = columns.to_vec();
                let writer = match std::mem::replace(&mut self.sink, Sink::Closed) {
                    Sink::Stream(writer) => writer,
                    _ => return Err(closed()),
                };
                let sheet = if self.options.table.is_empty() {
                    "Sheet1"
                } else {
                    self.options.table.as_str()
                };
                let xlsx = xlsx::XlsxSink::new(writer, &columns, self.options.header, sheet)?;
                self.sink = Sink::Xlsx(Some(Box::new(xlsx)));
            }
            ExportFormat::Csv | ExportFormat::Tsv => {}
        }
        Ok(())
    }

    /// Closes the open set: the JSON array or the `INSERT`.
    fn close_set(&mut self) -> io::Result<()> {
        match self.options.format {
            ExportFormat::Json if self.open_rows == 0 => {
                let Encoder { sink, .. } = self;
                let Sink::Stream(out) = sink else {
                    return Err(closed());
                };
                out.write_all(b"[]\n")?;
            }
            ExportFormat::Json => {
                let Encoder { sink, .. } = self;
                let Sink::Stream(out) = sink else {
                    return Err(closed());
                };
                out.write_all(b"\n]\n")?;
            }
            ExportFormat::SqlInsert if self.open_rows > 0 => {
                let Encoder { sink, .. } = self;
                let Sink::Stream(out) = sink else {
                    return Err(closed());
                };
                out.write_all(b";\n")?;
            }
            _ => {}
        }
        self.open_rows = 0;
        Ok(())
    }

    fn write_json_object<'a>(&mut self, row: impl Iterator<Item = Value<'a>>) -> io::Result<()> {
        let Encoder { sink, keys, .. } = self;
        let Sink::Stream(out) = sink else {
            return Err(closed());
        };
        out.write_all(b"{")?;
        for (index, (key, value)) in keys.iter().zip(row).enumerate() {
            if index > 0 {
                out.write_all(b",")?;
            }
            out.write_all(key.as_bytes())?;
            out.write_all(b":")?;
            write_json_value(out, value)?;
        }
        out.write_all(b"}")
    }

    fn write_delimited<'a>(&mut self, row: impl Iterator<Item = Value<'a>>) -> io::Result<()> {
        let delimiter = self.delimiter();
        let null = self.options.null;
        let Encoder { sink, line, .. } = self;
        let Sink::Stream(out) = sink else {
            return Err(closed());
        };
        line.clear();
        for (index, value) in row.enumerate() {
            if index > 0 {
                line.push(char::from(delimiter));
            }
            push_cell(line, value, delimiter, null);
        }
        line.push('\n');
        out.write_all(line.as_bytes())
    }

    fn write_insert<'a>(&mut self, row: impl Iterator<Item = Value<'a>>) -> io::Result<()> {
        let batch = self.options.batch.max(1);
        let dialect = self.options.dialect;
        let Encoder {
            sink,
            insert,
            open_rows,
            ..
        } = self;
        let Sink::Stream(out) = sink else {
            return Err(closed());
        };
        match (*open_rows, batch) {
            (0, 1) => write!(out, "{} (", insert)?,
            (0, _) => write!(out, "{}\n  (", insert)?,
            _ => out.write_all(b",\n  (")?,
        }
        for (index, value) in row.enumerate() {
            if index > 0 {
                out.write_all(b", ")?;
            }
            let text = sql_value(value, dialect);
            out.write_all(text.as_bytes())?;
        }
        *open_rows = (*open_rows + 1) % batch;
        let end: &[u8] = if *open_rows == 0 { b");\n" } else { b")" };
        out.write_all(end)
    }

    pub fn row<'a>(&mut self, row: impl Iterator<Item = Value<'a>>) -> io::Result<()> {
        match self.options.format {
            ExportFormat::Csv | ExportFormat::Tsv => self.write_delimited(row),
            ExportFormat::Json => {
                let start: &[u8] = if self.open_rows == 0 { b"[\n" } else { b",\n" };
                self.open_rows += 1;
                let Encoder { sink, .. } = self;
                let Sink::Stream(out) = sink else {
                    return Err(closed());
                };
                out.write_all(start)?;
                self.write_json_object(row)
            }
            ExportFormat::JsonLines => {
                self.write_json_object(row)?;
                let Encoder { sink, .. } = self;
                let Sink::Stream(out) = sink else {
                    return Err(closed());
                };
                out.write_all(b"\n")
            }
            ExportFormat::Markdown => {
                let null = self.options.null;
                let Encoder { sink, .. } = self;
                let Sink::Stream(out) = sink else {
                    return Err(closed());
                };
                markdown::values(out, row, null)
            }
            ExportFormat::Parquet => match &mut self.sink {
                Sink::Parquet(Some(sink)) => sink.push(row),
                _ => Err(closed()),
            },
            ExportFormat::Xlsx => match &mut self.sink {
                Sink::Xlsx(Some(sink)) => sink.push(row),
                _ => Err(closed()),
            },
            ExportFormat::SqlInsert => self.write_insert(row),
        }
    }

    /// Closes the format and sends the waiting bytes to the writer.
    pub fn finish(&mut self) -> io::Result<()> {
        self.close_set()?;
        let sink = std::mem::replace(&mut self.sink, Sink::Closed);
        let out = match sink {
            Sink::Stream(out) => out,
            Sink::Parquet(Some(sink)) => sink.finish()?,
            Sink::Xlsx(Some(sink)) => {
                let cut = sink.cut_cells();
                if cut > 0 {
                    self.warnings.push(text::xlsx_cells_cut(cut));
                }
                sink.finish()?
            }
            Sink::Parquet(None) | Sink::Xlsx(None) | Sink::Closed => return Err(closed()),
        };
        let mut out = out;
        let flushed = out.flush();
        self.sink = Sink::Stream(out);
        flushed
    }

    /// The writer after `finish`, so that the file can be synced before the rename.
    fn writer(&self) -> Option<&W> {
        match &self.sink {
            Sink::Stream(out) => Some(out),
            _ => None,
        }
    }

    fn into_stream(self) -> Option<W> {
        match self.sink {
            Sink::Stream(out) => Some(out),
            _ => None,
        }
    }

    #[cfg(test)]
    pub(crate) fn stream_mut(&mut self) -> Option<&mut W> {
        match &mut self.sink {
            Sink::Stream(out) => Some(out),
            _ => None,
        }
    }
}

/// The temporary file that the encoder writes. A test can make its writes fail.
struct Output {
    file: File,
    /// The bytes that the file still takes. `None` has no limit.
    #[cfg(test)]
    room: Option<usize>,
}

impl Seek for Output {
    fn seek(&mut self, position: io::SeekFrom) -> io::Result<u64> {
        self.file.seek(position)
    }
}

impl Write for Output {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        #[cfg(test)]
        if let Some(room) = &mut self.room {
            if bytes.len() > *room {
                return Err(io::Error::other("no space left on the disk"));
            }
            *room -= bytes.len();
        }
        self.file.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

struct State {
    /// `None` after `seal`.
    encoder: Option<Encoder<BufWriter<Output>>>,
    /// The locked file after `seal`, until `promote` or `discard`. The lock keeps the
    /// part from the cleanup of another export while the user chooses.
    sealed: Option<File>,
    error: Option<String>,
    /// The warnings of the encoder after `seal`.
    warnings: Vec<String>,
}

struct Shared {
    state: Mutex<State>,
    temporary: PathBuf,
    rows: AtomicUsize,
}

/// The file of one export. The connector thread writes the rows, and the interface
/// reads the count. A failed write ends the writes and keeps the first error.
#[derive(Clone)]
pub struct ExportWriter(Arc<Shared>);

impl std::fmt::Debug for ExportWriter {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_tuple("ExportWriter")
            .field(&self.0.temporary)
            .finish()
    }
}

/// `RunOptions` compares its fields, and two handles match when they share one file.
impl PartialEq for ExportWriter {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for ExportWriter {}

impl crate::sink::RowOutput for ExportWriter {
    fn start_rows(&self, columns: &[String]) {
        self.start(columns);
    }

    fn write(&self, row: &crate::grid::Row) -> bool {
        self.write_row(row.cells())
    }
}

impl ExportWriter {
    /// Creates the temporary file beside the destination, and the missing folders.
    /// The file holds a lock, so the cleanup of a later export keeps it.
    pub fn create(destination: &Path, options: ExportOptions) -> io::Result<Self> {
        if let Some(folder) = destination.parent() {
            fs::create_dir_all(folder)?;
            file::remove_orphan_temporaries(folder, file::OLD_TEMPORARY);
        }
        let temporary = file::temporary_unique(destination);
        let file = File::create_new(&temporary)?;
        if let Err(error) = file.try_lock() {
            drop(file);
            let _ = fs::remove_file(&temporary);
            return Err(io::Error::other(error.to_string()));
        }
        let out = Output {
            file,
            #[cfg(test)]
            room: None,
        };
        let out = BufWriter::with_capacity(WRITE_BUFFER, out);
        Ok(Self(Arc::new(Shared {
            state: Mutex::new(State {
                encoder: Some(Encoder::new(out, options)),
                sealed: None,
                error: None,
                warnings: Vec::new(),
            }),
            temporary,
            rows: AtomicUsize::new(0),
        })))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Applies one step to the encoder. It returns false after a failure or a seal.
    fn apply(&self, step: impl FnOnce(&mut Encoder<BufWriter<Output>>) -> io::Result<()>) -> bool {
        let mut state = self.state();
        if state.error.is_some() {
            return false;
        }
        let Some(encoder) = &mut state.encoder else {
            return false;
        };
        match step(encoder) {
            Ok(()) => true,
            Err(error) => {
                state.error = Some(error.to_string());
                false
            }
        }
    }

    pub fn start(&self, columns: &[String]) {
        self.apply(|encoder| encoder.start(columns));
    }

    /// Writes one row. A false value tells the reader to stop.
    pub fn write_row<'a>(&self, row: impl Iterator<Item = Value<'a>>) -> bool {
        let written = self.apply(|encoder| encoder.row(row));
        if written {
            self.0.rows.fetch_add(1, Ordering::Relaxed);
        }
        written
    }

    /// Closes the format and sends the file to the disk. A second call does nothing.
    pub fn seal(&self) {
        let mut state = self.state();
        let Some(mut encoder) = state.encoder.take() else {
            return;
        };
        let result = encoder.finish().and_then(|()| {
            encoder
                .writer()
                .map_or(Ok(()), |out| out.get_ref().file.sync_all())
        });
        if let Err(error) = result {
            state.error.get_or_insert_with(|| error.to_string());
        }
        state.warnings = encoder.warnings().to_vec();
        // A failed flush keeps the file and its lock too: a question can still keep it.
        let Some(out) = encoder.into_stream() else {
            state
                .error
                .get_or_insert_with(|| "the export writer is closed".to_owned());
            return;
        };
        let out = match out.into_inner() {
            Ok(out) => out,
            Err(error) => error.into_inner().into_parts().0,
        };
        state.sealed = Some(out.file);
    }

    /// Seals the file, closes it so the system can rename it, and renames it. After a
    /// failure, the file is locked again, so it stays until the user chooses.
    fn name(&self, rename: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
        self.seal();
        let mut state = self.state();
        state.sealed = None;
        let result = rename(&self.0.temporary);
        if result.is_err() {
            state.sealed = lock_again(&self.0.temporary);
        }
        result
    }

    pub fn rows(&self) -> usize {
        self.0.rows.load(Ordering::Relaxed)
    }

    pub fn error(&self) -> Option<String> {
        self.state().error.clone()
    }

    /// The changes that the format made to the rows, known after `seal`.
    pub fn warnings(&self) -> Vec<String> {
        self.state().warnings.clone()
    }

    /// Seals the file and gives it its final name.
    /// The file keeps the permissions of the file that it replaces. The change uses the
    /// open file, so a link at the path of the temporary file changes nothing.
    pub fn promote(&self, destination: &Path) -> io::Result<()> {
        self.seal();
        if let (Some(file), Ok(old)) = (&self.state().sealed, fs::metadata(destination)) {
            file.set_permissions(old.permissions())?;
        }
        self.name(|temporary| fs::rename(temporary, destination))
    }

    /// Seals the file and gives it its final name without replacing another file.
    pub fn promote_new(&self, destination: &Path) -> io::Result<()> {
        self.name(|temporary| {
            #[cfg(any(target_os = "linux", target_vendor = "apple", target_os = "redox"))]
            {
                use rustix::fs::{CWD, RenameFlags, renameat_with};
                renameat_with(CWD, temporary, CWD, destination, RenameFlags::NOREPLACE)?;
            }
            #[cfg(not(any(target_os = "linux", target_vendor = "apple", target_os = "redox")))]
            {
                fs::hard_link(temporary, destination)?;
                let _ = fs::remove_file(temporary);
            }
            Ok(())
        })
    }

    /// Removes the temporary file without a write to the disk.
    pub fn discard(&self) {
        let mut state = self.state();
        state.encoder = None;
        state.sealed = None;
        drop(state);
        let _ = fs::remove_file(&self.0.temporary);
    }
}

/// Opens and locks the temporary file of an export again.
fn lock_again(temporary: &Path) -> Option<File> {
    let file = File::options().write(true).open(temporary).ok()?;
    file.try_lock().ok()?;
    Some(file)
}

/// Returns the full path of the text of a field. `~` is the home folder, and any other
/// relative path starts at the current folder.
pub fn resolve_path(text: &str, home: Option<PathBuf>) -> io::Result<PathBuf> {
    let text = text.trim();
    let path = match (text.strip_prefix('~'), home) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => {
            home.join(rest.trim_start_matches('/'))
        }
        _ => PathBuf::from(text),
    };
    std::path::absolute(path)
}

/// Returns the name of a new file. A name holds no folder separator and no control
/// character, because a console or a Redis key can hold any text.
pub fn file_name(source: &str, stamp: &str, format: ExportFormat) -> String {
    let source: String = source
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':') || c.is_control() {
                '-'
            } else {
                c
            }
        })
        .collect();
    format!("{source}-{stamp}.{}", format.extension())
}

/// Returns the local time, as a file name writes it.
pub fn time_stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d-%H%M").to_string()
}
