//! The columns that a connection hides: the rows keep their shape, and the value of a
//! hidden column never leaves the sink of the result.

use crate::grid::{Row, Value};

/// The text that takes the place of a hidden value.
pub const MASKED: &str = "********";

/// What the text of a statement says about the columns of its result: which select items
/// read a hidden column, and which aliases carry one. A column that a statement computes
/// from a hidden column, or renames, is hidden too. The analysis is best effort: it reads
/// the select lists of the text, not what the server runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Derived {
    /// One flag for each item of the result select list. `None` when an item is `*` or
    /// `t.*`, because the item count no longer gives the column count.
    pub items: Option<Vec<bool>>,
    /// The aliases, in lower case, that carry a hidden column.
    pub aliases: Vec<String>,
}

/// The names of the columns to hide, as patterns. A `*` stands for any text, and the case
/// does not matter. `NULL` stays `NULL`, so the shape of the data stays.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ColumnMask {
    patterns: Vec<String>,
}

impl ColumnMask {
    /// Reads the patterns. A blank pattern hides nothing and is dropped. Returns `None`
    /// when no pattern is left.
    pub fn new<I, S>(patterns: I) -> Option<Self>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let patterns: Vec<String> = patterns
            .into_iter()
            .map(|pattern| pattern.as_ref().trim().to_lowercase())
            .filter(|pattern| !pattern.is_empty())
            .collect();
        (!patterns.is_empty()).then_some(Self { patterns })
    }

    /// Returns true when a pattern matches the name of the column.
    pub fn hides(&self, column: &str) -> bool {
        let column = column.to_lowercase();
        self.patterns
            .iter()
            .any(|pattern| matches_pattern(pattern, &column))
    }

    /// Returns the patterns that match none of the names. A pattern that matches nothing
    /// is often a misspelled name, so the user can check it.
    pub fn unmatched<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        let names: Vec<String> = names.into_iter().map(str::to_lowercase).collect();
        self.patterns
            .iter()
            .filter(|pattern| !names.iter().any(|name| matches_pattern(pattern, name)))
            .cloned()
            .collect()
    }

    /// Returns one flag for each column, or none when no column is hidden. `derived` adds
    /// the columns that the statement computes from a hidden column.
    pub fn flags(&self, columns: &[String], derived: Option<&Derived>) -> Vec<bool> {
        let flags: Vec<bool> = columns
            .iter()
            .enumerate()
            .map(|(index, column)| {
                self.hides(column)
                    || derived.is_some_and(|derived| derived.reads(index, column, columns.len()))
            })
            .collect();
        if flags.contains(&true) {
            flags
        } else {
            Vec::new()
        }
    }
}

impl Derived {
    /// Returns true when the statement computes the column from a hidden one.
    fn reads(&self, index: usize, column: &str, count: usize) -> bool {
        if let Some(items) = self.items.as_ref().filter(|items| items.len() == count) {
            return items[index];
        }
        let column = column.to_lowercase();
        self.aliases.contains(&column)
    }
}

/// Replaces the values of the flagged columns. `NULL` stays.
pub fn hide(row: Row, flags: &[bool]) -> Row {
    if flags.is_empty() {
        return row;
    }
    row.cells()
        .enumerate()
        .map(|(column, value)| {
            if flags.get(column).copied().unwrap_or(false) && value != Value::Null {
                Value::Text(MASKED)
            } else {
                value
            }
        })
        .collect()
}

/// Matches `text` with a pattern where `*` stands for any run of characters.
fn matches_pattern(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(first) = parts.next() else {
        return false;
    };
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    let tail: Vec<&str> = parts.collect();
    let Some((last, middle)) = tail.split_last() else {
        return rest.is_empty();
    };
    for part in middle {
        let Some(at) = rest.find(part) else {
            return false;
        };
        rest = &rest[at + part.len()..];
    }
    rest.ends_with(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(columns: &[&str]) -> Vec<String> {
        columns.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn a_pattern_that_matches_no_name_is_reported() {
        let mask = ColumnMask::new(["email", "*_token", "cpf"]).unwrap();
        let unmatched = mask.unmatched(["id", "EMAIL", "api_token"]);
        assert_eq!(unmatched, vec!["cpf".to_owned()]);
        assert!(mask.unmatched(["cpf", "email", "x_token"]).is_empty());
    }

    #[test]
    fn a_pattern_matches_the_whole_name_without_case_and_with_stars() {
        let mask = ColumnMask::new(["email", "*_token", "cpf*", "a*b*c"]).unwrap();
        for hidden in ["EMAIL", "api_token", "cpf", "cpf_hash", "abxbyc", "abc"] {
            assert!(mask.hides(hidden), "{hidden}");
        }
        for shown in ["email2", "token", "my_cpf", "ab", "tokens"] {
            assert!(!mask.hides(shown), "{shown}");
        }
    }

    #[test]
    fn blank_patterns_hide_nothing() {
        assert_eq!(ColumnMask::new(["", "  "]), None);
        assert_eq!(ColumnMask::new(Vec::<String>::new()), None);
    }

    #[test]
    fn a_hidden_column_keeps_null_and_replaces_the_rest() {
        let mask = ColumnMask::new(["secret"]).unwrap();
        let columns = names(&["id", "secret"]);
        let flags = mask.flags(&columns, None);
        assert_eq!(flags, [false, true]);
        let row: Row = [Value::Number("1"), Value::Text("hunter2")]
            .into_iter()
            .collect();
        let hidden = hide(row, &flags);
        assert_eq!(hidden.text(0).as_deref(), Some("1"));
        assert_eq!(hidden.text(1).as_deref(), Some(MASKED));
        let null: Row = [Value::Number("2"), Value::Null].into_iter().collect();
        assert_eq!(hide(null, &flags).get(1), Some(Value::Null));
    }

    #[test]
    fn no_hidden_column_gives_no_flags() {
        let mask = ColumnMask::new(["secret"]).unwrap();
        assert!(mask.flags(&names(&["id"]), None).is_empty());
    }

    #[test]
    fn a_derived_column_is_hidden_by_position_or_by_alias() {
        let mask = ColumnMask::new(["secret"]).unwrap();
        let columns = names(&["id", "x", "y"]);
        let by_position = Derived {
            items: Some(vec![false, true, false]),
            aliases: Vec::new(),
        };
        assert_eq!(
            mask.flags(&columns, Some(&by_position)),
            [false, true, false]
        );
        // With a wildcard the positions mean nothing, so only the aliases count.
        let by_alias = Derived {
            items: None,
            aliases: vec!["y".to_owned()],
        };
        assert_eq!(mask.flags(&columns, Some(&by_alias)), [false, false, true]);
        // A count that does not match the columns falls back to the aliases.
        let stale = Derived {
            items: Some(vec![true]),
            aliases: Vec::new(),
        };
        assert!(mask.flags(&columns, Some(&stale)).is_empty());
    }
}
