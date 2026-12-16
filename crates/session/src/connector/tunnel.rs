//! The command that runs before a connection, such as `ssh -L`. The command forwards a
//! free local port to the database, and the driver sends its TCP traffic to that port.
//! The host name of the connection stays for TLS, trust, and the password.

use std::net::{IpAddr, Ipv4Addr, TcpListener};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;
use tokio::process::{Child, ChildStderr, Command};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use super::target::{Address, Engine, NetworkTarget};
use super::{Capabilities, ConnectError, Connector, ErrorKind, Fix, Session};
use crate::grid::printable;
use crate::sql::Dialect;
use crate::text;
use crate::trace::TraceContext;

/// The variable that gives the free local port to the command.
pub const LOCAL_PORT_VARIABLE: &str = "SQLN_LOCAL_PORT";

/// The script that runs the command of the user. SQLN holds the other end of its
/// standard input. The end of that pipe, also after a kill of SQLN, stops each process
/// of the command.
const WRAPPER: &str = "exec 3<&0; sh -c \"$1\" 0</dev/null 3<&- & inner=$!; \
    ( trap '' TERM; cat <&3 >/dev/null; kill -TERM 0; kill -CONT 0 ) & \
    wait \"$inner\"; status=$?; trap '' TERM; kill -TERM 0; exit $status";
/// The time between two checks of the local port.
const PORT_CHECK: Duration = Duration::from_millis(100);
/// The last bytes of the messages of the command that an error shows.
const MESSAGE_BYTES: usize = 2048;
/// The wait for the last messages of a command that ended.
const MESSAGE_LIMIT: Duration = Duration::from_secs(1);

/// Refuses a command that cannot work with the source. `host` is the host of the
/// connection.
pub fn check(command: &str, engine: Engine, host: &str) -> Result<(), &'static str> {
    if !engine.accepts_pre_connect() {
        return Err(text::PRE_CONNECT_ENGINE);
    }
    if host.starts_with('/') {
        return Err(text::PRE_CONNECT_SOCKET);
    }
    if command.trim().is_empty() || command.chars().any(|c| c.is_control() && c != '\t') {
        return Err(text::PRE_CONNECT_LINE);
    }
    if !command.contains(LOCAL_PORT_VARIABLE) {
        return Err(text::PRE_CONNECT_PORT);
    }
    let literal = host.trim_start_matches('[').trim_end_matches(']');
    if engine.uses_http() && literal.parse::<IpAddr>().is_ok() {
        // The HTTP client sends a name to the local port, but never an address.
        return Err(text::PRE_CONNECT_ADDRESS);
    }
    Ok(())
}

/// Builds the connector of a driver for one target.
pub type Open = fn(NetworkTarget) -> Arc<dyn Connector>;

/// A connector that runs a command first. Nothing starts before the first session.
pub struct TunnelConnector {
    target: NetworkTarget,
    command: String,
    open: Open,
    /// Gives the dialect and the capabilities: the driver that opened the last session,
    /// or before it a driver that never connects. The part of the dialect that a session
    /// reads, such as the MySQL mode, stays in the driver that opened the session.
    current: Mutex<Arc<dyn Connector>>,
    running: tokio::sync::Mutex<Option<Running>>,
    /// Ends each connect in progress at a release.
    released: CancellationToken,
    /// The user accepted a connection without TLS until the release. Each driver that
    /// a new command opens receives it.
    plain_allowed: AtomicBool,
}

impl TunnelConnector {
    pub fn new(target: NetworkTarget, command: String, open: Open) -> Self {
        Self {
            current: Mutex::new(open(target.clone())),
            target,
            command,
            open,
            running: tokio::sync::Mutex::new(None),
            plain_allowed: AtomicBool::new(false),
            released: CancellationToken::new(),
        }
    }

    /// Uses the command that runs. A command that ended gets a new one.
    async fn session(&self, trace: Option<TraceContext>) -> Result<Box<dyn Session>, ConnectError> {
        let mut slot = self.running.lock().await;
        if let Some(running) = slot.as_mut()
            && running.ended().is_none()
        {
            let connector = running.connector.clone();
            drop(slot);
            self.pass_plain(&*connector);
            return connector.connect_traced(trace).await;
        }
        *slot = None;
        // A new command stays only after its first session. A failure or a cancel drops
        // it, and the drop stops it.
        let running = self.start().await?;
        // The acceptance can come while the command starts, so the driver reads it
        // only before its connect.
        self.pass_plain(&*running.connector);
        let session = running.connector.connect_traced(trace).await?;
        *self.current.lock().unwrap_or_else(PoisonError::into_inner) = running.connector.clone();
        *slot = Some(running);
        Ok(session)
    }

    /// Gives a driver the acceptance of a connection without TLS, when the user gave it.
    fn pass_plain(&self, connector: &dyn Connector) {
        if self.plain_allowed.load(Ordering::SeqCst) {
            connector.allow_plain_tls();
        }
    }

    fn current(&self) -> Arc<dyn Connector> {
        self.current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Starts the command, and waits until its local port accepts a connection. A drop
    /// of this future stops the command.
    async fn start(&self) -> Result<Running, ConnectError> {
        let Address::Tcp { host, port } = &self.target.address else {
            return Err(refused(text::PRE_CONNECT_SOCKET));
        };
        // The listener closes at once, so the command can take the port.
        let local = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .and_then(|listener| listener.local_addr())
            .map_err(|error| refused(text::pre_connect_no_port(&error)))?
            .port();
        let mut command = Command::new("sh");
        command
            .args(["-c", WRAPPER, "sqln-tunnel", &self.command])
            .env(LOCAL_PORT_VARIABLE, local.to_string())
            .env("SQLN_HOST", host)
            .env("SQLN_PORT", port.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        // A new session has no terminal, so a question of the command, such as a password
        // of `ssh`, cannot draw on the screen of SQLN. It also puts each process of the
        // command in one group.
        // SAFETY: `setsid` is the only operation between `fork` and `exec`.
        #[expect(
            unsafe_code,
            reason = "the `setsid` of the standard library is unstable"
        )]
        unsafe {
            command.pre_exec(|| {
                rustix::process::setsid()?;
                Ok(())
            });
        }
        let mut child = command
            .spawn()
            .map_err(|error| refused(text::pre_connect_no_start(&error)))?;
        let messages = Messages::read(child.stderr.take());
        let mut target = self.target.clone();
        target.local_port = Some(local);
        let mut running = Running {
            child,
            connector: (self.open)(target),
        };
        loop {
            if let Some(status) = running.ended() {
                // The end of the pipe stops the last processes, so the messages end.
                drop(running);
                let messages = messages.last().await;
                return Err(refused(text::pre_connect_ended(&status, &messages)));
            }
            if TcpStream::connect((Ipv4Addr::LOCALHOST, local))
                .await
                .is_ok()
            {
                return Ok(running);
            }
            tokio::time::sleep(PORT_CHECK).await;
        }
    }
}

#[async_trait]
impl Connector for TunnelConnector {
    fn dialect(&self) -> Dialect {
        self.current().dialect()
    }

    fn dialect_known(&self) -> bool {
        self.current().dialect_known()
    }

    fn capabilities(&self) -> Capabilities {
        self.current().capabilities()
    }

    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError> {
        self.connect_traced(None).await
    }

    /// A release ends the connect, so a disconnect never waits for a command that opens
    /// no port.
    async fn connect_traced(
        &self,
        trace: Option<TraceContext>,
    ) -> Result<Box<dyn Session>, ConnectError> {
        // A release that comes with the session wins, so no session outlives its command.
        tokio::select! {
            biased;
            () = self.released.cancelled() => Err(ConnectError::new(text::PRE_CONNECT_STOPPED)
                .kind(ErrorKind::Canceled)),
            session = self.session(trace) => session,
        }
    }

    async fn release(&self) {
        self.released.cancel();
        self.plain_allowed.store(false, Ordering::SeqCst);
        *self.running.lock().await = None;
    }

    /// The driver of the command reads it at its next connect.
    fn allow_plain_tls(&self) {
        self.plain_allowed.store(true, Ordering::SeqCst);
    }
}

/// One command that runs, and the driver that uses its port. A drop closes the standard
/// input of the child, and that stops the command.
struct Running {
    child: Child,
    connector: Arc<dyn Connector>,
}

impl Running {
    /// Returns the status of a command that ended.
    fn ended(&mut self) -> Option<String> {
        match self.child.try_wait() {
            Ok(status) => status.map(|status| status.to_string()),
            // SQLN cannot follow the command any more.
            Err(error) => Some(error.to_string()),
        }
    }
}

/// The last messages of the command, from its standard error. They never go to a log.
struct Messages {
    bytes: Arc<Mutex<Vec<u8>>>,
    reader: Option<JoinHandle<()>>,
}

impl Messages {
    fn read(pipe: Option<ChildStderr>) -> Self {
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let kept = bytes.clone();
        let reader = pipe.map(|mut pipe| {
            tokio::spawn(async move {
                let mut part = [0; 512];
                while let Ok(read @ 1..) = pipe.read(&mut part).await {
                    let mut bytes = kept.lock().unwrap_or_else(PoisonError::into_inner);
                    bytes.extend_from_slice(&part[..read]);
                    let extra = bytes.len().saturating_sub(MESSAGE_BYTES);
                    bytes.drain(..extra);
                }
            })
        });
        Self { bytes, reader }
    }

    /// Waits for the end of the messages, and returns them on one line.
    async fn last(self) -> String {
        if let Some(reader) = self.reader {
            let _ = tokio::time::timeout(MESSAGE_LIMIT, reader).await;
        }
        let bytes = self.bytes.lock().unwrap_or_else(PoisonError::into_inner);
        let text = String::from_utf8_lossy(&bytes);
        let lines: Vec<&str> = text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .collect();
        printable(&lines.join(" "))
    }
}

fn refused(message: impl Into<String>) -> ConnectError {
    ConnectError::new(message)
        .kind(ErrorKind::Connection)
        .fix(Some(Fix::PreConnect))
}
