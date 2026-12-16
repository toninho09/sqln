//! The SQL of a transfer: rows of a loaded grid become `INSERT` batches in one
//! transaction of the target connection.

use crate::catalog::RelationRef;
use crate::compare::schema::{Column, Table};
use crate::dialect::{Upsert, family, features};
use crate::grid::{Row, Value};
use crate::sql::literal::value_literal;
use crate::sql::{Dialect, from_clause, quote_identifier};
use crate::text;

/// The rows of one `INSERT` when the transfer writes its script.
pub const BATCH: usize = 100;
const ALWAYS_IDENTITY: &str = "GENERATED ALWAYS AS IDENTITY";
/// The alias of the new row of a MySQL upsert.
const ROW_ALIAS: &str = "sqln_new";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Insert,
    Upsert,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Insert => text::TRANSFER_INSERT,
            Self::Upsert => text::TRANSFER_UPSERT,
        }
    }
}

/// The columns and key of one transfer into a target table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// The target names of the columns to insert, in the order of the source rows.
    pub columns: Vec<String>,
    /// The target type of each column, or an empty text when it is unknown.
    pub types: Vec<String>,
    /// The place of each column in the source row.
    pub places: Vec<usize>,
    /// The columns of the target that make their own values and stay out.
    pub omitted: Vec<String>,
    /// The target key of an upsert.
    pub key: Vec<String>,
    pub mode: Mode,
    /// True when PostgreSQL needs `OVERRIDING SYSTEM VALUE`.
    pub overriding: bool,
    /// True when a MySQL upsert names the new row with an alias, as MySQL 8.0.19 and later
    /// read it. Without it the upsert uses `VALUES()`, which MySQL deprecates.
    pub row_alias: bool,
}

/// Checks a transfer from `source` columns into `target`.
///
/// `key` names the columns of an upsert key; an empty list takes the primary key.
pub fn plan(
    source: &[String],
    target: &Table,
    mode: Mode,
    key: &[String],
    dialect: Dialect,
) -> Result<Plan, String> {
    let names = target_names(source, target)?;
    let always = |column: &Column| {
        family(dialect).is_some_and(|family| family.always_identity())
            && column.auto.as_deref() == Some(ALWAYS_IDENTITY)
    };
    let omitted: Vec<String> = target
        .columns
        .iter()
        .filter(|column| column.generated.is_some() || always(column))
        .map(|column| column.name.clone())
        .collect();
    let mut columns = Vec::new();
    let mut types = Vec::new();
    let mut places = Vec::new();
    for (place, name) in names.into_iter().enumerate() {
        if !omitted.contains(&name) {
            types.push(
                target
                    .column(&name)
                    .map(|column| column.ty.clone())
                    .unwrap_or_default(),
            );
            columns.push(name);
            places.push(place);
        }
    }
    let key = match mode {
        Mode::Insert => Vec::new(),
        Mode::Upsert => {
            if features(dialect).upsert().is_none() {
                return Err(text::TRANSFER_NO_UPSERT.to_owned());
            }
            let key = if key.is_empty() {
                if target.primary.is_empty() {
                    return Err(text::TRANSFER_NO_KEY.to_owned());
                }
                target.primary.clone()
            } else {
                chosen_key(key, target)?
            };
            if key.iter().any(|key| !columns.contains(key)) {
                return Err(text::TRANSFER_KEY_MISSING.to_owned());
            }
            key
        }
    };
    let overriding = columns
        .iter()
        .any(|name| target.column(name).is_some_and(&always));
    Ok(Plan {
        columns,
        types,
        places,
        omitted,
        key,
        mode,
        overriding,
        row_alias: false,
    })
}

/// The target columns of a key that the user named, matched as the source names are:
/// exactly, or by the one column with the same name in another case.
fn chosen_key(key: &[String], target: &Table) -> Result<Vec<String>, String> {
    let mut columns: Vec<String> = Vec::with_capacity(key.len());
    for name in key {
        let found = match target_column(name, target) {
            Match::One(found) => found,
            Match::None => return Err(text::transfer_key_unknown(name)),
            Match::Many(many) => return Err(text::transfer_key_ambiguous(name, &many)),
        };
        if !columns.contains(&found) {
            columns.push(found);
        }
    }
    Ok(columns)
}

/// The target column of a name.
enum Match<'a> {
    One(String),
    None,
    /// The columns with the same name in another case.
    Many(Vec<&'a str>),
}

/// Finds the target column of a name: the exact name, or else the one column with the
/// same name in another case.
fn target_column<'a>(name: &str, target: &'a Table) -> Match<'a> {
    if target.column(name).is_some() {
        return Match::One(name.to_owned());
    }
    let lower = name.to_lowercase();
    let matches: Vec<&str> = target
        .columns
        .iter()
        .map(|column| column.name.as_str())
        .filter(|column| column.to_lowercase() == lower)
        .collect();
    match matches.as_slice() {
        [] => Match::None,
        [one] => Match::One((*one).to_owned()),
        _ => Match::Many(matches),
    }
}

/// Returns the unique keys of a target table from the rows of `transfer_columns_sql`:
/// the column name (column 1) and the unique indexes that hold it (column 11). Each
/// key lists its columns in the order of the table.
pub fn unique_keys(rows: &[Row]) -> Vec<Vec<String>> {
    let mut keys: Vec<(String, Vec<String>)> = Vec::new();
    for row in rows {
        let (Some(column), Some(indexes)) = (row.text(1), row.text(11)) else {
            continue;
        };
        for index in indexes.split(',').filter(|index| !index.is_empty()) {
            match keys.iter_mut().find(|(name, _)| name == index) {
                Some((_, columns)) => columns.push(column.clone()),
                None => keys.push((index.to_owned(), vec![column.clone()])),
            }
        }
    }
    keys.into_iter().map(|(_, columns)| columns).collect()
}

/// Returns why the target refuses a chosen upsert key: the key is neither the primary
/// key nor the columns of one unique index. `ON CONFLICT` needs such an index, and
/// `ON DUPLICATE KEY` would match rows by another key.
pub fn key_refusal(plan: &Plan, primary: &[String], unique: &[Vec<String>]) -> Option<String> {
    let same = |columns: &[String]| {
        columns.len() == plan.key.len() && columns.iter().all(|column| plan.key.contains(column))
    };
    if plan.mode != Mode::Upsert || same(primary) || unique.iter().any(|key| same(key)) {
        return None;
    }
    Some(text::transfer_key_not_unique(&plan.key.join(", ")))
}

/// Returns how the upsert of a plan writes a row that exists, for the window before the
/// run, or `None` for an insert.
pub fn upsert_form(plan: &Plan, dialect: Dialect) -> Option<String> {
    if plan.mode != Mode::Upsert {
        return None;
    }
    let key = plan.key.join(", ");
    Some(match features(dialect).upsert()? {
        Upsert::OnConflict => text::transfer_form_on_conflict(&key),
        Upsert::OnDuplicate if plan.row_alias => text::transfer_form_row_alias(&key),
        Upsert::OnDuplicate => text::transfer_form_values(&key),
    })
}

/// Returns true for a MySQL server that reads a row alias in an upsert: MySQL 8.0.19 or
/// later. MariaDB keeps `VALUES()`, and TiDB reports 8.0.11, so both keep it.
pub fn reads_row_alias(version: &str) -> bool {
    let lower = version.to_lowercase();
    if lower.contains("mariadb") || lower.contains("tidb") {
        return false;
    }
    let mut parts = version
        .split(|c: char| !c.is_ascii_digit())
        .take(3)
        .map(|part| part.parse::<u32>().unwrap_or(0));
    let numbers = (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    );
    numbers >= (8, 0, 19)
}

/// The target column of each source column. A name without an exact match takes the
/// one target column with the same name in another case, so `ID` reaches `id`.
fn target_names(source: &[String], target: &Table) -> Result<Vec<String>, String> {
    let mut names: Vec<String> = Vec::with_capacity(source.len());
    for (place, name) in source.iter().enumerate() {
        let found = match target_column(name, target) {
            Match::One(found) => found,
            Match::None => return Err(text::transfer_missing_column(name)),
            Match::Many(many) => return Err(text::transfer_ambiguous_column(name, &many)),
        };
        if let Some(first) = names.iter().position(|other| *other == found) {
            return Err(text::transfer_same_column(
                &source[first],
                &source[place],
                &found,
            ));
        }
        names.push(found);
    }
    Ok(names)
}

/// True for a column type that holds a boolean: `boolean`, or the MySQL `tinyint(1)`
/// and `bit(1)`.
fn is_boolean_type(ty: &str) -> bool {
    let lower: String = ty.to_ascii_lowercase().split_whitespace().collect();
    matches!(
        lower.as_str(),
        "bool" | "boolean" | "tinyint(1)" | "bit(1)" | "tinyint(1)unsigned"
    )
}

fn is_mysql_time_type(ty: &str, dialect: Dialect) -> bool {
    let lower = ty.trim().to_ascii_lowercase();
    dialect.base() == Dialect::MySql
        && (lower.starts_with("datetime") || lower.starts_with("timestamp"))
}

/// The truth of the text of a boolean in any source: PostgreSQL gives `t`, MySQL `1`.
fn truth(text: &str) -> Option<bool> {
    match text.trim().to_ascii_lowercase().as_str() {
        "t" | "true" | "1" => Some(true),
        "f" | "false" | "0" => Some(false),
        _ => None,
    }
}

/// Writes a timestamp offset as MySQL reads it: `+00` and `+0530` become `+00:00` and
/// `+05:30`. A text without such an offset stays as it is.
fn mysql_offset(text: &str) -> Option<String> {
    let start = text.get(10..)?.rfind(['+', '-'])? + 10;
    let (local, offset) = text.split_at(start);
    let digits = &offset[1..];
    if !digits.bytes().all(|digit| digit.is_ascii_digit()) {
        return None;
    }
    let sign = &offset[..1];
    match digits.len() {
        2 => Some(format!("{local}{sign}{digits}:00")),
        4 => Some(format!("{local}{sign}{}:{}", &digits[..2], &digits[2..])),
        _ => None,
    }
}

/// The literal of a cell for a target column. The source and the target can be
/// different databases, so a boolean or a timestamp offset changes to the form that
/// the target reads; any other value keeps the literal of its text.
pub fn target_literal(cell: Value<'_>, ty: &str, dialect: Dialect) -> String {
    let (Value::Text(text) | Value::Number(text)) = cell else {
        return value_literal(cell, dialect);
    };
    if is_boolean_type(ty)
        && let Some(truth) = truth(text)
    {
        return if truth { "TRUE" } else { "FALSE" }.to_owned();
    }
    if is_mysql_time_type(ty, dialect)
        && let Some(text) = mysql_offset(text)
    {
        return value_literal(Value::Text(&text), dialect);
    }
    value_literal(cell, dialect)
}

fn tail(plan: &Plan, dialect: Dialect) -> String {
    if plan.mode != Mode::Upsert {
        return String::new();
    }
    let Some(style) = features(dialect).upsert() else {
        return String::new();
    };
    let name = |name: &str| quote_identifier(name, dialect);
    let changed: Vec<&String> = plan
        .columns
        .iter()
        .filter(|column| !plan.key.contains(column))
        .collect();
    match style {
        Upsert::OnConflict => {
            let target: Vec<String> = plan.key.iter().map(|key| name(key)).collect();
            if changed.is_empty() {
                return format!(" ON CONFLICT ({}) DO NOTHING", target.join(", "));
            }
            let sets: Vec<String> = changed
                .iter()
                .map(|column| format!("{0} = excluded.{0}", name(column)))
                .collect();
            format!(
                " ON CONFLICT ({}) DO UPDATE SET {}",
                target.join(", "),
                sets.join(", ")
            )
        }
        Upsert::OnDuplicate => {
            let sets: Vec<String> = match changed.as_slice() {
                [] => plan
                    .columns
                    .iter()
                    .take(1)
                    .map(|column| format!("{0} = {0}", name(column)))
                    .collect(),
                columns if plan.row_alias => columns
                    .iter()
                    .map(|column| format!("{0} = {ROW_ALIAS}.{0}", name(column)))
                    .collect(),
                columns => columns
                    .iter()
                    .map(|column| format!("{0} = VALUES({0})", name(column)))
                    .collect(),
            };
            let alias = if plan.row_alias && !changed.is_empty() {
                format!(" AS {ROW_ALIAS}")
            } else {
                String::new()
            };
            format!("{alias} ON DUPLICATE KEY UPDATE {}", sets.join(", "))
        }
    }
}

pub struct Script {
    /// The statements, without a trailing semicolon, with `BEGIN` first and `COMMIT` last.
    pub statements: Vec<String>,
    pub rows: usize,
    pub batches: usize,
}

impl Script {
    /// The text that opens in the preview console.
    pub fn text(&self) -> String {
        let mut out = self.statements.join(";\n");
        out.push_str(";\n");
        out
    }
}

/// Builds the transaction script of a transfer into `relation`. The target dialect
/// writes the literals, so a different source type is fine.
pub fn script(
    relation: &RelationRef,
    columns: &[String],
    rows: &[Row],
    dialect: Dialect,
) -> Result<Script, String> {
    let plan = Plan {
        columns: columns.to_vec(),
        types: Vec::new(),
        places: (0..columns.len()).collect(),
        omitted: Vec::new(),
        key: Vec::new(),
        mode: Mode::Insert,
        overriding: false,
        row_alias: false,
    };
    script_plan(relation, &plan, rows, dialect)
}

/// Builds the transaction script of a planned transfer.
pub fn script_plan(
    relation: &RelationRef,
    plan: &Plan,
    rows: &[Row],
    dialect: Dialect,
) -> Result<Script, String> {
    if plan.columns.is_empty() {
        return Err(text::TRANSFER_NO_COLUMNS.to_owned());
    }
    if rows.is_empty() {
        return Err(text::TRANSFER_NO_ROWS.to_owned());
    }
    let names = plan
        .columns
        .iter()
        .map(|name| quote_identifier(name, dialect))
        .collect::<Vec<_>>()
        .join(", ");
    let table = if relation.schema.is_empty() {
        quote_identifier(&relation.relation, dialect)
    } else {
        from_clause(relation, dialect)
    };
    let overriding = if plan.overriding {
        " OVERRIDING SYSTEM VALUE"
    } else {
        ""
    };
    let tail = tail(plan, dialect);
    let mut statements = vec!["BEGIN".to_owned()];
    let mut batches = 0;
    for chunk in rows.chunks(BATCH.max(1)) {
        let mut values = Vec::with_capacity(chunk.len());
        for row in chunk {
            let cells = row.cells().collect::<Vec<_>>();
            let mut value = Vec::with_capacity(plan.places.len());
            for &place in &plan.places {
                let cell = cells
                    .get(place)
                    .ok_or_else(|| text::TRANSFER_REFUSED.to_owned())?;
                let ty = plan.types.get(value.len()).map_or("", String::as_str);
                value.push(target_literal(*cell, ty, dialect));
            }
            values.push(format!("  ({})", value.join(", ")));
        }
        statements.push(format!(
            "INSERT INTO {table} ({names}){overriding} VALUES\n{}{tail}",
            values.join(",\n")
        ));
        batches += 1;
    }
    statements.push("COMMIT".to_owned());
    Ok(Script {
        statements,
        rows: rows.len(),
        batches,
    })
}
