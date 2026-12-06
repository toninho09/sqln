//! The connector of Prometheus: PromQL over the HTTP API, and the requests of the API
//! as statements. Do not write a request or its answer in a log.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde_json::Value;
use sqln_core::message::MessageLevel;
use tokio_util::sync::CancellationToken;

use crate::catalog::{Catalog, ColumnNote, Columns, Relation, RelationKind, Schema};
use crate::connector::check_stop;
use crate::connector::target::NetworkTarget;
use crate::connector::{
    Canceller, Capabilities, ConnectError, Connector, ErrorKind, ExecError, Namespace,
    ResetOutcome, Session, SessionContext, StatementEnd, TransactionCommand, TransactionState,
};
use crate::grid::{RowWriter, Value as CellValue};
use crate::sink::{Flow, ResultSink};
use crate::sql::Dialect;
use crate::sql::elasticsearch::{Method, Request, Statement, encode};
use crate::sql::parameters::Parameter;
use crate::sql::prometheus::{
    ALERTS, LABELS, METRICS, RULES, TARGETS, is_read_request, parse_statement, parse_window, window,
};
use crate::text;
use crate::trace::{self, TraceContext};

mod api;
pub mod convert;
mod decode;

use api::{Answer, Api, Body, Data};
use convert::{Cell, Grid, List};
use window::Window;

pub struct PrometheusConnector {
    pub target: NetworkTarget,
}

impl PrometheusConnector {
    pub fn new(target: NetworkTarget) -> Self {
        Self { target }
    }
}

#[async_trait]
impl Connector for PrometheusConnector {
    fn dialect(&self) -> Dialect {
        Dialect::Prometheus
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            namespace: Namespace::None,
            transactions: false,
            table_filters: false,
            data_edit: false,
            parameters: false,
            single_session: false,
        }
    }

    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError> {
        let api = Api::new(&self.target)?;
        let answer = api
            .send(Method::Get, "/api/v1/status/buildinfo", None, 64 * 1024)
            .await
            .map_err(|error| ConnectError::new(error.message).kind(error.kind))?;
        let note = match answer.status {
            401 => return Err(ConnectError::refused_password(text::PROMETHEUS_REFUSED)),
            // An account without the right to read the build information can still
            // read its metrics. The console shows the note one time.
            403 => Some(text::PROMETHEUS_NO_VERSION.to_owned()),
            _ if answer.is_success() => {
                let data = answer.data().map_err(|error| {
                    if error.kind == ErrorKind::Resource {
                        ConnectError::new(error.message).kind(error.kind)
                    } else {
                        ConnectError::new(text::PROMETHEUS_NOT_SERVER)
                    }
                })?;
                if !data
                    .value
                    .get("version")
                    .and_then(Value::as_str)
                    .is_some_and(|version| !version.is_empty())
                {
                    return Err(ConnectError::new(text::PROMETHEUS_NOT_SERVER));
                }
                None
            }
            _ => {
                let error = answer.error();
                return Err(ConnectError::new(error.message).kind(error.kind));
            }
        };
        Ok(Box::new(PrometheusSession {
            api,
            canceller: Arc::new(PrometheusCanceller {
                running: Mutex::new(None),
            }),
            note,
            read_only: false,
            trace: None,
        }))
    }
}

/// Stops the request in progress. Prometheus has no request to cancel a query, so the
/// stop closes the connection, and the server stops the query when it writes.
struct PrometheusCanceller {
    /// The token of the request in progress.
    running: Mutex<Option<CancellationToken>>,
}

impl PrometheusCanceller {
    fn running(&self) -> std::sync::MutexGuard<'_, Option<CancellationToken>> {
        self.running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[async_trait]
impl Canceller for PrometheusCanceller {
    async fn cancel(&self) -> Result<(), String> {
        if let Some(token) = self.running().as_ref() {
            token.cancel();
        }
        Ok(())
    }
}

struct PrometheusSession {
    api: Api,
    canceller: Arc<PrometheusCanceller>,
    /// The note about the version, which the first statement shows.
    note: Option<String>,
    read_only: bool,
    trace: Option<TraceContext>,
}

async fn push_grid(sink: &mut ResultSink, grid: Grid<'_>) -> Result<(), ExecError> {
    sink.set_columns(grid.columns).await;
    let mut writer = RowWriter::default();
    for row in grid.rows {
        check_stop(sink)?;
        for cell in &row {
            writer.push(match cell {
                Cell::Null => CellValue::Null,
                Cell::Text(text) => CellValue::Text(text),
                Cell::Number(text) => CellValue::Number(text),
            });
        }
        if sink.push(writer.finish()).await != Flow::Continue {
            break;
        }
    }
    Ok(())
}

async fn report(data: Data, sink: &mut ResultSink) -> Value {
    for text in data.warnings {
        sink.notice(MessageLevel::Warning, text).await;
    }
    for text in data.infos {
        sink.notice(MessageLevel::Info, text).await;
    }
    data.value
}

/// The strings of a list answer, such as the names of the metrics.
fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(ToOwned::to_owned)
        .collect()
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

fn schema(name: &str, relations: Vec<Relation>) -> Schema {
    Schema {
        name: name.to_owned(),
        relations,
        ..Schema::default()
    }
}

impl PrometheusSession {
    /// Sends a request of a statement. Stop ends the wait and closes the connection.
    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<&Body>,
        limit: usize,
    ) -> Result<Answer, ExecError> {
        let running = CancellationToken::new();
        *self.canceller.running() = Some(running.clone());
        let answer = tokio::select! {
            answer = self.api.send(method, path, body, limit) => answer,
            () = running.cancelled() => Err(ExecError::with_kind(
                ErrorKind::Canceled,
                text::PROMETHEUS_CANCEL_CLOSED,
            )),
        };
        *self.canceller.running() = None;
        answer
    }

    /// Reads the `data` of an internal request, which the command history shows as a
    /// hidden record.
    async fn data(&self, path: &str) -> Result<Value, ExecError> {
        trace::observe(
            self.trace.clone(),
            format!("GET {path}"),
            self.api.read(path),
        )
        .await
    }

    /// Runs a PromQL expression with its window, and writes its samples.
    async fn promql(
        &self,
        expression: &str,
        window: Option<Window>,
        sink: &mut ResultSink,
    ) -> Result<Option<u64>, ExecError> {
        let (path, body) = match window {
            None => ("/api/v1/query", Body::form(&[("query", expression)])),
            Some(Window::At(time)) => {
                let time = window::rfc3339(time);
                (
                    "/api/v1/query",
                    Body::form(&[("query", expression), ("time", time.as_str())]),
                )
            }
            Some(Window::Range { start, end, step }) => {
                let start = window::rfc3339(start);
                let end = window::rfc3339(end);
                let step = window::duration_text(step);
                (
                    "/api/v1/query_range",
                    Body::form(&[
                        ("query", expression),
                        ("start", start.as_str()),
                        ("end", end.as_str()),
                        ("step", step.as_str()),
                    ]),
                )
            }
        };
        let answer = self
            .send(Method::Post, path, Some(&body), sink.memory_limit())
            .await?;
        let data = answer.data()?;
        drop(answer);
        let data = report(data, sink).await;
        push_grid(sink, convert::query(&data)?).await?;
        Ok(None)
    }

    /// Runs a request of the API as a statement, and writes its answer.
    async fn rest(
        &self,
        request: &Request,
        sink: &mut ResultSink,
    ) -> Result<Option<u64>, ExecError> {
        let body = request.body.as_ref().map(|body| Body::rest(&body.text));
        let answer = self
            .send(
                request.method,
                &request.path,
                body.as_ref(),
                sink.memory_limit(),
            )
            .await?;
        match answer.envelope()? {
            Some(data) => {
                drop(answer);
                let data = report(data, sink).await;
                let item = convert::item_of(&request.path);
                let grid = if convert::is_query(&request.path) && data.get("resultType").is_some() {
                    convert::query(&data)?
                } else {
                    convert::rest(
                        &data,
                        item.as_ref().map(|(list, name)| (*list, name.as_str())),
                        || check_stop(sink),
                    )?
                };
                push_grid(sink, grid).await?;
            }
            None => {
                push_grid(sink, convert::whole(answer.into_text()?)).await?;
            }
        }
        Ok(None)
    }

    async fn execute(
        &mut self,
        text: &str,
        parameters: &[Parameter],
        sink: &mut ResultSink,
    ) -> Result<Option<u64>, ExecError> {
        let statement = parse_statement(text).map_err(|error| {
            ExecError::with_kind(ErrorKind::Syntax, error.message).at(Some(error.offset))
        })?;
        if let Statement::Rest(request) = &statement
            && self.read_only
            && !is_read_request(request)
        {
            return Err(ExecError::with_kind(
                ErrorKind::Permission,
                text::PROMETHEUS_READ_ONLY,
            ));
        }
        if let Some(note) = self.note.take() {
            sink.notices(vec![note], 0).await;
        }
        check_stop(sink)?;
        if !parameters.is_empty() {
            return Err(ExecError::with_kind(
                ErrorKind::Unsupported,
                text::PROMETHEUS_NO_PARAMETERS,
            ));
        }
        match statement {
            Statement::Rest(request) => self.rest(&request, sink).await,
            Statement::Sql(expression) => {
                let (expression, window) = parse_window(&expression)
                    .map_err(|message| ExecError::with_kind(ErrorKind::Syntax, message))?;
                self.promql(&expression, window, sink).await
            }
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

    /// Reads the fields of one item of a list: the columns of its rows, with the first
    /// value of each column as the note of the column.
    async fn fields(
        &self,
        path: &str,
        list: List,
        item: &str,
    ) -> Result<(Vec<String>, Vec<ColumnNote>), ExecError> {
        let data = self.data(path).await?;
        let Grid { columns, rows } = convert::rest(&data, Some((list, item)), || Ok(()))?;
        let mut rows = rows.peekable();
        if rows.peek().is_none() {
            return Err(ExecError::with_kind(
                ErrorKind::Syntax,
                text::PROMETHEUS_ITEM_NOT_FOUND,
            ));
        }
        let mut notes = vec![
            ColumnNote {
                detail: String::new(),
                values: Vec::new()
            };
            columns.len()
        ];
        for row in rows {
            for (note, cell) in notes.iter_mut().zip(row) {
                if note.detail.is_empty() {
                    note.detail.push_str(cell.as_str());
                }
            }
            if notes.iter().all(|note| !note.detail.is_empty()) {
                break;
            }
        }
        Ok((columns, notes))
    }
}

#[async_trait]
impl Session for PrometheusSession {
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

    async fn transaction_state(&mut self) -> TransactionState {
        TransactionState::None
    }

    async fn control(&mut self, _: TransactionCommand) -> Result<(), ExecError> {
        Err(ExecError::with_kind(
            ErrorKind::Unsupported,
            text::PROMETHEUS_NO_TRANSACTIONS,
        ))
    }

    async fn reset(&mut self) -> ResetOutcome {
        self.read_only = false;
        ResetOutcome::Clean
    }

    async fn read_catalog(&mut self) -> Result<Catalog, ExecError> {
        let metrics = strings(&self.data("/api/v1/label/__name__/values").await?)
            .into_iter()
            .map(|name| relation(name, RelationKind::Table))
            .collect();
        // The other lists stay empty when the account cannot read them.
        let mut lists = Vec::new();
        for (schema_name, path, list) in [
            (TARGETS, "/api/v1/targets?state=any", List::Targets),
            (RULES, "/api/v1/rules", List::Rules),
            (ALERTS, "/api/v1/alerts", List::Alerts),
        ] {
            let relations = match self.data(path).await {
                Ok(data) => convert::items(&data, list)
                    .map(|(name, item)| {
                        let kind = if list == List::Rules
                            && item.fields.get("type").and_then(Value::as_str) == Some("recording")
                        {
                            RelationKind::Table
                        } else {
                            RelationKind::View
                        };
                        relation(name, kind)
                    })
                    .collect(),
                Err(_) => Vec::new(),
            };
            lists.push(schema(schema_name, relations));
        }
        // The hidden list of the label names feeds the completion of the console.
        let labels = match self.data("/api/v1/labels").await {
            Ok(data) => strings(&data)
                .into_iter()
                .map(|name| relation(name, RelationKind::View))
                .collect(),
            Err(_) => Vec::new(),
        };
        Ok(Catalog {
            schemas: std::iter::once(schema(METRICS, metrics))
                .chain(lists)
                .chain(std::iter::once(schema(LABELS, labels)))
                .collect(),
            current_schema: Some(METRICS.to_owned()),
        })
    }

    async fn read_schema_names(&mut self) -> Result<Vec<String>, ExecError> {
        Ok([METRICS, TARGETS, RULES, ALERTS, LABELS]
            .map(ToOwned::to_owned)
            .to_vec())
    }

    async fn read_columns(
        &mut self,
        schema: &str,
        relation: &str,
    ) -> Result<Vec<String>, ExecError> {
        self.read_noted_columns(schema, relation)
            .await
            .map(|(columns, _)| columns)
    }

    async fn read_noted_columns(
        &mut self,
        schema: &str,
        relation: &str,
    ) -> Result<(Vec<String>, Vec<ColumnNote>), ExecError> {
        match schema {
            METRICS => {
                let selector = format!("{{__name__={}}}", Value::String(relation.to_owned()));
                let data = self
                    .data(&format!("/api/v1/labels?match[]={}", encode(&selector)))
                    .await?;
                // The server sorts the names.
                let mut columns = strings(&data);
                drop(data);
                let mut notes = vec![
                    ColumnNote {
                        detail: "label".to_owned(),
                        values: Vec::new(),
                    };
                    columns.len()
                ];
                let metadata = self
                    .data(&format!("/api/v1/metadata?metric={}", encode(relation)))
                    .await?;
                let entries = metadata.get(relation).and_then(Value::as_array);
                for field in ["type", "help", "unit"] {
                    let mut values = Vec::new();
                    for entry in entries.into_iter().flatten() {
                        if let Some(value) = entry.get(field).and_then(Value::as_str)
                            && !values.contains(&value)
                        {
                            values.push(value);
                        }
                    }
                    if !values.is_empty() {
                        columns.push(format!("metadata.{field}"));
                        notes.push(ColumnNote {
                            detail: values.join("; "),
                            values: Vec::new(),
                        });
                    }
                }
                Ok((columns, notes))
            }
            TARGETS => {
                self.fields("/api/v1/targets?state=any", List::Targets, relation)
                    .await
            }
            RULES => self.fields("/api/v1/rules", List::Rules, relation).await,
            ALERTS => self.fields("/api/v1/alerts", List::Alerts, relation).await,
            _ => Ok((Vec::new(), Vec::new())),
        }
    }
}
