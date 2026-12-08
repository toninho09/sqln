//! The REST API of Elasticsearch and OpenSearch. Do not write a request or an answer in a
//! log: a request holds the credentials, and an answer can hold data.

use base64::Engine as _;
use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, HeaderValue};

use super::convert::reason;
use crate::connector::http::{self, network_error};
use crate::connector::target::NetworkTarget;
use crate::connector::{ConnectError, ErrorKind, ExecError};
use crate::text;
use sqln_rest_lang::elasticsearch::{Body, Method, encode};

/// The header that marks each request of SQLN, so that a cancel finds its task.
pub const OPAQUE_HEADER: &str = "X-Opaque-Id";
/// The limit of the answers of the internal reads, such as the task list.
const INTERNAL_LIMIT: usize = 16 * 1024 * 1024;

/// The status and the body of an answer.
#[derive(Debug)]
pub struct Answer {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Answer {
    pub fn is_success(&self) -> bool {
        (200..=299).contains(&self.status)
    }
}

/// The HTTP client of one connection. Clones share the connection pool of `reqwest`.
#[derive(Clone)]
pub struct Api {
    base: String,
    http: reqwest::Client,
    authorization: Option<HeaderValue>,
}

/// The value of the `Authorization` header: an API key, or a user and a password.
fn authorization(target: &NetworkTarget) -> Result<Option<HeaderValue>, ConnectError> {
    let password = target
        .password
        .as_ref()
        .map_or("", |password| password.expose());
    let value = if target.elastic.api_key {
        if password.is_empty() {
            return Ok(None);
        }
        format!("ApiKey {password}")
    } else {
        if target.user.is_empty() {
            return Ok(None);
        }
        let pair = format!("{}:{password}", target.user);
        format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode(pair)
        )
    };
    let mut value = HeaderValue::from_str(&value).map_err(|_| {
        ConnectError::new(
            "The user, the password, or the API key holds a character that HTTP does not accept.",
        )
    })?;
    value.set_sensitive(true);
    Ok(Some(value))
}

impl Api {
    pub fn new(target: &NetworkTarget) -> Result<Self, ConnectError> {
        let (base, http) = http::endpoint(target, text::VALUE_ELASTICSEARCH, None)?;
        Ok(Self {
            base,
            http,
            authorization: authorization(target)?,
        })
    }

    /// Sends a request and reads its answer, at most `limit` bytes. A status of an
    /// error is an answer too: the caller reads it.
    pub async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<&Body>,
        opaque: Option<&str>,
        limit: usize,
    ) -> Result<Answer, ExecError> {
        let method = match method {
            Method::Get => reqwest::Method::GET,
            Method::Head => reqwest::Method::HEAD,
            Method::Post => reqwest::Method::POST,
            Method::Put => reqwest::Method::PUT,
            Method::Delete => reqwest::Method::DELETE,
            Method::Patch => reqwest::Method::PATCH,
        };
        let url = reqwest::Url::parse(&format!("{}{path}", self.base)).map_err(|_| {
            ExecError::with_kind(ErrorKind::Syntax, "The path of the request is not valid.")
        })?;
        let mut request = self
            .http
            .request(method, url)
            .header(ACCEPT, "application/json");
        if let Some(value) = &self.authorization {
            request = request.header(AUTHORIZATION, value.clone());
        }
        if let Some(opaque) = opaque {
            request = request.header(OPAQUE_HEADER, opaque);
        }
        if let Some(body) = body {
            let kind = if body.ndjson {
                "application/x-ndjson"
            } else {
                "application/json"
            };
            request = request.header(CONTENT_TYPE, kind).body(body.text.clone());
        }
        let mut response = request.send().await.map_err(network_error)?;
        let status = response.status().as_u16();
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(network_error)? {
            if bytes.len() + chunk.len() > limit {
                return Err(ExecError::with_kind(
                    ErrorKind::Resource,
                    text::ELASTIC_TOO_LARGE,
                ));
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(Answer {
            status,
            body: bytes,
        })
    }

    /// Sends an internal request and returns the body of a success.
    pub async fn read(
        &self,
        method: Method,
        path: &str,
        body: Option<&Body>,
    ) -> Result<Vec<u8>, ExecError> {
        let answer = self.send(method, path, body, None, INTERNAL_LIMIT).await?;
        if answer.is_success() {
            Ok(answer.body)
        } else {
            Err(server_error(answer.status, &answer.body))
        }
    }

    /// Cancels the tasks of a request: the tasks with its opaque id and without a
    /// parent. It returns false when the server has no such task.
    pub async fn cancel_tasks(&self, opaque: &str) -> Result<bool, ExecError> {
        let body = self.read(Method::Get, "/_tasks", None).await?;
        let value: serde_json::Value =
            serde_json::from_slice(&body).map_err(|_| ExecError::new(text::ELASTIC_BAD_ANSWER))?;
        let mut ids = Vec::new();
        let nodes = value.get("nodes").and_then(serde_json::Value::as_object);
        for node in nodes.into_iter().flat_map(|nodes| nodes.values()) {
            let tasks = node.get("tasks").and_then(serde_json::Value::as_object);
            for (id, task) in tasks.into_iter().flat_map(|tasks| tasks.iter()) {
                let mine = task
                    .get("headers")
                    .and_then(|headers| headers.get(OPAQUE_HEADER))
                    .and_then(serde_json::Value::as_str)
                    == Some(opaque);
                let top = task.get("parent_task_id").is_none();
                let cancellable = task
                    .get("cancellable")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                if mine && top && cancellable {
                    ids.push(id.clone());
                }
            }
        }
        let mut cancelled = false;
        for id in ids {
            let path = format!("/_tasks/{}/_cancel", encode(&id));
            self.read(Method::Post, &path, None).await?;
            cancelled = true;
        }
        Ok(cancelled)
    }
}

/// The kind of an error type of the server.
fn error_kind(status: u16, kind: Option<&str>) -> ErrorKind {
    let kind = kind.unwrap_or("");
    if kind.contains("task_cancelled") {
        return ErrorKind::Canceled;
    }
    match status {
        401 => ErrorKind::Auth,
        403 => ErrorKind::Permission,
        408 | 504 => ErrorKind::Timeout,
        429 | 507 => ErrorKind::Resource,
        _ if kind.contains("parsing")
            || kind.contains("parse_exception")
            || kind.contains("verification")
            || kind.contains("SyntaxCheck")
            || kind.contains("json_parse") =>
        {
            ErrorKind::Syntax
        }
        _ => ErrorKind::Other,
    }
}

/// The error of an answer with the status of an error. The text comes from `error`: its
/// type and its reason, with the reason of its cause.
pub fn server_error(status: u16, body: &[u8]) -> ExecError {
    let value: Option<serde_json::Value> = serde_json::from_slice(body).ok();
    let error = value.as_ref().and_then(|value| value.get("error"));
    let Some(error) = error else {
        return ExecError::with_kind(error_kind(status, None), text::elastic_status(status));
    };
    let kind = error
        .get("type")
        .and_then(serde_json::Value::as_str)
        .or_else(|| {
            error
                .get("root_cause")
                .and_then(|causes| causes.get(0))
                .and_then(|cause| cause.get("type"))
                .and_then(serde_json::Value::as_str)
        });
    let mut message = reason(error);
    for cause in ["caused_by", "details"] {
        let extra = error.get(cause).map(|cause| match cause.as_str() {
            Some(text) => text.to_owned(),
            None => reason(cause),
        });
        if let Some(extra) =
            extra.filter(|extra| !extra.is_empty() && !message.contains(extra.as_str()))
        {
            message.push_str(&format!(" Cause: {extra}"));
        }
    }
    if message.contains("Result window is too large") {
        message.push(' ');
        message.push_str(text::ELASTIC_WINDOW_FIX);
    }
    let mut kind = error_kind(status, kind);
    // A cancelled search fails with `search_phase_execution_exception`, and the cancel
    // is a cause of each shard.
    if String::from_utf8_lossy(body).contains("task_cancelled_exception") {
        kind = ErrorKind::Canceled;
    }
    if kind == ErrorKind::Canceled {
        return ExecError::with_kind(kind, text::ELASTIC_CANCELED);
    }
    ExecError::with_kind(kind, message)
}
