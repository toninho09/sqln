//! Column types and cells: the values of an Arrow column as the grid shows them.

use duckdb::ToSql;
use duckdb::arrow::array::Array;
use duckdb::arrow::datatypes::DataType;
use duckdb::arrow::util::display::array_value_to_string;
use duckdb::types::Decimal;

use crate::grid::{RowWriter, Value};
use crate::sql::{Dialect, TransactionControl, transaction_control};
use crate::{ExecError, StatementEnd, TransactionState};

/// The presentation of a column. DuckDB reports each result column with an Arrow type.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ColumnKind {
    Text,
    Number,
    Binary,
}

/// The DuckDB name of a result type for the agent, such as `INTEGER` or `DECIMAL(5,2)`.
/// The result arrives as Arrow data, so the name comes from the Arrow type. A type without
/// a known DuckDB name keeps its Arrow name.
pub(super) fn sql_type(data_type: &DataType) -> String {
    let name = match data_type {
        DataType::Null => "NULL",
        DataType::Boolean => "BOOLEAN",
        DataType::Int8 => "TINYINT",
        DataType::Int16 => "SMALLINT",
        DataType::Int32 => "INTEGER",
        DataType::Int64 => "BIGINT",
        DataType::UInt8 => "UTINYINT",
        DataType::UInt16 => "USMALLINT",
        DataType::UInt32 => "UINTEGER",
        DataType::UInt64 => "UBIGINT",
        DataType::Float16 | DataType::Float32 => "FLOAT",
        DataType::Float64 => "DOUBLE",
        DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View => "VARCHAR",
        DataType::Binary | DataType::LargeBinary | DataType::BinaryView => "BLOB",
        DataType::FixedSizeBinary(16) => "UUID",
        DataType::Date32 | DataType::Date64 => "DATE",
        DataType::Time32(_) | DataType::Time64(_) => "TIME",
        DataType::Timestamp(_, Some(_)) => "TIMESTAMP WITH TIME ZONE",
        DataType::Timestamp(_, None) => "TIMESTAMP",
        DataType::Interval(_) | DataType::Duration(_) => "INTERVAL",
        DataType::Decimal128(precision, scale) | DataType::Decimal256(precision, scale) => {
            return format!("DECIMAL({precision},{scale})");
        }
        DataType::List(item) | DataType::LargeList(item) => {
            return format!("{}[]", sql_type(item.data_type()));
        }
        DataType::Dictionary(_, _) => "ENUM",
        DataType::Struct(_) => "STRUCT",
        DataType::Map(_, _) => "MAP",
        DataType::Union(_, _) => "UNION",
        other => return other.to_string(),
    };
    name.to_owned()
}

pub(super) fn column_kind(data_type: &DataType) -> ColumnKind {
    match data_type {
        DataType::Binary | DataType::LargeBinary | DataType::BinaryView => ColumnKind::Binary,
        DataType::FixedSizeBinary(_) => ColumnKind::Binary,
        other if other.is_numeric() => ColumnKind::Number,
        _ => ColumnKind::Text,
    }
}

/// Writes a cell from the Arrow array of its column. The text comes from Arrow, so a
/// list, a struct, a timestamp, and every other type keep the text of the database.
pub(super) fn write_cell(cells: &mut RowWriter, column: &dyn Array, row: usize, kind: ColumnKind) {
    // A column of the type `Null` holds NULL values without a null bit.
    if column.is_null(row) || matches!(column.data_type(), DataType::Null) {
        return cells.push(Value::Null);
    }
    let Ok(text) = array_value_to_string(column, row) else {
        return cells.push(Value::Null);
    };
    match kind {
        ColumnKind::Number => cells.push(Value::Number(&text)),
        ColumnKind::Text => cells.push(Value::Text(&text)),
        // Arrow writes a binary value as hexadecimal digits.
        ColumnKind::Binary => {
            let bytes = decode_hex(&text);
            cells.push(Value::binary(&bytes));
        }
    }
}

/// Reads the hexadecimal text of Arrow back into the bytes of the value.
fn decode_hex(text: &str) -> Vec<u8> {
    let digits = text.as_bytes();
    let mut bytes = Vec::with_capacity(digits.len() / 2);
    let value = |byte: u8| -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    };
    for pair in digits.as_chunks::<2>().0 {
        match (value(pair[0]), value(pair[1])) {
            (Some(high), Some(low)) => bytes.push(high << 4 | low),
            _ => return Vec::new(),
        }
    }
    bytes
}

/// Reads the state of the transaction. The driver reports `is_autocommit` as a constant,
/// so the session keeps the state. DuckDB accepts no statement inside a transaction that
/// an error aborted, and only a rollback ends it.
pub(super) fn next_state(
    state: TransactionState,
    sql: &str,
    result: &Result<StatementEnd, ExecError>,
) -> TransactionState {
    match result {
        Err(_) => match state {
            TransactionState::Open => TransactionState::Failed,
            other => other,
        },
        Ok(_) => match transaction_control(sql, Dialect::DuckDb) {
            Some(TransactionControl::Begin) => TransactionState::Open,
            Some(TransactionControl::End) => TransactionState::None,
            None => state,
        },
    }
}

/// Converts the text of a number to an exact `DECIMAL`, the type of a literal with the same
/// digits. Returns `None` when DuckDB cannot hold the digits.
fn exact_decimal(text: &str) -> Option<Decimal> {
    let (negative, unsigned) = text
        .strip_prefix('-')
        .map_or((false, text), |rest| (true, rest));
    let (mantissa, exponent) = unsigned.split_once(['e', 'E']).unwrap_or((unsigned, "0"));
    let exponent: i64 = exponent.parse().ok()?;
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let mut digits: i128 = format!("{whole}{fraction}").parse().ok()?;
    // The scale counts the digits after the point, less the exponent.
    let mut scale = i64::try_from(fraction.len()).ok()?.checked_sub(exponent)?;
    if scale < 0 {
        digits = digits.checked_mul(10_i128.checked_pow(u32::try_from(-scale).ok()?)?)?;
        scale = 0;
    }
    let scale = u8::try_from(scale).ok()?;
    let width = digits
        .checked_ilog10()
        .map_or(1, |log| log + 1)
        .max(u32::from(scale));
    let value = if negative { -digits } else { digits };
    Decimal::new(u8::try_from(width).ok()?, scale, value).ok()
}

pub(super) fn parameter_value(parameter: &crate::sql::parameters::Parameter) -> Box<dyn ToSql> {
    use crate::sql::parameters::Kind;
    match parameter.kind {
        Kind::Null => Box::new(duckdb::types::Null),
        Kind::Boolean => Box::new(parameter.value == "true"),
        // An integer binds as `HUGEINT`. Another number binds as an exact `DECIMAL`: a
        // float rounds 1.005 to 1.00, and a text would make the database compare text with
        // the column type. A number that DuckDB cannot hold keeps its text.
        Kind::Number => match parameter.value.parse::<i128>() {
            Ok(number) => Box::new(number),
            Err(_) => match exact_decimal(&parameter.value) {
                Some(decimal) => Box::new(decimal),
                None => Box::new(parameter.value.clone()),
            },
        },
        Kind::Text => Box::new(parameter.value.clone()),
    }
}
