//! Column types and cells: the text of each value as the grid shows it.

use mysql_async::Column;
use mysql_async::consts::{ColumnFlags, ColumnType};

use super::*;
use crate::grid::{Row, RowWriter, Value};

/// The name of the column type for the agent, such as `int unsigned` or `varchar`.
/// The protocol type has no length, so `varchar(20)` gives `varchar`.
pub(super) fn column_type(column: &Column) -> String {
    use ColumnType::*;
    let binary = column.character_set() == BINARY_CHARSET;
    // The server sends an ENUM or SET column as a string column with a flag.
    let flags = column.flags();
    let name = match column.column_type() {
        _ if flags.contains(ColumnFlags::ENUM_FLAG) => "enum",
        _ if flags.contains(ColumnFlags::SET_FLAG) => "set",
        MYSQL_TYPE_TINY => "tinyint",
        MYSQL_TYPE_SHORT => "smallint",
        MYSQL_TYPE_INT24 => "mediumint",
        MYSQL_TYPE_LONG => "int",
        MYSQL_TYPE_LONGLONG => "bigint",
        MYSQL_TYPE_FLOAT => "float",
        MYSQL_TYPE_DOUBLE => "double",
        MYSQL_TYPE_DECIMAL | MYSQL_TYPE_NEWDECIMAL => "decimal",
        MYSQL_TYPE_YEAR => "year",
        MYSQL_TYPE_DATE | MYSQL_TYPE_NEWDATE => "date",
        MYSQL_TYPE_TIME | MYSQL_TYPE_TIME2 => "time",
        MYSQL_TYPE_DATETIME | MYSQL_TYPE_DATETIME2 => "datetime",
        MYSQL_TYPE_TIMESTAMP | MYSQL_TYPE_TIMESTAMP2 => "timestamp",
        MYSQL_TYPE_BIT => "bit",
        MYSQL_TYPE_JSON => "json",
        MYSQL_TYPE_ENUM => "enum",
        MYSQL_TYPE_SET => "set",
        MYSQL_TYPE_GEOMETRY => "geometry",
        MYSQL_TYPE_NULL => "null",
        MYSQL_TYPE_VARCHAR | MYSQL_TYPE_VAR_STRING if binary => "varbinary",
        MYSQL_TYPE_VARCHAR | MYSQL_TYPE_VAR_STRING => "varchar",
        MYSQL_TYPE_STRING if binary => "binary",
        MYSQL_TYPE_STRING => "char",
        MYSQL_TYPE_TINY_BLOB | MYSQL_TYPE_MEDIUM_BLOB | MYSQL_TYPE_LONG_BLOB | MYSQL_TYPE_BLOB
            if binary =>
        {
            "blob"
        }
        MYSQL_TYPE_TINY_BLOB | MYSQL_TYPE_MEDIUM_BLOB | MYSQL_TYPE_LONG_BLOB | MYSQL_TYPE_BLOB => {
            "text"
        }
        _ => "unknown",
    };
    if is_number(column) && flags.contains(ColumnFlags::UNSIGNED_FLAG) {
        format!("{name} unsigned")
    } else {
        name.to_owned()
    }
}

pub(super) fn is_number(column: &Column) -> bool {
    matches!(
        column.column_type(),
        ColumnType::MYSQL_TYPE_TINY
            | ColumnType::MYSQL_TYPE_SHORT
            | ColumnType::MYSQL_TYPE_INT24
            | ColumnType::MYSQL_TYPE_LONG
            | ColumnType::MYSQL_TYPE_LONGLONG
            | ColumnType::MYSQL_TYPE_FLOAT
            | ColumnType::MYSQL_TYPE_DOUBLE
            | ColumnType::MYSQL_TYPE_DECIMAL
            | ColumnType::MYSQL_TYPE_NEWDECIMAL
            | ColumnType::MYSQL_TYPE_YEAR
    )
}

/// Numbers and dates also report the binary character set, so the type comes first.
pub(super) fn is_binary(column: &Column) -> bool {
    column.character_set() == BINARY_CHARSET
        && matches!(
            column.column_type(),
            ColumnType::MYSQL_TYPE_BIT
                | ColumnType::MYSQL_TYPE_TINY_BLOB
                | ColumnType::MYSQL_TYPE_MEDIUM_BLOB
                | ColumnType::MYSQL_TYPE_LONG_BLOB
                | ColumnType::MYSQL_TYPE_BLOB
                | ColumnType::MYSQL_TYPE_VAR_STRING
                | ColumnType::MYSQL_TYPE_STRING
                | ColumnType::MYSQL_TYPE_VARCHAR
                | ColumnType::MYSQL_TYPE_GEOMETRY
        )
}

pub(super) fn write_cell(row: &mut RowWriter, cell: Option<&mysql_async::Value>, column: &Column) {
    let bytes = match cell {
        None | Some(mysql_async::Value::NULL) => return row.push(Value::Null),
        Some(mysql_async::Value::Bytes(bytes)) => bytes.as_slice(),
        Some(other) => {
            let text = other.as_sql(true);
            return row.push(if is_number(column) {
                Value::Number(&text)
            } else {
                Value::Text(text.trim_matches('\''))
            });
        }
    };
    row.push(match std::str::from_utf8(bytes) {
        Ok(text) if !is_binary(column) && is_number(column) => Value::Number(text),
        Ok(text) if !is_binary(column) => Value::Text(text),
        _ => Value::binary(bytes),
    });
}

pub(super) fn row_values(cells: &mut RowWriter, row: &mysql_async::Row) -> Row {
    let columns = row.columns_ref();
    for (index, column) in columns.iter().enumerate() {
        write_cell(cells, row.as_ref(index), column);
    }
    cells.finish()
}
