//! The table that a file creates: the type of each column, read from the first rows.

use crate::catalog::RelationRef;
use crate::dialect::features;
use crate::sql::{Dialect, from_clause, quote_identifier};

/// The widest number that the type `Integer` and the type `Decimal` accept.
const MAX_DIGITS: usize = 18;

/// The type of a column of a table that the import creates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    Integer,
    Decimal,
    Date,
    Timestamp,
    #[default]
    Text,
}

impl Kind {
    pub const ALL: [Self; 5] = [
        Self::Integer,
        Self::Decimal,
        Self::Date,
        Self::Timestamp,
        Self::Text,
    ];

    /// Returns the type that the dialect writes for this kind.
    pub fn sql_type(self, dialect: Dialect) -> &'static str {
        features(dialect).import_type(self)
    }
}

fn all_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn is_integer(text: &str) -> bool {
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    // A leading zero is part of a code, such as `007`, so the column stays text.
    all_digits(digits) && digits.len() <= MAX_DIGITS && (digits == "0" || !digits.starts_with('0'))
}

fn is_decimal(text: &str) -> bool {
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    let Some((whole, fraction)) = digits.split_once('.') else {
        return false;
    };
    all_digits(whole)
        && all_digits(fraction)
        && whole.len() <= MAX_DIGITS
        && fraction.len() <= MAX_DIGITS
        && (whole == "0" || !whole.starts_with('0'))
}

fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && all_digits(&text[..4])
        && all_digits(&text[5..7])
        && all_digits(&text[8..])
        && (1..=12).contains(&text[5..7].parse::<u8>().unwrap_or(0))
        && (1..=31).contains(&text[8..].parse::<u8>().unwrap_or(0))
}

fn is_timestamp(text: &str) -> bool {
    let Some((date, time)) = text.split_once([' ', 'T']) else {
        return false;
    };
    let (clock, fraction) = match time.split_once('.') {
        Some((clock, fraction)) => (clock, Some(fraction)),
        None => (time, None),
    };
    let parts: Vec<&str> = clock.split(':').collect();
    is_date(date)
        && parts.len() == 3
        && parts.iter().all(|part| part.len() == 2 && all_digits(part))
        && parts[0].parse::<u8>().is_ok_and(|hour| hour < 24)
        && parts[1].parse::<u8>().is_ok_and(|minute| minute < 60)
        && parts[2].parse::<u8>().is_ok_and(|second| second < 61)
        && fraction.is_none_or(|fraction| all_digits(fraction) && fraction.len() <= 6)
}

fn kind_of(text: &str) -> Kind {
    if is_integer(text) {
        Kind::Integer
    } else if is_decimal(text) {
        Kind::Decimal
    } else if is_date(text) {
        Kind::Date
    } else if is_timestamp(text) {
        Kind::Timestamp
    } else {
        Kind::Text
    }
}

/// Returns the kind that holds a value of both kinds, or `Text`.
fn join(left: Kind, right: Kind) -> Kind {
    match (left, right) {
        (left, right) if left == right => left,
        (Kind::Integer, Kind::Decimal) | (Kind::Decimal, Kind::Integer) => Kind::Decimal,
        _ => Kind::Text,
    }
}

/// Returns the kind of each column of the file, from the values of its rows. `NULL`
/// values count for nothing, and a column with only `NULL` is text.
pub fn infer<'a>(width: usize, rows: impl IntoIterator<Item = &'a [Option<String>]>) -> Vec<Kind> {
    let mut kinds: Vec<Option<Kind>> = vec![None; width];
    for row in rows {
        for (kind, cell) in kinds.iter_mut().zip(row) {
            let Some(cell) = cell else {
                continue;
            };
            let found = kind_of(cell);
            *kind = Some(kind.map_or(found, |known| join(known, found)));
        }
    }
    kinds.into_iter().map(Option::unwrap_or_default).collect()
}

/// Returns the names of the columns of a new table: the names of the file, without
/// control characters, without a repeat, and never empty.
pub fn column_names(source: &[String]) -> Vec<String> {
    let mut names: Vec<String> = Vec::with_capacity(source.len());
    for (index, name) in source.iter().enumerate() {
        let clean: String = name
            .chars()
            .filter(|character| !character.is_control())
            .collect();
        let base = match clean.trim() {
            "" => format!("column{}", index + 1),
            trimmed => trimmed.to_owned(),
        };
        let mut candidate = base.clone();
        let mut suffix = 2;
        while names
            .iter()
            .any(|used| used.eq_ignore_ascii_case(&candidate))
        {
            candidate = format!("{base}_{suffix}");
            suffix += 1;
        }
        names.push(candidate);
    }
    names
}

/// Writes the `CREATE TABLE` of a table that the import creates.
pub fn create_table_sql(
    dialect: Dialect,
    schema: &str,
    name: &str,
    columns: &[(String, Kind)],
) -> String {
    let relation = RelationRef {
        schema: schema.to_owned(),
        relation: name.to_owned(),
    };
    let body: Vec<String> = columns
        .iter()
        .map(|(column, kind)| {
            format!(
                "{} {}",
                quote_identifier(column, dialect),
                kind.sql_type(dialect)
            )
        })
        .collect();
    format!(
        "CREATE TABLE {} ({})",
        from_clause(&relation, dialect),
        body.join(", ")
    )
}
