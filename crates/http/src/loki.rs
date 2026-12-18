//! The connector of Loki: LogQL over the HTTP API, the live tail of a log selector, and
//! the requests of the API as statements. Do not write a request or its answer in a log.

use std::collections::BTreeSet;

use async_trait::async_trait;
use base64::Engine as _;
use serde_json::Value;

use crate::catalog::{Catalog, ColumnNote, Relation, RelationKind};
use crate::connector::api::{Api, Body, Messages};
use crate::connector::rest::{RestBase, RestSource, Texts};
use crate::connector::samples::{self as grids, Grid, List};
use crate::connector::target::NetworkTarget;
use crate::connector::{
    Capabilities, CatalogRead, ConnectError, Connector, ErrorKind, ExecError, Namespace, Session,
};
use crate::sink::ResultSink;
use crate::sql::Dialect;
use crate::sql::request::{Method, ParseError, Request, Statement, encode};
use crate::sql::window::{self, Window};
use crate::text;
use sqln_lang::loki::{self, ALERTS, LABELS, RULES, STREAMS, is_read_request, parse_statement};

mod answer;
mod tail;

use answer::*;

/// The texts of the errors of the server.
const MESSAGES: Messages = Messages {
    too_large: text::LOKI_TOO_LARGE,
    bad_answer: text::LOKI_BAD_ANSWER,
    timed_out: text::LOKI_TIMED_OUT,
};

/// The texts that the shared steps of the session show.
const TEXTS: Texts = Texts {
    read_only: text::LOKI_READ_ONLY,
    no_parameters: text::LOKI_NO_PARAMETERS,
    canceled: text::LOKI_CANCEL_CLOSED,
    item_not_found: text::LOKI_ITEM_NOT_FOUND,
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
            startup_sql: false,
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
            base: RestBase::new(api, note, TEXTS),
            target: self.target.clone(),
        }))
    }
}

struct LokiSession {
    base: RestBase,
    /// The target of the connection. The tail opens its own connection to it.
    target: NetworkTarget,
}

impl LokiSession {
    /// Sends a LogQL expression with its window and its limit, and writes its lines or
    /// its samples.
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
            .base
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
            .base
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

    /// Reads all streams in the default time range of the series endpoint.
    async fn streams(&self) -> Result<Vec<Relation>, ExecError> {
        let data = self.base.data("/loki/api/v1/series").await?;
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
        Ok(self
            .base
            .list_data(path)
            .await?
            .map(|data| {
                grids::items(&data, list)
                    .map(|(name, _)| grids::relation(name, RelationKind::View))
                    .collect()
            })
            .unwrap_or_default())
    }
}

#[async_trait]
impl RestSource for LokiSession {
    fn base(&self) -> &RestBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut RestBase {
        &mut self.base
    }

    fn parse(text: &str) -> Result<Statement, ParseError> {
        parse_statement(text)
    }

    fn is_read_request(request: &Request) -> bool {
        is_read_request(request)
    }

    const QUERY_PATHS: &'static [&'static str] = QUERY_PATHS;
    const LISTS: &'static [(&'static str, List)] = LISTS;

    fn query_grid(data: &Value) -> Result<Grid<'_>, ExecError> {
        query(data, false)
    }

    async fn query(
        &mut self,
        expression: String,
        sink: &mut ResultSink,
    ) -> Result<Option<u64>, ExecError> {
        let parsed = loki::parse_query(&expression)
            .map_err(|message| ExecError::with_kind(ErrorKind::Syntax, message))?;
        if parsed.tail {
            self.tail(&parsed.expression, parsed.limit, sink).await
        } else {
            self.logql(&parsed, sink).await
        }
    }
}

#[async_trait]
impl CatalogRead for LokiSession {
    async fn read_catalog(&mut self) -> Result<Catalog, ExecError> {
        let labels = grids::named_relations(
            &self.base.data("/loki/api/v1/labels").await?,
            RelationKind::View,
        );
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
                    .base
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
                        comment: String::new(),
                        primary: false,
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
                    .base
                    .data(&format!("/loki/api/v1/label/{}/values", encode(relation)))
                    .await?;
                // The server sorts the values.
                let columns = grids::strings(&data);
                drop(data);
                let notes = vec![
                    ColumnNote {
                        detail: "value".to_owned(),
                        values: Vec::new(),
                        comment: String::new(),
                        primary: false,
                    };
                    columns.len()
                ];
                Ok((columns, notes))
            }
            RULES => {
                self.base
                    .item_columns(RULES_PATH, List::Rules, relation)
                    .await
            }
            ALERTS => {
                self.base
                    .item_columns(ALERTS_PATH, List::Alerts, relation)
                    .await
            }
            _ => Ok((Vec::new(), Vec::new())),
        }
    }
}
