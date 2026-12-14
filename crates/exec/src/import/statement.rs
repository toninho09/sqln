//! Writes the `INSERT` of a batch. A file is untrusted text, so each literal must keep
//! its meaning under any setting of the session.

use crate::clipboard::base64_bytes;
use crate::dialect::{ImportStyle, Upsert, features};
use crate::sql::literal::{binary_literal, bytes_literal, text_literal};
use crate::sql::{Dialect, quote_identifier};
use crate::text;
use sqln_lang::elasticsearch::{ID_COLUMN, bulk_head, bulk_item};

/// The size of a statement, without its first row. MySQL refuses a statement above
/// `max_allowed_packet`, and its smallest default is 4 MiB.
pub const MAX_STATEMENT_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetColumn {
    pub name: String,
    pub binary: bool,
    /// The column of the file that gives the values.
    pub source: usize,
}

/// What an `INSERT` does with a row whose key exists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Conflict {
    /// The statement fails, and the mode of the import decides.
    #[default]
    Fail,
    /// The row stays out and the table keeps its row.
    Skip,
    /// The row replaces the other columns of the row with these key columns.
    Update(Vec<String>),
}

/// The table of an import and the columns that receive values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// The name of the table, as the statement writes it.
    pub table: String,
    pub columns: Vec<TargetColumn>,
    pub dialect: Dialect,
    /// True when a file writes binary as Base64, as a JSON export does.
    pub base64: bool,
    pub conflict: Conflict,
}

/// Writes a value in the text format of `COPY`: a backslash, a tab, and a line break
/// have an escape, and the other characters stay.
fn escape_copy(value: &str, out: &mut String) {
    for character in value.chars() {
        match character {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
}

/// Returns true for the type of a column that holds bytes.
pub fn is_binary_type(name: &str) -> bool {
    let name = name.to_lowercase();
    name == "bytea" || name.contains("blob") || name.contains("binary")
}

/// Returns the digits of the text that a CSV export writes for binary.
fn hex_digits(value: &str) -> Option<&str> {
    let digits = value.strip_prefix("0x")?;
    let valid = digits.len().is_multiple_of(2) && digits.bytes().all(|b| b.is_ascii_hexdigit());
    valid.then_some(digits)
}

impl Target {
    /// Returns true when each batch is one `_bulk` request of documents.
    pub fn documents(&self) -> bool {
        crate::dialect::features(self.dialect).import() == Some(ImportStyle::Documents)
    }

    /// Writes the text between two rows.
    pub fn separator(&self) -> &'static str {
        if self.documents() { "\n" } else { ", " }
    }

    /// Writes the text before the rows.
    pub fn head(&self) -> String {
        if self.documents() {
            return bulk_head(&self.table);
        }
        let names: Vec<String> = self
            .columns
            .iter()
            .map(|column| quote_identifier(&column.name, self.dialect))
            .collect();
        format!("INSERT INTO {} ({}) VALUES ", self.table, names.join(", "))
    }

    fn upsert(&self) -> Option<Upsert> {
        features(self.dialect).upsert()
    }

    /// Writes the text after the rows: the clause that skips or updates a row that
    /// exists. A statement that fails on a key has none. MySQL skips with a no-op update,
    /// not with `INSERT IGNORE`: `IGNORE` also turns a `NOT NULL`, type, or foreign key
    /// error into a warning, and the import would lose the row without a word.
    pub fn tail(&self) -> String {
        let Some(style) = self.upsert() else {
            return String::new();
        };
        let name = |name: &str| quote_identifier(name, self.dialect);
        let keys = match &self.conflict {
            Conflict::Fail => return String::new(),
            Conflict::Skip => {
                return match style {
                    Upsert::OnConflict => " ON CONFLICT DO NOTHING".to_owned(),
                    Upsert::OnDuplicate => {
                        let first = self.columns.first().map(|column| name(&column.name));
                        first.map_or_else(String::new, |first| {
                            format!(" ON DUPLICATE KEY UPDATE {first} = {first}")
                        })
                    }
                };
            }
            Conflict::Update(keys) => keys,
        };
        let changed: Vec<&TargetColumn> = self
            .columns
            .iter()
            .filter(|column| !keys.contains(&column.name))
            .collect();
        match style {
            Upsert::OnConflict => {
                let target: Vec<String> = keys.iter().map(|key| name(key)).collect();
                if changed.is_empty() {
                    return format!(" ON CONFLICT ({}) DO NOTHING", target.join(", "));
                }
                let sets: Vec<String> = changed
                    .iter()
                    .map(|column| format!("{0} = excluded.{0}", name(&column.name)))
                    .collect();
                format!(
                    " ON CONFLICT ({}) DO UPDATE SET {}",
                    target.join(", "),
                    sets.join(", ")
                )
            }
            Upsert::OnDuplicate => {
                // Every column is a key: the update keeps the row as it is.
                let sets: Vec<String> = match changed.as_slice() {
                    [] => self
                        .columns
                        .iter()
                        .take(1)
                        .map(|column| format!("{0} = {0}", name(&column.name)))
                        .collect(),
                    columns => columns
                        .iter()
                        .map(|column| format!("{0} = VALUES({0})", name(&column.name)))
                        .collect(),
                };
                format!(" ON DUPLICATE KEY UPDATE {}", sets.join(", "))
            }
        }
    }

    fn literal(&self, column: &TargetColumn, value: &str) -> Result<String, String> {
        if value.contains('\0') {
            return Err(text::import_nul(&column.name));
        }
        if !column.binary {
            return Ok(text_literal(value, self.dialect));
        }
        if self.base64 {
            return match base64_bytes(value) {
                Some(bytes) => Ok(bytes_literal(&bytes, self.dialect)),
                None => Err(text::import_base64(&column.name)),
            };
        }
        // The export writes a binary value that is valid text as that text. A bare
        // literal would keep the type of text, and `bytea` would read each backslash.
        Ok(match hex_digits(value) {
            Some(digits) => binary_literal(digits, self.dialect),
            None => bytes_literal(value.as_bytes(), self.dialect),
        })
    }

    /// Writes one document of a `_bulk` request. The `_id` column gives its id, and
    /// each other value goes as text.
    fn document(&self, cells: &[Option<String>]) -> Result<String, String> {
        let mut id = None;
        let mut fields = Vec::with_capacity(self.columns.len());
        for column in &self.columns {
            let value = cells.get(column.source).and_then(Option::as_deref);
            if value.is_some_and(|value| value.contains('\0')) {
                return Err(text::import_nul(&column.name));
            }
            if column.name == ID_COLUMN {
                id = value;
            } else {
                fields.push((column.name.as_str(), value));
            }
        }
        Ok(bulk_item(id, &fields))
    }

    /// True when each batch goes as `COPY ... FROM STDIN`: the dialect sends it, and the
    /// import fails on a known key, because `COPY` has no clause that skips or updates.
    pub fn copies(&self) -> bool {
        self.conflict == Conflict::Fail && features(self.dialect).copy_import()
    }

    /// Writes the statement that reads the rows of a batch from standard input.
    pub fn copy_head(&self) -> String {
        let names: Vec<String> = self
            .columns
            .iter()
            .map(|column| quote_identifier(&column.name, self.dialect))
            .collect();
        format!("COPY {} ({}) FROM STDIN", self.table, names.join(", "))
    }

    /// Writes one row in the text format of `COPY`, with its end of line, or the reason
    /// that the row cannot go. A value reads as the literal of an `INSERT` does.
    pub fn copy_line(&self, cells: &[Option<String>]) -> Result<String, String> {
        let mut line = String::new();
        for (index, column) in self.columns.iter().enumerate() {
            if index > 0 {
                line.push('\t');
            }
            let Some(value) = cells.get(column.source).and_then(Option::as_deref) else {
                line.push_str("\\N");
                continue;
            };
            if value.contains('\0') {
                return Err(text::import_nul(&column.name));
            }
            if !column.binary {
                escape_copy(value, &mut line);
                continue;
            }
            let bytes = if self.base64 {
                base64_bytes(value).ok_or_else(|| text::import_base64(&column.name))?
            } else if let Some(digits) = hex_digits(value) {
                (0..digits.len() / 2)
                    .filter_map(|at| u8::from_str_radix(&digits[at * 2..at * 2 + 2], 16).ok())
                    .collect()
            } else {
                value.as_bytes().to_vec()
            };
            // The `bytea` input reads `\x` and hexadecimal digits.
            let mut hex = String::with_capacity(bytes.len() * 2 + 2);
            hex.push_str("\\x");
            for byte in bytes {
                hex.push_str(&format!("{byte:02x}"));
            }
            escape_copy(&hex, &mut line);
        }
        line.push('\n');
        Ok(line)
    }

    /// Writes the values of one row, or the reason that the row cannot go.
    pub fn values(&self, cells: &[Option<String>]) -> Result<String, String> {
        if self.documents() {
            return self.document(cells);
        }
        let mut values = String::from("(");
        for (index, column) in self.columns.iter().enumerate() {
            if index > 0 {
                values.push_str(", ");
            }
            match cells.get(column.source).and_then(Option::as_deref) {
                Some(value) => values.push_str(&self.literal(column, value)?),
                None => values.push_str("NULL"),
            }
        }
        values.push(')');
        Ok(values)
    }
}
