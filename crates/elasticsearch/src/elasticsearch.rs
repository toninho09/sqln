//! Elasticsearch and OpenSearch connector over the REST API. A session holds no server
//! state: each statement is one request, or the pages of one SQL answer. The server has
//! no transactions.

mod api;
pub mod convert;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde::Deserialize;
use tokio_util::sync::CancellationToken;

use self::api::{Answer, Api, server_error};
use self::convert::{Cell, Table, mapping_fields};
use crate::catalog::{Catalog, Columns, Relation, RelationKind, Schema};
use crate::connector::target::NetworkTarget;
use crate::connector::{
    Canceller, Capabilities, CatalogRead, ConnectError, Connector, ErrorKind, ExecError, Namespace,
    ResetOutcome, Session, SessionContext, StatementEnd, TransactionCommand, TransactionState,
    check_stop,
};
use crate::grid::{RowWriter, Value};
use crate::sink::{Flow, ResultSink};
use crate::sql::Dialect;
use crate::sql::parameters::{Kind, Parameter};
use crate::text;
use crate::trace::{self, TraceContext};
use sqln_rest_lang::elasticsearch::{
    Body, CATALOG_SCHEMA, Method, Request, Statement, encode, is_read, is_read_request,
    json_string, parse,
};

/// A call of the canceller that gets no answer in this time closes the connection.
const CANCEL_LIMIT: Duration = Duration::from_secs(5);
/// The rows of one page of an SQL answer.
const FETCH_SIZE: usize = 1000;
/// The oldest versions that SQLN supports.
const MIN_ELASTICSEARCH: u32 = 8;
const MIN_OPENSEARCH: u32 = 2;

/// The product of the server, which chooses the SQL endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Distribution {
    Elasticsearch,
    OpenSearch,
}

impl Distribution {
    fn name(self) -> &'static str {
        match self {
            Self::Elasticsearch => "Elasticsearch",
            Self::OpenSearch => "OpenSearch",
        }
    }

    fn sql_path(self) -> &'static str {
        match self {
            Self::Elasticsearch => "/_sql?format=json",
            Self::OpenSearch => "/_plugins/_sql?format=jdbc",
        }
    }

    fn close_path(self) -> &'static str {
        match self {
            Self::Elasticsearch => "/_sql/close",
            Self::OpenSearch => "/_plugins/_sql/close",
        }
    }
}

#[derive(Deserialize)]
struct Version {
    number: String,
    #[serde(default)]
    distribution: Option<String>,
}

#[derive(Deserialize)]
struct Info {
    version: Version,
}

/// Reads the answer of `GET /`: the product, and a note when its version is too old.
pub fn server_info(body: &[u8]) -> Option<(Distribution, Option<String>)> {
    let info: Info = serde_json::from_slice(body).ok()?;
    let distribution = if info.version.distribution.as_deref() == Some("opensearch") {
        Distribution::OpenSearch
    } else {
        Distribution::Elasticsearch
    };
    let major: u32 = info
        .version
        .number
        .split('.')
        .next()
        .and_then(|major| major.parse().ok())
        .unwrap_or(0);
    let minimum = match distribution {
        Distribution::Elasticsearch => MIN_ELASTICSEARCH,
        Distribution::OpenSearch => MIN_OPENSEARCH,
    };
    let note = (major < minimum)
        .then(|| text::elastic_old_version(distribution.name(), &info.version.number));
    Some((distribution, note))
}

pub struct ElasticConnector {
    target: NetworkTarget,
    /// True after a session showed the note of an old version.
    warned: AtomicBool,
}

impl ElasticConnector {
    pub fn new(target: NetworkTarget) -> Self {
        Self {
            target,
            warned: AtomicBool::new(false),
        }
    }
}

#[async_trait]
impl Connector for ElasticConnector {
    fn dialect(&self) -> Dialect {
        Dialect::Elasticsearch
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            namespace: Namespace::None,
            transactions: false,
            table_filters: true,
            data_edit: false,
            parameters: true,
            single_session: false,
        }
    }

    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError> {
        let api = Api::new(&self.target)?;
        let answer = api
            .send(Method::Get, "/", None, None, 1024 * 1024)
            .await
            .map_err(|error| ConnectError::new(error.message).kind(error.kind))?;
        let (distribution, note) = match answer.status {
            401 => return Err(ConnectError::refused_password(text::ELASTIC_REFUSED)),
            // An account without the `monitor` privilege cannot read `GET /`, but it can
            // still read its indices. The SQL endpoint of OpenSearch tells the product.
            403 => {
                let distribution = probe_opensearch(&api).await;
                let note = match distribution {
                    Distribution::OpenSearch => text::ELASTIC_NO_VERSION_OPENSEARCH,
                    Distribution::Elasticsearch => text::ELASTIC_NO_VERSION,
                };
                (distribution, Some(note.to_owned()))
            }
            _ if answer.is_success() => server_info(&answer.body)
                .ok_or_else(|| ConnectError::new(text::ELASTIC_BAD_ANSWER))?,
            status => {
                let error = server_error(status, &answer.body);
                return Err(ConnectError::new(error.message).kind(error.kind));
            }
        };
        let note = note.filter(|_| !self.warned.swap(true, Ordering::Relaxed));
        Ok(Box::new(ElasticSession {
            canceller: Arc::new(ElasticCanceller {
                api: api.clone(),
                running: Mutex::default(),
            }),
            api,
            distribution,
            note,
            read_only: false,
            rejected: Vec::new(),
            trace: None,
        }))
    }
}

/// Asks the SQL endpoint of OpenSearch for `SELECT 1`. Only OpenSearch answers it with
/// success: Elasticsearch refuses `_plugins` as an index name. Any other answer keeps the
/// endpoint of Elasticsearch.
async fn probe_opensearch(api: &Api) -> Distribution {
    let body = Body {
        text: r#"{"query":"SELECT 1"}"#.to_owned(),
        ndjson: false,
    };
    let answer = api
        .send(
            Method::Post,
            Distribution::OpenSearch.sql_path(),
            Some(&body),
            None,
            1024 * 1024,
        )
        .await;
    if answer.is_ok_and(|answer| answer.is_success()) {
        Distribution::OpenSearch
    } else {
        Distribution::Elasticsearch
    }
}

/// The request in progress: its opaque id, and the token that ends its wait.
#[derive(Clone)]
struct Running {
    opaque: String,
    token: CancellationToken,
}

/// Stops the request in progress: it cancels the task of the request on the server. A
/// server that refuses the task list or the cancel gets a closed connection instead.
struct ElasticCanceller {
    api: Api,
    running: Mutex<Option<Running>>,
}

impl ElasticCanceller {
    fn running(&self) -> std::sync::MutexGuard<'_, Option<Running>> {
        self.running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[async_trait]
impl Canceller for ElasticCanceller {
    async fn cancel(&self) -> Result<(), String> {
        let Some(running) = self.running().clone() else {
            return Ok(());
        };
        let cancelled =
            tokio::time::timeout(CANCEL_LIMIT, self.api.cancel_tasks(&running.opaque)).await;
        if !matches!(cancelled, Ok(Ok(true))) {
            running.token.cancel();
        }
        Ok(())
    }
}

struct ElasticSession {
    api: Api,
    canceller: Arc<ElasticCanceller>,
    distribution: Distribution,
    /// The note of an old version, which the first statement shows.
    note: Option<String>,
    read_only: bool,
    /// The documents of the last `_bulk` that the server refused.
    rejected: Vec<(usize, String)>,
    trace: Option<TraceContext>,
}

/// Writes the rows of a grid. It returns false when the grid takes no more rows.
async fn push_rows(sink: &mut ResultSink, rows: &[Vec<Cell>]) -> bool {
    let mut writer = RowWriter::default();
    for row in rows {
        for cell in row {
            writer.push(match cell {
                Cell::Null => Value::Null,
                Cell::Text(text) => Value::Text(text),
                Cell::Number(text) => Value::Number(text),
            });
        }
        if sink.push(writer.finish()).await != Flow::Continue {
            return false;
        }
    }
    true
}

async fn push_table(sink: &mut ResultSink, table: &Table) {
    sink.set_columns(table.columns.clone()).await;
    // The notes are about the whole answer, also when the grid takes only a part of it.
    push_rows(sink, &table.rows).await;
    sink.notices(table.notes.clone(), 0).await;
}

/// Writes a parameter as a value of the `params` list of Elasticsearch SQL.
fn elastic_parameter(parameter: &Parameter) -> String {
    match parameter.kind {
        Kind::Text => json_string(&parameter.value),
        Kind::Number | Kind::Boolean => parameter.value.clone(),
        Kind::Null => "null".to_owned(),
    }
}

/// Writes a parameter as an item of the `parameters` list of OpenSearch SQL.
fn opensearch_parameter(parameter: &Parameter) -> String {
    let (kind, value) = match parameter.kind {
        Kind::Text => ("string", json_string(&parameter.value)),
        Kind::Number if parameter.value.contains(['.', 'e', 'E']) => {
            ("double", parameter.value.clone())
        }
        Kind::Number => ("long", parameter.value.clone()),
        Kind::Boolean => ("boolean", parameter.value.clone()),
        Kind::Null => ("null", "null".to_owned()),
    };
    format!("{{\"type\":\"{kind}\",\"value\":{value}}}")
}

/// Writes the body that reads the next page of a cursor or closes the cursor.
fn cursor_body(cursor: &str) -> Body {
    Body {
        text: format!("{{\"cursor\":{}}}", json_string(cursor)),
        ndjson: false,
    }
}

/// Returns true for an SQL error that the page size causes on OpenSearch, where only
/// the old engine pages an answer.
fn refuses_pages(error: &ExecError) -> bool {
    let message = error.message.to_ascii_lowercase();
    message.contains("fetch_size") || message.contains("cursor") || message.contains("pagination")
}

impl ElasticSession {
    /// Sends a request of a statement. Stop can cancel it until its answer arrives.
    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<&Body>,
        limit: usize,
    ) -> Result<Answer, ExecError> {
        let running = Running {
            opaque: format!("sqln-{}", uuid::Uuid::new_v4()),
            token: CancellationToken::new(),
        };
        *self.canceller.running() = Some(running.clone());
        let answer = tokio::select! {
            answer = self.api.send(method, path, body, Some(&running.opaque), limit) => Some(answer),
            () = running.token.cancelled() => None,
        };
        *self.canceller.running() = None;
        answer.unwrap_or_else(|| {
            Err(ExecError::with_kind(
                ErrorKind::Canceled,
                text::ELASTIC_CANCEL_CLOSED,
            ))
        })
    }

    /// Sends a request of a statement and returns the body of a success.
    async fn send_ok(
        &self,
        method: Method,
        path: &str,
        body: Option<&Body>,
        limit: usize,
    ) -> Result<Vec<u8>, ExecError> {
        let answer = self.send(method, path, body, limit).await?;
        if answer.is_success() {
            Ok(answer.body)
        } else {
            Err(server_error(answer.status, &answer.body))
        }
    }

    /// Runs an internal read, which the command history shows as a hidden record.
    async fn internal(&self, path: &str) -> Result<Vec<u8>, ExecError> {
        let command = format!("GET {path}");
        trace::observe(
            self.trace.clone(),
            command,
            self.api.read(Method::Get, path, None),
        )
        .await
    }

    async fn rest(
        &mut self,
        request: &Request,
        sink: &mut ResultSink,
    ) -> Result<Option<u64>, ExecError> {
        let answer = self
            .send(
                request.method,
                &request.path,
                request.body.as_ref(),
                sink.memory_limit(),
            )
            .await?;
        if !answer.is_success() && request.method != Method::Head {
            return Err(server_error(answer.status, &answer.body));
        }
        let table = convert::response(request, answer.status, &answer.body);
        if let Some(cursor) = &table.cursor {
            self.close_cursor(cursor).await;
        }
        push_table(sink, &table).await;
        self.rejected = table.rejected;
        Ok(table.changed)
    }

    /// Closes a cursor. The answer is not needed: a failed close leaves the cursor until
    /// its time limit on the server.
    async fn close_cursor(&self, cursor: &str) {
        let _ = self
            .api
            .read(
                Method::Post,
                self.distribution.close_path(),
                Some(&cursor_body(cursor)),
            )
            .await;
    }

    /// Writes the body of an SQL request.
    fn sql_body(&self, sql: &str, parameters: &[Parameter], pages: bool) -> Body {
        let mut text = format!("{{\"query\":{}", json_string(sql));
        if pages {
            text.push_str(&format!(",\"fetch_size\":{FETCH_SIZE}"));
        }
        if !parameters.is_empty() {
            let (name, values): (&str, Vec<String>) = match self.distribution {
                Distribution::Elasticsearch => {
                    ("params", parameters.iter().map(elastic_parameter).collect())
                }
                Distribution::OpenSearch => (
                    "parameters",
                    parameters.iter().map(opensearch_parameter).collect(),
                ),
            };
            text.push_str(&format!(",\"{name}\":[{}]", values.join(",")));
        }
        text.push('}');
        Body {
            text,
            ndjson: false,
        }
    }

    /// Runs an SQL statement and reads its pages until the end or the row cap. A cursor
    /// that stays open at the cap or after a failed page gets a close request.
    async fn sql(
        &mut self,
        sql: &str,
        parameters: &[Parameter],
        sink: &mut ResultSink,
    ) -> Result<Option<u64>, ExecError> {
        let path = self.distribution.sql_path();
        let limit = sink.memory_limit();
        let first = self
            .send_ok(
                Method::Post,
                path,
                Some(&self.sql_body(sql, parameters, true)),
                limit,
            )
            .await;
        let body = match first {
            Err(error)
                if self.distribution == Distribution::OpenSearch && refuses_pages(&error) =>
            {
                let body = self.sql_body(sql, parameters, false);
                self.send_ok(Method::Post, path, Some(&body), limit).await?
            }
            other => other?,
        };
        let mut page =
            convert::sql_page(&body).ok_or_else(|| ExecError::new(text::ELASTIC_BAD_ANSWER))?;
        sink.set_columns(page.columns().unwrap_or_default()).await;
        loop {
            let rows = page.take_rows();
            let more = push_rows(sink, &rows).await;
            let Some(cursor) = page.cursor.take() else {
                break;
            };
            if !more {
                self.close_cursor(&cursor).await;
                break;
            }
            let next = cursor_body(&cursor);
            let body = match self.send_ok(Method::Post, path, Some(&next), limit).await {
                Ok(body) => body,
                Err(error) => {
                    // A failed page leaves the cursor open on the server until it expires.
                    self.close_cursor(&cursor).await;
                    return Err(error);
                }
            };
            page =
                convert::sql_page(&body).ok_or_else(|| ExecError::new(text::ELASTIC_BAD_ANSWER))?;
        }
        Ok(None)
    }

    async fn execute(
        &mut self,
        text: &str,
        parameters: &[Parameter],
        sink: &mut ResultSink,
    ) -> Result<Option<u64>, ExecError> {
        self.rejected.clear();
        let statement = parse(text).map_err(|error| {
            ExecError::with_kind(ErrorKind::Syntax, error.message).at(Some(error.offset))
        })?;
        if self.read_only && !is_read(&statement) {
            return Err(ExecError::with_kind(
                ErrorKind::Permission,
                text::ELASTIC_READ_ONLY,
            ));
        }
        if let Some(note) = self.note.take() {
            sink.notices(vec![note], 0).await;
        }
        check_stop(sink)?;
        match statement {
            Statement::Rest(_) if !parameters.is_empty() => Err(ExecError::with_kind(
                ErrorKind::Unsupported,
                text::ELASTIC_PARAMETERS_REST,
            )),
            Statement::Rest(request) => {
                let result = self.rest(&request, sink).await;
                if !is_read_request(&request)
                    && let Err(error) = &result
                    && matches!(error.kind, ErrorKind::Canceled | ErrorKind::Timeout)
                {
                    sink.notices(vec![text::WRITE_STOPPED.to_owned()], 0).await;
                }
                result
            }
            Statement::Sql(sql) => self.sql(&sql, parameters, sink).await,
        }
    }

    async fn finish(
        &mut self,
        text: &str,
        parameters: &[Parameter],
        mut sink: ResultSink,
    ) -> Result<StatementEnd, ExecError> {
        let command = crate::sql::parameters::command(text, parameters);
        let read = trace::observe(
            self.trace.clone(),
            command,
            self.execute(text, parameters, &mut sink),
        )
        .await;
        let (rows, limit) = sink.finish().await;
        read.map(|changed| StatementEnd {
            rows,
            has_columns: true,
            changed,
            limit,
        })
    }
}

#[derive(Deserialize)]
struct IndexRow {
    index: String,
}

#[derive(Deserialize)]
struct AliasRow {
    alias: String,
}

#[derive(Deserialize)]
struct DataStream {
    name: String,
    #[serde(default)]
    hidden: bool,
}

#[derive(Deserialize)]
struct DataStreams {
    data_streams: Vec<DataStream>,
}

fn relation(name: String, kind: RelationKind) -> Relation {
    Relation {
        name,
        kind,
        columns: Columns::NotLoaded,
        foreign_keys: Vec::new(),
        referencing: Vec::new(),
        notes: Vec::new(),
    }
}

/// Returns true for a name that the explorer hides: a hidden or system index, and the
/// backing index of a data stream, start with a dot.
fn is_hidden(name: &str) -> bool {
    name.starts_with('.')
}

#[async_trait]
impl Session for ElasticSession {
    fn set_trace_context(&mut self, trace: Option<TraceContext>) {
        self.trace = trace;
    }

    fn canceller(&self) -> Arc<dyn Canceller> {
        trace::canceller(self.canceller.clone(), &self.trace)
    }

    async fn apply_context(&mut self, context: &SessionContext) -> Result<(), ExecError> {
        self.read_only = context.read_only;
        Ok(())
    }

    async fn run(&mut self, sql: &str, sink: ResultSink) -> Result<StatementEnd, ExecError> {
        self.finish(sql, &[], sink).await
    }

    async fn run_parameters(
        &mut self,
        sql: &str,
        parameters: &[Parameter],
        sink: ResultSink,
    ) -> Result<StatementEnd, ExecError> {
        self.finish(sql, parameters, sink).await
    }

    fn take_rejected(&mut self) -> Vec<(usize, String)> {
        std::mem::take(&mut self.rejected)
    }

    async fn transaction_state(&mut self) -> TransactionState {
        TransactionState::None
    }

    async fn control(&mut self, _: TransactionCommand) -> Result<(), ExecError> {
        Err(ExecError::with_kind(
            ErrorKind::Unsupported,
            text::ELASTIC_NO_TRANSACTIONS,
        ))
    }

    async fn reset(&mut self) -> ResetOutcome {
        self.read_only = false;
        self.rejected.clear();
        ResetOutcome::Clean
    }
}

#[async_trait]
impl CatalogRead for ElasticSession {
    async fn read_catalog(&mut self) -> Result<Catalog, ExecError> {
        let bad = |_| ExecError::new(text::ELASTIC_BAD_ANSWER);
        let body = self
            .internal("/_cat/indices?format=json&h=index&s=index&expand_wildcards=open")
            .await?;
        let indices: Vec<IndexRow> = serde_json::from_slice(&body).map_err(bad)?;
        let body = self.internal("/_cat/aliases?format=json&h=alias").await?;
        let aliases: Vec<AliasRow> = serde_json::from_slice(&body).map_err(bad)?;
        // A server without data streams answers with an error, and the list stays empty.
        // OpenSearch refuses `expand_wildcards` here, so the hidden streams go away below.
        let streams = match self.internal("/_data_stream").await {
            Ok(body) => serde_json::from_slice::<DataStreams>(&body)
                .map(|streams| streams.data_streams)
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        let mut relations: Vec<Relation> = indices
            .into_iter()
            .map(|row| relation(row.index, RelationKind::Table))
            .chain(
                aliases
                    .into_iter()
                    .map(|row| relation(row.alias, RelationKind::View)),
            )
            .chain(
                streams
                    .into_iter()
                    .filter(|stream| !stream.hidden)
                    .map(|stream| relation(stream.name, RelationKind::View)),
            )
            .filter(|relation| !is_hidden(&relation.name))
            .collect();
        relations.sort_by(|left, right| left.name.cmp(&right.name));
        relations.dedup_by(|left, right| left.name == right.name);
        Ok(Catalog {
            schemas: vec![Schema {
                name: CATALOG_SCHEMA.to_owned(),
                relations,
                ..Schema::default()
            }],
            current_schema: Some(CATALOG_SCHEMA.to_owned()),
        })
    }

    async fn read_schema_names(&mut self) -> Result<Vec<String>, ExecError> {
        Ok(vec![CATALOG_SCHEMA.to_owned()])
    }

    async fn read_columns(&mut self, _: &str, relation: &str) -> Result<Vec<String>, ExecError> {
        let body = self
            .internal(&format!("/{}/_mapping", encode(relation)))
            .await?;
        let fields =
            mapping_fields(&body).ok_or_else(|| ExecError::new(text::ELASTIC_BAD_ANSWER))?;
        let mut names: Vec<String> = Vec::new();
        for field in fields {
            if !names.contains(&field.name) {
                names.push(field.name);
            }
        }
        Ok(names)
    }
}
