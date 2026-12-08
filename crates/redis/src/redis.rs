//! Redis and Valkey connector. Each statement is one command line, with the quote rules
//! of `redis-cli`. RESP3 gives the type of each reply, so a map reaches the grid as a map.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use redis::aio::MultiplexedConnection;
use redis::{Cmd, RedisResult, Value as Reply};
use tokio::time::timeout;

use super::auto_tls::AutoTls;
use super::target::{NetworkTarget, Tls};
use super::{
    Canceller, Capabilities, CatalogRead, ConnectError, Connector, ErrorKind as Kind, ExecError,
    Fix, Namespace, ResetOutcome, Session, SessionContext, StatementEnd, TransactionCommand,
    TransactionState, describe,
};
use crate::catalog::{Catalog, Schema};
use crate::sink::ResultSink;
use crate::sql::Dialect;
use crate::text;

pub mod live;

mod connect;
mod read;
mod reply;

use connect::*;
pub use reply::*;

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
}

#[async_trait]
impl CatalogRead for RedisSession {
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

    use redis::{ErrorKind, RedisError};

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
}
