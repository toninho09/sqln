//! DuckDB connector. `duckdb` is synchronous, so each session owns one thread.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use async_trait::async_trait;
use duckdb::arrow::array::Array;
use duckdb::arrow::datatypes::DataType;
use duckdb::arrow::util::display::array_value_to_string;
use duckdb::types::Decimal;
use duckdb::{AccessMode, Config, Connection, InterruptHandle, ToSql};
use tokio::sync::{Mutex, oneshot};

use super::{
    Canceller, ConnectError, Connector, ErrorKind, ExecError, Fix, ResetOutcome, Session,
    SessionContext, StatementEnd, TransactionCommand, TransactionState, check_stop,
};
use crate::catalog::{Catalog, Columns, Relation, RelationKind, Schema};
use crate::connector::duckdb::*;
use crate::grid::{RowWriter, Value};
use crate::sink::{Flow, ResultSink};
use crate::sql::{
    Dialect, TokenKind, changes_state, changes_without_result, counts_rows, is_plain_read,
    quote_identifier, quote_literal, tokenize,
};
use crate::text;
use crate::trace::{self, TraceContext};

const MAIN_SCHEMA: &str = "main";

/// Opens the one database of a connector. Every session clones this connection, so all
/// of them share one instance: a second `Connection::open` of the same file would make an
/// isolated instance, and a write of one would not reach the other.
fn open(target: &DuckdbTarget) -> Result<Connection, ConnectError> {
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
    text: String,
    base: String,
    format: DataFormat,
    compression: Option<Compression>,
    url: Option<&'a DataUrl>,
    storage: Option<&'a Storage>,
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
        let settings = file
            .storage
            .filter(|_| url.scheme.is_bucket())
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
    let read = read_function(file.format, &file.text, file.compression);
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
fn read_function(format: DataFormat, text: &str, compression: Option<Compression>) -> String {
    let file = quote_literal(text, Dialect::DuckDb);
    let codec = match compression {
        Some(Compression::Gzip) => ", compression = 'gzip'",
        Some(Compression::Zstd) => ", compression = 'zstd'",
        None => "",
    };
    match format {
        DataFormat::Parquet => format!("read_parquet({file})"),
        DataFormat::Json => format!("read_json({file}{codec})"),
        DataFormat::Tsv => format!("read_csv({file}{codec}, delim = '\t')"),
        DataFormat::Csv => format!("read_csv({file}{codec})"),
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
        return Err(ConnectError::missing_extension(extension, &url.url));
    }
    if !loaded {
        connection
            .execute_batch(&format!("LOAD {name}"))
            .map_err(|error| ConnectError::new(error.to_string()))?;
    }
    Ok(())
}

/// Returns `installed` and `loaded` for an extension of DuckDB.
fn extension_state(connection: &Connection, name: &str) -> Result<(bool, bool), ConnectError> {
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
fn view_name(base: &str) -> String {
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

pub struct DuckdbConnector {
    target: DuckdbTarget,
    /// The thread that owns the database. Every session clones the owner connection, so all
    /// of them share one instance: a second `Connection::open` of the same file would make
    /// an isolated instance, and a write of one would not reach the other.
    owner: Mutex<Option<Owner>>,
}

struct Owner {
    id: u64,
    requests: Sender<OwnerRequest>,
}

/// The owner that one call uses: its identity and its channel. A sender has no stable
/// comparison, so the identity is a number.
#[derive(Clone)]
struct OwnerHandle {
    id: u64,
    requests: Sender<OwnerRequest>,
}

/// Gives each owner thread its identity.
static NEXT_OWNER_ID: AtomicU64 = AtomicU64::new(1);

enum OwnerRequest {
    /// Returns a connection that shares the database of the owner.
    Clone(oneshot::Sender<Result<Connection, ConnectError>>),
}

impl DuckdbConnector {
    pub fn new(target: DuckdbTarget) -> Self {
        Self {
            target,
            owner: Mutex::new(None),
        }
    }

    /// Returns the owner that serves the calls, and starts its thread on the first call.
    /// The lock spans the open, so a second caller waits for the first one instead of
    /// opening the file again: two opens of one file race for its lock.
    async fn owner(&self) -> Result<OwnerHandle, ConnectError> {
        let mut owner = self.owner.lock().await;
        if let Some(owner) = owner.as_ref() {
            return Ok(OwnerHandle {
                id: owner.id,
                requests: owner.requests.clone(),
            });
        }
        let target = self.target.clone();
        let (requests, inbox) = channel();
        let (opened, wait_opened) = oneshot::channel();
        thread::Builder::new()
            .name("duckdb-owner".to_owned())
            .spawn(move || {
                let connection = match open(&target) {
                    Ok(connection) => connection,
                    Err(error) => {
                        let _ = opened.send(Err(error));
                        return;
                    }
                };
                let _ = opened.send(Ok(()));
                serve_owner(&connection, &inbox);
            })
            .map_err(|error| ConnectError::new(error.to_string()))?;
        // The first connection reports a failure of the open, and no owner stays then.
        wait_opened.await.map_err(|_| thread_stopped())??;
        let id = NEXT_OWNER_ID.fetch_add(1, Ordering::Relaxed);
        *owner = Some(Owner {
            id,
            requests: requests.clone(),
        });
        Ok(OwnerHandle { id, requests })
    }

    /// Returns a connection that shares the database of the connector. The owner thread
    /// is the only holder of the database, so a file clears a dead owner and starts a
    /// new one once. A database in memory dies with its thread: a restart would hand out
    /// an empty database without a word, so it keeps the failure.
    async fn connection(&self) -> Result<Connection, ConnectError> {
        let memory = self.target.is_memory();
        for _ in 0..2 {
            let handle = self.owner().await?;
            let (reply, answer) = oneshot::channel();
            if handle.requests.send(OwnerRequest::Clone(reply)).is_ok() {
                return answer.await.map_err(|_| thread_stopped())?;
            }
            if memory {
                return Err(thread_stopped());
            }
            let mut owner = self.owner.lock().await;
            // Another caller can start a new owner first. That one stays.
            if owner.as_ref().is_some_and(|entry| entry.id == handle.id) {
                *owner = None;
            }
        }
        Err(thread_stopped())
    }
}

/// The error of a DuckDB thread that no longer answers.
fn thread_stopped() -> ConnectError {
    ConnectError::new("The DuckDB thread stopped.".to_owned())
}

/// Runs in the owner thread. It ends when the connector drops the sender.
fn serve_owner(connection: &Connection, inbox: &Receiver<OwnerRequest>) {
    while let Ok(request) = inbox.recv() {
        match request {
            OwnerRequest::Clone(reply) => {
                let clone = connection
                    .try_clone()
                    .map_err(|error| ConnectError::new(error.to_string()));
                let _ = reply.send(clone);
            }
        }
    }
}

#[async_trait]
impl Connector for DuckdbConnector {
    fn dialect(&self) -> Dialect {
        Dialect::DuckDb
    }

    fn capabilities(&self) -> super::Capabilities {
        super::Capabilities {
            // `main`, plus the schemas that a user creates.
            namespace: super::Namespace::Schema,
            parameters: true,
            // A table tab edits rows through a key, and the compare read that finds the
            // key is not part of this connector yet.
            data_edit: false,
            single_session: self.target.is_memory(),
            ..super::Capabilities::default()
        }
    }

    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError> {
        self.connect_traced(None).await
    }

    async fn connect_traced(
        &self,
        trace: Option<TraceContext>,
    ) -> Result<Box<dyn Session>, ConnectError> {
        let memory = self.target.is_memory();
        let database = self.connection().await?;
        let (opened, wait_opened) = oneshot::channel();
        let (requests, inbox) = channel();
        let opening_trace = trace.clone();
        thread::Builder::new()
            .name("duckdb-session".to_owned())
            .spawn(move || {
                // The clone ran no statement, so its current database names the catalog
                // of the connection. `SET schema` changes the current database of a
                // session later, and the catalog read needs the name that stays.
                let current: String =
                    match database.query_row("SELECT current_database()", [], |row| row.get(0)) {
                        Ok(current) => current,
                        Err(error) => {
                            let _ = opened.send(Err(ConnectError::new(error.to_string())));
                            return;
                        }
                    };
                let _ = opened.send(Ok(database.interrupt_handle()));
                serve(&database, &inbox, opening_trace, current);
            })
            .map_err(|error| ConnectError::new(error.to_string()))?;
        let interrupt = wait_opened
            .await
            .map_err(|_| ConnectError::new("The DuckDB thread stopped.".to_owned()))??;
        Ok(Box::new(DuckdbSession {
            requests,
            interrupt: Arc::new(Interrupt(interrupt)),
            memory,
            read_only: self.target.read_only,
            read_only_target: self.target.read_only,
            trace,
        }))
    }
}

type Reply<T> = oneshot::Sender<Result<T, ExecError>>;

enum Request {
    Trace(Option<TraceContext>),
    Context(SessionContext, Reply<()>),
    Run(
        String,
        Vec<crate::sql::parameters::Parameter>,
        ResultSink,
        Reply<StatementEnd>,
    ),
    TransactionOpen(oneshot::Sender<TransactionState>),
    Control(TransactionCommand, Reply<()>),
    Catalog(Reply<Catalog>),
    Columns(String, String, Reply<Vec<String>>),
}

fn exec_error(error: duckdb::Error) -> ExecError {
    ExecError::with_kind(error_kind(&error), error.to_string())
}

/// The kind of a DuckDB error, from its result code. DuckDB reports most statement
/// errors without a specific code, so they stay `Other`.
fn error_kind(error: &duckdb::Error) -> ErrorKind {
    use duckdb::ffi::ErrorCode;
    let duckdb::Error::DuckDBFailure(failure, _) = error else {
        return ErrorKind::Other;
    };
    match failure.code {
        ErrorCode::OperationInterrupted => ErrorKind::Canceled,
        ErrorCode::PermissionDenied | ErrorCode::ReadOnly => ErrorKind::Permission,
        ErrorCode::OutOfMemory | ErrorCode::DiskFull => ErrorKind::Resource,
        _ => ErrorKind::Other,
    }
}

/// Runs in the session thread. It ends when the session drops its sender. `database`
/// names the catalog of the connection, which the catalog read needs to tell the schemas
/// of the attached databases apart.
fn serve(
    conn: &Connection,
    inbox: &Receiver<Request>,
    mut trace: Option<TraceContext>,
    database: String,
) {
    // The connection cannot report its transaction state, so the thread keeps it.
    let mut transaction = TransactionState::None;
    while let Ok(request) = inbox.recv() {
        match request {
            Request::Trace(context) => trace = context,
            Request::Context(context, reply) => {
                let _ = reply.send(apply_context(conn, &context, &trace));
            }
            Request::Run(sql, parameters, sink, reply) => {
                let command = crate::sql::parameters::command(&sql, &parameters);
                let result =
                    trace::observe_blocking(&trace, command, || run(conn, &sql, &parameters, sink));
                transaction = next_state(transaction, &sql, &result);
                let _ = reply.send(result);
            }
            Request::TransactionOpen(reply) => {
                let _ = reply.send(transaction);
            }
            Request::Control(command, reply) => {
                let sql = match command {
                    TransactionCommand::Begin => "BEGIN",
                    TransactionCommand::Commit => "COMMIT",
                    TransactionCommand::Rollback => "ROLLBACK",
                };
                let result = trace::observe_blocking(&trace, sql, || conn.execute_batch(sql))
                    .map_err(exec_error);
                if result.is_ok() {
                    transaction = match command {
                        TransactionCommand::Begin => TransactionState::Open,
                        TransactionCommand::Commit | TransactionCommand::Rollback => {
                            TransactionState::None
                        }
                    };
                }
                let _ = reply.send(result);
            }
            Request::Catalog(reply) => {
                let _ = reply.send(read_catalog(conn, &database, &trace).map_err(exec_error));
            }
            Request::Columns(schema, relation, reply) => {
                let _ = reply.send(
                    read_columns(conn, &database, &schema, &relation, &trace).map_err(exec_error),
                );
            }
        }
    }
}

/// Applies the schema of a console. `read_only` cannot change an open database, so a
/// writable connection keeps it in the runner, which refuses a changing statement.
fn apply_context(
    conn: &Connection,
    context: &SessionContext,
    trace: &Option<TraceContext>,
) -> Result<(), ExecError> {
    let sql = match &context.schema {
        Some(schema) => format!("SET schema = {}", quote_identifier(schema, Dialect::DuckDb)),
        None => "RESET schema".to_owned(),
    };
    trace::observe_blocking(trace, &sql, || conn.execute_batch(&sql)).map_err(exec_error)
}

/// The presentation of a column. DuckDB reports each result column with an Arrow type.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ColumnKind {
    Text,
    Number,
    Binary,
}

/// The DuckDB name of a result type for the agent, such as `INTEGER` or `DECIMAL(5,2)`.
/// The result arrives as Arrow data, so the name comes from the Arrow type. A type without
/// a known DuckDB name keeps its Arrow name.
fn sql_type(data_type: &DataType) -> String {
    let name = match data_type {
        DataType::Null => "NULL",
        DataType::Boolean => "BOOLEAN",
        DataType::Int8 => "TINYINT",
        DataType::Int16 => "SMALLINT",
        DataType::Int32 => "INTEGER",
        DataType::Int64 => "BIGINT",
        DataType::UInt8 => "UTINYINT",
        DataType::UInt16 => "USMALLINT",
        DataType::UInt32 => "UINTEGER",
        DataType::UInt64 => "UBIGINT",
        DataType::Float16 | DataType::Float32 => "FLOAT",
        DataType::Float64 => "DOUBLE",
        DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View => "VARCHAR",
        DataType::Binary | DataType::LargeBinary | DataType::BinaryView => "BLOB",
        DataType::FixedSizeBinary(16) => "UUID",
        DataType::Date32 | DataType::Date64 => "DATE",
        DataType::Time32(_) | DataType::Time64(_) => "TIME",
        DataType::Timestamp(_, Some(_)) => "TIMESTAMP WITH TIME ZONE",
        DataType::Timestamp(_, None) => "TIMESTAMP",
        DataType::Interval(_) | DataType::Duration(_) => "INTERVAL",
        DataType::Decimal128(precision, scale) | DataType::Decimal256(precision, scale) => {
            return format!("DECIMAL({precision},{scale})");
        }
        DataType::List(item) | DataType::LargeList(item) => {
            return format!("{}[]", sql_type(item.data_type()));
        }
        DataType::Dictionary(_, _) => "ENUM",
        DataType::Struct(_) => "STRUCT",
        DataType::Map(_, _) => "MAP",
        DataType::Union(_, _) => "UNION",
        other => return other.to_string(),
    };
    name.to_owned()
}

fn column_kind(data_type: &DataType) -> ColumnKind {
    match data_type {
        DataType::Binary | DataType::LargeBinary | DataType::BinaryView => ColumnKind::Binary,
        DataType::FixedSizeBinary(_) => ColumnKind::Binary,
        other if other.is_numeric() => ColumnKind::Number,
        _ => ColumnKind::Text,
    }
}

/// Writes a cell from the Arrow array of its column. The text comes from Arrow, so a
/// list, a struct, a timestamp, and every other type keep the text of the database.
fn write_cell(cells: &mut RowWriter, column: &dyn Array, row: usize, kind: ColumnKind) {
    // A column of the type `Null` holds NULL values without a null bit.
    if column.is_null(row) || matches!(column.data_type(), DataType::Null) {
        return cells.push(Value::Null);
    }
    let Ok(text) = array_value_to_string(column, row) else {
        return cells.push(Value::Null);
    };
    match kind {
        ColumnKind::Number => cells.push(Value::Number(&text)),
        ColumnKind::Text => cells.push(Value::Text(&text)),
        // Arrow writes a binary value as hexadecimal digits.
        ColumnKind::Binary => {
            let bytes = decode_hex(&text);
            cells.push(Value::binary(&bytes));
        }
    }
}

/// Reads the hexadecimal text of Arrow back into the bytes of the value.
fn decode_hex(text: &str) -> Vec<u8> {
    let digits = text.as_bytes();
    let mut bytes = Vec::with_capacity(digits.len() / 2);
    let value = |byte: u8| -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    };
    for pair in digits.as_chunks::<2>().0 {
        match (value(pair[0]), value(pair[1])) {
            (Some(high), Some(low)) => bytes.push(high << 4 | low),
            _ => return Vec::new(),
        }
    }
    bytes
}

/// Reads the state of the transaction. The driver reports `is_autocommit` as a constant,
/// so the session keeps the state. DuckDB accepts no statement inside a transaction that
/// an error aborted, and only a rollback ends it.
fn next_state(
    state: TransactionState,
    sql: &str,
    result: &Result<StatementEnd, ExecError>,
) -> TransactionState {
    match result {
        Err(_) => match state {
            TransactionState::Open => TransactionState::Failed,
            other => other,
        },
        Ok(_) => match transaction_word(sql) {
            Some(Control::Begin) => TransactionState::Open,
            Some(Control::End) => TransactionState::None,
            None => state,
        },
    }
}

enum Control {
    Begin,
    End,
}

/// Returns the transaction command that a statement runs.
fn transaction_word(sql: &str) -> Option<Control> {
    let tokens = tokenize(sql, Dialect::DuckDb);
    let word = tokens
        .iter()
        .find(|token| token.kind != TokenKind::Comment)
        .filter(|token| token.kind == TokenKind::Word)
        .map(|token| &sql[token.start()..token.end()])
        .unwrap_or("");
    match word.to_ascii_uppercase().as_str() {
        "BEGIN" | "START" => Some(Control::Begin),
        "COMMIT" | "END" | "ROLLBACK" | "ABORT" => Some(Control::End),
        _ => None,
    }
}

/// Converts the text of a number to an exact `DECIMAL`, the type of a literal with the same
/// digits. Returns `None` when DuckDB cannot hold the digits.
fn exact_decimal(text: &str) -> Option<Decimal> {
    let (negative, unsigned) = text
        .strip_prefix('-')
        .map_or((false, text), |rest| (true, rest));
    let (mantissa, exponent) = unsigned.split_once(['e', 'E']).unwrap_or((unsigned, "0"));
    let exponent: i64 = exponent.parse().ok()?;
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let mut digits: i128 = format!("{whole}{fraction}").parse().ok()?;
    // The scale counts the digits after the point, less the exponent.
    let mut scale = i64::try_from(fraction.len()).ok()?.checked_sub(exponent)?;
    if scale < 0 {
        digits = digits.checked_mul(10_i128.checked_pow(u32::try_from(-scale).ok()?)?)?;
        scale = 0;
    }
    let scale = u8::try_from(scale).ok()?;
    let width = digits
        .checked_ilog10()
        .map_or(1, |log| log + 1)
        .max(u32::from(scale));
    let value = if negative { -digits } else { digits };
    Decimal::new(u8::try_from(width).ok()?, scale, value).ok()
}

fn parameter_value(parameter: &crate::sql::parameters::Parameter) -> Box<dyn ToSql> {
    use crate::sql::parameters::Kind;
    match parameter.kind {
        Kind::Null => Box::new(duckdb::types::Null),
        Kind::Boolean => Box::new(parameter.value == "true"),
        // An integer binds as `HUGEINT`. Another number binds as an exact `DECIMAL`: a
        // float rounds 1.005 to 1.00, and a text would make the database compare text with
        // the column type. A number that DuckDB cannot hold keeps its text.
        Kind::Number => match parameter.value.parse::<i128>() {
            Ok(number) => Box::new(number),
            Err(_) => match exact_decimal(&parameter.value) {
                Some(decimal) => Box::new(decimal),
                None => Box::new(parameter.value.clone()),
            },
        },
        Kind::Text => Box::new(parameter.value.clone()),
    }
}

fn run(
    conn: &Connection,
    sql: &str,
    parameters: &[crate::sql::parameters::Parameter],
    mut sink: ResultSink,
) -> Result<StatementEnd, ExecError> {
    let mut statement = conn.prepare(sql).map_err(exec_error)?;
    let values: Vec<Box<dyn ToSql>> = parameters.iter().map(parameter_value).collect();
    check_stop(&sink)?;
    // The prepared statement tells the shape, but DuckDB answers every row change with
    // one `Count` column, also under `WITH`: a change without `RETURNING` goes through
    // `execute`, because the `Count` row belongs to the statement, not to the user.
    if statement.column_count() == 0 || changes_without_result(sql, Dialect::DuckDb) {
        let bound = values.iter().map(|value| value.as_ref() as &dyn ToSql);
        let changed = statement
            .execute(duckdb::params_from_iter(bound))
            .map_err(exec_error)?;
        let changed = counts_rows(sql, Dialect::DuckDb).then_some(changed as u64);
        let (rows, limit) = sink.finish_blocking();
        return Ok(StatementEnd {
            rows,
            has_columns: false,
            changed,
            limit,
        });
    }
    let bound = values.iter().map(|value| value.as_ref() as &dyn ToSql);
    // The stream keeps the result on the server side, so the row cap stops a large read
    // before the client holds every row.
    let batches = statement
        .stream_arrow(duckdb::params_from_iter(bound))
        .map_err(exec_error)?;
    let schema = batches.get_schema();
    let kinds: Vec<ColumnKind> = schema
        .fields()
        .iter()
        .map(|field| column_kind(field.data_type()))
        .collect();
    sink.set_typed_columns_blocking(
        schema.fields().iter().map(|f| f.name().clone()).collect(),
        schema
            .fields()
            .iter()
            .map(|f| Some(sql_type(f.data_type())))
            .collect(),
    );
    let read_only = is_plain_read(sql, Dialect::DuckDb);
    let mut cells = RowWriter::default();
    let mut storing = true;
    let mut stopped = false;
    for batch in batches {
        let batch = batch.map_err(exec_error)?;
        if !storing {
            continue;
        }
        for row in 0..batch.num_rows() {
            for (index, kind) in kinds.iter().enumerate() {
                write_cell(&mut cells, batch.column(index).as_ref(), row, *kind);
            }
            if sink.push_blocking(cells.finish()) != Flow::Continue {
                // A read ends in the client. A change that returns rows runs to its end,
                // because only the database can finish it.
                if read_only {
                    stopped = true;
                    break;
                }
                storing = false;
            }
        }
        if stopped {
            break;
        }
    }
    let (rows, limit) = sink.finish_blocking();
    Ok(StatementEnd {
        rows,
        has_columns: true,
        changed: None,
        limit,
    })
}

fn read_catalog(
    conn: &Connection,
    database: &str,
    trace: &Option<TraceContext>,
) -> duckdb::Result<Catalog> {
    // The current schema is the one of the session, which a console changes with
    // `SET schema`, as PostgreSQL reads it. A name with a dot is a schema of an attached
    // database.
    let anchor = crate::sql::quote_literal(database, Dialect::DuckDb);
    let sql = format!(
        "SELECT CASE WHEN current_database() = {anchor} THEN current_schema() \
         ELSE current_database() || '.' || current_schema() END"
    );
    let current: Option<String> =
        trace::observe_blocking(trace, &sql, || conn.query_row(&sql, [], |row| row.get(0)))?;
    // `duckdb_schemas`, `duckdb_tables`, and `duckdb_views` list the objects of every
    // database the session attached, and a schema name alone cannot reach one of its
    // schemas: a schema of another database keeps the `catalog.schema` name. The
    // catalogs of DuckDB itself stay out.
    let sql = format!(
        "SELECT CASE WHEN database_name = {anchor} THEN schema_name \
           ELSE database_name || '.' || schema_name END, database_name, schema_name \
         FROM duckdb_schemas() \
         WHERE database_name NOT IN ('system', 'temp') \
           AND schema_name NOT IN ('information_schema', 'pg_catalog') \
         ORDER BY 1"
    );
    let names: Vec<(String, String, String)> = trace::observe_blocking(trace, &sql, || {
        let mut statement = conn.prepare(&sql)?;
        let names = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        names.collect()
    })?;

    let mut schemas = Vec::with_capacity(names.len());
    for (name, catalog, schema) in names {
        let catalog = crate::sql::quote_literal(&catalog, Dialect::DuckDb);
        let schema = crate::sql::quote_literal(&schema, Dialect::DuckDb);
        let sql = format!(
            "SELECT table_name, 'table' FROM duckdb_tables() \
             WHERE database_name = {catalog} AND schema_name = {schema} \
             UNION ALL \
             SELECT view_name, 'view' FROM duckdb_views() \
             WHERE database_name = {catalog} AND schema_name = {schema} AND NOT internal \
             ORDER BY 1"
        );
        let relations = trace::observe_blocking(trace, &sql, || {
            let mut statement = conn.prepare(&sql)?;
            let relations = statement.query_map([], |row| {
                let kind: String = row.get(1)?;
                Ok(Relation {
                    name: row.get(0)?,
                    kind: if kind == "view" {
                        RelationKind::View
                    } else {
                        RelationKind::Table
                    },
                    columns: Columns::NotLoaded,
                    foreign_keys: Vec::new(),
                    referencing: Vec::new(),
                    notes: Vec::new(),
                })
            })?;
            relations.collect()
        })?;
        schemas.push(Schema {
            name,
            relations,
            ..Schema::default()
        });
    }
    Ok(Catalog {
        schemas,
        current_schema: Some(current.unwrap_or_else(|| MAIN_SCHEMA.to_owned())),
    })
}

fn read_columns(
    conn: &Connection,
    database: &str,
    schema: &str,
    relation: &str,
    trace: &Option<TraceContext>,
) -> duckdb::Result<Vec<String>> {
    // A schema name with a dot is the `catalog.schema` name of an attached database.
    let (catalog, schema) = match schema.split_once('.') {
        Some((catalog, schema)) => (catalog, schema),
        None => (database, schema),
    };
    let sql = "SELECT column_name FROM duckdb_columns() \
               WHERE database_name = ?3 AND schema_name = ?2 AND table_name = ?1 \
               ORDER BY column_index";
    trace::observe_blocking(
        trace,
        format_args!("{sql}\nParameters: ?1={relation:?}, ?2={schema:?}, ?3={catalog:?}"),
        || {
            let mut statement = conn.prepare(sql)?;
            let names = statement.query_map((relation, schema, catalog), |row| row.get(0))?;
            names.collect()
        },
    )
}

struct Interrupt(Arc<InterruptHandle>);

#[async_trait]
impl Canceller for Interrupt {
    async fn cancel(&self) -> Result<(), String> {
        self.cancel_traced(None).await
    }
    async fn cancel_traced(&self, trace: Option<TraceContext>) -> Result<(), String> {
        trace::observe(trace, "duckdb_interrupt", async {
            self.0.interrupt();
            Ok(())
        })
        .await
    }
}

struct DuckdbSession {
    trace: Option<TraceContext>,
    requests: Sender<Request>,
    interrupt: Arc<Interrupt>,
    /// True when the database of the session lives in memory, so the session stays.
    memory: bool,
    /// The read-only choice of the connection arrives at each reservation. A DuckDB
    /// connection cannot change its access mode, so a write is refused here.
    read_only: bool,
    /// True for a read-only target. The view of a data file lives in a writable database
    /// in memory, so only this refusal protects it.
    read_only_target: bool,
}

impl DuckdbSession {
    async fn ask<T>(
        &self,
        request: Request,
        answer: oneshot::Receiver<Result<T, ExecError>>,
    ) -> Result<T, ExecError> {
        self.requests
            .send(request)
            .map_err(|_| ExecError::new("The DuckDB thread stopped."))?;
        answer
            .await
            .map_err(|_| ExecError::new("The DuckDB thread stopped."))?
    }

    /// Refuses a statement that changes data on a read-only connection. A connection
    /// that opened its file with `access_mode = READ_ONLY` already refuses it.
    fn refuse_write(&self, sql: &str) -> Result<(), ExecError> {
        if self.read_only && changes_state(sql, Dialect::DuckDb) {
            return Err(ExecError::new(text::DUCKDB_READ_ONLY).fix(Some(Fix::ReadOnly)));
        }
        Ok(())
    }
}

#[async_trait]
impl Session for DuckdbSession {
    fn set_trace_context(&mut self, trace: Option<TraceContext>) {
        self.trace = trace.clone();
        let _ = self.requests.send(Request::Trace(trace));
    }

    fn canceller(&self) -> Arc<dyn Canceller> {
        trace::canceller(self.interrupt.clone(), &self.trace)
    }

    async fn apply_context(&mut self, context: &SessionContext) -> Result<(), ExecError> {
        self.read_only = context.read_only || self.read_only_target;
        let (reply, answer) = oneshot::channel();
        self.ask(Request::Context(context.clone(), reply), answer)
            .await
    }

    async fn run(&mut self, sql: &str, sink: ResultSink) -> Result<StatementEnd, ExecError> {
        self.refuse_write(sql)?;
        let (reply, answer) = oneshot::channel();
        self.ask(
            Request::Run(sql.to_owned(), Vec::new(), sink, reply),
            answer,
        )
        .await
    }

    async fn run_parameters(
        &mut self,
        sql: &str,
        parameters: &[crate::sql::parameters::Parameter],
        sink: ResultSink,
    ) -> Result<StatementEnd, ExecError> {
        self.refuse_write(sql)?;
        let (reply, answer) = oneshot::channel();
        self.ask(
            Request::Run(sql.to_owned(), parameters.to_vec(), sink, reply),
            answer,
        )
        .await
    }

    async fn transaction_state(&mut self) -> TransactionState {
        let (reply, answer) = oneshot::channel();
        if self.requests.send(Request::TransactionOpen(reply)).is_err() {
            return TransactionState::Unknown;
        }
        answer.await.unwrap_or(TransactionState::Unknown)
    }

    async fn control(&mut self, command: TransactionCommand) -> Result<(), ExecError> {
        let (reply, answer) = oneshot::channel();
        self.ask(Request::Control(command, reply), answer).await
    }

    /// A new connection is the only cleanup that removes temporary tables. A database
    /// in memory lives in this session, so the session stays and the cleanup keeps it.
    async fn reset(&mut self) -> ResetOutcome {
        if self.memory {
            ResetOutcome::Clean
        } else {
            ResetOutcome::Discard
        }
    }

    async fn read_catalog(&mut self) -> Result<Catalog, ExecError> {
        let (reply, answer) = oneshot::channel();
        self.ask(Request::Catalog(reply), answer).await
    }

    async fn read_columns(
        &mut self,
        schema: &str,
        relation: &str,
    ) -> Result<Vec<String>, ExecError> {
        let (reply, answer) = oneshot::channel();
        let request = Request::Columns(schema.to_owned(), relation.to_owned(), reply);
        self.ask(request, answer).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!(
            "sqln-duckdb-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|time| time.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&folder).unwrap();
        folder.join(name)
    }

    #[test]
    fn the_view_name_loses_the_suffixes_and_keeps_only_plain_characters() {
        assert_eq!(view_name("vendas"), "vendas");
        assert_eq!(view_name("a b"), "a_b");
        assert_eq!(view_name("1a"), "t_1a");
        assert_eq!(view_name(""), "data");
        assert_eq!(view_name("数据"), "数据");
    }

    #[test]
    fn a_compressed_csv_file_opens_as_a_view() {
        let path = temp_path("sales.csv.gz");
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(&format!(
                "COPY (SELECT 1 AS id, 'a' AS name UNION ALL SELECT 2, 'b') TO {} (FORMAT CSV, HEADER)",
                quote_literal(path.to_str().unwrap(), Dialect::DuckDb)
            ))
            .unwrap();
        let target = DuckdbTarget {
            source: DuckdbSource::Data(path.clone()),
            allow_create: false,
            read_only: true,
            storage: None,
        };
        let connection = open(&target).unwrap();
        let count: i64 = connection
            .query_row("SELECT count(*) FROM sales", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 2);
        let names: Vec<String> = connection
            .prepare("SELECT name FROM sales ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(names, ["a", "b"]);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn the_state_of_an_extension_tells_installed_and_loaded() {
        let connection = Connection::open_in_memory().unwrap();
        assert_eq!(
            extension_state(&connection, "parquet").unwrap(),
            (true, true)
        );
        assert_eq!(
            extension_state(&connection, "no_such_extension").unwrap(),
            (false, false)
        );
        assert!(extension_installed(Extension::Httpfs).is_ok());
    }

    #[test]
    fn a_missing_extension_fails_the_connection_with_its_marker() {
        let error = ConnectError::missing_extension(Extension::Azure, "https://example.test/a.csv");
        assert_eq!(
            error.message,
            "The DuckDB extension azure is not installed. SQLN needs it to read https://example.test/a.csv."
        );
        assert_eq!(
            error.extension_missing.map(|m| m.extension),
            Some(Extension::Azure)
        );
        assert!(ConnectError::new("x").extension_missing.is_none());
    }
}
