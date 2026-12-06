//! The HTTP API of Prometheus. Do not write a request or an answer in a log: a request
//! holds the credentials, and an answer can hold data.

use base64::Engine as _;
use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, HeaderName, HeaderValue};
use serde_json::Value;

use super::decode;

use crate::connector::http::{self, network_error};
use crate::connector::target::{NetworkTarget, PromAuth, prom_header};
use crate::connector::{ConnectError, ErrorKind, ExecError};
use crate::sql::elasticsearch::{Method, encode};
use crate::text;

/// The limit of the answers of the internal reads, such as the lists of the explorer.
const INTERNAL_LIMIT: usize = 16 * 1024 * 1024;

/// The status and the body of an answer.
#[derive(Debug)]
pub struct Answer {
    pub status: u16,
    body: Vec<u8>,
    limit: usize,
}

pub struct Data {
    pub value: Value,
    pub warnings: Vec<String>,
    pub infos: Vec<String>,
}

impl Answer {
    pub fn is_success(&self) -> bool {
        (200..=299).contains(&self.status)
    }

    pub fn data(&self) -> Result<Data, ExecError> {
        self.envelope()?
            .ok_or_else(|| ExecError::new(text::PROMETHEUS_BAD_ANSWER))
    }

    /// Returns `None` for a successful response outside the Prometheus envelope.
    pub fn envelope(&self) -> Result<Option<Data>, ExecError> {
        if !self.is_success() {
            return Err(self.error());
        }
        if self.body.iter().find(|byte| !byte.is_ascii_whitespace()) != Some(&b'{') {
            return Ok(None);
        }
        let mut value = match decode::value(&self.body, self.limit) {
            Ok(value) => value,
            Err(error) if error.kind == ErrorKind::Resource => return Err(error),
            Err(_) => return Ok(None),
        };
        match value.get("status").and_then(Value::as_str) {
            Some("success") => Ok(value.get_mut("data").map(Value::take).map(|data| Data {
                value: data,
                warnings: notices(&mut value, "warnings"),
                infos: notices(&mut value, "infos"),
            })),
            Some("error") if value.get("error").is_some() || value.get("errorType").is_some() => {
                Err(server_error(self.status, value))
            }
            _ => Ok(None),
        }
    }

    pub fn error(&self) -> ExecError {
        match decode::value(&self.body, self.limit) {
            Ok(value) => server_error(self.status, value),
            Err(error) if error.kind == ErrorKind::Resource => error,
            Err(_) => server_error(self.status, Value::Null),
        }
    }

    /// Returns a REST answer that does not use the Prometheus JSON envelope.
    pub fn into_text(self) -> Result<String, ExecError> {
        let mut text = match String::from_utf8(self.body) {
            Ok(text) => text,
            Err(error) => {
                let bytes = error.into_bytes();
                let len = bytes.utf8_chunks().fold(0usize, |len, chunk| {
                    len.saturating_add(chunk.valid().len())
                        .saturating_add(3 * usize::from(!chunk.invalid().is_empty()))
                });
                if bytes.capacity().saturating_add(len) > self.limit {
                    return Err(decode::too_large());
                }
                let mut text = String::with_capacity(len);
                for chunk in bytes.utf8_chunks() {
                    text.push_str(chunk.valid());
                    if !chunk.invalid().is_empty() {
                        text.push('\u{fffd}');
                    }
                }
                text
            }
        };
        text.truncate(text.trim_end().len());
        drop(text.drain(..text.len() - text.trim_start().len()));
        if text.is_empty() {
            text = format!("HTTP {}", self.status);
        }
        Ok(text)
    }
}

fn notices(value: &mut Value, name: &str) -> Vec<String> {
    let Some(Value::Array(items)) = value.get_mut(name).map(Value::take) else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(|item| match item {
            Value::String(text) => Some(text),
            _ => None,
        })
        .collect()
}

/// The body of a request: its content type and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Body {
    pub content_type: &'static str,
    pub text: String,
}

impl Body {
    /// The form fields of the API, with each name and value encoded.
    pub fn form(fields: &[(&str, &str)]) -> Self {
        Self::form_fields(fields.iter().copied())
    }

    fn form_fields<'a>(fields: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let text = fields
            .into_iter()
            .map(|(name, value)| format!("{}={}", encode(name), encode(value)))
            .collect::<Vec<_>>()
            .join("&");
        Self {
            content_type: "application/x-www-form-urlencoded",
            text,
        }
    }

    /// Sends an object with simple values as form fields. Other bodies stay JSON.
    pub fn rest(text: &str) -> Self {
        if let Ok(serde_json::Value::Object(object)) = serde_json::from_str(text) {
            let mut fields = Vec::new();
            for (name, value) in &object {
                if let Some(list) = value.as_array() {
                    for value in list {
                        let Some(value) = form_value(value) else {
                            return Self::json(text);
                        };
                        fields.push((name.as_str(), value));
                    }
                } else if let Some(value) = form_value(value) {
                    fields.push((name.as_str(), value));
                } else {
                    return Self::json(text);
                }
            }
            return Self::form_fields(fields.iter().map(|(name, value)| (*name, value.as_ref())));
        }
        Self::json(text)
    }

    fn json(text: &str) -> Self {
        Self {
            content_type: "application/json",
            text: text.to_owned(),
        }
    }
}

fn form_value(value: &serde_json::Value) -> Option<std::borrow::Cow<'_, str>> {
    match value {
        serde_json::Value::String(text) => Some(text.as_str().into()),
        serde_json::Value::Bool(_) | serde_json::Value::Number(_) => Some(value.to_string().into()),
        _ => None,
    }
}

/// The HTTP client of one connection. Clones share the connection pool of `reqwest`.
#[derive(Clone)]
pub struct Api {
    base: String,
    http: reqwest::Client,
    authorization: Option<HeaderValue>,
    header: Option<(HeaderName, HeaderValue)>,
}

fn bad_header_char() -> ConnectError {
    ConnectError::new(
        "The user, the password, the token, or the header holds a character that HTTP does not accept.",
    )
}

/// The value of the `Authorization` header, by the sign-in choice of the connection.
fn authorization(target: &NetworkTarget) -> Result<Option<HeaderValue>, ConnectError> {
    let password = target
        .password
        .as_ref()
        .map_or("", |password| password.expose());
    let value = match target.prom.auth {
        PromAuth::Basic => {
            if target.user.is_empty() {
                return Ok(None);
            }
            let pair = format!("{}:{password}", target.user);
            format!(
                "Basic {}",
                base64::engine::general_purpose::STANDARD.encode(pair)
            )
        }
        PromAuth::Bearer => {
            if password.is_empty() {
                return Ok(None);
            }
            format!("Bearer {password}")
        }
        PromAuth::Header => {
            if password.is_empty() {
                return Ok(None);
            }
            password.to_owned()
        }
    };
    let mut value = HeaderValue::from_str(&value).map_err(|_| bad_header_char())?;
    value.set_sensitive(true);
    Ok(Some(value))
}

/// Reads the free header of the options. The parser of the address already checked its
/// form, so a header that HTTP refuses is a character that the header name or value
/// cannot hold.
fn free_header(target: &NetworkTarget) -> Result<Option<(HeaderName, HeaderValue)>, ConnectError> {
    let Some(header) = &target.prom.header else {
        return Ok(None);
    };
    let (name, value) = prom_header(header).map_err(ConnectError::new)?;
    let name = HeaderName::from_bytes(name.as_bytes()).map_err(|_| bad_header_char())?;
    let mut value = HeaderValue::from_str(&value).map_err(|_| bad_header_char())?;
    value.set_sensitive(true);
    Ok(Some((name, value)))
}

impl Api {
    pub fn new(target: &NetworkTarget) -> Result<Self, ConnectError> {
        let (base, http) = http::endpoint(target, text::VALUE_PROMETHEUS, None)?;
        Ok(Self {
            base,
            http,
            authorization: authorization(target)?,
            header: free_header(target)?,
        })
    }

    /// Sends a request and reads its answer, at most `limit` bytes. A status of an
    /// error is an answer too: the caller reads it.
    pub async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<&Body>,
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
        if let Some((name, value)) = &self.header {
            request = request.header(name.clone(), value.clone());
        }
        if let Some(body) = body {
            request = request
                .header(CONTENT_TYPE, body.content_type)
                .body(body.text.clone());
        }
        let mut response = request.send().await.map_err(network_error)?;
        let status = response.status().as_u16();
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(network_error)? {
            let len = bytes.len().saturating_add(chunk.len());
            if len > limit {
                return Err(decode::too_large());
            }
            if len > bytes.capacity() {
                let capacity = bytes.capacity().saturating_mul(2).max(len).min(limit);
                bytes.reserve_exact(capacity - bytes.len());
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(Answer {
            status,
            body: bytes,
            limit,
        })
    }

    /// Sends an internal GET request and returns its data.
    pub async fn read(&self, path: &str) -> Result<Value, ExecError> {
        let answer = self.send(Method::Get, path, None, INTERNAL_LIMIT).await?;
        Ok(answer.data()?.value)
    }
}

/// The kind of an error of the server by its HTTP status, when the body gives no
/// error type.
fn status_kind(status: u16) -> ErrorKind {
    match status {
        400 | 404 | 405 | 422 => ErrorKind::Syntax,
        401 => ErrorKind::Auth,
        403 => ErrorKind::Permission,
        408 | 504 => ErrorKind::Timeout,
        429 | 503 | 507 => ErrorKind::Resource,
        501 => ErrorKind::Unsupported,
        _ => ErrorKind::Other,
    }
}

/// The error of an answer of the API: `status` is `error`, and `errorType` and `error`
/// give its kind and its reason. An answer without that form gives the HTTP status.
fn server_error(status: u16, mut value: Value) -> ExecError {
    let kind = match value.get("errorType").and_then(Value::as_str) {
        Some("bad_data") => ErrorKind::Syntax,
        Some("timeout") => ErrorKind::Timeout,
        Some("unavailable") => ErrorKind::Resource,
        Some(_) => ErrorKind::Other,
        None => status_kind(status),
    };
    let message = match value.get_mut("error").map(Value::take) {
        Some(Value::String(reason)) => reason,
        _ if kind == ErrorKind::Timeout => text::PROMETHEUS_TIMED_OUT.to_owned(),
        _ => format!("The server answered with HTTP status {status}."),
    };
    ExecError::with_kind(kind, message)
}
