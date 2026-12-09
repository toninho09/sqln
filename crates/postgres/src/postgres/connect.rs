//! Opening a connection: the driver configuration, TLS, the connection task, and the connect errors.

use std::future::poll_fn;
use std::io;
use std::net::{IpAddr, Ipv4Addr};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, ready};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpStream, UnixStream};
use tokio_postgres::config::SslMode;
use tokio_postgres::error::SqlState;
use tokio_postgres::{AsyncMessage, Config};
use tokio_postgres_rustls::MakeRustlsConnect;

use super::*;
use crate::fix::network_fix;
use crate::target::{Address, NetworkTarget, Tls};
use crate::{ConnectError, ErrorKind, TlsRefusal, TransactionState, describe, tls};

/// The driver configuration of one attempt. The target has a resolved TLS mode.
fn config(target: &NetworkTarget) -> Config {
    let mut config = Config::new();
    config.user(&target.user).application_name("sqln");
    config
        .keepalives(true)
        .keepalives_idle(Duration::from_secs(30))
        .keepalives_interval(Duration::from_secs(10))
        .keepalives_retries(3);
    if let Some(password) = &target.password {
        config.password(password.expose());
    }
    if let Some(database) = &target.database {
        config.dbname(database);
    }
    match &target.address {
        Address::Tcp { host, port } => {
            config.host(host);
            match target.local_port {
                // The host name stays for TLS. The TCP connection goes to the local port.
                Some(local) => config.hostaddr(IpAddr::V4(Ipv4Addr::LOCALHOST)).port(local),
                None => config.port(*port),
            };
        }
        Address::Socket(path) => {
            config.host_path(path);
        }
    }
    // `Prefer`, the driver default, accepts a server without TLS and gives no notice.
    // `AutoTls` does the fallback, so that the user sees it.
    config.ssl_mode(match target.tls {
        Tls::Disabled => SslMode::Disable,
        Tls::Verify(_) | Tls::Auto => SslMode::Require,
    });
    config
}

/// `SslMode::Disable` never uses the value that this function returns without TLS.
fn tls_connect(target: &NetworkTarget) -> Result<MakeRustlsConnect, ConnectError> {
    let files = match &target.tls {
        Tls::Verify(files) => tls::client_config(files)?,
        Tls::Disabled | Tls::Auto => tls::unused_client_config()?,
    };
    Ok(MakeRustlsConnect::new(files))
}

fn connect_error(error: &tokio_postgres::Error, address: &Address) -> ConnectError {
    let Some(database) = error.as_db_error() else {
        return ConnectError::new(describe(error))
            .kind(client_error_kind(error))
            .fix(network_fix(error, address));
    };
    let message = format!("{} ({})", database.message(), database.code().code());
    // `28000` also covers a rule of `pg_hba.conf`, which a new password does not change.
    if *database.code() == SqlState::INVALID_PASSWORD {
        ConnectError::refused_password(message)
    } else {
        ConnectError::new(message)
            .kind(state_kind(database.code()))
            .fix(state_fix(database.code()))
    }
}

/// The error of a socket before the protocol starts.
fn socket_error(error: &io::Error, address: &Address) -> ConnectError {
    ConnectError::new(error.to_string())
        .kind(ErrorKind::Connection)
        .fix(network_fix(error, address))
}

/// A plain attempt that the server refuses with `28000` can be a rule of `pg_hba.conf`
/// that accepts only TLS, so the automatic mode tries again with TLS.
fn plain_error(error: &tokio_postgres::Error, address: &Address) -> ConnectError {
    let refused = error
        .as_db_error()
        .is_some_and(|database| *database.code() == SqlState::INVALID_AUTHORIZATION_SPECIFICATION);
    let failure = connect_error(error, address);
    if refused {
        failure.tls_refused(TlsRefusal::ServerNeedsTls)
    } else {
        failure
    }
}

/// The driver calls the TLS connector only after the server answers `S` to the TLS
/// request. A TLS error before that call, without a database or socket error, is the
/// answer `N`: the server has no TLS.
fn tls_error(
    error: &tokio_postgres::Error,
    handshake: &AtomicBool,
    address: &Address,
) -> ConnectError {
    let refused = !handshake.load(Ordering::SeqCst)
        && error.as_db_error().is_none()
        && client_error_kind(error) == ErrorKind::Other;
    let failure = connect_error(error, address);
    if refused {
        failure.tls_refused(TlsRefusal::ServerHasNoTls)
    } else {
        failure
    }
}

/// Opens one session with the resolved TLS mode of `target`.
pub(super) async fn connect_once(target: NetworkTarget) -> Result<PostgresSession, ConnectError> {
    let tls = tls_connect(&target)?;
    let enabled = Arc::new(AtomicBool::new(false));
    let notices = Arc::new(Mutex::new(Notices::default()));
    let config = config(&target);
    let client = if matches!(target.tls, Tls::Disabled) {
        match &target.address {
            Address::Tcp { host, port } => {
                let socket = TcpStream::connect(target.dial(host, *port))
                    .await
                    .map_err(|error| socket_error(&error, &target.address))?;
                socket
                    .set_nodelay(true)
                    .map_err(|error| socket_error(&error, &target.address))?;
                let keepalive = socket2::TcpKeepalive::new()
                    .with_time(Duration::from_secs(30))
                    .with_interval(Duration::from_secs(10))
                    .with_retries(3);
                socket2::SockRef::from(&socket)
                    .set_tcp_keepalive(&keepalive)
                    .map_err(|error| socket_error(&error, &target.address))?;
                let (client, connection) = config
                    .connect_raw(
                        text_io::TextIo::new(socket, enabled.clone()),
                        tokio_postgres::NoTls,
                    )
                    .await
                    .map_err(|error| plain_error(&error, &target.address))?;
                drive(connection, notices.clone());
                client
            }
            Address::Socket(folder) => {
                let socket = UnixStream::connect(folder.join(format!(".s.PGSQL.{DEFAULT_PORT}")))
                    .await
                    .map_err(|error| socket_error(&error, &target.address))?;
                let (client, connection) = config
                    .connect_raw(
                        text_io::TextIo::new(socket, enabled.clone()),
                        tokio_postgres::NoTls,
                    )
                    .await
                    .map_err(|error| connect_error(&error, &target.address))?;
                drive(connection, notices.clone());
                client
            }
        }
    } else {
        let handshake = Arc::new(AtomicBool::new(false));
        let (client, connection) = config
            .connect(text_io::TextTls {
                inner: tls.clone(),
                enabled: enabled.clone(),
                handshake: handshake.clone(),
            })
            .await
            .map_err(|error| tls_error(&error, &handshake, &target.address))?;
        drive(connection, notices.clone());
        client
    };
    enabled.store(true, Ordering::SeqCst);
    let canceller = Arc::new(PostgresCanceller {
        token: client.cancel_token(),
        target: target.clone(),
        tls,
    });
    Ok(PostgresSession {
        client,
        canceller,
        transaction: TransactionState::None,
        notices,
        connect_notice: None,
        statements_lost: false,
        trace: None,
    })
}

fn drive<S, T>(mut connection: tokio_postgres::Connection<S, T>, notices: Arc<Mutex<Notices>>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    T: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        while let Some(message) = poll_fn(|context| connection.poll_message(context)).await {
            match message {
                Ok(AsyncMessage::Notice(notice)) => {
                    if let Ok(mut notices) = notices.lock() {
                        notices.push(with_detail(
                            format!("{}: {}", notice.severity(), notice.message()),
                            &notice,
                        ));
                    }
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
    });
}

/// Reads to the end of the connection after its shutdown. The driver returns after
/// it writes the cancel request, and the server handles the request some time later.
/// The server closes the connection after that work, so the end of this stream proves
/// that the request cannot reach a statement that starts later.
pub(super) struct UntilClosed<S> {
    pub(super) stream: S,
    pub(super) shut_down: bool,
}

impl<S: AsyncRead + Unpin> AsyncRead for UntilClosed<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(context, buffer)
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncWrite for UntilClosed<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write(context, data)
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        if !self.shut_down {
            ready!(Pin::new(&mut self.stream).poll_shutdown(context))?;
            self.shut_down = true;
        }
        let mut space = [0; 64];
        loop {
            let mut buffer = ReadBuf::new(&mut space);
            match ready!(Pin::new(&mut self.stream).poll_read(context, &mut buffer)) {
                Ok(()) if buffer.filled().is_empty() => return Poll::Ready(Ok(())),
                Ok(()) => {}
                // The server can reset the connection when it closes it.
                Err(_) => return Poll::Ready(Ok(())),
            }
        }
    }
}
