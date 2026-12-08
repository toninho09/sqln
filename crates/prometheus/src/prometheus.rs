//! The connector of Prometheus: PromQL over the HTTP API, and the requests of the API
//! as statements. Do not write a request or its answer in a log.

use async_trait::async_trait;
use serde_json::Value;

use crate::catalog::{Catalog, ColumnNote, RelationKind};
use crate::connector::api::{Api, Body, Messages};
use crate::connector::rest::{self, RestBase, RestSource, Texts};
use crate::connector::samples::{self as grids, Grid};
use crate::connector::target::NetworkTarget;
use crate::connector::{
    Capabilities, CatalogRead, ConnectError, Connector, ErrorKind, ExecError, Namespace, Session,
};
use crate::sink::ResultSink;
use crate::sql::Dialect;
use crate::text;
use sqln_rest_lang::elasticsearch::{Method, ParseError, Request, Statement, encode};
use sqln_rest_lang::prometheus::{
    ALERTS, LABELS, METRICS, RULES, TARGETS, is_read_request, parse_statement, parse_window, window,
};

pub mod convert;

use convert::List;
use window::Window;

/// The texts of the errors of the server.
const MESSAGES: Messages = Messages {
    too_large: text::PROMETHEUS_TOO_LARGE,
    bad_answer: text::PROMETHEUS_BAD_ANSWER,
    timed_out: text::PROMETHEUS_TIMED_OUT,
};

/// The texts that the shared steps of the session show.
const TEXTS: Texts = Texts {
    read_only: text::PROMETHEUS_READ_ONLY,
    no_parameters: text::PROMETHEUS_NO_PARAMETERS,
    canceled: text::PROMETHEUS_CANCEL_CLOSED,
    item_not_found: text::PROMETHEUS_ITEM_NOT_FOUND,
};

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
        let api = Api::new(&self.target, text::VALUE_PROMETHEUS, MESSAGES)?;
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
            base: RestBase::new(api, note, TEXTS),
        }))
    }
}

struct PrometheusSession {
    base: RestBase,
}

impl PrometheusSession {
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
            .base
            .send(Method::Post, path, Some(&body), sink)
            .await?;
        let data = answer.data()?;
        drop(answer);
        let data = grids::report(data, sink).await;
        grids::push(sink, convert::query(&data)?).await?;
        Ok(None)
    }
}

#[async_trait]
impl RestSource for PrometheusSession {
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

    const QUERY_PATHS: &'static [&'static str] = convert::QUERY_PATHS;
    const LISTS: &'static [(&'static str, List)] = convert::LISTS;

    fn query_grid(data: &Value) -> Result<Grid<'_>, ExecError> {
        convert::query(data)
    }

    async fn query(
        &mut self,
        expression: String,
        sink: &mut ResultSink,
    ) -> Result<Option<u64>, ExecError> {
        let (expression, window) = parse_window(&expression)
            .map_err(|message| ExecError::with_kind(ErrorKind::Syntax, message))?;
        self.promql(&expression, window, sink).await
    }
}

#[async_trait]
impl CatalogRead for PrometheusSession {
    async fn read_catalog(&mut self) -> Result<Catalog, ExecError> {
        let metrics = grids::strings(&self.base.data("/api/v1/label/__name__/values").await?)
            .into_iter()
            .map(|name| grids::relation(name, RelationKind::Table))
            .collect();
        // The other lists stay empty when the account cannot read them.
        let mut lists = Vec::new();
        for (schema_name, path, list) in [
            (TARGETS, "/api/v1/targets?state=any", List::Targets),
            (RULES, "/api/v1/rules", List::Rules),
            (ALERTS, "/api/v1/alerts", List::Alerts),
        ] {
            let relations = match self.base.data(path).await {
                Ok(data) => convert::items(&data, list)
                    .map(|(name, item)| {
                        let kind = if list == List::Rules
                            && item.fields.get("type").and_then(Value::as_str) == Some("recording")
                        {
                            RelationKind::Table
                        } else {
                            RelationKind::View
                        };
                        grids::relation(name, kind)
                    })
                    .collect(),
                Err(error) if rest::unreadable(&error) => Vec::new(),
                Err(error) => return Err(error),
            };
            lists.push(grids::schema(schema_name, relations));
        }
        // The hidden list of the label names feeds the completion of the console.
        let labels = match self.base.data("/api/v1/labels").await {
            Ok(data) => grids::strings(&data)
                .into_iter()
                .map(|name| grids::relation(name, RelationKind::View))
                .collect(),
            Err(error) if rest::unreadable(&error) => Vec::new(),
            Err(error) => return Err(error),
        };
        Ok(Catalog {
            schemas: std::iter::once(grids::schema(METRICS, metrics))
                .chain(lists)
                .chain(std::iter::once(grids::schema(LABELS, labels)))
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
                    .base
                    .data(&format!("/api/v1/labels?match[]={}", encode(&selector)))
                    .await?;
                // The server sorts the names.
                let mut columns = grids::strings(&data);
                drop(data);
                let mut notes = vec![
                    ColumnNote {
                        detail: "label".to_owned(),
                        values: Vec::new(),
                    };
                    columns.len()
                ];
                let metadata = self
                    .base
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
                self.base
                    .item_columns("/api/v1/targets?state=any", List::Targets, relation)
                    .await
            }
            RULES => {
                self.base
                    .item_columns("/api/v1/rules", List::Rules, relation)
                    .await
            }
            ALERTS => {
                self.base
                    .item_columns("/api/v1/alerts", List::Alerts, relation)
                    .await
            }
            _ => Ok((Vec::new(), Vec::new())),
        }
    }
}
