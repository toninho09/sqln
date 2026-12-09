//! Opening a connection: the connection settings, the TLS probe, and the stream.

use std::sync::Arc;
use std::time::Duration;

use redis::aio::MultiplexedConnection;
use redis::{AsyncConnectionConfig, ErrorKind, ProtocolVersion, RedisConnectionInfo, RedisError};
use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_rustls::TlsConnector;

use super::*;
use crate::fix::network_fix;
use crate::target::{Address, NetworkTarget, Tls};
use crate::text;
use crate::{ConnectError, ErrorKind as Kind, TlsRefusal, describe, tls};

fn connect_failed(error: impl std::fmt::Display) -> ConnectError {
    ConnectError::new(error.to_string())
}

/// The error of the socket or of TLS before the protocol starts.
fn socket_failed(error: &std::io::Error, address: &Address) -> ConnectError {
    ConnectError::new(error.to_string())
        .kind(Kind::Connection)
        .fix(network_fix(error, address))
}

/// `NOAUTH` means that the server needs a password and the connection has none.
fn connect_error(error: &RedisError) -> ConnectError {
    let refused = error.kind() == ErrorKind::AuthenticationFailed
        || matches!(error.code(), Some("NOAUTH" | "WRONGPASS"));
    if refused {
        ConnectError::refused_password(describe(error))
    } else {
        ConnectError::new(describe(error)).kind(error_kind(error))
    }
}

fn connection_info(target: &NetworkTarget) -> Result<RedisConnectionInfo, ConnectError> {
    let database = target
        .database
        .as_deref()
        .map_or(Ok(0), str::parse::<i64>)
        .map_err(|_| ConnectError::new(text::FORM_REDIS_DATABASE))?;
    let mut info = RedisConnectionInfo::default()
        .set_protocol(ProtocolVersion::RESP3)
        .set_db(database);
    if !target.user.is_empty() {
        info = info.set_username(&target.user);
    }
    if let Some(password) = &target.password {
        info = info.set_password(password.expose());
    }
    Ok(info)
}

/// A connection to the server, with or without TLS.
pub(super) trait Transport: AsyncRead + AsyncWrite + Unpin + Send + Sync {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send + Sync> Transport for T {}
type Stream = Box<dyn Transport>;

/// Starts the driver on a stream. The runner holds the time limits, because the limits
/// of the driver would stop a command that waits, such as `BLPOP`.
pub(super) async fn start(
    info: &RedisConnectionInfo,
    stream: Stream,
) -> Result<MultiplexedConnection, ConnectError> {
    let config = AsyncConnectionConfig::new().set_response_timeout(None);
    let (conn, driver) = MultiplexedConnection::new_with_config(info, stream, config)
        .await
        .map_err(|error| connect_error(&error))?;
    tokio::spawn(driver);
    Ok(conn)
}

/// The wait for the first byte of the answer to the probe.
const PROBE_LIMIT: Duration = Duration::from_secs(3);

/// Sends `PING` without TLS and without a password, and returns true when the first byte
/// of the answer is a RESP type. A server with TLS closes the connection, sends a TLS
/// alert, or waits. A plain server can wait for the line end of a TLS request, so the
/// automatic mode asks with this probe before the TLS request.
async fn speaks_resp(host: &str, port: u16) -> Result<bool, ConnectError> {
    let mut stream = TcpStream::connect((host, port))
        .await
        .map_err(connect_failed)?;
    if stream.write_all(b"PING\r\n").await.is_err() {
        return Ok(false);
    }
    let mut first = [0; 1];
    let answer = timeout(PROBE_LIMIT, stream.read(&mut first)).await;
    Ok(matches!(answer, Ok(Ok(1))) && b"+-:$*_#,(!=%~>|".contains(&first[0]))
}

/// In the automatic mode, the probe refuses an attempt that the server cannot accept,
/// before the password goes to the server.
async fn probe(host: &str, port: u16, tls_mode: &Tls) -> Result<(), ConnectError> {
    let resp = speaks_resp(host, port).await?;
    match tls_mode {
        Tls::Verify(_) if resp => Err(ConnectError::new(text::REDIS_SERVER_HAS_NO_TLS)
            .tls_refused(TlsRefusal::ServerHasNoTls)),
        Tls::Disabled if !resp => {
            Err(ConnectError::new(text::REDIS_SERVER_NEEDS_TLS)
                .tls_refused(TlsRefusal::ServerNeedsTls))
        }
        _ => Ok(()),
    }
}

/// Opens the TCP connection of `target`, whose address names `name` and `port`.
async fn open_tcp(
    target: &NetworkTarget,
    name: &str,
    port: u16,
    auto: bool,
) -> Result<Stream, ConnectError> {
    let tls_mode = &target.tls;
    let (host, port) = target.dial(name, port);
    if auto {
        probe(host, port, tls_mode).await?;
    }
    let address = Address::Tcp {
        host: host.to_owned(),
        port,
    };
    let failed = |error: std::io::Error| socket_failed(&error, &address);
    let stream = TcpStream::connect((host, port)).await.map_err(failed)?;
    stream.set_nodelay(true).map_err(failed)?;
    let Tls::Verify(files) = tls_mode else {
        return Ok(Box::new(stream));
    };
    let config = tls::client_config(files)?;
    let name = ServerName::try_from(name.to_owned()).map_err(connect_failed)?;
    let stream = TlsConnector::from(Arc::new(config))
        .connect(name, stream)
        .await
        .map_err(failed)?;
    Ok(Box::new(stream))
}

#[cfg(unix)]
async fn open_socket(path: &std::path::Path, tls_mode: &Tls) -> Result<Stream, ConnectError> {
    if matches!(tls_mode, Tls::Verify(_)) {
        return Err(ConnectError::new(text::REDIS_SOCKET_TLS));
    }
    let stream = tokio::net::UnixStream::connect(path)
        .await
        .map_err(|error| socket_failed(&error, &Address::Socket(path.to_owned())))?;
    Ok(Box::new(stream))
}

#[cfg(not(unix))]
async fn open_socket(_path: &std::path::Path, _tls_mode: &Tls) -> Result<Stream, ConnectError> {
    Err(ConnectError::new(text::REDIS_NO_SOCKET))
}

/// Opens the stream of a target, with the TLS rule of SQLN. `auto` is true for an
/// attempt of the automatic mode.
pub(super) async fn open_stream(
    target: &NetworkTarget,
    auto: bool,
) -> Result<Stream, ConnectError> {
    match &target.address {
        Address::Tcp { host, port } => open_tcp(target, host, *port, auto).await,
        Address::Socket(path) => open_socket(path, &target.tls).await,
    }
}

pub(super) async fn open(
    target: &NetworkTarget,
    auto: bool,
) -> Result<MultiplexedConnection, ConnectError> {
    let info = connection_info(target)?;
    start(&info, open_stream(target, auto).await?).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TlsRefusal;
    use crate::connector::target::TlsFiles;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Starts a server that reads the probe and then sends `answer`, or closes the
    /// connection without an answer.
    async fn fake_server(answer: Option<&'static [u8]>) -> u16 {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut probe = [0; 6];
            stream.read_exact(&mut probe).await.unwrap();
            assert_eq!(&probe, b"PING\r\n");
            if let Some(answer) = answer {
                stream.write_all(answer).await.unwrap();
            }
        });
        port
    }

    fn probe_answer(answer: Option<&'static [u8]>, tls_mode: &Tls) -> Result<(), ConnectError> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let port = fake_server(answer).await;
            probe("127.0.0.1", port, tls_mode).await
        })
    }

    #[test]
    fn a_resp_answer_to_the_probe_is_a_server_without_tls() {
        let verify = Tls::Verify(TlsFiles::default());
        for answer in [&b"-NOAUTH Authentication required.\r\n"[..], b"+PONG\r\n"] {
            let error = probe_answer(Some(answer), &verify).unwrap_err();
            assert_eq!(error.tls_refused, Some(TlsRefusal::ServerHasNoTls));
            assert!(probe_answer(Some(answer), &Tls::Disabled).is_ok());
        }
    }

    #[test]
    fn a_closed_connection_or_a_tls_alert_is_a_server_that_needs_tls() {
        let verify = Tls::Verify(TlsFiles::default());
        for answer in [None, Some(&[0x15_u8, 0x03, 0x03][..])] {
            let error = probe_answer(answer, &Tls::Disabled).unwrap_err();
            assert_eq!(error.tls_refused, Some(TlsRefusal::ServerNeedsTls));
            assert!(probe_answer(answer, &verify).is_ok());
        }
    }
}
