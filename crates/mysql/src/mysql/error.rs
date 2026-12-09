//! The errors of a statement: the kind, the server code, and the place of a syntax error.

use mysql_async::Error as DriverError;

use super::*;
use crate::{ErrorKind, ExecError, describe};

/// Finds the text after `near` in a syntax error of the database.
pub(super) fn syntax_offset(message: &str, sql: &str) -> Option<usize> {
    let (_, after) = message.split_once("near '")?;
    let (near, line) = after.rsplit_once("' at line ")?;
    if near.is_empty() {
        return Some(sql.len());
    }
    let line: usize = line.trim().parse().ok()?;
    let start: usize = sql
        .split_inclusive('\n')
        .take(line.saturating_sub(1))
        .map(str::len)
        .sum();
    sql.get(start..)?.find(near).map(|found| start + found)
}

pub(super) fn exec_error(error: &DriverError, sql: &str) -> ExecError {
    match error {
        DriverError::Server(server) => ExecError::with_kind(
            code_kind(server.code),
            format!("{} ({})", server.message, server.code),
        )
        .at(syntax_offset(&server.message, sql))
        .fix(code_fix(server.code)),
        other => ExecError::with_kind(error_kind(other), describe(other)),
    }
}

/// The kind of an error of the driver. A failure of the socket ends the connection.
pub(super) fn error_kind(error: &DriverError) -> ErrorKind {
    match error {
        DriverError::Server(server) => code_kind(server.code),
        DriverError::Io(_) => ErrorKind::Connection,
        DriverError::Driver(mysql_async::DriverError::ConnectionClosed) => ErrorKind::Connection,
        _ => ErrorKind::Other,
    }
}

/// The kind of a server error code. See "Server Error Message Reference" of MySQL.
pub(super) fn code_kind(code: u16) -> ErrorKind {
    match code {
        // Parse error, unknown table, column, database, or function, and a wrong value.
        1054 | 1064 | 1146 | 1049 | 1305 | 1149 | 1630 => ErrorKind::Syntax,
        // A missing privilege, and a write in a read-only transaction or server.
        1044 | 1142 | 1143 | 1227 | 1370 | 1792 | 1290 => ErrorKind::Permission,
        1045 | 1698 | 1251 => ErrorKind::Auth,
        QUERY_INTERRUPTED => ErrorKind::Canceled,
        // `max_execution_time` and a lock wait.
        3024 | 1205 => ErrorKind::Timeout,
        // Too many connections, out of memory, and a full table or disk.
        1040 | 1041 | 1037 | 1038 | 1114 | 1021 => ErrorKind::Resource,
        1235 => ErrorKind::Unsupported,
        // The server went away or lost the connection during the query.
        2006 | 2013 | 1927 | 1053 => ErrorKind::Connection,
        _ => ErrorKind::Other,
    }
}

pub(super) fn server_code(error: &DriverError) -> Option<u16> {
    match error {
        DriverError::Server(server) => Some(server.code),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_offset_follows_the_line_of_the_error_and_counts_bytes() {
        assert_eq!(
            syntax_offset("near 'FORM' at line 1", "SELECT FORM t"),
            Some(7)
        );
        // An error on a later line starts after the bytes of the earlier lines.
        let sql = "SELECT '–' AS a\n  FORM t\n  WHERE a = 1";
        assert_eq!(
            syntax_offset("near 'FORM' at line 2", sql),
            sql.find("FORM")
        );
        assert_eq!("SELECT '–'\n".len(), 13);
        // An empty place is the end of the statement.
        assert_eq!(syntax_offset("near '' at line 3", sql), Some(sql.len()));
    }
}
