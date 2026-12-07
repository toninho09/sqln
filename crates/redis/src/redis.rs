//! Redis and Valkey connector. Each statement is one command line, with the quote rules
//! of `redis-cli`. RESP3 gives the type of each reply, so a map reaches the grid as a map.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use redis::aio::MultiplexedConnection;
use redis::{
    AsyncConnectionConfig, Cmd, ErrorKind, ProtocolVersion, RedisConnectionInfo, RedisError,
    RedisResult, ServerErrorKind, Value as Reply,
};
use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_rustls::TlsConnector;

use super::auto_tls::AutoTls;
use super::fix::network_fix;
use super::target::{Address, NetworkTarget, Tls};
use super::{
    Canceller, Capabilities, ConnectError, Connector, ErrorKind as Kind, ExecError, Fix, Namespace,
    ResetOutcome, Session, SessionContext, StatementEnd, TlsRefusal, TransactionCommand,
    TransactionState, check_stop, describe, tls,
};
use crate::catalog::{Catalog, Columns, Relation, RelationKind, Schema};
use crate::grid::{Row, RowWriter, Value};
use crate::sink::{Flow, ResultSink};
use crate::sql::Dialect;
use crate::text;

pub mod live;

use crate::connector::redis::{VALUE_PAGE, split_words};

/// A session call that gets no answer in this time counts as lost.
const SESSION_LIMIT: Duration = Duration::from_secs(5);
/// The explorer shows at most this count of keys in each database.
pub const MAX_KEYS: usize = 1_000;
/// The `COUNT` hint of each step of a `SCAN` family command.
const SCAN_STEP: &str = "1000";

/// The items of one part of a paged `LRANGE` or `ZRANGE`.
const RANGE_STEP: i64 = 1_000;
/// These commands only receive messages, so a read-only connection accepts them.
const SUBSCRIBE: &[&str] = &["SUBSCRIBE", "PSUBSCRIBE", "SSUBSCRIBE"];
/// These commands change the identity of a session that the pool gives to other consoles.
const IDENTITY: &[&str] = &["AUTH", "HELLO", "RESET"];

fn connect_failed(error: impl std::fmt::Display) -> ConnectError {
    ConnectError::new(error.to_string())
}

/// The error of the socket or of TLS before the protocol starts.
fn socket_failed(error: &std::io::Error, address: &Address) -> ConnectError {
    ConnectError::new(error.to_string())
        .kind(Kind::Connection)
        .fix(network_fix(error, address))
}

/// `NOAUTH` means that the server needs a password and the connection has none.
fn connect_error(error: &RedisError) -> ConnectError {
    let refused = error.kind() == ErrorKind::AuthenticationFailed
        || matches!(error.code(), Some("NOAUTH" | "WRONGPASS"));
    if refused {
        ConnectError::refused_password(describe(error))
    } else {
        ConnectError::new(describe(error)).kind(error_kind(error))
    }
}

fn connection_info(target: &NetworkTarget) -> Result<RedisConnectionInfo, ConnectError> {
    let database = target
        .database
        .as_deref()
        .map_or(Ok(0), str::parse::<i64>)
        .map_err(|_| ConnectError::new(text::FORM_REDIS_DATABASE))?;
    let mut info = RedisConnectionInfo::default()
        .set_protocol(ProtocolVersion::RESP3)
        .set_db(database);
    if !target.user.is_empty() {
        info = info.set_username(&target.user);
    }
    if let Some(password) = &target.password {
        info = info.set_password(password.expose());
    }
    Ok(info)
}

/// A connection to the server, with or without TLS.
trait Transport: AsyncRead + AsyncWrite + Unpin + Send + Sync {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send + Sync> Transport for T {}
type Stream = Box<dyn Transport>;

/// Starts the driver on a stream. The runner holds the time limits, because the limits
/// of the driver would stop a command that waits, such as `BLPOP`.
async fn start(
    info: &RedisConnectionInfo,
    stream: Stream,
) -> Result<MultiplexedConnection, ConnectError> {
    let config = AsyncConnectionConfig::new().set_response_timeout(None);
    let (conn, driver) = MultiplexedConnection::new_with_config(info, stream, config)
        .await
        .map_err(|error| connect_error(&error))?;
    tokio::spawn(driver);
    Ok(conn)
}

/// The wait for the first byte of the answer to the probe.
const PROBE_LIMIT: Duration = Duration::from_secs(3);

/// Sends `PING` without TLS and without a password, and returns true when the first byte
/// of the answer is a RESP type. A server with TLS closes the connection, sends a TLS
/// alert, or waits. A plain server can wait for the line end of a TLS request, so the
/// automatic mode asks with this probe before the TLS request.
async fn speaks_resp(host: &str, port: u16) -> Result<bool, ConnectError> {
    let mut stream = TcpStream::connect((host, port))
        .await
        .map_err(connect_failed)?;
    if stream.write_all(b"PING\r\n").await.is_err() {
        return Ok(false);
    }
    let mut first = [0; 1];
    let answer = timeout(PROBE_LIMIT, stream.read(&mut first)).await;
    Ok(matches!(answer, Ok(Ok(1))) && b"+-:$*_#,(!=%~>|".contains(&first[0]))
}

/// In the automatic mode, the probe refuses an attempt that the server cannot accept,
/// before the password goes to the server.
async fn probe(host: &str, port: u16, tls_mode: &Tls) -> Result<(), ConnectError> {
    let resp = speaks_resp(host, port).await?;
    match tls_mode {
        Tls::Verify(_) if resp => Err(ConnectError::new(text::REDIS_SERVER_HAS_NO_TLS)
            .tls_refused(TlsRefusal::ServerHasNoTls)),
        Tls::Disabled if !resp => {
            Err(ConnectError::new(text::REDIS_SERVER_NEEDS_TLS)
                .tls_refused(TlsRefusal::ServerNeedsTls))
        }
        _ => Ok(()),
    }
}

/// Opens the TCP connection of `target`, whose address names `name` and `port`.
async fn open_tcp(
    target: &NetworkTarget,
    name: &str,
    port: u16,
    auto: bool,
) -> Result<Stream, ConnectError> {
    let tls_mode = &target.tls;
    let (host, port) = target.dial(name, port);
    if auto {
        probe(host, port, tls_mode).await?;
    }
    let address = Address::Tcp {
        host: host.to_owned(),
        port,
    };
    let failed = |error: std::io::Error| socket_failed(&error, &address);
    let stream = TcpStream::connect((host, port)).await.map_err(failed)?;
    stream.set_nodelay(true).map_err(failed)?;
    let Tls::Verify(files) = tls_mode else {
        return Ok(Box::new(stream));
    };
    let config = tls::client_config(files)?;
    let name = ServerName::try_from(name.to_owned()).map_err(connect_failed)?;
    let stream = TlsConnector::from(Arc::new(config))
        .connect(name, stream)
        .await
        .map_err(failed)?;
    Ok(Box::new(stream))
}

#[cfg(unix)]
async fn open_socket(path: &std::path::Path, tls_mode: &Tls) -> Result<Stream, ConnectError> {
    if matches!(tls_mode, Tls::Verify(_)) {
        return Err(ConnectError::new(text::REDIS_SOCKET_TLS));
    }
    let stream = tokio::net::UnixStream::connect(path)
        .await
        .map_err(|error| socket_failed(&error, &Address::Socket(path.to_owned())))?;
    Ok(Box::new(stream))
}

#[cfg(not(unix))]
async fn open_socket(_path: &std::path::Path, _tls_mode: &Tls) -> Result<Stream, ConnectError> {
    Err(ConnectError::new(text::REDIS_NO_SOCKET))
}

/// Opens the stream of a target, with the TLS rule of SQLN. `auto` is true for an
/// attempt of the automatic mode.
async fn open_stream(target: &NetworkTarget, auto: bool) -> Result<Stream, ConnectError> {
    match &target.address {
        Address::Tcp { host, port } => open_tcp(target, host, *port, auto).await,
        Address::Socket(path) => open_socket(path, &target.tls).await,
    }
}

async fn open(target: &NetworkTarget, auto: bool) -> Result<MultiplexedConnection, ConnectError> {
    let info = connection_info(target)?;
    start(&info, open_stream(target, auto).await?).await
}

pub struct RedisConnector {
    target: NetworkTarget,
    auto_tls: AutoTls,
}

impl RedisConnector {
    pub fn new(target: NetworkTarget) -> Self {
        Self {
            target,
            auto_tls: AutoTls::default(),
        }
    }
}

#[async_trait]
impl Connector for RedisConnector {
    fn dialect(&self) -> Dialect {
        Dialect::Redis
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            namespace: Namespace::Database,
            transactions: false,
            table_filters: false,
            data_edit: false,
            parameters: false,
            single_session: false,
        }
    }

    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError> {
        self.connect_traced(None).await
    }

    async fn release(&self) {
        self.auto_tls.forget();
    }

    async fn connect_traced(
        &self,
        trace: Option<crate::trace::TraceContext>,
    ) -> Result<Box<dyn Session>, ConnectError> {
        let auto = self.target.tls == Tls::Auto;
        // The canceller and the live reads open their own connections with the mode
        // that connected.
        let ((resolved, mut conn), notice) = self
            .auto_tls
            .connect(&self.target, |target| async move {
                let conn = open(&target, auto).await?;
                Ok((target, conn))
            })
            .await?;
        // An account without this right can run commands, but Stop then closes the session.
        let client = crate::trace::observe(
            trace.clone(),
            "CLIENT ID",
            redis::cmd("CLIENT").arg("ID").query_async(&mut conn),
        )
        .await
        .ok();
        let database = self.target.database.clone();
        Ok(Box::new(RedisSession {
            conn,
            canceller: Arc::new(RedisCanceller {
                target: resolved,
                client,
            }),
            database: database.unwrap_or_else(|| "0".to_owned()),
            read_only: false,
            connect_notice: notice,
            trace,
        }))
    }
}

struct RedisCanceller {
    target: NetworkTarget,
    /// The `CLIENT ID` of the session.
    client: Option<i64>,
}

impl RedisCanceller {
    /// The server can stop only a command that waits. Other commands answer 0.
    async fn unblock(&self, trace: Option<crate::trace::TraceContext>) -> Result<(), String> {
        let client = self.client.ok_or(text::REDIS_NO_STOP)?;
        let mut conn = open(&self.target, false)
            .await
            .map_err(|error| error.message)?;
        let command = crate::limited::limited(format_args!("CLIENT UNBLOCK {client} ERROR"));
        let stopped: i64 = crate::trace::observe(
            trace,
            command,
            redis::cmd("CLIENT")
                .arg("UNBLOCK")
                .arg(client)
                .arg("ERROR")
                .query_async(&mut conn),
        )
        .await
        .map_err(|error| describe(&error))?;
        if stopped == 1 {
            Ok(())
        } else {
            Err(text::REDIS_NO_STOP.to_owned())
        }
    }
}

#[async_trait]
impl Canceller for RedisCanceller {
    async fn cancel(&self) -> Result<(), String> {
        self.cancel_traced(None).await
    }

    async fn cancel_traced(&self, trace: Option<crate::trace::TraceContext>) -> Result<(), String> {
        match timeout(SESSION_LIMIT, self.unblock(trace)).await {
            Ok(result) => result,
            Err(_) => Err("The cancel request got no answer.".to_owned()),
        }
    }
}

fn exec_error(error: &RedisError) -> ExecError {
    let kind = error_kind(error);
    // A replica answers `READONLY` to a write.
    let fix = (error.kind() == ErrorKind::Server(ServerErrorKind::ReadOnly))
        .then_some(Fix::ServerReadOnly);
    match (error.code(), error.detail()) {
        (Some(code), Some(detail)) => ExecError::with_kind(kind, format!("{code} {detail}")),
        _ => ExecError::with_kind(kind, describe(error)),
    }
    .fix(fix)
}

/// The kind of a Redis error, from the kind of the library and the code of the server.
fn error_kind(error: &RedisError) -> Kind {
    if error.is_timeout() {
        return Kind::Timeout;
    }
    if error.is_connection_dropped() || error.is_connection_refusal() || error.is_io_error() {
        return Kind::Connection;
    }
    match error.kind() {
        ErrorKind::AuthenticationFailed => Kind::Auth,
        ErrorKind::Server(ServerErrorKind::NoPerm) => Kind::Permission,
        ErrorKind::Server(ServerErrorKind::ReadOnly) => Kind::Permission,
        ErrorKind::Server(ServerErrorKind::BusyLoading) => Kind::Resource,
        _ => match error.code() {
            Some("NOAUTH" | "WRONGPASS") => Kind::Auth,
            Some("OOM") => Kind::Resource,
            _ => Kind::Other,
        },
    }
}

/// Writes a reply as text, for a value inside another value.
fn reply_text(reply: &Reply) -> String {
    let list = |items: &[Reply]| {
        let items: Vec<String> = items.iter().map(reply_text).collect();
        items.join(", ")
    };
    match reply {
        Reply::Nil => "nil".to_owned(),
        Reply::Okay => "OK".to_owned(),
        Reply::Int(number) => number.to_string(),
        Reply::Double(number) => number.to_string(),
        Reply::Boolean(value) => value.to_string(),
        Reply::SimpleString(text) => text.clone(),
        Reply::VerbatimString { text, .. } => text.clone(),
        // Bytes that are not UTF-8 use the hexadecimal form of a binary cell.
        Reply::BulkString(bytes) => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            Err(_) => crate::grid::hex(bytes),
        },
        Reply::Array(items) | Reply::Set(items) => format!("[{}]", list(items)),
        Reply::Map(pairs) => {
            let pairs: Vec<String> = pairs
                .iter()
                .map(|(key, value)| format!("{}: {}", reply_text(key), reply_text(value)))
                .collect();
            format!("{{{}}}", pairs.join(", "))
        }
        Reply::Attribute { data, .. } => reply_text(data),
        other => format!("{other:?}"),
    }
}

/// Writes the value of one cell of the grid.
fn write_cell(row: &mut RowWriter, reply: &Reply) {
    match reply {
        Reply::Nil => row.push(Value::Null),
        Reply::Int(number) => row.push(Value::Number(&number.to_string())),
        Reply::Double(number) => row.push(Value::Number(&number.to_string())),
        Reply::BulkString(bytes) => row.push(match std::str::from_utf8(bytes) {
            Ok(text) => Value::Text(text),
            Err(_) => Value::binary(bytes),
        }),
        Reply::Attribute { data, .. } => write_cell(row, data),
        other => row.push(Value::Text(&reply_text(other))),
    }
}

fn row(cells: &[&Reply]) -> Row {
    let mut row = RowWriter::default();
    cells.iter().for_each(|reply| write_cell(&mut row, reply));
    row.finish()
}

/// Writes a reply as a grid, with its columns and rows. `None` is a reply without data:
/// `OK` reports only the end of a command.
pub fn reply_grid(reply: &Reply) -> Option<(Vec<&'static str>, Vec<Row>)> {
    match reply {
        Reply::Okay => None,
        Reply::Attribute { data, .. } => reply_grid(data),
        Reply::Array(items) | Reply::Set(items) => Some((
            vec![text::REDIS_COLUMN_VALUE],
            items.iter().map(|item| row(&[item])).collect(),
        )),
        Reply::Map(pairs) => Some((
            vec![text::REDIS_COLUMN_FIELD, text::REDIS_COLUMN_VALUE],
            pairs
                .iter()
                .map(|(key, value)| row(&[key, value]))
                .collect(),
        )),
        other => Some((vec![text::REDIS_COLUMN_VALUE], vec![row(&[other])])),
    }
}

/// Returns each stream of an `XREAD` answer with its entries. RESP3 gives a map; RESP2
/// gives a list of pairs. A time limit without entries gives nil.
fn stream_entries(reply: &Reply) -> Vec<(&Reply, &Reply)> {
    match reply {
        Reply::Map(pairs) => pairs
            .iter()
            .map(|(name, entries)| (name, entries))
            .collect(),
        Reply::Attribute { data, .. } => stream_entries(data),
        other => items(other)
            .iter()
            .filter_map(|pair| match items(pair) {
                [name, entries] => Some((name, entries)),
                _ => None,
            })
            .collect(),
    }
}

/// Returns the items of a list or of a set. Any other reply has no items.
fn items(reply: &Reply) -> &[Reply] {
    match reply {
        Reply::Array(items) | Reply::Set(items) => items,
        _ => &[],
    }
}

/// Builds the rows of a hash or a set from the flat items of `SCAN`. A broken reply
/// can end with a group without its last values, so each row grows with nulls.
fn scan_rows(found: &[Reply], columns: usize) -> Vec<Row> {
    found
        .chunks(columns)
        .map(|cells| {
            let mut row = RowWriter::default();
            cells.iter().for_each(|reply| write_cell(&mut row, reply));
            (cells.len()..columns).for_each(|_| row.push(Value::Null));
            row.finish()
        })
        .collect()
}

/// Reads the numbers of the databases with keys from the text of `INFO keyspace`.
pub fn keyspace_databases(info: &str) -> Vec<u32> {
    info.lines()
        .filter_map(|line| line.strip_prefix("db")?.split_once(':')?.0.parse().ok())
        .collect()
}

/// Sorts the names of databases by number, without repeats.
fn sorted_numbers(names: impl Iterator<Item = String>) -> Vec<String> {
    let mut numbers: Vec<String> = names.collect();
    numbers.sort_by_key(|number| number.parse::<u32>().unwrap_or(u32::MAX));
    numbers.dedup();
    numbers
}

/// Sends rows to the sink. It returns false when the sink accepts no more rows.
async fn push_rows(rows: Vec<Row>, sink: &mut ResultSink) -> bool {
    for row in rows {
        if sink.push(row).await != Flow::Continue {
            return false;
        }
    }
    true
}

async fn set_columns(columns: &[&str], sink: &mut ResultSink) {
    sink.set_columns(columns.iter().map(|name| (*name).to_owned()).collect())
        .await;
}

/// Returns true when a reply had data for the grid.
async fn show(reply: &Reply, sink: &mut ResultSink) -> bool {
    let Some((columns, rows)) = reply_grid(reply) else {
        return false;
    };
    set_columns(&columns, sink).await;
    push_rows(rows, sink).await;
    sink.close_result().await;
    true
}

/// The parts of `start..=stop`, each with at most `RANGE_STEP` items. A range that
/// ends before its start gives no part.
fn range_parts(start: i64, stop: i64) -> impl Iterator<Item = (i64, i64)> {
    let mut first = start;
    let mut open = start <= stop;
    std::iter::from_fn(move || {
        if !open {
            return None;
        }
        let part = (first, stop.min(first.saturating_add(RANGE_STEP - 1)));
        open = part.1 < stop;
        first = part.1.saturating_add(1);
        Some(part)
    })
}

/// The smallest stream id after `id`, as the start of the next `XRANGE`. A `(` before the
/// id would need Redis 6.2.
fn next_stream_id(id: &[u8]) -> Option<Vec<u8>> {
    let (time, sequence) = std::str::from_utf8(id).ok()?.split_once('-')?;
    let (time, sequence): (u64, u64) = (time.parse().ok()?, sequence.parse().ok()?);
    let next = match sequence.checked_add(1) {
        Some(sequence) => format!("{time}-{sequence}"),
        None => format!("{}-0", time.checked_add(1)?),
    };
    Some(next.into_bytes())
}

/// The part of a collection that one page of a key tab reads.
#[derive(Clone, Copy)]
struct Page {
    offset: usize,
    count: usize,
}

impl Page {
    fn last(self) -> usize {
        self.offset + self.count.saturating_sub(1)
    }
}

struct RedisCommand<'a>(&'a [&'a [u8]]);

impl std::fmt::Display for RedisCommand<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (index, word) in self.0.iter().enumerate() {
            if index > 0 {
                f.write_str(" ")?;
            }
            f.write_str("\"")?;
            for byte in *word {
                match byte {
                    b'"' | b'\\' => write!(f, "\\{}", char::from(*byte))?,
                    0x20..=0x7e => write!(f, "{}", char::from(*byte))?,
                    _ => write!(f, "\\x{byte:02x}")?,
                }
            }
            f.write_str("\"")?;
        }
        Ok(())
    }
}

struct RedisSession {
    trace: Option<crate::trace::TraceContext>,
    conn: MultiplexedConnection,
    canceller: Arc<RedisCanceller>,
    /// The database of the connection. A cleanup returns to it.
    database: String,
    read_only: bool,
    /// The notice of the connection, such as a fallback to no TLS. The first statement
    /// shows it in **Messages**.
    connect_notice: Option<&'static str>,
}

impl RedisSession {
    async fn ask(&mut self, words: &[&[u8]]) -> Result<Reply, ExecError> {
        self.ask_traced(words, self.trace.clone()).await
    }

    async fn ask_traced(
        &mut self,
        words: &[&[u8]],
        trace: Option<crate::trace::TraceContext>,
    ) -> Result<Reply, ExecError> {
        let mut command = Cmd::new();
        for word in words {
            command.arg(*word);
        }
        crate::trace::observe(
            trace,
            RedisCommand(words),
            command.query_async(&mut self.conn),
        )
        .await
        .map_err(|error| exec_error(&error))
    }

    async fn select(&mut self, database: &str) -> Result<(), ExecError> {
        self.ask(&[b"SELECT", database.as_bytes()]).await.map(drop)
    }

    /// Returns the databases with keys and the current database, in order.
    async fn database_numbers(&mut self) -> Result<Vec<String>, ExecError> {
        let info = reply_text(&self.ask(&[b"INFO", b"keyspace"]).await?);
        let numbers = keyspace_databases(&info)
            .into_iter()
            .map(|number| number.to_string());
        Ok(sorted_numbers(numbers.chain([self.database.clone()])))
    }

    /// Returns true when the server marks a command as a read. Any other answer returns
    /// false, so a server that does not answer refuses the command.
    async fn is_read(&mut self, name: &[u8]) -> bool {
        let Ok(reply) = self
            .ask_traced(
                &[b"COMMAND", b"INFO", name],
                self.trace
                    .as_ref()
                    .map(crate::trace::TraceContext::internal),
            )
            .await
        else {
            return false;
        };
        let flags = items(&reply)
            .first()
            .and_then(|info| items(info).get(2))
            .map_or(&[][..], items);
        flags
            .iter()
            .any(|flag| reply_text(flag).eq_ignore_ascii_case("readonly"))
    }

    async fn check(&mut self, name: &[u8], argument: Option<&[u8]>) -> Result<(), ExecError> {
        let upper = String::from_utf8_lossy(name).to_ascii_uppercase();
        if IDENTITY.contains(&upper.as_str()) {
            return Err(ExecError::new(text::REDIS_IDENTITY));
        }
        // The session waits for each answer, so a command without an answer has no end.
        let reply = argument.is_some_and(|argument| argument.eq_ignore_ascii_case(b"REPLY"));
        if upper == "CLIENT" && reply {
            return Err(ExecError::new(text::REDIS_NO_REPLY));
        }
        if self.read_only && !SUBSCRIBE.contains(&upper.as_str()) && !self.is_read(name).await {
            return Err(
                ExecError::with_kind(Kind::Permission, text::REDIS_READ_ONLY)
                    .fix(Some(Fix::ReadOnly)),
            );
        }
        Ok(())
    }

    async fn read(&mut self, line: &str, sink: &mut ResultSink) -> Result<bool, ExecError> {
        let words = split_words(line)?;
        let Some(name) = words.first() else {
            return Err(ExecError::new(text::REDIS_NO_COMMAND));
        };
        if name.as_slice() == VALUE_PAGE.as_bytes() {
            check_stop(sink)?;
            return self.read_value(&words, sink).await;
        }
        self.check(name, words.get(1).map(Vec::as_slice)).await?;
        check_stop(sink)?;
        if crate::sql::is_continuous(line, Dialect::Redis) {
            let upper = String::from_utf8_lossy(name).to_ascii_uppercase();
            return if upper.starts_with("XREAD") {
                self.tail(words, sink).await
            } else {
                live::run(&self.canceller.target, &words, self.trace.clone(), sink).await
            };
        }
        let words: Vec<&[u8]> = words.iter().map(Vec::as_slice).collect();
        if let Some(shown) = self.read_paged(&words, sink).await? {
            return Ok(shown);
        }
        let reply = self.ask(&words).await?;
        Ok(show(&reply, sink).await)
    }

    /// Reads a whole collection in parts, so a large reply does not stay in memory before
    /// the grid limits it. The read ends when the grid takes no more rows. `None` is a
    /// command that SQLN does not page.
    async fn read_paged(
        &mut self,
        words: &[&[u8]],
        sink: &mut ResultSink,
    ) -> Result<Option<bool>, ExecError> {
        let all = Page {
            offset: 0,
            count: usize::MAX,
        };
        let upper = String::from_utf8_lossy(words[0]).to_ascii_uppercase();
        match (upper.as_str(), words) {
            ("HGETALL", [_, key]) => {
                let columns = [text::REDIS_COLUMN_FIELD, text::REDIS_COLUMN_VALUE];
                self.read_scan(b"HSCAN", key, &columns, all, sink)
                    .await
                    .map(Some)
            }
            ("SMEMBERS", [_, key]) => {
                let columns = [text::REDIS_COLUMN_VALUE];
                self.read_scan(b"SSCAN", key, &columns, all, sink)
                    .await
                    .map(Some)
            }
            ("LRANGE", [_, key, start, stop]) => {
                self.read_range(words, b"LLEN", key, (start, stop), sink)
                    .await
            }
            ("ZRANGE", [_, key, start, stop, ..])
                if words.len() == 4
                    || (words.len() == 5 && words[4].eq_ignore_ascii_case(b"WITHSCORES")) =>
            {
                self.read_range(words, b"ZCARD", key, (start, stop), sink)
                    .await
            }
            _ => Ok(None),
        }
    }

    /// Runs an index range command in parts of `RANGE_STEP` items. Each part keeps the
    /// other words of the command, so its reply has the shape of the whole reply. A
    /// negative index counts from the end, as in Redis. An index that is not a number
    /// returns `None`, and the server reports the error.
    async fn read_range(
        &mut self,
        words: &[&[u8]],
        length: &[u8],
        key: &[u8],
        (start, stop): (&[u8], &[u8]),
        sink: &mut ResultSink,
    ) -> Result<Option<bool>, ExecError> {
        let number = |word: &[u8]| std::str::from_utf8(word).ok()?.parse::<i64>().ok();
        let (Some(mut start), Some(mut stop)) = (number(start), number(stop)) else {
            return Ok(None);
        };
        if start < 0 || stop < 0 {
            let reply = self.ask(&[length, key]).await?;
            let Reply::Int(total) = reply else {
                return Err(ExecError::new(text::REDIS_BAD_REPLY));
            };
            if start < 0 {
                start = (total + start).max(0);
            }
            if stop < 0 {
                // A stop before the first item stays below the start, so the range is
                // empty, as in Redis.
                stop += total;
            }
        }
        // An array reply has one column, whichever part gives it.
        set_columns(&[text::REDIS_COLUMN_VALUE], sink).await;
        for (first, last) in range_parts(start, stop) {
            let (from, to) = (first.to_string(), last.to_string());
            let mut part = words.to_vec();
            part[2] = from.as_bytes();
            part[3] = to.as_bytes();
            let reply = self.ask(&part).await?;
            let (_, rows) =
                reply_grid(&reply).ok_or_else(|| ExecError::new(text::REDIS_BAD_REPLY))?;
            let full = i64::try_from(rows.len()).unwrap_or(i64::MAX) > last - first;
            if !push_rows(rows, sink).await || !full {
                break;
            }
        }
        sink.close_result().await;
        Ok(Some(true))
    }

    /// Runs `XREAD` or `XREADGROUP` again after each answer, from the last entry of each
    /// stream, until the user stops it. A `$` starts after the last entry that exists now,
    /// so no entry goes between two reads. A `>` of a group stays. A group with another id
    /// is not continuous, so it does not come here.
    async fn tail(
        &mut self,
        mut words: Vec<Vec<u8>>,
        sink: &mut ResultSink,
    ) -> Result<bool, ExecError> {
        let streams = words
            .iter()
            .position(|word| word.eq_ignore_ascii_case(b"STREAMS"))
            .map(|at| at + 1);
        let count = streams.map_or(0, |first| (words.len() - first) / 2);
        let Some(first) =
            streams.filter(|first| count > 0 && (words.len() - first).is_multiple_of(2))
        else {
            // The server reports the syntax error.
            let words: Vec<&[u8]> = words.iter().map(Vec::as_slice).collect();
            let reply = self.ask(&words).await?;
            return Ok(show(&reply, sink).await);
        };
        for index in 0..count {
            if words[first + count + index] == b"$" {
                let key = words[first + index].clone();
                let last = self
                    .ask(&[b"XREVRANGE", &key, b"+", b"-", b"COUNT", b"1"])
                    .await?;
                words[first + count + index] = items(&last)
                    .first()
                    .and_then(|entry| items(entry).first())
                    .map_or_else(|| b"0-0".to_vec(), |id| reply_text(id).into_bytes());
            }
        }
        set_columns(
            &[
                text::REDIS_COLUMN_STREAM,
                text::REDIS_COLUMN_ID,
                text::REDIS_COLUMN_FIELDS,
            ],
            sink,
        )
        .await;
        let stop = sink.stop_token();
        let canceller = self.canceller.clone();
        loop {
            sink.flush().await;
            let reply = {
                let refs: Vec<&[u8]> = words.iter().map(Vec::as_slice).collect();
                let ask = self.ask(&refs);
                tokio::pin!(ask);
                tokio::select! {
                    reply = &mut ask => reply,
                    () = stop.cancelled() => {
                        // A failed request leaves the read waiting, and the runner then
                        // closes the session.
                        let _ = canceller.cancel().await;
                        ask.await
                    }
                }
            };
            // The answer that came with the stop still shows: a group already counts its
            // entries as delivered.
            let stopped = stop.is_cancelled();
            let reply = match reply {
                Err(_) if stopped => return Ok(true),
                reply => reply?,
            };
            for (stream, entries) in stream_entries(&reply) {
                let index =
                    (0..count).find(|index| words[first + index] == reply_text(stream).as_bytes());
                for entry in items(entries) {
                    let [id, fields] = items(entry) else {
                        continue;
                    };
                    if stopped {
                        sink.push_received(row(&[stream, id, fields])).await;
                        continue;
                    }
                    if let Some(index) = index
                        && words[first + count + index] != b">"
                    {
                        words[first + count + index] = reply_text(id).into_bytes();
                    }
                    if sink.push(row(&[stream, id, fields])).await != Flow::Continue {
                        return Ok(true);
                    }
                }
            }
            if stopped {
                return Ok(true);
            }
        }
    }

    /// Reads one page of a key, with the command of its type.
    async fn read_value(
        &mut self,
        words: &[Vec<u8>],
        sink: &mut ResultSink,
    ) -> Result<bool, ExecError> {
        let number = |word: &[u8]| std::str::from_utf8(word).ok()?.parse::<usize>().ok();
        let [_, database, key, offset, count] = words else {
            return Err(ExecError::new(text::REDIS_BAD_PAGE));
        };
        let (Some(offset), Some(count)) = (number(offset), number(count)) else {
            return Err(ExecError::new(text::REDIS_BAD_PAGE));
        };
        let page = Page { offset, count };
        self.select(&String::from_utf8_lossy(database)).await?;
        let kind = reply_text(&self.ask(&[b"TYPE", key]).await?);
        match kind.as_str() {
            "string" => self.read_string(key, page, sink).await,
            "list" => self.read_list(key, page, sink).await,
            "hash" => {
                let columns = [text::REDIS_COLUMN_FIELD, text::REDIS_COLUMN_VALUE];
                self.read_scan(b"HSCAN", key, &columns, page, sink).await
            }
            "set" => {
                let columns = [text::REDIS_COLUMN_VALUE];
                self.read_scan(b"SSCAN", key, &columns, page, sink).await
            }
            "zset" => self.read_sorted(key, page, sink).await,
            "stream" => self.read_stream(key, page, sink).await,
            "none" => Err(ExecError::new(text::REDIS_NO_KEY)),
            other => Err(ExecError::new(text::redis_unknown_type(other))),
        }
    }

    async fn read_string(
        &mut self,
        key: &[u8],
        page: Page,
        sink: &mut ResultSink,
    ) -> Result<bool, ExecError> {
        set_columns(&[text::REDIS_COLUMN_VALUE], sink).await;
        if page.offset == 0 {
            let reply = self.ask(&[b"GET", key]).await?;
            sink.push(row(&[&reply])).await;
        }
        sink.close_result().await;
        Ok(true)
    }

    async fn read_list(
        &mut self,
        key: &[u8],
        page: Page,
        sink: &mut ResultSink,
    ) -> Result<bool, ExecError> {
        let (first, last) = (page.offset.to_string(), page.last().to_string());
        let reply = self
            .ask(&[b"LRANGE", key, first.as_bytes(), last.as_bytes()])
            .await?;
        Ok(show(&reply, sink).await)
    }

    async fn read_sorted(
        &mut self,
        key: &[u8],
        page: Page,
        sink: &mut ResultSink,
    ) -> Result<bool, ExecError> {
        let (first, last) = (page.offset.to_string(), page.last().to_string());
        let reply = self
            .ask(&[
                b"ZRANGE",
                key,
                first.as_bytes(),
                last.as_bytes(),
                b"WITHSCORES",
            ])
            .await?;
        let rows = items(&reply)
            .iter()
            .map(|pair| match items(pair) {
                [member, score] => row(&[member, score]),
                _ => row(&[pair, &Reply::Nil]),
            })
            .collect();
        set_columns(&[text::REDIS_COLUMN_MEMBER, text::REDIS_COLUMN_SCORE], sink).await;
        push_rows(rows, sink).await;
        sink.close_result().await;
        Ok(true)
    }

    /// `XRANGE` has no offset, so this page reads the entries before it again, in parts of
    /// `RANGE_STEP` entries. Each part starts after the last id of the part before, so the
    /// skipped entries do not stay in memory.
    async fn read_stream(
        &mut self,
        key: &[u8],
        page: Page,
        sink: &mut ResultSink,
    ) -> Result<bool, ExecError> {
        let step = usize::try_from(RANGE_STEP).unwrap_or(usize::MAX);
        let (mut start, mut skip) = (b"-".to_vec(), page.offset);
        let mut rows = Vec::new();
        while rows.len() < page.count {
            let wanted = (skip + page.count - rows.len()).min(step);
            let count = wanted.to_string();
            let reply = self
                .ask(&[b"XRANGE", key, &start, b"+", b"COUNT", count.as_bytes()])
                .await?;
            let entries = items(&reply);
            let passed = skip.min(entries.len());
            skip -= passed;
            rows.extend(entries[passed..].iter().map(|entry| match items(entry) {
                [id, fields] => row(&[id, fields]),
                _ => row(&[entry, &Reply::Nil]),
            }));
            let last = entries.last().and_then(|entry| match items(entry).first() {
                Some(Reply::BulkString(id)) => next_stream_id(id),
                _ => None,
            });
            match last {
                Some(next) if entries.len() == wanted => start = next,
                _ => break,
            }
        }
        rows.truncate(page.count);
        set_columns(&[text::REDIS_COLUMN_ID, text::REDIS_COLUMN_FIELDS], sink).await;
        push_rows(rows, sink).await;
        sink.close_result().await;
        Ok(true)
    }

    /// Reads a hash or a set with its `SCAN` command. These commands have no offset, so
    /// a page repeats the steps before it, as `OFFSET` does in SQL.
    async fn read_scan(
        &mut self,
        verb: &[u8],
        key: &[u8],
        columns: &[&str],
        page: Page,
        sink: &mut ResultSink,
    ) -> Result<bool, ExecError> {
        set_columns(columns, sink).await;
        let mut cursor = "0".to_owned();
        let (mut skip, mut left) = (page.offset, page.count);
        loop {
            let reply = self
                .ask(&[verb, key, cursor.as_bytes(), b"COUNT", SCAN_STEP.as_bytes()])
                .await?;
            let [next, found] = items(&reply) else {
                return Err(ExecError::new(text::REDIS_BAD_REPLY));
            };
            let rows: Vec<Row> = scan_rows(items(found), columns.len())
                .into_iter()
                .skip(skip)
                .take(left)
                .collect();
            skip = skip.saturating_sub(items(found).len() / columns.len());
            left -= rows.len();
            let accepted = push_rows(rows, sink).await;
            cursor = reply_text(next);
            if left == 0 || cursor == "0" || !accepted {
                sink.close_result().await;
                return Ok(true);
            }
        }
    }

    /// Reads the keys of the current database, until the limit of the explorer. A key
    /// that is not UTF-8 has no name for the catalog, so it counts as hidden.
    async fn read_keys(&mut self) -> Result<(Vec<Relation>, bool), ExecError> {
        let mut names = Vec::new();
        let mut hidden = false;
        let mut cursor = "0".to_owned();
        loop {
            let reply = self
                .ask(&[b"SCAN", cursor.as_bytes(), b"COUNT", SCAN_STEP.as_bytes()])
                .await?;
            let [next, keys] = items(&reply) else {
                return Err(ExecError::new(text::REDIS_BAD_REPLY));
            };
            for key in items(keys) {
                match key {
                    Reply::BulkString(bytes) => match String::from_utf8(bytes.clone()) {
                        Ok(name) => names.push(name),
                        Err(_) => hidden = true,
                    },
                    _ => hidden = true,
                }
            }
            cursor = reply_text(next);
            names.sort_unstable();
            names.dedup();
            if cursor == "0" || names.len() >= MAX_KEYS {
                break;
            }
        }
        let partial = hidden || cursor != "0" || names.len() > MAX_KEYS;
        names.truncate(MAX_KEYS);
        let relations = names
            .into_iter()
            .map(|name| Relation {
                name,
                kind: RelationKind::Table,
                columns: Columns::NotLoaded,
                foreign_keys: Vec::new(),
                referencing: Vec::new(),
                notes: Vec::new(),
            })
            .collect();
        Ok((relations, partial))
    }

    /// Removes what a statement left in the session, in one round trip. `DISCARD` fails
    /// outside `MULTI`, and an old server does not know each `CLIENT` subcommand. Those
    /// answers are normal, so only `UNWATCH` and `SELECT` give the result.
    async fn clean(&mut self) -> bool {
        let mut pipe = redis::pipe();
        pipe.ignore_errors()
            .cmd("DISCARD")
            .cmd("CLIENT")
            .arg("SETNAME")
            .arg("")
            .cmd("CLIENT")
            .arg("TRACKING")
            .arg("OFF")
            .cmd("CLIENT")
            .arg("NO-EVICT")
            .arg("OFF")
            .cmd("CLIENT")
            .arg("NO-TOUCH")
            .arg("OFF")
            .cmd("UNWATCH")
            .cmd("SELECT")
            .arg(&self.database);
        let command = format!(
            "DISCARD\nCLIENT SETNAME \"\"\nCLIENT TRACKING OFF\nCLIENT NO-EVICT OFF\nCLIENT NO-TOUCH OFF\nUNWATCH\nSELECT {}",
            self.database
        );
        let replies: Result<Vec<RedisResult<Reply>>, _> = crate::trace::observe(
            self.trace.clone(),
            command,
            pipe.query_async(&mut self.conn),
        )
        .await;
        matches!(replies.as_deref(), Ok([.., Ok(_), Ok(_)]))
    }
}

#[async_trait]
impl Session for RedisSession {
    fn set_trace_context(&mut self, trace: Option<crate::trace::TraceContext>) {
        self.trace = trace;
    }

    fn canceller(&self) -> Arc<dyn Canceller> {
        crate::trace::canceller(self.canceller.clone(), &self.trace)
    }

    async fn apply_context(&mut self, context: &SessionContext) -> Result<(), ExecError> {
        self.read_only = context.read_only;
        match &context.schema {
            Some(database) => self.select(database).await,
            None => Ok(()),
        }
    }

    async fn run(&mut self, sql: &str, mut sink: ResultSink) -> Result<StatementEnd, ExecError> {
        if let Some(notice) = self.connect_notice.take() {
            sink.notices(vec![notice.to_owned()], 0).await;
        }
        let read = self.read(sql, &mut sink).await;
        let (rows, limit) = sink.finish().await;
        read.map(|has_columns| StatementEnd {
            rows,
            has_columns,
            changed: None,
            limit,
        })
    }

    async fn transaction_state(&mut self) -> TransactionState {
        TransactionState::None
    }

    async fn control(&mut self, _command: TransactionCommand) -> Result<(), ExecError> {
        Err(ExecError::with_kind(
            Kind::Unsupported,
            text::REDIS_NO_TRANSACTIONS,
        ))
    }

    async fn reset(&mut self) -> ResetOutcome {
        match timeout(SESSION_LIMIT, self.clean()).await {
            Ok(true) => ResetOutcome::Clean,
            _ => ResetOutcome::Discard,
        }
    }

    async fn is_alive(&mut self) -> bool {
        matches!(
            timeout(SESSION_LIMIT, self.ask(&[b"PING"])).await,
            Ok(Ok(_))
        )
    }

    async fn read_catalog(&mut self) -> Result<Catalog, ExecError> {
        self.read_catalog_of(&[]).await
    }

    /// Without a list, it reads the databases with keys and the current database. With a
    /// list, it reads the databases of the list and the current database, also when they
    /// are empty.
    async fn read_catalog_of(&mut self, databases: &[String]) -> Result<Catalog, ExecError> {
        let current = self.database.clone();
        let numbers = if databases.is_empty() {
            self.database_numbers().await?
        } else {
            sorted_numbers(databases.iter().cloned().chain([current.clone()]))
        };
        let mut schemas = Vec::with_capacity(numbers.len());
        for name in numbers {
            self.select(&name).await?;
            let (relations, partial) = self.read_keys().await?;
            schemas.push(Schema {
                name,
                relations,
                partial,
                ..Schema::default()
            });
        }
        self.select(&current).await?;
        Ok(Catalog {
            schemas,
            current_schema: Some(current),
        })
    }

    /// Reads no keys: `INFO keyspace` gives the names.
    async fn read_schema_names(&mut self) -> Result<Vec<String>, ExecError> {
        self.database_numbers().await
    }

    /// A key has no columns.
    async fn read_columns(
        &mut self,
        _schema: &str,
        _relation: &str,
    ) -> Result<Vec<String>, ExecError> {
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connector::target::TlsFiles;

    /// Starts a server that reads the probe and then sends `answer`, or closes the
    /// connection without an answer.
    async fn fake_server(answer: Option<&'static [u8]>) -> u16 {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut probe = [0; 6];
            stream.read_exact(&mut probe).await.unwrap();
            assert_eq!(&probe, b"PING\r\n");
            if let Some(answer) = answer {
                stream.write_all(answer).await.unwrap();
            }
        });
        port
    }

    fn probe_answer(answer: Option<&'static [u8]>, tls_mode: &Tls) -> Result<(), ConnectError> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let port = fake_server(answer).await;
            probe("127.0.0.1", port, tls_mode).await
        })
    }

    #[test]
    fn nested_bytes_that_are_not_utf8_show_in_hexadecimal() {
        let reply = Reply::Array(vec![Reply::Array(vec![
            Reply::BulkString(vec![0xff, 0x00]),
            Reply::BulkString(b"text".to_vec()),
        ])]);
        let (_, rows) = reply_grid(&reply).unwrap();
        assert_eq!(rows[0].text(0).as_deref(), Some("[0xFF00, text]"));
    }

    #[test]
    fn a_resp_answer_to_the_probe_is_a_server_without_tls() {
        let verify = Tls::Verify(TlsFiles::default());
        for answer in [&b"-NOAUTH Authentication required.\r\n"[..], b"+PONG\r\n"] {
            let error = probe_answer(Some(answer), &verify).unwrap_err();
            assert_eq!(error.tls_refused, Some(TlsRefusal::ServerHasNoTls));
            assert!(probe_answer(Some(answer), &Tls::Disabled).is_ok());
        }
    }

    #[test]
    fn a_closed_connection_or_a_tls_alert_is_a_server_that_needs_tls() {
        let verify = Tls::Verify(TlsFiles::default());
        for answer in [None, Some(&[0x15_u8, 0x03, 0x03][..])] {
            let error = probe_answer(answer, &Tls::Disabled).unwrap_err();
            assert_eq!(error.tls_refused, Some(TlsRefusal::ServerNeedsTls));
            assert!(probe_answer(answer, &verify).is_ok());
        }
    }

    #[test]
    fn library_errors_give_their_kind() {
        let auth = RedisError::from((ErrorKind::AuthenticationFailed, "refused"));
        assert_eq!(exec_error(&auth).kind, Kind::Auth);
        let reset = RedisError::from(std::io::Error::from(std::io::ErrorKind::ConnectionReset));
        assert_eq!(exec_error(&reset).kind, Kind::Connection);
        let late = RedisError::from(std::io::Error::from(std::io::ErrorKind::TimedOut));
        assert_eq!(exec_error(&late).kind, Kind::Timeout);
        let other = RedisError::from((ErrorKind::Client, "other"));
        assert_eq!(exec_error(&other).kind, Kind::Other);
    }

    #[test]
    fn a_short_group_of_a_scan_grows_with_nulls() {
        let item = |text: &str| Reply::BulkString(text.as_bytes().to_vec());
        let found = vec![item("a"), item("1"), item("b")];
        let rows = scan_rows(&found, 2);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].columns(), 2);
        assert_eq!(
            rows[1].columns(),
            2,
            "the row of a broken reply keeps its width"
        );
        assert_eq!(rows[1].get(1), Some(Value::Null));
    }

    #[test]
    fn range_parts_cut_the_range_in_steps_and_stop_at_the_end() {
        assert_eq!(
            range_parts(0, 2_499).collect::<Vec<_>>(),
            [(0, 999), (1_000, 1_999), (2_000, 2_499)]
        );
        assert_eq!(
            range_parts(1_300, 2_499).collect::<Vec<_>>(),
            [(1_300, 2_299), (2_300, 2_499)]
        );
        assert_eq!(range_parts(998, 1_001).collect::<Vec<_>>(), [(998, 1_001)]);
        assert_eq!(range_parts(0, 0).collect::<Vec<_>>(), [(0, 0)]);
        assert_eq!(range_parts(5, 2).collect::<Vec<_>>(), []);
        // A stop at the limit of the type ends the parts and does not wrap.
        let parts = range_parts(i64::MAX - 1, i64::MAX).collect::<Vec<_>>();
        assert_eq!(parts, [(i64::MAX - 1, i64::MAX)]);
    }
}
