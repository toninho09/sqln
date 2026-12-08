//! The errors of DuckDB: the kind of each error.

use crate::{ErrorKind, ExecError};

pub(super) const THREAD_STOPPED: &str = "The DuckDB thread stopped.";

pub(super) fn exec_error(error: duckdb::Error) -> ExecError {
    ExecError::with_kind(error_kind(&error), error.to_string())
}

/// The kind of a DuckDB error, from its result code. DuckDB reports most statement
/// errors without a specific code, so they stay `Other`.
fn error_kind(error: &duckdb::Error) -> ErrorKind {
    use duckdb::ffi::ErrorCode;
    let duckdb::Error::DuckDBFailure(failure, _) = error else {
        return ErrorKind::Other;
    };
    match failure.code {
        ErrorCode::OperationInterrupted => ErrorKind::Canceled,
        ErrorCode::PermissionDenied | ErrorCode::ReadOnly => ErrorKind::Permission,
        ErrorCode::OutOfMemory | ErrorCode::DiskFull => ErrorKind::Resource,
        _ => ErrorKind::Other,
    }
}
