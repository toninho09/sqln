//! The command that gives the password of a connection, such as
//! `aws rds generate-db-auth-token`. It runs at each new session of the pool, and its
//! output is the password. A session that is open stays valid after its token expires.

use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use tokio::io::AsyncReadExt;
use tokio::process::{Child, Command};
use tokio_util::sync::CancellationToken;

use super::target::{Address, Engine, NetworkTarget, Secret};
use super::tunnel::Open;
use super::{Capabilities, ConnectError, Connector, ErrorKind, Fix, Session};
use crate::grid::printable;
use crate::sql::Dialect;
use crate::text;
use crate::trace::TraceContext;

/// The most bytes of the token. A token that is longer is not a token.
pub const TOKEN_BYTES: usize = 16 * 1024;
/// The last bytes of the messages of the command that an error shows.
const MESSAGE_BYTES: u64 = 2048;
/// The time that the command has, when the pool gives no shorter limit.
const COMMAND_LIMIT: Duration = Duration::from_secs(60);

/// Refuses a command that cannot work with the source.
pub fn check(command: &str, engine: Engine) -> Result<(), &'static str> {
    if !engine.accepts_password_command() {
        return Err(text::PASSWORD_COMMAND_ENGINE);
    }
    if command.trim().is_empty() || command.chars().any(|c| c.is_control() && c != '\t') {
        return Err(text::PASSWORD_COMMAND_LINE);
    }
    Ok(())
}

/// A connector that runs a command before each session, and uses its output as the
/// password.
pub struct TokenConnector {
    target: NetworkTarget,
    command: String,
    open: Open,
    /// Gives the dialect and the capabilities: the driver of the last session, or before
    /// it a driver that never connects.
    current: Mutex<Arc<dyn Connector>>,
    /// Ends each connect in progress at a release.
    released: CancellationToken,
    /// The user accepted a connection without TLS until the release. Each driver that
    /// a new token opens receives it.
    plain_allowed: AtomicBool,
}

impl TokenConnector {
    pub fn new(target: NetworkTarget, command: String, open: Open) -> Self {
        Self {
            current: Mutex::new(open(target.clone())),
            target,
            command,
            open,
            released: CancellationToken::new(),
            plain_allowed: AtomicBool::new(false),
        }
    }

    fn current(&self) -> Arc<dyn Connector> {
        self.current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    async fn session(&self, trace: Option<TraceContext>) -> Result<Box<dyn Session>, ConnectError> {
        let token = run(&self.command, &self.target).await?;
        let mut target = self.target.clone();
        target.password = Some(Secret::new(token));
        let connector = (self.open)(target);
        if self.plain_allowed.load(Ordering::SeqCst) {
            connector.allow_plain_tls();
        }
        let session = connector.connect_traced(trace).await.map_err(|mut error| {
            if error.password_refused {
                // The user cannot type a better password, so no question opens.
                error.password_refused = false;
                error.message = text::PASSWORD_COMMAND_REFUSED.to_owned();
            }
            error
        })?;
        *self.current.lock().unwrap_or_else(PoisonError::into_inner) = connector;
        Ok(session)
    }
}

#[async_trait]
impl Connector for TokenConnector {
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

    /// A release ends the connect, so a disconnect never waits for the command.
    async fn connect_traced(
        &self,
        trace: Option<TraceContext>,
    ) -> Result<Box<dyn Session>, ConnectError> {
        tokio::select! {
            biased;
            () = self.released.cancelled() => Err(ConnectError::new(text::PASSWORD_COMMAND_STOPPED)
                .kind(ErrorKind::Canceled)),
            session = self.session(trace) => session,
        }
    }

    async fn release(&self) {
        self.released.cancel();
        self.plain_allowed.store(false, Ordering::SeqCst);
    }

    fn allow_plain_tls(&self) {
        self.plain_allowed.store(true, Ordering::SeqCst);
    }
}

/// Runs the command, and returns its output as the token. A drop of this future stops
/// the command. Neither its output nor its messages go to a log.
async fn run(command: &str, target: &NetworkTarget) -> Result<String, ConnectError> {
    let mut process = Command::new("sh");
    process
        .args(["-c", command])
        .env("SQLN_USER", &target.user)
        .env(
            "SQLN_DATABASE",
            target.database.as_deref().unwrap_or_default(),
        )
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    match &target.address {
        Address::Tcp { host, port } => {
            process
                .env("SQLN_HOST", host)
                .env("SQLN_PORT", port.to_string());
        }
        Address::Socket(path) => {
            // The socket has no port, so the command never reads the one of SQLN.
            process.env("SQLN_HOST", path).env_remove("SQLN_PORT");
        }
    }
    // A new session has no terminal, so a question of the command cannot draw on the
    // screen of SQLN.
    // SAFETY: `setsid` is the only operation between `fork` and `exec`.
    #[expect(
        unsafe_code,
        reason = "the `setsid` of the standard library is unstable"
    )]
    unsafe {
        process.pre_exec(|| {
            rustix::process::setsid()?;
            Ok(())
        });
    }
    let mut child = process
        .spawn()
        .map_err(|error| refused(text::password_command_no_start(&error)))?;
    let mut group = Group::new(&child);
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(refused(text::PASSWORD_COMMAND_EMPTY.to_owned()));
    };
    let work = async {
        let mut token = Vec::new();
        let mut messages = Vec::new();
        let mut stdout = stdout.take(TOKEN_BYTES as u64 + 1);
        let mut stderr = stderr.take(MESSAGE_BYTES);
        // Each pipe is read to its end after the limit, and the rest is dropped. A command
        // that writes more than a limit never waits for a reader until the time ends.
        let out = async {
            let _ = stdout.read_to_end(&mut token).await;
            let _ = tokio::io::copy(stdout.get_mut(), &mut tokio::io::sink()).await;
        };
        let err = async {
            let _ = stderr.read_to_end(&mut messages).await;
            let _ = tokio::io::copy(stderr.get_mut(), &mut tokio::io::sink()).await;
        };
        let _ = tokio::join!(out, err);
        if token.len() > TOKEN_BYTES {
            return Err(refused(text::PASSWORD_COMMAND_LONG.to_owned()));
        }
        let waited = child.wait().await;
        group.stopped();
        let status = waited.map_err(|error| refused(text::password_command_no_start(&error)))?;
        if !status.success() {
            return Err(refused(text::password_command_ended(
                &status.to_string(),
                &first_line(&messages),
            )));
        }
        parse(&token)
    };
    tokio::time::timeout(COMMAND_LIMIT, work)
        .await
        .unwrap_or_else(|_| Err(refused(text::PASSWORD_COMMAND_LIMIT.to_owned())))
}

/// Returns the token: the output without the spaces around it.
fn parse(output: &[u8]) -> Result<String, ConnectError> {
    let text = String::from_utf8_lossy(output);
    let token = text.trim();
    if token.is_empty() {
        return Err(refused(text::PASSWORD_COMMAND_EMPTY.to_owned()));
    }
    if token.chars().any(char::is_control) {
        return Err(refused(text::PASSWORD_COMMAND_LINE_OUTPUT.to_owned()));
    }
    Ok(token.to_owned())
}

/// The first line of the messages of the command, without control characters.
fn first_line(messages: &[u8]) -> String {
    let text = String::from_utf8_lossy(messages);
    let line = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default();
    printable(line)
}

fn refused(message: String) -> ConnectError {
    ConnectError::new(message)
        .kind(ErrorKind::Connection)
        .fix(Some(Fix::PasswordCommand))
}

/// Ends the whole process group of the command when the run drops before the command.
struct Group(Option<rustix::process::Pid>);

impl Group {
    fn new(child: &Child) -> Self {
        let pid = child
            .id()
            .and_then(|id| i32::try_from(id).ok())
            .and_then(rustix::process::Pid::from_raw);
        Self(pid)
    }

    fn stopped(&mut self) {
        self.0 = None;
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        if let Some(pgid) = self.0 {
            let _ = rustix::process::kill_process_group(pgid, rustix::process::Signal::KILL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_token_is_the_output_without_the_spaces_around_it() {
        assert_eq!(parse(b"  token-1\n").unwrap(), "token-1");
    }

    #[test]
    fn an_empty_output_is_not_a_token() {
        assert_eq!(
            parse(b" \n").unwrap_err().message,
            text::PASSWORD_COMMAND_EMPTY
        );
    }

    #[test]
    fn an_output_with_two_lines_is_not_a_token() {
        assert_eq!(
            parse(b"one\ntwo\n").unwrap_err().message,
            text::PASSWORD_COMMAND_LINE_OUTPUT
        );
    }

    #[test]
    fn the_check_refuses_other_engines_and_empty_lines() {
        assert!(check("echo x", Engine::Postgres).is_ok());
        assert!(check("echo x", Engine::MySql).is_ok());
        assert_eq!(
            check("echo x", Engine::Redis),
            Err(text::PASSWORD_COMMAND_ENGINE)
        );
        assert_eq!(
            check("  ", Engine::Postgres),
            Err(text::PASSWORD_COMMAND_LINE)
        );
        assert_eq!(
            check("echo\nx", Engine::Postgres),
            Err(text::PASSWORD_COMMAND_LINE)
        );
    }
}
