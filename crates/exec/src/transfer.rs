//! The SQL of a transfer: rows of a loaded grid become `INSERT` batches in one
//! transaction of the target connection.

use crate::catalog::RelationRef;
use crate::compare::schema::{Column, Table};
use crate::dialect::{Upsert, family, features};
use crate::grid::Row;
use crate::sql::literal::value_literal;
use crate::sql::{Dialect, from_clause, quote_identifier};
use crate::text;

/// The rows of one `INSERT` when the transfer writes its script.
pub const BATCH: usize = 100;
const ALWAYS_IDENTITY: &str = "GENERATED ALWAYS AS IDENTITY";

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
    /// The names of the columns to insert, in the order of the source rows.
    pub columns: Vec<String>,
    /// The place of each column in the source row.
    pub places: Vec<usize>,
    /// The columns of the target that make their own values and stay out.
    pub omitted: Vec<String>,
    /// The target key of an upsert.
    pub key: Vec<String>,
    pub mode: Mode,
    /// True when PostgreSQL needs `OVERRIDING SYSTEM VALUE`.
    pub overriding: bool,
}

/// Checks a transfer from `source` columns into `target`.
pub fn plan(
    source: &[String],
    target: &Table,
    mode: Mode,
    dialect: Dialect,
) -> Result<Plan, String> {
    for name in source {
        if target.column(name).is_none() {
            return Err(text::transfer_missing_column(name));
        }
    }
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
    let mut places = Vec::new();
    for (place, name) in source.iter().enumerate() {
        if !omitted.contains(name) {
            columns.push(name.clone());
            places.push(place);
        }
    }
    let key = match mode {
        Mode::Insert => Vec::new(),
        Mode::Upsert => {
            if features(dialect).upsert().is_none() {
                return Err(text::TRANSFER_NO_UPSERT.to_owned());
            }
            if target.primary.is_empty() {
                return Err(text::TRANSFER_NO_KEY.to_owned());
            }
            if target.primary.iter().any(|key| !columns.contains(key)) {
                return Err(text::TRANSFER_KEY_MISSING.to_owned());
            }
            target.primary.clone()
        }
    };
    let overriding = columns
        .iter()
        .any(|name| target.column(name).is_some_and(&always));
    Ok(Plan {
        columns,
        places,
        omitted,
        key,
        mode,
        overriding,
    })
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
                columns => columns
                    .iter()
                    .map(|column| format!("{0} = VALUES({0})", name(column)))
                    .collect(),
            };
            format!(" ON DUPLICATE KEY UPDATE {}", sets.join(", "))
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
        places: (0..columns.len()).collect(),
        omitted: Vec::new(),
        key: Vec::new(),
        mode: Mode::Insert,
        overriding: false,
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
                value.push(value_literal(*cell, dialect));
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
