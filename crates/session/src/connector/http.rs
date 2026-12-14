//! The HTTP client of the connectors that use an HTTP API, such as Databricks,
//! ClickHouse, and libSQL. The client uses the TLS rules of `tls`.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::time::Duration;

use reqwest::header::{CONTENT_LENGTH, HOST, HeaderMap, HeaderValue};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

use super::target::{Address, NetworkTarget, Tls, TlsFiles};
use super::{ConnectError, ErrorKind, ExecError, api, describe, tls};

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// The time between two TCP keepalive probes.
const KEEPALIVE: Duration = Duration::from_secs(30);
/// The redirects that a copy of a file follows. The client of a connector follows none,
/// because it sends the credentials of the user to one host.
const COPY_REDIRECTS: usize = 10;
/// A copy stops when no bytes arrive for this time.
const COPY_STALL: Duration = Duration::from_secs(60);

/// Builds a client. Without files, the client has no TLS. The client does not follow
/// redirects, because a redirect can send the credentials to a different host.
/// `read_timeout` is the time limit between two parts of an answer. Without it, TCP
/// keepalive finds a stopped connection, and a long statement can wait for its first
/// part.
pub fn client(
    files: Option<&TlsFiles>,
    read_timeout: Option<Duration>,
) -> Result<reqwest::Client, ConnectError> {
    build(builder(files, read_timeout)?)
}

fn builder(
    files: Option<&TlsFiles>,
    read_timeout: Option<Duration>,
) -> Result<reqwest::ClientBuilder, ConnectError> {
    let config = match files {
        Some(files) => tls::client_config(files)?,
        None => tls::unused_client_config()?,
    };
    let builder = reqwest::Client::builder()
        .tls_backend_preconfigured(config)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(CONNECT_TIMEOUT)
        .tcp_keepalive(KEEPALIVE);
    Ok(match read_timeout {
        Some(limit) => builder.read_timeout(limit),
        None => builder,
    })
}

fn build(builder: reqwest::ClientBuilder) -> Result<reqwest::Client, ConnectError> {
    builder
        .build()
        .map_err(|error| ConnectError::new(describe(&error.without_url())))
}

/// The text of a network error. The URL stays out, because it can hold a secret.
pub fn network_error(error: reqwest::Error) -> ExecError {
    let kind = if error.is_timeout() {
        ErrorKind::Timeout
    } else if error.is_connect() || error.is_request() || error.is_body() {
        ErrorKind::Connection
    } else {
        ErrorKind::Other
    };
    ExecError::with_kind(kind, describe(&error.without_url()))
}

/// The base address of a target and its client. The automatic TLS mode uses only its
/// first attempt, because the HTTP client gives no clear signal of a server without TLS.
/// `source` names the database in the error of a socket address.
pub fn endpoint(
    target: &NetworkTarget,
    source: &str,
    read_timeout: Option<Duration>,
) -> Result<(String, reqwest::Client), ConnectError> {
    let Address::Tcp { host, port } = &target.address else {
        return Err(ConnectError::new(format!(
            "A {source} connection needs a host, not a socket."
        )));
    };
    // Such a character ends the host in a URL. The password would go to another host
    // than the host that the interface shows.
    if host.contains(|c: char| c.is_whitespace() || c.is_control() || "/\\?#@%[]".contains(c)) {
        return Err(ConnectError::new(format!(
            "The host of the {source} connection holds a character that is not valid in a host."
        )));
    }
    let name = host;
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.clone()
    };
    let tls = target.first_tls();
    let (scheme, files) = match &tls {
        Tls::Verify(files) => ("https", Some(files)),
        _ => ("http", None),
    };
    let mut builder = builder(files, read_timeout)?;
    let mut url_port = *port;
    if let Some(local) = target.local_port {
        // The URL keeps the host name for TLS. The name resolves to this computer, the
        // URL takes the local port, and the `Host` header keeps the port of the server.
        // HTTP/2 would send the local port to the server in place of that header.
        let authority = HeaderValue::try_from(format!("{host}:{port}"))
            .map_err(|error| ConnectError::new(error.to_string()))?;
        builder = builder
            .resolve(name, SocketAddr::from((Ipv4Addr::LOCALHOST, local)))
            .default_headers(HeaderMap::from_iter([(HOST, authority)]))
            .no_proxy()
            .http1_only();
        url_port = local;
    }
    Ok((format!("{scheme}://{host}:{url_port}"), build(builder)?))
}

/// Returns true when `uri` names the host and the scheme of `base`. A server writes the
/// next page of a result at the address of its own protocol, so a port of 80 or 443 stays
/// out of the URI, and a tunnel keeps the port of the server. The port is not part of the
/// check: the host is what receives the credentials of the connection.
pub fn same_host(base: &str, uri: &str) -> bool {
    match (reqwest::Url::parse(base), reqwest::Url::parse(uri)) {
        (Ok(base), Ok(uri)) => base.scheme() == uri.scheme() && base.host_str() == uri.host_str(),
        _ => false,
    }
}

/// A client for a file at a URL that the user gave. It checks the certificate of the
/// server with the roots of the system, and it follows a limited number of redirects.
fn copy_client() -> Result<reqwest::Client, ConnectError> {
    let config = tls::client_config(&TlsFiles::default())?;
    build(
        reqwest::Client::builder()
            .tls_backend_preconfigured(config)
            .redirect(reqwest::redirect::Policy::limited(COPY_REDIRECTS))
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(COPY_STALL)
            .tcp_keepalive(KEEPALIVE),
    )
}

/// The size of the file at a URL, when the server tells it. A failure or an answer
/// without a length gives `None`: the copy does not depend on it.
pub async fn size(url: &str) -> Option<u64> {
    let client = copy_client().ok()?;
    let response = client
        .head(url)
        .timeout(CONNECT_TIMEOUT)
        .send()
        .await
        .ok()?;
    let response = response.error_for_status().ok()?;
    response
        .headers()
        .get(CONTENT_LENGTH)?
        .to_str()
        .ok()?
        .parse()
        .ok()
}

/// Copies the file at a URL to `dest`. The copy stops at `limit` bytes, when no bytes
/// arrive for a minute, or when `cancel` fires. `progress` receives the bytes so far and
/// the size that the server informed, when it did.
/// A failure leaves the part of the file on disk: the caller removes it.
pub async fn copy_to_file(
    url: &str,
    dest: &Path,
    limit: u64,
    cancel: CancellationToken,
    mut progress: impl FnMut(u64, Option<u64>) + Send,
) -> Result<u64, ExecError> {
    let stopped =
        |kind, reason: &str| ExecError::with_kind(kind, format!("The copy stopped: {reason}."));
    let client = copy_client().map_err(|error| ExecError::new(error.message))?;
    let mut response = tokio::select! {
        _ = cancel.cancelled() => return Err(stopped(ErrorKind::Canceled, "the user stopped it")),
        answer = client.get(url).send() => answer.map_err(network_error)?,
    };
    let status = response.status();
    if !status.is_success() {
        return Err(ExecError::with_kind(
            api::status_kind(status.as_u16()),
            format!(
                "The server did not send the file: HTTP {} {}.",
                status.as_u16(),
                status.canonical_reason().unwrap_or_default()
            ),
        ));
    }
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)
        .await
        .map_err(|error| ExecError::new(format!("The copy could not write the file: {error}")))?;
    let total = response
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok());
    let mut bytes = 0u64;
    loop {
        let chunk = tokio::select! {
            _ = cancel.cancelled() => return Err(stopped(ErrorKind::Canceled, "the user stopped it")),
            chunk = tokio::time::timeout(COPY_STALL, response.chunk()) => match chunk {
                Err(_) => return Err(stopped(ErrorKind::Timeout, "no bytes arrived for a minute")),
                Ok(Ok(Some(chunk))) => chunk,
                Ok(Ok(None)) => break,
                Ok(Err(error)) => return Err(network_error(error)),
            },
        };
        bytes += chunk.len() as u64;
        if bytes > limit {
            return Err(ExecError::with_kind(
                ErrorKind::Resource,
                format!("The file is larger than the limit of the copy ({limit} bytes)."),
            ));
        }
        file.write_all(&chunk).await.map_err(|error| {
            ExecError::new(format!("The copy could not write the file: {error}"))
        })?;
        progress(bytes, total);
    }
    file.flush()
        .await
        .map_err(|error| ExecError::new(format!("The copy could not write the file: {error}")))?;
    if cancel.is_cancelled() {
        return Err(stopped(ErrorKind::Canceled, "the user stopped it"));
    }
    Ok(bytes)
}
