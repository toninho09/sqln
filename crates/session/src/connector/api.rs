//! The HTTP API of a server with a JSON envelope, such as Prometheus and Loki: the
//! client with the credentials of the connection, the bodies, and the answers with a
//! memory limit. Do not write a request or an answer in a log: a request holds the
//! credentials, and an answer can hold data.

use base64::Engine as _;
use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, HeaderName, HeaderValue};
use serde_json::Value;

mod decode;

use crate::connector::http::{self, network_error};
use crate::connector::target::{HttpAuth, NetworkTarget, http_header};
use crate::connector::{ConnectError, ErrorKind, ExecError};
use sqln_rest_lang::elasticsearch::{Method, encode};

/// The limit of the answers of the internal reads, such as the lists of the explorer.
pub const INTERNAL_LIMIT: usize = 16 * 1024 * 1024;

/// Decodes one JSON message within the result memory budget.
pub fn decode_json(bytes: &[u8], limit: usize, messages: Messages) -> Result<Value, ExecError> {
    decode::value(bytes, limit, messages)
}

/// The messages of the errors of a server. Each connector gives the text of its source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Messages {
    /// The answer is larger than the memory limit.
    pub too_large: &'static str,
    /// The answer is not in the form that the connector reads.
    pub bad_answer: &'static str,
    /// The server stopped the query after a timeout, and its body gives no reason.
    pub timed_out: &'static str,
}

/// The status and the body of an answer.
#[derive(Debug)]
pub struct Answer {
    pub status: u16,
    body: Vec<u8>,
    limit: usize,
    messages: Messages,
}

/// The `data` of a successful envelope, with its notices.
pub struct Data {
    pub value: Value,
    pub warnings: Vec<String>,
    pub infos: Vec<String>,
}

impl Answer {
    /// Parses the body as one JSON value, such as the build information of a server
    /// without the envelope.
    pub fn value(&self) -> Result<Value, ExecError> {
        decode::value(&self.body, self.limit, self.messages)
    }

    pub fn is_success(&self) -> bool {
        (200..=299).contains(&self.status)
    }

    /// The raw body, for a source that reads it in its own form.
    pub fn into_body(self) -> Vec<u8> {
        self.body
    }

    pub fn data(&self) -> Result<Data, ExecError> {
        self.envelope()?
            .ok_or_else(|| ExecError::new(self.messages.bad_answer))
    }

    /// Returns `None` for a successful response outside the JSON envelope.
    pub fn envelope(&self) -> Result<Option<Data>, ExecError> {
        if !self.is_success() {
            return Err(self.error());
        }
        if self.body.iter().find(|byte| !byte.is_ascii_whitespace()) != Some(&b'{') {
            return Ok(None);
        }
        let mut value = match decode::value(&self.body, self.limit, self.messages) {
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
                Err(server_error(self.status, value, self.messages))
            }
            _ => Ok(None),
        }
    }

    /// Returns a plain-text response body without copying it.
    pub fn text(&self) -> Option<&str> {
        std::str::from_utf8(&self.body).ok()
    }

    pub fn error(&self) -> ExecError {
        match decode::value(&self.body, self.limit, self.messages) {
            Ok(value) => server_error(self.status, value, self.messages),
            Err(error) if error.kind == ErrorKind::Resource => error,
            Err(_) => server_error(self.status, Value::Null, self.messages),
        }
    }

    /// Returns a REST answer that does not use the JSON envelope.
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
                    return Err(decode::too_large(self.messages));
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
    messages: Messages,
}

fn bad_header_char() -> ConnectError {
    ConnectError::new(
        "The user, the password, the token, or the header holds a character that HTTP does not accept.",
    )
}

/// The form of the `Authorization` header of a connection.
#[derive(Clone, Copy)]
pub enum Scheme {
    /// The user and the password, as `Basic`.
    Basic,
    /// The password after a word, such as `Bearer` or `ApiKey`.
    Token(&'static str),
    /// The password is the whole value.
    Raw,
}

impl From<HttpAuth> for Scheme {
    fn from(auth: HttpAuth) -> Self {
        match auth {
            HttpAuth::Basic => Self::Basic,
            HttpAuth::Bearer => Self::Token("Bearer"),
            HttpAuth::Header => Self::Raw,
        }
    }
}

/// The value of the `Authorization` header in the form of `scheme`. A connection
/// without the user of `Basic`, or without the password of the other forms, sends none.
fn authorization(
    target: &NetworkTarget,
    scheme: Scheme,
) -> Result<Option<HeaderValue>, ConnectError> {
    let password = target
        .password
        .as_ref()
        .map_or("", |password| password.expose());
    let value = match scheme {
        Scheme::Basic => {
            if target.user.is_empty() {
                return Ok(None);
            }
            let pair = format!("{}:{password}", target.user);
            format!(
                "Basic {}",
                base64::engine::general_purpose::STANDARD.encode(pair)
            )
        }
        Scheme::Token(word) => {
            if password.is_empty() {
                return Ok(None);
            }
            format!("{word} {password}")
        }
        Scheme::Raw => {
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
    let Some(header) = &target.http.header else {
        return Ok(None);
    };
    let (name, value) = http_header(header).map_err(ConnectError::new)?;
    let name = HeaderName::from_bytes(name.as_bytes()).map_err(|_| bad_header_char())?;
    let mut value = HeaderValue::from_str(&value).map_err(|_| bad_header_char())?;
    value.set_sensitive(true);
    Ok(Some((name, value)))
}

impl Api {
    /// Builds the client of a connection. `source` names the server in the error of a
    /// socket address. `messages` gives the texts of the errors of the server.
    pub fn new(
        target: &NetworkTarget,
        source: &'static str,
        messages: Messages,
    ) -> Result<Self, ConnectError> {
        let mut api = Self::with_scheme(target, source, messages, target.http.auth.into())?;
        api.header = free_header(target)?;
        Ok(api)
    }

    /// Builds the client of a connection whose sign-in does not come from the HTTP
    /// options, such as Elasticsearch. It sends no free header.
    pub fn with_scheme(
        target: &NetworkTarget,
        source: &'static str,
        messages: Messages,
        scheme: Scheme,
    ) -> Result<Self, ConnectError> {
        let (base, http) = http::endpoint(target, source, None)?;
        Ok(Self {
            base,
            http,
            authorization: authorization(target, scheme)?,
            header: None,
            messages,
        })
    }

    /// The address of the server, such as `http://localhost:3100`, and the client of the
    /// connection, with its TLS rules and its credentials.
    pub fn endpoint(&self) -> (&str, &reqwest::Client) {
        (&self.base, &self.http)
    }

    /// The `Authorization` header of the connection, when the sign-in choice sets one.
    pub fn authorization(&self) -> Option<&HeaderValue> {
        self.authorization.as_ref()
    }

    /// The free header of the connection, as `Name: value`, when the text sets one.
    pub fn header(&self) -> Option<&(HeaderName, HeaderValue)> {
        self.header.as_ref()
    }

    /// The texts of the errors of the server.
    pub fn messages(&self) -> Messages {
        self.messages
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
        let content = body.map(|body| (body.content_type, body.text.as_str()));
        self.send_with(method, path, content, None, limit).await
    }

    /// Sends a request with the content type and the text of its body, and with one
    /// more header, such as the `X-Opaque-Id` of Elasticsearch.
    pub async fn send_with(
        &self,
        method: Method,
        path: &str,
        content: Option<(&'static str, &str)>,
        extra: Option<(&'static str, &str)>,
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
        if let Some((name, value)) = extra {
            request = request.header(name, value);
        }
        if let Some((content_type, text)) = content {
            request = request
                .header(CONTENT_TYPE, content_type)
                .body(text.to_owned());
        }
        let mut response = request.send().await.map_err(network_error)?;
        let status = response.status().as_u16();
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(network_error)? {
            let len = bytes.len().saturating_add(chunk.len());
            if len > limit {
                return Err(decode::too_large(self.messages));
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
            messages: self.messages,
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
pub fn status_kind(status: u16) -> ErrorKind {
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
/// The `errorType` of Prometheus sets the kind; the status of Loki sets it.
pub fn server_error(status: u16, mut value: Value, messages: Messages) -> ExecError {
    let kind = match value.get("errorType").and_then(Value::as_str) {
        Some("bad_data") => ErrorKind::Syntax,
        Some("timeout") => ErrorKind::Timeout,
        Some("unavailable") => ErrorKind::Resource,
        Some(_) => ErrorKind::Other,
        None => status_kind(status),
    };
    let message = match value.get_mut("error").map(Value::take) {
        Some(Value::String(reason)) => reason,
        _ if kind == ErrorKind::Timeout => messages.timed_out.to_owned(),
        _ => status_text(status),
    };
    ExecError::with_kind(kind, message)
}

/// The text of an error of a server that gives no reason with its HTTP status.
pub fn status_text(status: u16) -> String {
    format!("The server answered with HTTP status {status}.")
}
