//! Column kinds and cells: the values of a row as the grid shows them.

use tokio_postgres::SimpleQueryRow;
use tokio_postgres::types::Type;

use crate::grid::{Row, RowWriter, Value};
use crate::{ExecError, describe};

/// The presentation of a column. The simple protocol does not report the column types.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ColumnKind {
    Text,
    Number,
    Binary,
}

pub(super) fn column_kind(column: &Type) -> ColumnKind {
    match *column {
        Type::INT2
        | Type::INT4
        | Type::INT8
        | Type::FLOAT4
        | Type::FLOAT8
        | Type::NUMERIC
        | Type::OID => ColumnKind::Number,
        Type::BYTEA => ColumnKind::Binary,
        _ => ColumnKind::Text,
    }
}

/// Reads the `\x00ff` form. The `escape` form of `bytea_output` stays as text.
pub(super) fn write_bytea(row: &mut RowWriter, text: &str) {
    let decoded = text
        .strip_prefix("\\x")
        .filter(|hex| hex.len().is_multiple_of(2))
        .and_then(|hex| {
            (0..hex.len() / 2)
                .map(|index| u8::from_str_radix(hex.get(index * 2..index * 2 + 2)?, 16).ok())
                .collect::<Option<Box<[u8]>>>()
        });
    row.push(decoded.as_deref().map_or(Value::Text(text), Value::binary));
}

pub(super) fn row_values(
    cells: &mut RowWriter,
    row: &SimpleQueryRow,
    kinds: &[ColumnKind],
) -> Result<Row, ExecError> {
    for index in 0..row.len() {
        let text = row
            .try_get(index)
            .map_err(|error| ExecError::new(describe(&error)))?;
        match (text, kinds.get(index)) {
            (None, _) => cells.push(Value::Null),
            (Some(text), Some(ColumnKind::Number)) => cells.push(Value::Number(text)),
            (Some(text), Some(ColumnKind::Binary)) => write_bytea(cells, text),
            (Some(text), _) => cells.push(Value::Text(text)),
        }
    }
    Ok(cells.finish())
}
