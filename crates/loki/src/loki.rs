//! The connector of Loki: LogQL over the HTTP API, the live tail of a log selector, and
//! the requests of the API as statements. Do not write a request or its answer in a log.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use base64::Engine as _;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::catalog::{Catalog, ColumnNote, Relation, RelationKind};
use crate::connector::api::{Answer, Api, Body, Messages};
use crate::connector::check_stop;
use crate::connector::samples::{self as grids, List};
use crate::connector::target::NetworkTarget;
use crate::connector::{
    Canceller, Capabilities, CatalogRead, ConnectError, Connector, ErrorKind, ExecError, Namespace,
    ResetOutcome, Session, SessionContext, StatementEnd, TransactionCommand, TransactionState,
};
use crate::sink::ResultSink;
use crate::sql::Dialect;
use crate::sql::parameters::Parameter;
use crate::sql::window::{self, Window};
use crate::text;
use crate::trace::{self, TraceContext};
use sqln_rest_lang::elasticsearch::{Method, Request, Statement, encode};
use sqln_rest_lang::loki::{
    self, ALERTS, LABELS, RULES, STREAMS, is_read_request, parse_statement,
};

mod answer;
mod tail;

use answer::*;

/// The texts of the errors of the server.
const MESSAGES: Messages = Messages {
    too_large: text::LOKI_TOO_LARGE,
    bad_answer: text::LOKI_BAD_ANSWER,
    timed_out: text::LOKI_TIMED_OUT,
};

/// The path of the build information of the server.
const BUILD_INFO: &str = "/loki/api/v1/status/buildinfo";

const RULES_PATH: &str = "/prometheus/api/v1/rules";
const ALERTS_PATH: &str = "/prometheus/api/v1/alerts";

/// The seconds that a log query reads when it has no window: Loki refuses a log
/// query on the instant endpoint.
const INSTANT_LOOKBACK: f64 = 60.0 * 60.0;
/// The largest body of a refusal of the tail.
const REFUSAL_LIMIT: usize = 64 * 1024;

/// The time limit of the close of a live tail after **Stop**.
const TAIL_CLOSE_LIMIT: std::time::Duration = std::time::Duration::from_secs(1);

pub struct LokiConnector {
    pub target: NetworkTarget,
}

impl LokiConnector {
    pub fn new(target: NetworkTarget) -> Self {
        Self { target }
    }
}

#[async_trait]
impl Connector for LokiConnector {
    fn dialect(&self) -> Dialect {
        Dialect::Loki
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
        let api = Api::new(&self.target, text::VALUE_LOKI, MESSAGES)?;
        let answer = api
            .send(Method::Get, BUILD_INFO, None, REFUSAL_LIMIT)
            .await
            .map_err(|error| ConnectError::new(error.message).kind(error.kind))?;
        let note = match answer.status {
            401 => return Err(ConnectError::refused_password(text::LOKI_REFUSED)),
            // An account without the right to read the build information can still
            // read its logs. The console shows the note one time.
            403 => Some(text::LOKI_NO_VERSION.to_owned()),
            _ if answer.is_success() => {
                // The build information has no envelope.
                let info = answer
                    .value()
                    .map_err(|_| ConnectError::new(text::LOKI_NOT_SERVER))?;
                if !info
                    .get("version")
                    .and_then(Value::as_str)
                    .is_some_and(|version| !version.is_empty())
                {
                    return Err(ConnectError::new(text::LOKI_NOT_SERVER));
                }
                None
            }
            _ => {
                let error = answer.error();
                return Err(ConnectError::new(error.message).kind(error.kind));
            }
        };
        Ok(Box::new(LokiSession {
            api,
            target: self.target.clone(),
            canceller: Arc::new(LokiCanceller {
                running: Mutex::new(None),
            }),
            note,
            read_only: false,
            trace: None,
        }))
    }
}

/// Stops the request in progress. Loki has no request to cancel a query, so the stop
/// closes the connection, and the server stops the query when it writes. The live tail
/// ends with the stop token of the sink.
struct LokiCanceller {
    /// The token of the request in progress.
    running: Mutex<Option<CancellationToken>>,
}

impl LokiCanceller {
    fn running(&self) -> std::sync::MutexGuard<'_, Option<CancellationToken>> {
        self.running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[async_trait]
impl Canceller for LokiCanceller {
    async fn cancel(&self) -> Result<(), String> {
        if let Some(token) = self.running().as_ref() {
            token.cancel();
        }
        Ok(())
    }
}

struct LokiSession {
    api: Api,
    /// The target of the connection. The tail opens its own connection to it.
    target: NetworkTarget,
    canceller: Arc<LokiCanceller>,
    /// The note about the version, which the first statement shows.
    note: Option<String>,
    read_only: bool,
    trace: Option<TraceContext>,
}

impl LokiSession {
    /// Sends a request of a statement. Stop ends the wait and closes the connection.
    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<&Body>,
        sink: &mut ResultSink,
    ) -> Result<Answer, ExecError> {
        let request = self.api.send(method, path, body, sink.memory_limit());
        self.cancellable(sink.stop_token().child_token(), request)
            .await
    }

    /// Waits for a request, and ends the wait when Stop cancels `running`.
    async fn cancellable<T>(
        &self,
        running: CancellationToken,
        request: impl Future<Output = Result<T, ExecError>>,
    ) -> Result<T, ExecError> {
        *self.canceller.running() = Some(running.clone());
        let answer = tokio::select! {
            biased;
            () = running.cancelled() => Err(ExecError::with_kind(
                ErrorKind::Canceled,
                text::LOKI_CANCEL_CLOSED,
            )),
            answer = request => answer,
        };
        *self.canceller.running() = None;
        answer
    }

    /// Reads the `data` of an internal request, which the command history shows as a
    /// hidden record. Stop ends the wait as it does for a statement.
    async fn data(&self, path: &str) -> Result<Value, ExecError> {
        let request = trace::observe(
            self.trace.clone(),
            format!("GET {path}"),
            self.api.read(path),
        );
        self.cancellable(CancellationToken::new(), request).await
    }

    /// Runs a LogQL expression with its window and its limit, and writes its lines or
    /// its samples.
    /// Sends a LogQL expression, and writes its answer.
    ///
    /// A window sends a range query. A time, or no clause, sends an instant query.
    /// Loki refuses a log query on the instant endpoint: then the query reads the
    /// hour that ends at the time.
    async fn logql(
        &self,
        parsed: &loki::Query,
        sink: &mut ResultSink,
    ) -> Result<Option<u64>, ExecError> {
        let expression = parsed.expression.as_str();
        let instant = match parsed.window {
            None => Some(chrono::Utc::now().timestamp_micros() as f64 / 1e6),
            Some(Window::At(at)) => Some(at),
            Some(Window::Range { start, end, step }) => {
                self.range(
                    expression,
                    window::rfc3339(start),
                    window::rfc3339(end),
                    Some(window::duration_text(step)),
                    parsed.limit,
                    sink,
                )
                .await?;
                return Ok(None);
            }
        };
        let at = window::rfc3339(instant.unwrap_or_default());
        let mut fields = vec![("query", expression), ("time", at.as_str())];
        // Without a limit, the server applies its default.
        let limit = parsed.limit.map(|limit| limit.to_string());
        if let Some(limit) = limit.as_deref() {
            fields.push(("limit", limit));
        }
        let answer = self
            .send(
                Method::Post,
                "/loki/api/v1/query",
                Some(&Body::form(&fields)),
                sink,
            )
            .await?;
        if !refused_log_query(&answer) {
            let data = logql_data(&answer)?;
            drop(answer);
            let data = grids::report(data, sink).await;
            grids::push(sink, query(&data, true)?).await?;
            return Ok(None);
        }
        // The hour that ends at the time.
        let at = instant.unwrap_or_default();
        drop(answer);
        self.range(
            expression,
            window::rfc3339(at - INSTANT_LOOKBACK),
            window::rfc3339(at),
            None,
            parsed.limit,
            sink,
        )
        .await
    }

    /// Sends a range query. Without a step, the server selects one.
    async fn range(
        &self,
        expression: &str,
        start: String,
        end: String,
        step: Option<String>,
        limit: Option<u32>,
        sink: &mut ResultSink,
    ) -> Result<Option<u64>, ExecError> {
        let mut fields = vec![
            ("query", expression),
            ("start", start.as_str()),
            ("end", end.as_str()),
        ];
        if let Some(step) = step.as_deref() {
            fields.push(("step", step));
        }
        let limit = limit.map(|limit| limit.to_string());
        // Without a limit, the server applies its default.
        if let Some(limit) = limit.as_deref() {
            fields.push(("limit", limit));
        }
        let answer = self
            .send(
                Method::Post,
                "/loki/api/v1/query_range",
                Some(&Body::form(&fields)),
                sink,
            )
            .await?;
        let data = logql_data(&answer)?;
        drop(answer);
        let data = grids::report(data, sink).await;
        grids::push(sink, query(&data, true)?).await?;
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
            .send(request.method, &request.path, body.as_ref(), sink)
            .await?;
        match answer.envelope()? {
            Some(data) => {
                drop(answer);
                let data = grids::report(data, sink).await;
                let item = item_of(&request.path);
                let grid = if is_query(&request.path) && data.get("resultType").is_some() {
                    query(&data, false)?
                } else {
                    grids::rest(
                        &data,
                        item.as_ref().map(|(list, name)| (*list, name.as_str())),
                        || check_stop(sink),
                    )?
                };
                grids::push(sink, grid).await?;
            }
            None => {
                grids::push(sink, grids::whole(answer.into_text()?)).await?;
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
                text::LOKI_READ_ONLY,
            ));
        }
        if let Some(note) = self.note.take() {
            sink.notices(vec![note], 0).await;
        }
        check_stop(sink)?;
        if !parameters.is_empty() {
            return Err(ExecError::with_kind(
                ErrorKind::Unsupported,
                text::LOKI_NO_PARAMETERS,
            ));
        }
        match statement {
            Statement::Rest(request) => self.rest(&request, sink).await,
            Statement::Sql(expression) => {
                let parsed = loki::parse_query(&expression)
                    .map_err(|message| ExecError::with_kind(ErrorKind::Syntax, message))?;
                if parsed.tail {
                    self.tail(&parsed.expression, parsed.limit, sink).await
                } else {
                    self.logql(&parsed, sink).await
                }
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
    async fn item_columns(
        &self,
        path: &str,
        list: List,
        item: &str,
    ) -> Result<(Vec<String>, Vec<ColumnNote>), ExecError> {
        let data = self.data(path).await?;
        grids::fields(&data, (list, item), text::LOKI_ITEM_NOT_FOUND)
    }

    /// Reads all streams in the default time range of the series endpoint.
    async fn streams(&self) -> Result<Vec<Relation>, ExecError> {
        let data = self.data("/loki/api/v1/series").await?;
        let streams: BTreeSet<_> = data
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_object)
            .map(selector)
            .collect();
        Ok(streams
            .into_iter()
            .map(|name| grids::relation(name, RelationKind::View))
            .collect())
    }

    /// The relations of a list of the ruler. The list stays empty when the server runs
    /// no ruler.
    async fn list(&mut self, path: &str, list: List) -> Result<Vec<Relation>, ExecError> {
        Ok(match self.data(path).await {
            Ok(data) => grids::items(&data, list)
                .map(|(name, _)| grids::relation(name, RelationKind::View))
                .collect(),
            Err(error) if unreadable(&error) => Vec::new(),
            Err(error) => return Err(error),
        })
    }
}

/// Whether a list of the catalog stays empty after the error, as when the account
/// cannot read it or the server does not serve it. A stop, a time limit, a broken
/// connection, or a busy server ends the read of the catalog instead, so it does not
/// look complete.
fn unreadable(error: &ExecError) -> bool {
    !matches!(
        error.kind,
        ErrorKind::Canceled | ErrorKind::Timeout | ErrorKind::Connection | ErrorKind::Resource
    )
}

#[async_trait]
impl Session for LokiSession {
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
            text::LOKI_NO_TRANSACTIONS,
        ))
    }

    async fn reset(&mut self) -> ResetOutcome {
        self.read_only = false;
        ResetOutcome::Clean
    }
}

#[async_trait]
impl CatalogRead for LokiSession {
    async fn read_catalog(&mut self) -> Result<Catalog, ExecError> {
        let labels = grids::strings(&self.data("/loki/api/v1/labels").await?)
            .into_iter()
            .map(|name| grids::relation(name, RelationKind::View))
            .collect();
        let rules = self.list(RULES_PATH, List::Rules).await?;
        let alerts = self.list(ALERTS_PATH, List::Alerts).await?;
        Ok(Catalog {
            schemas: vec![
                grids::schema(STREAMS, self.streams().await?),
                grids::schema(LABELS, labels),
                grids::schema(RULES, rules),
                grids::schema(ALERTS, alerts),
            ],
            current_schema: Some(STREAMS.to_owned()),
        })
    }

    async fn read_schema_names(&mut self) -> Result<Vec<String>, ExecError> {
        Ok([STREAMS, LABELS, RULES, ALERTS]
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
            STREAMS => {
                let data = self
                    .data(&format!("/loki/api/v1/series?match[]={}", encode(relation)))
                    .await?;
                // The columns of a stream are the labels of the first stream that
                // answers the selector, then the time and the line.
                let mut columns: Vec<String> = data
                    .as_array()
                    .and_then(|streams| streams.first())
                    .and_then(Value::as_object)
                    .map(|stream| stream.keys().cloned().collect())
                    .unwrap_or_default();
                let mut notes = vec![
                    ColumnNote {
                        detail: "label".to_owned(),
                        values: Vec::new(),
                    };
                    columns.len()
                ];
                columns.push("time".to_owned());
                columns.push("line".to_owned());
                notes.push(ColumnNote::default());
                notes.push(ColumnNote::default());
                Ok((columns, notes))
            }
            LABELS => {
                let data = self
                    .data(&format!("/loki/api/v1/label/{}/values", encode(relation)))
                    .await?;
                // The server sorts the values.
                let columns = grids::strings(&data);
                drop(data);
                let notes = vec![
                    ColumnNote {
                        detail: "value".to_owned(),
                        values: Vec::new(),
                    };
                    columns.len()
                ];
                Ok((columns, notes))
            }
            RULES => self.item_columns(RULES_PATH, List::Rules, relation).await,
            ALERTS => self.item_columns(ALERTS_PATH, List::Alerts, relation).await,
            _ => Ok((Vec::new(), Vec::new())),
        }
    }
}
