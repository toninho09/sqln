//! The errors of the server: the kind and the fix of each SQL state, and the place of a statement error.

use std::io;

use tokio_postgres::error::{DbError, ErrorPosition, SqlState};

use crate::{ErrorKind, ExecError, Fix, describe, text};

/// The kind of an error that has no SQLSTATE: the connection or the client library.
pub(super) fn client_error_kind(error: &tokio_postgres::Error) -> ErrorKind {
    let io = std::error::Error::source(error).and_then(|source| source.downcast_ref::<io::Error>());
    if let Some(io) = io {
        if io.kind() == io::ErrorKind::TimedOut {
            return ErrorKind::Timeout;
        }
        return ErrorKind::Connection;
    }
    if error.is_closed() {
        ErrorKind::Connection
    } else {
        ErrorKind::Other
    }
}

/// The configuration that can correct a SQLSTATE. See the appendix "PostgreSQL Error
/// Codes". `28000` is a rule of `pg_hba.conf` or of the server, not a wrong password.
pub(super) fn state_fix(state: &SqlState) -> Option<Fix> {
    match state.code() {
        "3D000" => Some(Fix::Database),
        "28000" => Some(Fix::ServerRule),
        "53300" => Some(Fix::PoolLimit),
        "42501" => Some(Fix::Privilege),
        "25006" => Some(Fix::ReadOnly),
        _ => None,
    }
}

/// The kind of a SQLSTATE, by its class. See the appendix "PostgreSQL Error Codes".
pub(super) fn state_kind(state: &SqlState) -> ErrorKind {
    let code = state.code();
    match code {
        "42501" => return ErrorKind::Permission,
        "57014" => return ErrorKind::Canceled,
        "57P01" | "57P02" | "57P03" => return ErrorKind::Connection,
        "25006" => return ErrorKind::Permission,
        _ => {}
    }
    match code.get(..2) {
        Some("42") => ErrorKind::Syntax,
        Some("28") => ErrorKind::Auth,
        Some("08") => ErrorKind::Connection,
        Some("53" | "54") => ErrorKind::Resource,
        Some("0A") => ErrorKind::Unsupported,
        _ => ErrorKind::Other,
    }
}

/// The database counts characters from 1, and the editor uses bytes from 0.
/// An error at the end of the text points past the last character.
fn byte_offset(sql: &str, position: u32) -> Option<usize> {
    let index = usize::try_from(position).ok()?.checked_sub(1)?;
    sql.char_indices()
        .map(|(offset, _)| offset)
        .chain([sql.len()])
        .nth(index)
}

/// Adds the detail and the hint of a message of the database.
pub(super) fn with_detail(mut message: String, database: &DbError) -> String {
    if let Some(detail) = database.detail() {
        message = format!("{message}\n{detail}");
    }
    if let Some(hint) = database.hint() {
        message = format!("{message}\n{hint}");
    }
    message
}

/// The functions that the session commands and the lock waits use, and that PostgreSQL
/// compatible servers such as CockroachDB lack.
const BACKEND_FUNCTIONS: [&str; 3] = [
    "pg_blocking_pids",
    "pg_cancel_backend",
    "pg_terminate_backend",
];

/// Explains an undefined backend function: the server is not PostgreSQL, and a bare
/// "unknown function" would hide that.
fn with_server_hint(message: String, state: &SqlState, sql: &str) -> String {
    let lacks = *state == SqlState::UNDEFINED_FUNCTION
        && BACKEND_FUNCTIONS.iter().any(|name| sql.contains(name));
    if lacks {
        format!("{message}\n{}", text::POSTGRES_LACKS_BACKEND_FUNCTION)
    } else {
        message
    }
}

pub(super) fn exec_error(error: &tokio_postgres::Error, sql: &str) -> ExecError {
    let Some(database) = error.as_db_error() else {
        return ExecError::with_kind(client_error_kind(error), describe(error));
    };
    let message = format!("{} ({})", database.message(), database.code().code());
    let message = with_detail(message, database);
    let message = with_server_hint(message, database.code(), sql);
    let offset = match database.position() {
        Some(ErrorPosition::Original(position)) => byte_offset(sql, *position),
        _ => None,
    };
    ExecError::with_kind(state_kind(database.code()), message)
        .at(offset)
        .fix(state_fix(database.code()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Fix;

    #[test]
    fn a_missing_backend_function_names_the_server() {
        let message = "unknown function: pg_blocking_pids() (42883)".to_owned();
        let hint = |state: &SqlState, sql: &str| with_server_hint(message.clone(), state, sql);
        let sql = "SELECT pg_catalog.pg_cancel_backend(1)";
        assert!(
            hint(&SqlState::UNDEFINED_FUNCTION, sql)
                .ends_with(text::POSTGRES_LACKS_BACKEND_FUNCTION)
        );
        // Another function or another error keeps the message of the server.
        assert_eq!(
            hint(&SqlState::UNDEFINED_FUNCTION, "SELECT nope()"),
            message
        );
        assert_eq!(hint(&SqlState::SYNTAX_ERROR, sql), message);
    }

    #[test]
    fn a_configuration_state_gives_its_fix() {
        let cases = [
            (SqlState::INVALID_CATALOG_NAME, Some(Fix::Database)),
            (
                SqlState::INVALID_AUTHORIZATION_SPECIFICATION,
                Some(Fix::ServerRule),
            ),
            (SqlState::TOO_MANY_CONNECTIONS, Some(Fix::PoolLimit)),
            (SqlState::INSUFFICIENT_PRIVILEGE, Some(Fix::Privilege)),
            (SqlState::READ_ONLY_SQL_TRANSACTION, Some(Fix::ReadOnly)),
            (SqlState::INVALID_PASSWORD, None),
            (SqlState::SYNTAX_ERROR, None),
        ];
        for (state, fix) in cases {
            assert_eq!(state_fix(&state), fix, "{}", state.code());
        }
    }
}
