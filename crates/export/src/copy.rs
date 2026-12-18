//! The text of "Copy as": the cells of a range of the grid in one format.

use super::{Encoder, ExportFormat, ExportOptions, sql_value};
use crate::grid::{Range, ResultTable, Value, hex};
use crate::sql::Dialect;
use crate::text;

/// A format of "Copy as".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyFormat {
    Csv,
    Json,
    Markdown,
    /// The statement in a code block, then the Markdown table.
    MarkdownWithQuery,
    SqlInsert,
    InList,
}

impl CopyFormat {
    const ALL: [Self; 6] = [
        Self::Csv,
        Self::Json,
        Self::Markdown,
        Self::SqlInsert,
        Self::InList,
        Self::MarkdownWithQuery,
    ];

    /// Lists the formats of a dialect. A command-line dialect has no SQL formats. A
    /// result without a statement has no format with the statement.
    pub fn offered(dialect: Dialect, statement: bool) -> Vec<Self> {
        Self::ALL
            .into_iter()
            .filter(|format| {
                !dialect.is_command_line() || !matches!(format, Self::SqlInsert | Self::InList)
            })
            .filter(|format| statement || *format != Self::MarkdownWithQuery)
            .collect()
    }
}

/// The text of one copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copied {
    pub text: String,
    /// The `NULL` values that an `IN` list leaves out.
    pub skipped_nulls: usize,
}

/// Writes the cells of `range` in a format. `insert_table` is the target of `INSERT`, as
/// the statement writes it. `statement` is the text of the statement of the result. The
/// error is the reason that the user reads.
pub fn copy_text(
    table: &ResultTable,
    range: Range,
    format: CopyFormat,
    insert_table: &str,
    statement: Option<&str>,
    dialect: Dialect,
) -> Result<Copied, String> {
    // The columns of the range are view positions: a copy follows the order of the view
    // and leaves out the columns that the view does not show.
    let columns = table.view_columns(range.left, range.right);
    let failed = || text::COPY_FAILED.to_owned();
    if columns.is_empty() {
        return Err(failed());
    }
    let names: Vec<String> = columns
        .iter()
        .map(|column| table.columns[*column].clone())
        .collect();
    let names = names.as_slice();
    let rows = (range.top..=range.bottom)
        .map(|row| table.cells_of(row, &columns).map(Vec::into_iter))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(failed)?;
    let mut skipped_nulls = 0;
    let options = |format| ExportOptions {
        format,
        table: insert_table.to_owned(),
        dialect,
        ..ExportOptions::default()
    };
    let text = match format {
        CopyFormat::Csv => encode(names, rows, options(ExportFormat::Csv))?,
        CopyFormat::Json => encode(names, rows, options(ExportFormat::Json))?,
        CopyFormat::SqlInsert => encode(names, rows, options(ExportFormat::SqlInsert))?,
        CopyFormat::Markdown => markdown(names, rows),
        CopyFormat::MarkdownWithQuery => {
            let statement = statement.ok_or_else(|| text::COPY_NO_STATEMENT.to_owned())?;
            format!(
                "{}\n{}",
                code_block(statement, dialect),
                markdown(names, rows)
            )
        }
        CopyFormat::InList => {
            if names.len() != 1 {
                return Err(text::COPY_IN_ONE_COLUMN.to_owned());
            }
            let mut values = Vec::new();
            for value in rows.into_iter().flatten() {
                if value == Value::Null {
                    skipped_nulls += 1;
                } else {
                    values.push(sql_value(value, dialect));
                }
            }
            if values.is_empty() {
                return Err(text::COPY_IN_ONLY_NULL.to_owned());
            }
            format!("({})", values.join(", "))
        }
    };
    Ok(Copied {
        text,
        skipped_nulls,
    })
}

/// Writes rows with the encoder of the export files.
fn encode<'a>(
    names: &[String],
    rows: Vec<impl Iterator<Item = Value<'a>>>,
    options: ExportOptions,
) -> Result<String, String> {
    let mut out = std::io::Cursor::new(Vec::new());
    let written = {
        let mut encoder = Encoder::new(&mut out, options);
        encoder
            .start(names)
            .and_then(|()| rows.into_iter().try_for_each(|row| encoder.row(row)))
            .and_then(|()| encoder.finish())
    };
    written.map_err(|error| error.to_string())?;
    String::from_utf8(out.into_inner()).map_err(|error| error.to_string())
}

/// Writes a statement in a fenced code block. The fence is longer than each run of
/// backticks in the statement, so the statement cannot close it.
fn code_block(statement: &str, dialect: Dialect) -> String {
    let longest = statement
        .split(|c| c != '`')
        .map(str::len)
        .max()
        .unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    let language = if dialect.is_command_line() { "" } else { "sql" };
    format!("{fence}{language}\n{}\n{fence}\n", statement.trim())
}

fn markdown<'a>(names: &[String], rows: Vec<impl Iterator<Item = Value<'a>>>) -> String {
    let mut out = String::new();
    markdown_row(
        &mut out,
        names.iter().map(|name| super::markdown::cell(name)),
    );
    markdown_row(&mut out, names.iter().map(|_| "---".to_owned()));
    for row in rows {
        markdown_row(
            &mut out,
            row.map(|value| match value {
                // As in a CSV copy, `NULL` is an empty cell.
                Value::Null => String::new(),
                Value::Text(text) | Value::Number(text) => super::markdown::cell(text),
                Value::Binary(bytes) => match bytes.text() {
                    Some(text) => super::markdown::cell(text),
                    None => hex(&bytes),
                },
            }),
        );
    }
    out
}

fn markdown_row(out: &mut String, cells: impl Iterator<Item = String>) {
    out.push('|');
    for cell in cells {
        out.push(' ');
        out.push_str(&cell);
        out.push_str(" |");
    }
    out.push('\n');
}
