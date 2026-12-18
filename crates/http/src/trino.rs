//! Trino connector over the client REST protocol. A statement is a `POST /v1/statement`,
//! and the answer is a chain of pages: each page holds a `nextUri`, and the last one holds
//! none. A cancel is a `DELETE` of the last `nextUri`. Each request carries the catalog and
//! the schema of the session, so the server keeps no session state. Do not write a request
//! or an answer in a log: a request holds the password, and an answer can hold data.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::Value as Json;
use tokio_util::sync::CancellationToken;

use crate::catalog::{Catalog, Columns, Relation, RelationKind, Schema};
use crate::connector::http::{self, network_error};
use crate::connector::target::{NetworkTarget, Secret};
use crate::connector::{
    Canceller, Capabilities, CatalogRead, ConnectError, Connector, ErrorKind, ExecError, Namespace,
    ResetOutcome, Session, SessionContext, StatementEnd, check_stop, check_stop_token,
};
use crate::grid::{RowWriter, Value};
use crate::sink::{Flow, ResultSink};
use crate::sql::{Dialect, changes_state, quote_identifier, quote_literal};
use crate::text;
use crate::trace::{self, TraceContext};

/// The time limit of one request.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
/// The pause before the next request of a page without rows. Trino asks for 50 to 100 ms.
const POLL_PAUSE: Duration = Duration::from_millis(75);
/// The name of the client in the `X-Trino-Source` header.
const SOURCE: &str = "sqln";
const INFORMATION_SCHEMA: &str = "information_schema";

pub struct TrinoConnector {
    target: NetworkTarget,
}

impl TrinoConnector {
    pub fn new(target: NetworkTarget) -> Self {
        Self { target }
    }
}

/// One page of an answer.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    #[serde(default)]
    next_uri: Option<String>,
    #[serde(default)]
    columns: Option<Vec<Column>>,
    #[serde(default)]
    data: Option<Vec<Vec<Json>>>,
    #[serde(default)]
    error: Option<QueryError>,
}

#[derive(Debug, Deserialize)]
struct Column {
    name: String,
    #[serde(default, rename = "type")]
    kind: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct QueryError {
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    error_name: Option<String>,
    #[serde(default)]
    error_type: Option<String>,
}

impl QueryError {
    fn into_exec_error(self) -> ExecError {
        let kind = match (self.error_name.as_deref(), self.error_type.as_deref()) {
            (Some("USER_CANCELED"), _) => ErrorKind::Canceled,
            (Some("PERMISSION_DENIED" | "ACCESS_DENIED"), _) => ErrorKind::Permission,
            (Some("SYNTAX_ERROR"), _) => ErrorKind::Syntax,
            (_, Some("INSUFFICIENT_RESOURCES")) => ErrorKind::Resource,
            _ => ErrorKind::Other,
        };
        let message = self
            .message
            .unwrap_or_else(|| text::TRINO_BAD_ANSWER.to_owned());
        ExecError::with_kind(
            kind,
            match self.error_name {
                Some(name) => format!("{message} ({name})"),
                None => message,
            },
        )
    }
}

/// The requests of the protocol.
#[derive(Clone)]
struct Api {
    base: String,
    user: String,
    password: Option<Secret>,
    http: reqwest::Client,
}

impl Api {
    fn new(target: &NetworkTarget) -> Result<Self, ConnectError> {
        let (base, http) = http::endpoint(target, "Trino", Some(REQUEST_TIMEOUT))?;
        let password = target
            .password
            .clone()
            .filter(|password| !password.expose().is_empty());
        // Trino takes a password only over TLS, and it refuses the request otherwise.
        if password.is_some() && !base.starts_with("https://") {
            return Err(ConnectError::new(text::TRINO_NEEDS_TLS));
        }
        Ok(Self {
            base,
            user: target.user.clone(),
            password,
            http,
        })
    }

    fn authorize(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let request = request
            .header("X-Trino-User", &self.user)
            .timeout(REQUEST_TIMEOUT);
        match &self.password {
            Some(password) => request.basic_auth(&self.user, Some(password.expose())),
            None => request,
        }
    }

    /// Starts a statement and returns its first page.
    async fn start(
        &self,
        sql: &str,
        catalog: Option<&str>,
        schema: Option<&str>,
        stop: Option<&CancellationToken>,
    ) -> Result<Page, ExecError> {
        let mut request = self
            .authorize(self.http.post(format!("{}/v1/statement", self.base)))
            .header("X-Trino-Source", SOURCE)
            .header("X-Trino-Time-Zone", "UTC")
            .body(sql.to_owned());
        if let Some(catalog) = catalog {
            request = request.header("X-Trino-Catalog", catalog);
        }
        if let Some(schema) = schema {
            request = request.header("X-Trino-Schema", schema);
        }
        page(request, stop).await
    }

    /// Reads the page that `uri` names.
    async fn next(&self, uri: &str, stop: Option<&CancellationToken>) -> Result<Page, ExecError> {
        page(self.authorize(self.http.get(self.checked(uri)?)), stop).await
    }

    /// Stops the statement that `uri` names.
    async fn cancel(&self, uri: &str) -> Result<(), String> {
        let uri = self.checked(uri).map_err(|error| error.message)?;
        let response = self
            .authorize(self.http.delete(uri))
            .send()
            .await
            .map_err(|error| network_error(error).message)?;
        if response.status().is_success() || response.status().as_u16() == 404 {
            Ok(())
        } else {
            Err(text::trino_status(response.status().as_u16()))
        }
    }

    /// The server names the next page. SQLN sends the password only to the host of the
    /// connection, so a link to another host stops the statement.
    fn checked<'a>(&self, uri: &'a str) -> Result<&'a str, ExecError> {
        if http::same_host(&self.base, uri) {
            Ok(uri)
        } else {
            Err(ExecError::new(text::TRINO_BAD_ANSWER))
        }
    }
}

async fn page(
    request: reqwest::RequestBuilder,
    stop: Option<&CancellationToken>,
) -> Result<Page, ExecError> {
    // Trino answers 503 when it is busy, and asks for a retry.
    for _ in 0..20 {
        if let Some(token) = stop {
            check_stop_token(token)?;
        }
        let Some(retry) = request.try_clone() else {
            break;
        };
        let response = retry.send().await.map_err(network_error)?;
        let status = response.status().as_u16();
        match status {
            200 => {
                let bytes = response.bytes().await.map_err(network_error)?;
                return serde_json::from_slice(&bytes)
                    .map_err(|_| ExecError::new(text::TRINO_BAD_ANSWER));
            }
            401 | 403 => {
                return Err(ExecError::with_kind(ErrorKind::Auth, text::TRINO_REFUSED));
            }
            502..=504 => tokio::time::sleep(POLL_PAUSE).await,
            _ => return Err(ExecError::new(text::trino_status(status))),
        }
    }
    Err(ExecError::with_kind(
        ErrorKind::Connection,
        text::trino_status(503),
    ))
}

/// The page that a cancel must stop, and a cancel that arrived before it.
#[derive(Default)]
struct Running {
    next: Option<String>,
    cancel: bool,
}

struct TrinoCanceller {
    api: Api,
    running: Mutex<Running>,
}

impl TrinoCanceller {
    fn running(&self) -> std::sync::MutexGuard<'_, Running> {
        self.running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn start(&self) {
        *self.running() = Running::default();
    }

    /// Keeps the next page. Returns true when a cancel arrived before it.
    fn advance(&self, next: Option<&str>) -> bool {
        let mut running = self.running();
        running.next = next.map(str::to_owned);
        running.cancel
    }
}

#[async_trait]
impl Canceller for TrinoCanceller {
    async fn cancel(&self) -> Result<(), String> {
        let next = {
            let mut running = self.running();
            running.cancel = true;
            running.next.clone()
        };
        match next {
            Some(uri) => self.api.cancel(&uri).await,
            // The statement gets its page later, and `run` sends the cancel then.
            None => Ok(()),
        }
    }
}

#[async_trait]
impl Connector for TrinoConnector {
    fn dialect(&self) -> Dialect {
        Dialect::Trino
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            namespace: Namespace::Schema,
            transactions: false,
            data_edit: false,
            ..Capabilities::default()
        }
    }

    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError> {
        let api = Api::new(&self.target)?;
        let session = TrinoSession {
            canceller: Arc::new(TrinoCanceller {
                api: api.clone(),
                running: Mutex::default(),
            }),
            api,
            start_catalog: self.target.database.clone(),
            schema: None,
            read_only: false,
            trace: None,
        };
        if let Err(error) = session.query("SELECT 1").await {
            return Err(if error.kind == ErrorKind::Auth {
                ConnectError::refused_password(text::TRINO_REFUSED)
            } else {
                ConnectError::new(error.message).kind(error.kind)
            });
        }
        Ok(Box::new(session))
    }
}

struct TrinoSession {
    api: Api,
    canceller: Arc<TrinoCanceller>,
    /// The catalog of the connection.
    start_catalog: Option<String>,
    schema: Option<String>,
    read_only: bool,
    trace: Option<TraceContext>,
}

impl TrinoSession {
    async fn read(&self, sql: &str, sink: &mut ResultSink) -> Result<bool, ExecError> {
        check_stop(sink)?;
        let stop = sink.stop_token();
        self.canceller.start();
        let mut page = self
            .api
            .start(
                sql,
                self.start_catalog.as_deref(),
                self.schema.as_deref(),
                Some(&stop),
            )
            .await?;
        let mut has_columns = false;
        let mut row = RowWriter::default();
        let limit = sink.memory_limit();
        loop {
            if self.canceller.advance(page.next_uri.as_deref()) {
                if let Some(uri) = &page.next_uri {
                    let _ = self.api.cancel(uri).await;
                }
                return Err(ExecError::with_kind(
                    ErrorKind::Canceled,
                    text::TRINO_CANCELED,
                ));
            }
            if let Some(error) = page.error.take() {
                return Err(error.into_exec_error());
            }
            if let Some(columns) = page.columns.take().filter(|_| !has_columns) {
                has_columns = true;
                let (names, types) = columns
                    .into_iter()
                    .map(|column| (column.name, column.kind))
                    .unzip();
                sink.set_typed_columns(names, types).await;
            }
            let rows = page.data.take().unwrap_or_default();
            let idle = rows.is_empty();
            let mut size = 0usize;
            for cells in rows {
                for cell in &cells {
                    size = size.saturating_add(push_cell(&mut row, cell));
                }
                if size > limit {
                    if let Some(uri) = &page.next_uri {
                        let _ = self.api.cancel(uri).await;
                    }
                    return Err(ExecError::with_kind(
                        ErrorKind::Resource,
                        text::answer_too_large("Trino", limit),
                    ));
                }
                if sink.push(row.finish()).await != Flow::Continue {
                    if let Some(uri) = &page.next_uri {
                        let _ = self.api.cancel(uri).await;
                    }
                    return Ok(has_columns);
                }
            }
            let Some(uri) = page.next_uri.take() else {
                return Ok(has_columns);
            };
            check_stop(sink)?;
            if idle {
                tokio::time::sleep(POLL_PAUSE).await;
            }
            page = self.api.next(&uri, Some(&stop)).await?;
        }
    }

    /// Runs a catalog read and returns its cells as text.
    async fn query(&self, sql: &str) -> Result<Vec<Vec<Option<String>>>, ExecError> {
        let mut page = self
            .api
            .start(sql, self.start_catalog.as_deref(), None, None)
            .await?;
        let mut rows = Vec::new();
        loop {
            if let Some(error) = page.error.take() {
                return Err(error.into_exec_error());
            }
            for cells in page.data.take().unwrap_or_default() {
                rows.push(cells.iter().map(cell_text).collect());
            }
            let Some(uri) = page.next_uri.take() else {
                return Ok(rows);
            };
            page = self.api.next(&uri, None).await?;
        }
    }

    async fn observed(&self, sql: &str) -> Result<Vec<Vec<Option<String>>>, ExecError> {
        trace::observe(self.trace.clone(), sql, self.query(sql)).await
    }

    fn catalog(&self) -> Result<&str, ExecError> {
        self.start_catalog
            .as_deref()
            .ok_or_else(|| ExecError::with_kind(ErrorKind::Unsupported, text::TRINO_NO_CATALOG))
    }
}

/// Writes a cell into the row. Returns its size in bytes.
fn push_cell(row: &mut RowWriter, cell: &Json) -> usize {
    match cell {
        Json::Null => {
            row.push(Value::Null);
            0
        }
        Json::String(text) => {
            row.push(Value::Text(text));
            text.len()
        }
        Json::Number(number) => {
            let text = number.to_string();
            row.push(Value::Number(&text));
            text.len()
        }
        other => {
            let text = other.to_string();
            row.push(Value::Text(&text));
            text.len()
        }
    }
}

fn cell_text(cell: &Json) -> Option<String> {
    match cell {
        Json::Null => None,
        Json::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
    }
}

#[async_trait]
impl Session for TrinoSession {
    fn set_trace_context(&mut self, trace: Option<TraceContext>) {
        self.trace = trace;
    }

    fn canceller(&self) -> Arc<dyn Canceller> {
        trace::canceller(self.canceller.clone(), &self.trace)
    }

    async fn apply_context(&mut self, context: &SessionContext) -> Result<(), ExecError> {
        self.read_only = context.read_only;
        self.schema.clone_from(&context.schema);
        Ok(())
    }

    async fn run(&mut self, sql: &str, mut sink: ResultSink) -> Result<StatementEnd, ExecError> {
        if self.read_only && changes_state(sql, Dialect::Trino) {
            return Err(ExecError::with_kind(
                ErrorKind::Permission,
                text::TRINO_READ_ONLY,
            ));
        }
        let read = trace::observe(self.trace.clone(), sql, self.read(sql, &mut sink)).await;
        let (rows, limit) = sink.finish().await;
        read.map(|has_columns| StatementEnd {
            rows,
            has_columns,
            changed: None,
            limit,
        })
    }

    async fn reset(&mut self) -> ResetOutcome {
        self.schema = None;
        self.read_only = false;
        ResetOutcome::Clean
    }
}

fn relation(name: String, kind: Option<&str>) -> Relation {
    Relation {
        name,
        kind: if kind.is_some_and(|kind| kind.contains("VIEW")) {
            RelationKind::View
        } else {
            RelationKind::Table
        },
        columns: Columns::NotLoaded,
        foreign_keys: Vec::new(),
        referencing: Vec::new(),
        notes: Vec::new(),
        comment: None,
    }
}

#[async_trait]
impl CatalogRead for TrinoSession {
    async fn read_catalog(&mut self) -> Result<Catalog, ExecError> {
        let catalog = self.catalog()?.to_owned();
        let catalog = quote_identifier(&catalog, Dialect::Trino);
        let literal = |name: &str| quote_literal(name, Dialect::Trino);
        let mut schemas: Vec<Schema> = self
            .observed(&format!(
                "SELECT schema_name FROM {catalog}.{INFORMATION_SCHEMA}.schemata \
                 WHERE schema_name <> {} ORDER BY schema_name",
                literal(INFORMATION_SCHEMA)
            ))
            .await?
            .into_iter()
            .filter_map(|row| row.into_iter().next().flatten())
            .map(|name| Schema {
                name,
                ..Schema::default()
            })
            .collect();
        let rows = self
            .observed(&format!(
                "SELECT table_schema, table_name, table_type \
                 FROM {catalog}.{INFORMATION_SCHEMA}.tables \
                 WHERE table_schema <> {} ORDER BY table_schema, table_name",
                literal(INFORMATION_SCHEMA)
            ))
            .await?;
        for row in rows {
            let [Some(schema), Some(name), kind] = <[Option<String>; 3]>::try_from(row)
                .map_err(|_| ExecError::new(text::TRINO_BAD_ANSWER))?
            else {
                continue;
            };
            if let Some(found) = schemas.iter_mut().find(|found| found.name == schema) {
                found.relations.push(relation(name, kind.as_deref()));
            }
        }
        Ok(Catalog {
            schemas,
            current_schema: self.schema.clone(),
        })
    }

    async fn read_columns(
        &mut self,
        schema: &str,
        relation: &str,
    ) -> Result<Vec<String>, ExecError> {
        let catalog = self.catalog()?.to_owned();
        let catalog = quote_identifier(&catalog, Dialect::Trino);
        let literal = |name: &str| quote_literal(name, Dialect::Trino);
        let rows = self
            .observed(&format!(
                "SELECT column_name FROM {catalog}.{INFORMATION_SCHEMA}.columns \
                 WHERE table_schema = {} AND table_name = {} ORDER BY ordinal_position",
                literal(schema),
                literal(relation)
            ))
            .await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| row.into_iter().next().flatten())
            .collect())
    }
}
