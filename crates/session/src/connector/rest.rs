//! The base of a session over an HTTP API that takes the statements of a query language
//! and the requests of its API, such as Prometheus and Loki. The source gives its
//! language and its queries; this module gives the cancel, the read-only check, the
//! note of the first statement, the requests of the API, the trace, and the `Session`
//! contract. Do not write a request or its answer in a log.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::sql::request::{Method, ParseError, Request, Statement};
use async_trait::async_trait;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::catalog::ColumnNote;
use crate::connector::api::{Answer, Api, Body};
use crate::connector::samples::{self as grids, Grid, List};
use crate::connector::{
    Canceller, CatalogRead, ErrorKind, ExecError, ResetOutcome, Session, SessionContext,
    StatementEnd, check_stop,
};
use crate::sink::ResultSink;
use crate::sql::parameters::Parameter;
use crate::trace::{self, TraceContext};

/// The texts of a source that the shared steps show.
pub struct Texts {
    /// The refusal of a request that can write on a read-only connection.
    pub read_only: &'static str,
    /// The refusal of query parameters.
    pub no_parameters: &'static str,
    /// The error of a request that Stop ended.
    pub canceled: &'static str,
    /// The error of an item that its list no longer holds.
    pub item_not_found: &'static str,
}

/// Stops the request in progress. These servers have no request to cancel a query, so
/// the stop closes the connection, and the server stops the query when it writes.
pub struct RestCanceller {
    /// The token of the request in progress.
    running: Mutex<Option<CancellationToken>>,
}

impl RestCanceller {
    /// Sets the token that the next stop cancels, or clears it.
    pub fn set_running(&self, token: Option<CancellationToken>) {
        *self.running() = token;
    }

    fn running(&self) -> MutexGuard<'_, Option<CancellationToken>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl Canceller for RestCanceller {
    async fn cancel(&self) -> Result<(), String> {
        if let Some(token) = self.running().as_ref() {
            token.cancel();
        }
        Ok(())
    }
}

/// The state that each session of these servers has.
pub struct RestBase {
    pub api: Api,
    pub canceller: Arc<RestCanceller>,
    /// The note about the version, which the first statement shows.
    note: Option<String>,
    read_only: bool,
    trace: Option<TraceContext>,
    texts: Texts,
}

impl RestBase {
    pub fn new(api: Api, note: Option<String>, texts: Texts) -> Self {
        Self {
            api,
            canceller: Arc::new(RestCanceller {
                running: Mutex::new(None),
            }),
            note,
            read_only: false,
            trace: None,
            texts,
        }
    }

    /// Sends a request of a statement. Stop ends the wait and closes the connection.
    pub async fn send(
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
        self.canceller.set_running(Some(running.clone()));
        let answer = tokio::select! {
            biased;
            () = running.cancelled() => Err(ExecError::with_kind(
                ErrorKind::Canceled,
                self.texts.canceled,
            )),
            answer = request => answer,
        };
        self.canceller.set_running(None);
        answer
    }

    /// Reads the `data` of an internal request, which the command history shows as a
    /// hidden record. Stop ends the wait as it does for a statement.
    pub async fn data(&self, path: &str) -> Result<Value, ExecError> {
        let request = trace::observe(
            self.trace.clone(),
            format!("GET {path}"),
            self.api.read(path),
        );
        self.cancellable(CancellationToken::new(), request).await
    }

    /// Reads the `data` of a list of the catalog. It is `None` when the list stays
    /// empty after the error: see [`unreadable`].
    pub async fn list_data(&self, path: &str) -> Result<Option<Value>, ExecError> {
        match self.data(path).await {
            Ok(data) => Ok(Some(data)),
            Err(error) if unreadable(&error) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Reads the fields of one item of a list: the columns of its rows, with the first
    /// value of each column as the note of the column.
    pub async fn item_columns(
        &self,
        path: &str,
        list: List,
        item: &str,
    ) -> Result<(Vec<String>, Vec<ColumnNote>), ExecError> {
        let data = self.data(path).await?;
        grids::fields(&data, (list, item), self.texts.item_not_found)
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

/// Returns the list and the item that a path reads, such as one rule: the path is one of
/// `lists`, and its `name` filter is not empty.
pub fn item_of(path: &str, lists: &[(&str, List)]) -> Option<(List, String)> {
    let url = reqwest::Url::parse("http://server")
        .and_then(|url| url.join(path))
        .ok()?;
    let path = url.path().trim_end_matches('/');
    let (_, list) = lists.iter().find(|(list_path, _)| *list_path == path)?;
    let item = url
        .query_pairs()
        .find(|(name, _)| name == "name")
        .map(|(_, item)| item.into_owned())
        .filter(|item| !item.is_empty())?;
    Some((*list, item))
}

/// Whether a path, without its query, is one of `paths`.
fn is_query(path: &str, paths: &[&str]) -> bool {
    let path = path.split('?').next().unwrap_or("").trim_start_matches('/');
    paths
        .iter()
        .any(|query| query.trim_start_matches('/') == path)
}

/// A source over an HTTP API. Each source gets the `Session` contract from this trait.
#[async_trait]
pub trait RestSource: CatalogRead + Sync {
    fn base(&self) -> &RestBase;
    fn base_mut(&mut self) -> &mut RestBase;
    /// Reads a statement: a request of the API, or a query of the language.
    fn parse(text: &str) -> Result<Statement, ParseError>;
    /// Whether a request of the API only reads.
    fn is_read_request(request: &Request) -> bool;
    /// The paths of the API that run a query, so their answer holds samples or lines.
    const QUERY_PATHS: &'static [&'static str];
    /// The paths of the API that read a list, and the list of each one. The `name`
    /// filter of such a request chooses one item of the list.
    const LISTS: &'static [(&'static str, List)];
    /// The grid of the answer of a query that a request of the API sent.
    fn query_grid(data: &Value) -> Result<Grid<'_>, ExecError>;
    /// Runs a query of the language, and writes its answer.
    async fn query(
        &mut self,
        expression: String,
        sink: &mut ResultSink,
    ) -> Result<Option<u64>, ExecError>;
}

/// Runs a request of the API as a statement, and writes its answer.
async fn request<S: RestSource>(
    source: &S,
    request: &Request,
    sink: &mut ResultSink,
) -> Result<Option<u64>, ExecError> {
    let body = request.body.as_ref().map(|body| Body::rest(&body.text));
    let answer = source
        .base()
        .send(request.method, &request.path, body.as_ref(), sink)
        .await?;
    match answer.envelope()? {
        Some(data) => {
            drop(answer);
            let data = grids::report(data, sink).await;
            let item = item_of(&request.path, S::LISTS);
            let grid =
                if is_query(&request.path, S::QUERY_PATHS) && data.get("resultType").is_some() {
                    S::query_grid(&data)?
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

async fn execute<S: RestSource>(
    source: &mut S,
    text: &str,
    parameters: &[Parameter],
    sink: &mut ResultSink,
) -> Result<Option<u64>, ExecError> {
    let statement = S::parse(text).map_err(|error| {
        ExecError::with_kind(ErrorKind::Syntax, error.message).at(Some(error.offset))
    })?;
    let base = source.base_mut();
    if let Statement::Rest(request) = &statement
        && base.read_only
        && !S::is_read_request(request)
    {
        return Err(ExecError::with_kind(
            ErrorKind::Permission,
            base.texts.read_only,
        ));
    }
    if let Some(note) = base.note.take() {
        sink.notices(vec![note], 0).await;
    }
    check_stop(sink)?;
    if !parameters.is_empty() {
        return Err(ExecError::with_kind(
            ErrorKind::Unsupported,
            base.texts.no_parameters,
        ));
    }
    match statement {
        Statement::Rest(rest) => request(source, &rest, sink).await,
        Statement::Sql(expression) => source.query(expression, sink).await,
    }
}

async fn finish<S: RestSource>(
    source: &mut S,
    text: &str,
    parameters: &[Parameter],
    mut sink: ResultSink,
) -> Result<StatementEnd, ExecError> {
    let command = crate::sql::parameters::command(text, parameters);
    let trace = source.base().trace.clone();
    let read = trace::observe(trace, command, execute(source, text, parameters, &mut sink)).await;
    let (rows, limit) = sink.finish().await;
    read.map(|changed| StatementEnd {
        rows,
        has_columns: true,
        changed,
        limit,
    })
}

#[async_trait]
impl<S: RestSource> Session for S {
    fn set_trace_context(&mut self, trace: Option<TraceContext>) {
        self.base_mut().trace = trace;
    }

    fn canceller(&self) -> Arc<dyn Canceller> {
        let base = self.base();
        trace::canceller(base.canceller.clone(), &base.trace)
    }

    async fn apply_context(&mut self, context: &SessionContext) -> Result<(), ExecError> {
        self.base_mut().read_only = context.read_only;
        Ok(())
    }

    async fn run(&mut self, sql: &str, sink: ResultSink) -> Result<StatementEnd, ExecError> {
        finish(self, sql, &[], sink).await
    }

    async fn run_parameters(
        &mut self,
        sql: &str,
        parameters: &[Parameter],
        sink: ResultSink,
    ) -> Result<StatementEnd, ExecError> {
        finish(self, sql, parameters, sink).await
    }

    async fn reset(&mut self) -> ResetOutcome {
        self.base_mut().read_only = false;
        ResetOutcome::Clean
    }
}
