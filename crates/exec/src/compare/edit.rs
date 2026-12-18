//! The edits of the table form on the model of a table, and the texts of its new keys and
//! indexes in a dialect. The script of the form comes from `ddl::alter_script`.

use super::schema::{ConstraintKind, Index, Table, Target, quoted_list, target_text};
use crate::dialect::{Family, family};
use crate::sql::{Dialect, TokenKind, quote_identifier, tokenize};

/// The rules of a foreign key when its target row leaves, in the order of the form.
pub const ON_DELETE: [&str; 5] = [
    "NO ACTION",
    "RESTRICT",
    "CASCADE",
    "SET NULL",
    "SET DEFAULT",
];

/// The words that can follow the actions of a foreign key.
const AFTER_ACTIONS: [&str; 4] = [
    " ON UPDATE ",
    " DEFERRABLE",
    " NOT DEFERRABLE",
    " INITIALLY ",
];

/// Renames a column of the table in its columns, its primary key, its keys, and its
/// indexes. A foreign key to the same table also changes its target columns.
pub fn rename_column(table: &mut Table, dialect: Dialect, old: &str, new: &str) {
    let swap = |name: &mut String| {
        if name == old {
            *name = new.to_owned();
        }
    };
    for column in &mut table.columns {
        swap(&mut column.name);
    }
    table.primary.iter_mut().for_each(swap);
    let own = Target {
        schema: None,
        table: table.name.clone(),
    };
    for constraint in &mut table.constraints {
        let touched = constraint.columns.iter().any(|name| name == old);
        constraint.columns.iter_mut().for_each(swap);
        match constraint.kind {
            ConstraintKind::Foreign => {
                let target_touched = constraint.target.as_ref() == Some(&own)
                    && constraint.target_columns.iter().any(|name| name == old);
                if target_touched {
                    constraint.target_columns.iter_mut().for_each(swap);
                }
                if touched || target_touched {
                    constraint.definition = foreign_text(
                        dialect,
                        &constraint.columns,
                        constraint.target.as_ref(),
                        &constraint.target_columns,
                        actions(&constraint.definition),
                    );
                }
            }
            ConstraintKind::Unique | ConstraintKind::Check => {
                constraint.definition = rename_in(&constraint.definition, dialect, old, new);
            }
        }
    }
    for index in &mut table.indexes {
        index.parts.iter_mut().for_each(swap);
        index.definition = rename_in(&index.definition, dialect, old, new);
    }
}

/// Returns the text of an index after its table, as the model reads it.
pub fn index_definition(dialect: Dialect, parts: &[String]) -> String {
    let list = quoted_list(parts, dialect);
    match family(dialect) {
        Some(Family::Postgres) => format!("btree ({list})"),
        Some(Family::MySql | Family::Sqlite) | None => format!("({list})"),
    }
}

/// Returns the text of a new foreign key with its rule on delete, in the form that the
/// model reads back: MySQL and SQLite give both rules.
pub fn foreign_definition(
    dialect: Dialect,
    columns: &[String],
    target: &Target,
    target_columns: &[String],
    rule: &str,
) -> String {
    match family(dialect) {
        Some(Family::Postgres) => {
            let text = foreign_text(dialect, columns, Some(target), target_columns, "");
            with_on_delete(&text, dialect, rule)
        }
        Some(Family::MySql | Family::Sqlite) | None => {
            let actions = format!("ON UPDATE NO ACTION ON DELETE {rule}");
            foreign_text(dialect, columns, Some(target), target_columns, &actions)
        }
    }
}

/// Returns the rule on delete of a foreign key. A key without the clause has `NO ACTION`.
pub fn on_delete(definition: &str) -> &'static str {
    delete_clause(definition).map_or(ON_DELETE[0], |(_, rule)| rule)
}

/// Returns the foreign key with another rule on delete. PostgreSQL writes no clause for
/// `NO ACTION`; MySQL and SQLite always write it.
pub fn with_on_delete(definition: &str, dialect: Dialect, rule: &str) -> String {
    let silent = rule == ON_DELETE[0] && family(dialect) == Some(Family::Postgres);
    let clause = if silent {
        String::new()
    } else {
        format!(" ON DELETE {rule}")
    };
    if let Some((range, _)) = delete_clause(definition) {
        return format!(
            "{}{clause}{}",
            &definition[..range.start],
            &definition[range.end..]
        );
    }
    let at = AFTER_ACTIONS
        .iter()
        .filter_map(|word| definition.find(word))
        .min()
        .unwrap_or(definition.len());
    format!("{}{clause}{}", &definition[..at], &definition[at..])
}

/// Writes the `CREATE TABLE` text of a SQLite table from its model. An `INTEGER` key of
/// one column keeps `AUTOINCREMENT` when the old text has it.
pub fn sqlite_table_text(table: &Table, old: Option<&str>) -> String {
    let dialect = Dialect::Sqlite;
    let autoincrement = old.is_some_and(|text| has_word(text, "AUTOINCREMENT"))
        && table.primary.len() == 1
        && table
            .column(&table.primary[0])
            .is_some_and(|column| column.ty.eq_ignore_ascii_case("INTEGER"));
    let mut parts: Vec<String> = table
        .columns
        .iter()
        .map(|column| {
            if autoincrement && column.name == table.primary[0] {
                format!(
                    "{} INTEGER PRIMARY KEY AUTOINCREMENT",
                    quote_identifier(&column.name, dialect)
                )
            } else {
                super::ddl::column_text(column, dialect)
            }
        })
        .collect();
    if !autoincrement && !table.primary.is_empty() {
        parts.push(format!(
            "PRIMARY KEY ({})",
            quoted_list(&table.primary, dialect)
        ));
    }
    parts.extend(
        table
            .constraints
            .iter()
            .map(|constraint| constraint.definition.clone()),
    );
    let body = parts
        .iter()
        .map(|part| format!("    {part}"))
        .collect::<Vec<_>>()
        .join(",\n");
    format!(
        "CREATE TABLE {} (\n{body}\n)",
        quote_identifier(&table.name, dialect)
    )
}

/// Returns true when an index has an expression, a method other than plain btree, a
/// WHERE clause, an operator class, a prefix length, a sort order, or a collation. The
/// form keeps such an index read-only, so a change never loses these attributes.
pub fn complex_index(dialect: Dialect, index: &Index, columns: &[String]) -> bool {
    if !index
        .parts
        .iter()
        .all(|part| columns.iter().any(|column| column == part))
    {
        return true;
    }
    let word = |text: &str, words: &[&str]| {
        tokenize(text, dialect).iter().any(|token| {
            token.kind == TokenKind::Word
                && words
                    .iter()
                    .any(|word| text[token.start()..token.end()].eq_ignore_ascii_case(word))
        })
    };
    let attrs = ["where", "desc", "asc", "nulls", "collate"];
    match family(dialect) {
        Some(Family::Postgres) => {
            let lower = index.definition.trim_start().to_ascii_lowercase();
            !lower.starts_with("btree (") && !lower.starts_with("btree(")
                || word(&index.definition, &attrs)
        }
        Some(Family::MySql) => {
            index.definition != format!("({})", quoted_list(&index.parts, dialect))
        }
        Some(Family::Sqlite) => {
            !index.definition.trim_start().starts_with('(') || word(&index.definition, &attrs)
        }
        None => true,
    }
}

/// Returns true when a constraint definition names a column.
pub fn references_column(definition: &str, dialect: Dialect, column: &str) -> bool {
    tokenize(definition, dialect).iter().any(|token| {
        let word = &definition[token.start()..token.end()];
        match token.kind {
            TokenKind::Word => word.eq_ignore_ascii_case(column),
            TokenKind::QuotedIdentifier => quote_identifier(column, dialect) == word,
            _ => false,
        }
    })
}

/// Returns true when the SQL text has the word outside names, strings, and comments.
pub fn has_word(text: &str, word: &str) -> bool {
    tokenize(text, Dialect::Sqlite).iter().any(|token| {
        token.kind == TokenKind::Word && text[token.start()..token.end()].eq_ignore_ascii_case(word)
    })
}

/// Writes a foreign key from its parts and the text of its actions.
fn foreign_text(
    dialect: Dialect,
    columns: &[String],
    target: Option<&Target>,
    target_columns: &[String],
    actions: &str,
) -> String {
    let target = target
        .map(|target| target_text(target, None, dialect))
        .unwrap_or_default();
    let list = if target_columns.is_empty() {
        String::new()
    } else {
        format!(" ({})", quoted_list(target_columns, dialect))
    };
    let mut text = format!(
        "FOREIGN KEY ({}) REFERENCES {target}{list}",
        quoted_list(columns, dialect)
    );
    if !actions.is_empty() {
        text.push(' ');
        text.push_str(actions);
    }
    text
}

/// Returns the text after the target of a foreign key: its match, actions, and checks.
fn actions(definition: &str) -> &str {
    let Some(start) = definition.find(" REFERENCES ") else {
        return "";
    };
    let rest = &definition[start..];
    [
        " MATCH ",
        " ON ",
        " DEFERRABLE",
        " NOT DEFERRABLE",
        " INITIALLY ",
    ]
    .iter()
    .filter_map(|word| rest.find(word))
    .min()
    .map_or("", |at| rest[at..].trim_start())
}

/// Returns the place of ` ON DELETE <rule>` in a foreign key and the rule.
fn delete_clause(definition: &str) -> Option<(std::ops::Range<usize>, &'static str)> {
    const CLAUSE: &str = " ON DELETE ";
    let start = definition.find(CLAUSE)?;
    let after = &definition[start + CLAUSE.len()..];
    let rule = ON_DELETE
        .iter()
        .filter(|rule| after.starts_with(*rule))
        .max_by_key(|rule| rule.len())?;
    Some((start..start + CLAUSE.len() + rule.len(), rule))
}

/// Replaces each name of the column in SQL text with the new name in quotes.
fn rename_in(text: &str, dialect: Dialect, old: &str, new: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    for token in tokenize(text, dialect) {
        let word = &text[token.start()..token.end()];
        let same = match token.kind {
            TokenKind::Word => word.eq_ignore_ascii_case(old),
            TokenKind::QuotedIdentifier => quote_identifier(old, dialect) == word,
            _ => false,
        };
        if same {
            out.push_str(&text[copied..token.start()]);
            out.push_str(&quote_identifier(new, dialect));
            copied = token.end();
        }
    }
    out.push_str(&text[copied..]);
    out
}
