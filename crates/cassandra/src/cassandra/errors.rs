//! Reads the cause of a driver error. The driver keeps the error of the server, or of the
//! socket, inside several layers, and some layers do not give it as a source.

use std::io;

use scylla::errors::{
    ConnectionError, ConnectionPoolError, ConnectionSetupRequestErrorKind, DbError, MetadataError,
    MetadataFetchErrorKind, NewSessionError, NextPageError, NextRowError, PagerExecutionError,
    PrepareError, RequestAttemptError, RequestError, SchemaAgreementError, UseKeyspaceError,
};

use crate::connector::fix::network_fix;
use crate::connector::target::Address;
use crate::connector::{ConnectError, ErrorKind, ExecError, describe};
use crate::text;

/// The cause of a failure that SQLN can read.
pub enum Cause<'a> {
    /// The server refused the request, with its text.
    Server(&'a DbError, &'a str),
    /// The server asks for a user and a password, and the connection has none.
    NoCredentials,
    Socket(&'a io::Error),
    Timeout,
}

impl Cause<'_> {
    fn kind(&self) -> ErrorKind {
        match self {
            Cause::Server(error, _) => server_kind(error),
            Cause::NoCredentials => ErrorKind::Auth,
            Cause::Socket(_) => ErrorKind::Connection,
            Cause::Timeout => ErrorKind::Timeout,
        }
    }
}

/// The kind of an error code of the server.
fn server_kind(error: &DbError) -> ErrorKind {
    match error {
        DbError::SyntaxError | DbError::Invalid => ErrorKind::Syntax,
        DbError::AuthenticationError => ErrorKind::Auth,
        DbError::Unauthorized => ErrorKind::Permission,
        DbError::ReadTimeout { .. } | DbError::WriteTimeout { .. } => ErrorKind::Timeout,
        DbError::Unavailable { .. }
        | DbError::Overloaded
        | DbError::IsBootstrapping
        | DbError::RateLimitReached { .. } => ErrorKind::Resource,
        _ => ErrorKind::Other,
    }
}

fn attempt(error: &RequestAttemptError) -> Option<Cause<'_>> {
    match error {
        RequestAttemptError::DbError(error, message) => Some(Cause::Server(error, message)),
        _ => None,
    }
}

fn connection(error: &ConnectionError) -> Option<Cause<'_>> {
    match error {
        ConnectionError::IoError(error) => Some(Cause::Socket(error)),
        ConnectionError::ConnectionSetupRequestError(error) => match &error.error {
            ConnectionSetupRequestErrorKind::DbError(error, message) => {
                Some(Cause::Server(error, message))
            }
            ConnectionSetupRequestErrorKind::MissingAuthentication => Some(Cause::NoCredentials),
            _ => None,
        },
        ConnectionError::UseKeyspaceError(error) => use_keyspace(error),
        _ => None,
    }
}

fn pool(error: &ConnectionPoolError) -> Option<Cause<'_>> {
    match error {
        ConnectionPoolError::Broken {
            last_connection_error,
        } => connection(last_connection_error),
        _ => None,
    }
}

fn request(error: &RequestError) -> Option<Cause<'_>> {
    match error {
        RequestError::ConnectionPoolError(error) => pool(error),
        RequestError::RequestTimeout(_) => Some(Cause::Timeout),
        RequestError::LastAttemptError(error) => attempt(error),
        _ => None,
    }
}

pub fn prepare(error: &PrepareError) -> Option<Cause<'_>> {
    match error {
        PrepareError::ConnectionPoolError(error) => pool(error),
        PrepareError::AllAttemptsFailed { first_attempt } => attempt(first_attempt),
        _ => None,
    }
}

pub fn use_keyspace(error: &UseKeyspaceError) -> Option<Cause<'_>> {
    match error {
        UseKeyspaceError::RequestError(error) => attempt(error),
        UseKeyspaceError::RequestTimeout(_) => Some(Cause::Timeout),
        _ => None,
    }
}

fn schema_agreement(error: &SchemaAgreementError) -> Option<Cause<'_>> {
    match error {
        SchemaAgreementError::ConnectionPoolError(error) => pool(error),
        SchemaAgreementError::PrepareError(error) => prepare(error),
        SchemaAgreementError::RequestError(error) => attempt(error),
        SchemaAgreementError::Timeout(_) => Some(Cause::Timeout),
        _ => None,
    }
}

fn metadata(error: &MetadataError) -> Option<Cause<'_>> {
    match error {
        MetadataError::ConnectionPoolError(error) => pool(error),
        MetadataError::FetchError(error) => match &error.error {
            MetadataFetchErrorKind::PrepareError(error) => attempt(error),
            MetadataFetchErrorKind::NextRowError(error) => next_row(error),
            _ => None,
        },
        _ => None,
    }
}

fn next_page(error: &NextPageError) -> Option<Cause<'_>> {
    match error {
        NextPageError::RequestFailure(error) => request(error),
        _ => None,
    }
}

pub fn next_row(error: &NextRowError) -> Option<Cause<'_>> {
    match error {
        NextRowError::NextPageError(error) => next_page(error),
        _ => None,
    }
}

pub fn pager(error: &PagerExecutionError) -> Option<Cause<'_>> {
    match error {
        PagerExecutionError::PrepareError(error) => prepare(error),
        PagerExecutionError::NextPageError(error) => next_page(error),
        PagerExecutionError::UseKeyspaceError(error) => use_keyspace(error),
        PagerExecutionError::SchemaAgreementError(error) => schema_agreement(error),
        PagerExecutionError::MetadataError(error) => metadata(error),
        _ => None,
    }
}

fn new_session(error: &NewSessionError) -> Option<Cause<'_>> {
    match error {
        NewSessionError::MetadataError(error) => metadata(error),
        NewSessionError::UseKeyspaceError(error) => use_keyspace(error),
        _ => None,
    }
}

/// The error of a statement. The text of the server is the message, and the kind comes
/// from its code.
pub fn exec_error(cause: Option<Cause<'_>>, error: &dyn std::error::Error) -> ExecError {
    match cause {
        Some(Cause::Server(code, message)) => ExecError::with_kind(server_kind(code), message),
        Some(cause) => ExecError::with_kind(cause.kind(), describe(error)),
        None => ExecError::new(describe(error)),
    }
}

/// The error of a connection attempt. A refused password asks for another password.
pub fn connect_error(error: &NewSessionError, address: &Address) -> ConnectError {
    match new_session(error) {
        Some(Cause::Server(DbError::AuthenticationError, _) | Cause::NoCredentials) => {
            ConnectError::refused_password(text::CASSANDRA_REFUSED)
        }
        Some(Cause::Server(code, message)) => ConnectError::new(message).kind(server_kind(code)),
        Some(Cause::Socket(socket)) => ConnectError::new(describe(error))
            .kind(ErrorKind::Connection)
            .fix(network_fix(socket, address)),
        Some(Cause::Timeout) => ConnectError::new(describe(error)).kind(ErrorKind::Timeout),
        None => ConnectError::new(describe(error))
            .kind(ErrorKind::Connection)
            .fix(network_fix(error, address)),
    }
}
