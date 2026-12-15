//! Markdown tables for the export files and "Copy as".

use std::io::{self, Write};

use crate::grid::{Value, hex};

/// Keeps a text inside one cell: a cell is one line, and `|` ends it.
pub(crate) fn cell(text: &str) -> String {
    text.replace("\r\n", " ")
        .replace(['\r', '\n'], " ")
        .replace('\\', "\\\\")
        .replace('|', "\\|")
}

fn value_cell(value: Value<'_>, null: &str) -> String {
    match value {
        Value::Null => cell(null),
        Value::Text(text) | Value::Number(text) => cell(text),
        Value::Binary(bytes) => match bytes.text() {
            Some(text) => cell(text),
            None => hex(&bytes),
        },
    }
}

fn row(out: &mut impl Write, cells: impl Iterator<Item = String>) -> io::Result<()> {
    out.write_all(b"|")?;
    for cell in cells {
        out.write_all(b" ")?;
        out.write_all(cell.as_bytes())?;
        out.write_all(b" |")?;
    }
    out.write_all(b"\n")
}

/// Writes the header row and the separator that follows it.
pub(crate) fn header(out: &mut impl Write, columns: &[String]) -> io::Result<()> {
    row(out, columns.iter().map(|name| cell(name)))?;
    row(out, columns.iter().map(|_| "---".to_owned()))
}

/// Writes one row of cells.
pub(crate) fn values<'a>(
    out: &mut impl Write,
    row: impl Iterator<Item = Value<'a>>,
    null: &str,
) -> io::Result<()> {
    let cells = row.map(|value| value_cell(value, null)).collect::<Vec<_>>();
    self::row(out, cells.into_iter())
}
