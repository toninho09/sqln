//! A failure with the configuration change that can correct it. A driver reads the
//! cause from a code, an error type, or a setting, never from the error text.

use crate::text;

/// A configuration that can cause a failure. Each value names the cause and the field
/// that the user can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix {
    /// The TLS mode needs TLS, and the server has no TLS.
    TlsOff,
    /// The TLS mode is off, and the server needs TLS.
    TlsOn,
    /// Automatic TLS reached a remote server without TLS, and the user has not accepted
    /// a connection without TLS.
    PlainFallback,
    /// SQLN does not trust the authority of the server certificate.
    CertificateIssuer,
    /// The server certificate is for another name.
    CertificateName,
    /// The server certificate is expired or not valid yet.
    CertificateDate,
    /// The database does not exist.
    Database,
    /// SQLN cannot find or reach the host.
    Host,
    /// Nothing accepts connections at the port.
    Port,
    /// The command before the connection did not open its local port.
    PreConnect,
    /// The password command failed or wrote no token.
    PasswordCommand,
    /// The socket file does not exist.
    Socket,
    /// SQLN cannot open the database file.
    File,
    /// A rule of the server refuses the user, the host, or the TLS mode.
    ServerRule,
    /// The server has no free connection.
    PoolLimit,
    /// The connection time limit ended.
    ConnectLimit,
    /// The `Read only` setting of the connection refused a write.
    ReadOnly,
    /// The server, the file, or the transaction refused a write.
    ServerReadOnly,
    /// The user of the connection lacks a privilege.
    Privilege,
    /// The statement time limit of the connection ended.
    SqlTimeout,
    /// Another process holds the lock of the database file.
    LockLimit,
}

impl Fix {
    /// Returns the line that tells the user what to change.
    pub fn hint(self) -> String {
        text::fix_hint(self)
    }
}

/// An error text and the configuration change that can correct it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Failure {
    pub message: String,
    pub fix: Option<Fix>,
}

impl Failure {
    pub fn new(message: impl Into<String>, fix: Option<Fix>) -> Self {
        Self {
            message: message.into(),
            fix,
        }
    }

    /// Returns the hint line, when the failure has a known cause.
    pub fn hint(&self) -> Option<String> {
        self.fix.map(Fix::hint)
    }

    /// Returns the message and the hint on one line, for a place with one line only.
    pub fn one_line(&self) -> String {
        match self.hint() {
            Some(hint) => format!("{} {hint}", self.message),
            None => self.message.clone(),
        }
    }

    /// Returns the message and the hint on two lines.
    pub fn two_lines(&self) -> String {
        match self.hint() {
            Some(hint) => format!("{}\n{hint}", self.message),
            None => self.message.clone(),
        }
    }
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::new(message, None)
    }
}

impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        Self::new(message, None)
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// The cause of a failure, read from the code of the driver and never from its text. The
/// runtime uses it to decide what happens to the session. A driver that cannot tell
/// leaves `Other`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ErrorKind {
    /// The database refused the statement: syntax, an unknown name, or a wrong type.
    Syntax,
    /// The account lacks a privilege for the statement or the object.
    Permission,
    /// The database refused the account, its password, or a rule of access.
    Auth,
    /// The connection stopped or could not start. The session cannot run again.
    Connection,
    /// A time limit of the database or of the network ended the work.
    Timeout,
    /// A cancel request stopped the statement.
    Canceled,
    /// The database lacks memory, disk, connections, or another limit.
    Resource,
    /// The database or the connector does not support the request.
    Unsupported,
    #[default]
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExecError {
    pub message: String,
    /// Byte offset of the error in the statement, when the database reports it.
    pub offset: Option<usize>,
    pub kind: ErrorKind,
    /// The configuration that can correct the failure, read from a code or a setting.
    pub fix: Option<Fix>,
}

impl std::fmt::Display for ExecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl ExecError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            offset: None,
            kind: ErrorKind::Other,
            fix: None,
        }
    }

    pub fn with_kind(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self::new(message).kind(kind)
    }

    #[must_use]
    pub fn kind(mut self, kind: ErrorKind) -> Self {
        self.kind = kind;
        self
    }

    #[must_use]
    pub fn at(mut self, offset: Option<usize>) -> Self {
        self.offset = offset;
        self
    }

    #[must_use]
    pub fn fix(mut self, fix: Option<Fix>) -> Self {
        self.fix = fix;
        self
    }

    /// Returns true when the session of this error cannot run another statement.
    pub fn closes_session(&self) -> bool {
        self.kind == ErrorKind::Connection
    }
}

impl From<ExecError> for Failure {
    fn from(error: ExecError) -> Self {
        Failure::new(error.message, error.fix)
    }
}
