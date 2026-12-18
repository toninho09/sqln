//! PostgreSQL connector. It reads through the simple protocol, so each value keeps
//! the text of the database.

mod parameters;
mod text_io;

use std::pin::pin;
use std::time::Duration;

use async_trait::async_trait;
use futures_util::TryStreamExt;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpStream, UnixStream};
use tokio::time::timeout;
use tokio_postgres::CancelToken;
use tokio_postgres::error::SqlState;
use tokio_postgres::tls::MakeTlsConnect;
use tokio_postgres::types::Type;
use tokio_postgres_rustls::MakeRustlsConnect;

use super::auto_tls::AutoTls;
use super::target::{Address, NetworkTarget};
use super::{
    Canceller, Capabilities, ConnectError, Connector, ExecError, Namespace, Session, StatementEnd,
    TransactionState, check_stop, describe,
};
use crate::grid::{RowWriter, Value};
use crate::sink::{Flow, ResultSink};
use crate::sql::{Dialect, counts_rows, is_plain_read};

mod cells;
mod connect;
mod copy;
mod error;
mod session;

use cells::*;
use connect::*;
use error::*;
use session::*;

/// The two clocks differ only inside a transaction. The simple protocol gives each
/// call its own statement time, and a failed transaction refuses this call.
/// CockroachDB gives two different clocks in each statement, but it gives the state in
/// `transaction_status`. PostgreSQL has no such setting, so the first value is `NULL`.
const TRANSACTION_PROBE: &str = "SELECT COALESCE(\
    current_setting('transaction_status', true) <> 'NoTxn', \
    transaction_timestamp() <> statement_timestamp())";
/// The steps of `DISCARD ALL` without `DEALLOCATE ALL`. The driver keeps the statements
/// of its type lookup in a cache, and `DEALLOCATE ALL` removes them from the server.
/// `DISCARD PLANS` runs alone after these steps.
const CLEANUP_SQL: &str = "CLOSE ALL; SET SESSION AUTHORIZATION DEFAULT; RESET ALL; \
    UNLISTEN *; SELECT pg_advisory_unlock_all(); DISCARD TEMP; DISCARD SEQUENCES;";
/// CockroachDB refuses this step with `0A000`, and it keeps no plans for a session to
/// remove. The cleanup accepts that refusal.
const DISCARD_PLANS_SQL: &str = "DISCARD PLANS";
/// The statements of `PREPARE`. The statements of the driver are not in this list.
const USER_STATEMENTS_SQL: &str = "SELECT name FROM pg_prepared_statements WHERE from_sql";
const CATALOG_SQL: &str = concat!(
    "SELECT n.nspname, c.relname, c.relkind \
    FROM pg_catalog.pg_namespace n \
    LEFT JOIN pg_catalog.pg_class c \
      ON c.relnamespace = n.oid AND c.relkind IN ('r', 'p', 'f', 'v', 'm') \
    WHERE ",
    sqln_sql::postgres_user_schemas!(),
    " ORDER BY 1, 2"
);
/// The routines, sequences, triggers, and types of each schema of `CATALOG_SQL`. A member
/// of an extension stays out, and so do aggregates, window functions, and the internal
/// triggers of the keys: `pg_get_functiondef` refuses an aggregate.
const OBJECTS_SQL: &str = concat!(
    "SELECT n.nspname::text, o.name, o.kind, o.detail \
    FROM ( \
      SELECT p.pronamespace AS space, p.proname::text AS name, \
        CASE p.prokind WHEN 'p' THEN 'procedure' ELSE 'function' END AS kind, \
        pg_catalog.pg_get_function_identity_arguments(p.oid) AS detail, \
        'pg_catalog.pg_proc'::pg_catalog.regclass AS class, p.oid \
      FROM pg_catalog.pg_proc p WHERE p.prokind IN ('f', 'p') \
      UNION ALL \
      SELECT c.relnamespace, c.relname::text, 'sequence', '', \
        'pg_catalog.pg_class'::pg_catalog.regclass, c.oid \
      FROM pg_catalog.pg_class c WHERE c.relkind = 'S' \
      UNION ALL \
      SELECT c.relnamespace, t.tgname::text, 'trigger', c.relname::text, \
        'pg_catalog.pg_trigger'::pg_catalog.regclass, t.oid \
      FROM pg_catalog.pg_trigger t JOIN pg_catalog.pg_class c ON c.oid = t.tgrelid \
      WHERE NOT t.tgisinternal \
      UNION ALL \
      SELECT t.typnamespace, t.typname::text, \
        CASE t.typtype WHEN 'e' THEN 'enum' ELSE 'domain' END, '', \
        'pg_catalog.pg_type'::pg_catalog.regclass, t.oid \
      FROM pg_catalog.pg_type t WHERE t.typtype IN ('e', 'd') \
    ) o \
    JOIN pg_catalog.pg_namespace n ON n.oid = o.space \
    WHERE ",
    sqln_sql::postgres_user_schemas!(),
    " AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_depend d \
      WHERE d.classid = o.class AND d.objid = o.oid AND d.deptype = 'e')"
);
/// The name, the type, the comment of each column, and whether it is in the primary key.
const COLUMNS_SQL: &str = "\
    SELECT a.attname::text, pg_catalog.format_type(a.atttypid, a.atttypmod), \
    pg_catalog.col_description(c.oid, a.attnum::int), \
    EXISTS (SELECT 1 FROM pg_catalog.pg_index i \
      WHERE i.indrelid = c.oid AND i.indisprimary AND a.attnum = ANY (i.indkey)) \
    FROM pg_catalog.pg_attribute a \
    JOIN pg_catalog.pg_class c ON c.oid = a.attrelid \
    JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
    WHERE n.nspname = $1::text AND c.relname = $2::text AND a.attnum > 0 AND NOT a.attisdropped \
    ORDER BY a.attnum";
const RELATION_COMMENT_SQL: &str = "\
    SELECT pg_catalog.obj_description(c.oid, 'pg_class') \
    FROM pg_catalog.pg_class c \
    JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
    WHERE n.nspname = $1::text AND c.relname = $2::text";
/// `unnest` has no schema here: only that form reads two arrays in parallel.
const FOREIGN_KEYS_SQL: &str = "\
    SELECT k.conname::text, rn.nspname::text, r.relname::text, a.attname::text, t.attname::text \
    FROM pg_catalog.pg_constraint k \
    JOIN pg_catalog.pg_class c ON c.oid = k.conrelid \
    JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
    JOIN pg_catalog.pg_class r ON r.oid = k.confrelid \
    JOIN pg_catalog.pg_namespace rn ON rn.oid = r.relnamespace \
    CROSS JOIN LATERAL unnest(k.conkey, k.confkey) WITH ORDINALITY AS u(source, target, place) \
    JOIN pg_catalog.pg_attribute a ON a.attrelid = k.conrelid AND a.attnum = u.source \
    JOIN pg_catalog.pg_attribute t ON t.attrelid = k.confrelid AND t.attnum = u.target \
    WHERE k.contype = 'f' AND n.nspname = $1::text AND c.relname = $2::text \
    ORDER BY k.conname, u.place";
/// The keys of other tables that reach a relation, with the shape of `FOREIGN_KEYS_SQL`:
/// the column of the relation comes before the column of the other table. A key that a
/// partition copies from its parent stays out.
const REFERENCING_KEYS_SQL: &str = "\
    SELECT k.conname::text, n.nspname::text, c.relname::text, t.attname::text, a.attname::text \
    FROM pg_catalog.pg_constraint k \
    JOIN pg_catalog.pg_class c ON c.oid = k.conrelid \
    JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
    JOIN pg_catalog.pg_class r ON r.oid = k.confrelid \
    JOIN pg_catalog.pg_namespace rn ON rn.oid = r.relnamespace \
    CROSS JOIN LATERAL unnest(k.confkey, k.conkey) WITH ORDINALITY AS u(target, source, place) \
    JOIN pg_catalog.pg_attribute t ON t.attrelid = k.confrelid AND t.attnum = u.target \
    JOIN pg_catalog.pg_attribute a ON a.attrelid = k.conrelid AND a.attnum = u.source \
    WHERE k.contype = 'f' AND k.conparentid = 0 AND rn.nspname = $1::text AND r.relname = $2::text \
    ORDER BY n.nspname, c.relname, k.conname, u.place";
/// A session call that gets no answer in this time counts as lost.
const SESSION_LIMIT: Duration = Duration::from_secs(5);
/// The port in the name of a Unix socket file.
const DEFAULT_PORT: u16 = 5432;

pub struct PostgresConnector {
    target: NetworkTarget,
    auto_tls: AutoTls,
}

impl PostgresConnector {
    pub fn new(target: NetworkTarget) -> Self {
        Self {
            target,
            auto_tls: AutoTls::default(),
        }
    }
}

/// Reads one row of `OBJECTS_SQL`. A missing cell gives an empty text.
fn object_row(row: Vec<Option<String>>) -> [String; 4] {
    let mut cells = row.into_iter().map(Option::unwrap_or_default);
    std::array::from_fn(|_| cells.next().unwrap_or_default())
}

#[async_trait]
impl Connector for PostgresConnector {
    fn dialect(&self) -> Dialect {
        Dialect::Postgres
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            namespace: Namespace::Schema,
            transactions: true,
            parameters: true,
            startup_sql: true,
            ..Capabilities::default()
        }
    }

    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError> {
        let (mut session, notice) = self.auto_tls.connect(&self.target, connect_once).await?;
        session.connect_notice = notice;
        Ok(Box::new(session))
    }

    async fn release(&self) {
        self.auto_tls.forget();
    }

    fn allow_plain_tls(&self) {
        self.auto_tls.allow_plain();
    }
}

struct PostgresCanceller {
    token: CancelToken,
    target: NetworkTarget,
    tls: MakeRustlsConnect,
}

impl PostgresCanceller {
    async fn send_on<S>(
        &self,
        stream: S,
        host: &str,
        trace: Option<crate::trace::TraceContext>,
    ) -> Result<(), String>
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let stream = UntilClosed {
            stream,
            shut_down: false,
        };
        let mut tls = self.tls.clone();
        // The error type of this connector is `Infallible`.
        let Ok(connect) =
            <MakeRustlsConnect as MakeTlsConnect<UntilClosed<S>>>::make_tls_connect(&mut tls, host);
        crate::trace::observe(
            trace,
            "PostgreSQL CancelRequest",
            self.token.cancel_query_raw(stream, connect),
        )
        .await
        .map_err(|error| describe(&error))
    }

    async fn send(&self, trace: Option<crate::trace::TraceContext>) -> Result<(), String> {
        match &self.target.address {
            Address::Tcp { host, port } => {
                let stream = TcpStream::connect(self.target.dial(host, *port))
                    .await
                    .map_err(|error| error.to_string())?;
                self.send_on(stream, host, trace).await
            }
            Address::Socket(folder) => {
                let path = folder.join(format!(".s.PGSQL.{DEFAULT_PORT}"));
                let stream = UnixStream::connect(path)
                    .await
                    .map_err(|error| error.to_string())?;
                self.send_on(stream, "", trace).await
            }
        }
    }
}

#[async_trait]
impl Canceller for PostgresCanceller {
    async fn cancel(&self) -> Result<(), String> {
        self.cancel_traced(None).await
    }

    async fn cancel_traced(&self, trace: Option<crate::trace::TraceContext>) -> Result<(), String> {
        match timeout(SESSION_LIMIT, self.send(trace)).await {
            Ok(result) => result,
            Err(_) => Err("The cancel request got no answer.".to_owned()),
        }
    }
}
