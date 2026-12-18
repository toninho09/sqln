//! The SQL of a table tab: the count, the pages, the filters, the order, and the rules
//! of each language for them.

use crate::catalog::{Relation, RelationRef};
use crate::complete::quote_name;
use crate::connector::redis::value_page;
use crate::grid::{Row, Value};
use crate::sql::dialect::Language;
use crate::sql::literal::value_literal;
use crate::sql::{Dialect, TokenKind, cql, from_clause, quote_identifier, split, tokenize};
use crate::structure::Scope;
use crate::text;

/// Returns true when the text is one statement without an open token. A semicolon,
/// an open quote, or an open block comment would change the query that follows.
pub fn is_one_statement(sql: &str, dialect: Dialect) -> bool {
    let open = tokenize(sql, dialect).iter().any(|token| {
        if token.kind == TokenKind::Comment {
            sql[token.start()..].starts_with("/*") && !token.closed
        } else {
            !token.closed
        }
    });
    !open && split(sql, dialect).len() == 1
}

/// Writes the `FROM` and `WHERE` clauses after a select list.
fn from_where(dialect: Dialect, relation: &RelationRef, filter: &str) -> String {
    let mut sql = format!(" FROM {}", from_clause(relation, dialect));
    if !filter.is_empty() {
        sql.push_str("\nWHERE ");
        sql.push_str(filter);
    }
    sql
}

/// Builds the query of the rows of a filter. It returns `None` for a filter that does
/// not make one statement.
pub fn count_sql(dialect: Dialect, relation: &RelationRef, filter: &str) -> Option<String> {
    match dialect.language() {
        Language::Mongodb => sqln_lang::mongodb::collection_count(relation, filter),
        Language::Elasticsearch => Some(sqln_lang::elasticsearch::index_count(relation, filter)),
        // A Prometheus or Loki item has no table tab. A Redis or Kafka tab never counts,
        // and its text is not one SQL statement.
        Language::Prometheus | Language::Loki => None,
        Language::Sql | Language::Cql | Language::Redis | Language::Kafka => {
            let sql = format!("SELECT COUNT(*){}", from_where(dialect, relation, filter));
            is_one_statement(&sql, dialect).then_some(sql)
        }
    }
}

/// Builds the query of all rows. Each clause starts a line, so a line comment in
/// the filter cannot remove the next clause.
pub fn select_sql(dialect: Dialect, relation: &RelationRef, filter: &str, order: &str) -> String {
    let mut sql = format!("SELECT *{}", from_where(dialect, relation, filter));
    if !order.is_empty() {
        sql.push_str("\nORDER BY ");
        sql.push_str(order);
    }
    sql
}

/// Writes the part of a query that reads one page and the row after it.
fn limit_clause(page_size: usize, offset: usize) -> String {
    format!("\nLIMIT {} OFFSET {offset}", page_size.saturating_add(1))
}

/// Builds the query of one page.
pub fn page_sql(
    dialect: Dialect,
    relation: &RelationRef,
    filter: &str,
    order: &str,
    page_size: usize,
    offset: usize,
) -> Result<String, String> {
    let count = page_size.saturating_add(1);
    match dialect.language() {
        Language::Redis => Ok(value_page(relation, offset, count)),
        Language::Mongodb => {
            sqln_lang::mongodb::collection_page(relation, filter, order, offset, count)
        }
        Language::Elasticsearch => Ok(sqln_lang::elasticsearch::index_page(
            relation, filter, order, offset, count,
        )),
        Language::Kafka => {
            // A Kafka tab has one page, so a later page reads nothing.
            let count = if offset == 0 { page_size } else { 0 };
            Ok(sqln_lang::kafka::page_text(relation, filter, count))
        }
        // A Prometheus or Loki item has no table tab.
        Language::Prometheus => Err(text::PROMETHEUS_NO_TABLE_TAB.to_owned()),
        Language::Loki => Err(text::LOKI_NO_TABLE_TAB.to_owned()),
        Language::Sql => {
            let mut sql = select_sql(dialect, relation, filter, order);
            sql.push_str(&limit_clause(page_size, offset));
            if is_one_statement(&sql, dialect) {
                Ok(sql)
            } else {
                Err(text::TABLE_TEXT_REFUSED.to_owned())
            }
        }
        // CQL has no `OFFSET`, so the connector skips the rows of the earlier pages.
        Language::Cql => {
            let sql = select_sql(dialect, relation, filter, order);
            if is_one_statement(&sql, dialect) {
                Ok(cql::page_text(&sql, offset, count))
            } else {
                Err(text::TABLE_TEXT_REFUSED.to_owned())
            }
        }
    }
}

/// Returns the rows that the query of a structure bounds itself, when it does. The list of
/// statements carries `LIMIT 200`, so a tab that shows it asks for no other page.
pub fn structure_page_rows(scope: Scope) -> Option<usize> {
    (scope == Scope::Statements).then_some(crate::structure::STATEMENTS_BOUND)
}

/// Builds the query of one page of the structure of a relation. `read_sql` is the query
/// of the whole structure, or `None` when the dialect has none. The list of statements
/// carries its own bound, so its single page is the query itself.
pub fn structure_page_sql(
    dialect: Dialect,
    scope: Scope,
    read_sql: Option<String>,
    page_size: usize,
    offset: usize,
) -> Result<String, String> {
    match dialect.language() {
        // The list of statements carries its own bound, so one page holds the head of it.
        _ if scope == Scope::Statements => {
            read_sql.ok_or_else(|| text::STRUCTURE_REFUSED.to_owned())
        }
        Language::Cql => read_sql
            .map(|sql| cql::page_text(&sql, offset, page_size.saturating_add(1)))
            .ok_or_else(|| text::STRUCTURE_REFUSED.to_owned()),
        // A request of a command-line source has no `LIMIT`, so its structure has one page.
        _ if dialect.is_command_line() && offset > 0 => {
            Err(text::ELASTIC_STRUCTURE_ONE_PAGE.to_owned())
        }
        _ if dialect.is_command_line() => {
            read_sql.ok_or_else(|| text::STRUCTURE_REFUSED.to_owned())
        }
        _ => read_sql
            .map(|sql| sql + &limit_clause(page_size, offset))
            .ok_or_else(|| text::STRUCTURE_REFUSED.to_owned()),
    }
}

/// Returns the reason that a click on a column header gives no order, or `None` when the
/// click orders the rows.
pub fn sort_click_refusal(dialect: Dialect) -> Option<&'static str> {
    match dialect.language() {
        // A MongoDB tab has one column of documents, so the order needs a sort document.
        Language::Mongodb => Some(text::MONGODB_NO_SORT_CLICK),
        // An index tab shows `_source` as one column, so the order needs field names.
        Language::Elasticsearch => Some(text::ELASTIC_NO_SORT_CLICK),
        Language::Sql
        | Language::Cql
        | Language::Redis
        | Language::Kafka
        | Language::Prometheus
        | Language::Loki => None,
    }
}

/// Writes the condition that keeps the rows with a value in a column. With `exclude`, it
/// removes them. SQL rules apply, so a condition with `<>` also removes the `NULL` rows.
pub fn value_condition(column: &str, value: Value<'_>, dialect: Dialect, exclude: bool) -> String {
    let name = quote_identifier(column, dialect);
    match (value, exclude) {
        (Value::Null, false) => format!("{name} IS NULL"),
        (Value::Null, true) => format!("{name} IS NOT NULL"),
        (value, false) => format!("{name} = {}", value_literal(value, dialect)),
        (value, true) => format!("{name} <> {}", value_literal(value, dialect)),
    }
}

/// Adds a condition to the text of a `WHERE` field. The field holds one line, so a line
/// comment would hide the condition, and a line break would change its value. The error
/// is the reason that the user reads.
pub fn and_filter(
    current: &str,
    condition: &str,
    dialect: Dialect,
) -> Result<String, &'static str> {
    if condition.chars().any(char::is_control) {
        return Err(text::VALUE_FILTER_LINES);
    }
    let current = current.trim();
    if current.is_empty() {
        return Ok(condition.to_owned());
    }
    let line_comment = tokenize(current, dialect).iter().any(|token| {
        token.kind == TokenKind::Comment && !current[token.start()..].starts_with("/*")
    });
    if line_comment || !is_one_statement(current, dialect) {
        return Err(text::VALUE_FILTER_CURRENT);
    }
    Ok(format!("({current}) AND {condition}"))
}

/// One way from a row of a table tab to the rows that a key joins to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Follow {
    pub target: RelationRef,
    /// The `WHERE` text of the tab of the target.
    pub filter: String,
    /// The text of the list: a mark of the direction, the table, and its columns.
    pub label: String,
}

/// Lists the keys of a row of a table: the keys that leave the table, then the keys of
/// other tables that reach it. The keys of the column of the cursor come first. A key
/// with `NULL` in the row, or with a column that the grid does not show, stays out.
/// `columns` are the columns of the grid, and `schema` is the schema of the table.
pub fn follow_choices(
    schema: &str,
    relation: &Relation,
    columns: &[String],
    row: &Row,
    cursor: usize,
    dialect: Dialect,
) -> Vec<Follow> {
    let leaving = relation
        .foreign_keys
        .iter()
        .map(|key| (text::FOLLOW_LEAVING, key));
    let reaching = relation
        .referencing
        .iter()
        .map(|key| (text::FOLLOW_REACHING, key));
    let at_cursor = columns.get(cursor);
    let mut choices: Vec<(bool, Follow)> = Vec::new();
    for (mark, key) in leaving.chain(reaching) {
        let parts: Option<Vec<String>> = key
            .columns
            .iter()
            .zip(&key.target_columns)
            .map(|(column, target)| {
                let place = columns.iter().position(|name| name == column)?;
                let value = row.get(place).filter(|value| *value != Value::Null)?;
                Some(value_condition(target, value, dialect, false))
            })
            .collect();
        let Some(parts) = parts else {
            continue;
        };
        let table = if key.target.schema == schema {
            key.target.relation.clone()
        } else {
            format!("{}.{}", key.target.schema, key.target.relation)
        };
        let label = format!("{mark} {table} ({})", key.target_columns.join(", "));
        let first = at_cursor.is_some_and(|column| key.columns.contains(column));
        let follow = Follow {
            target: key.target.clone(),
            filter: parts.join(" AND "),
            label,
        };
        choices.push((first, follow));
    }
    choices.sort_by_key(|(first, _)| !first);
    choices.into_iter().map(|(_, follow)| follow).collect()
}

/// Compares two `ORDER BY` texts without case and without extra blanks.
fn same_order(a: &str, b: &str) -> bool {
    let words = |text: &str| {
        text.split_whitespace()
            .map(str::to_lowercase)
            .collect::<Vec<_>>()
    };
    words(a) == words(b)
}

/// Wraps a console query in an outer `ORDER BY` for a click on a column header. It
/// returns `None` for a text that is not one SQL statement that only reads.
pub fn sorted_sql(base: &str, column: &str, descending: bool, dialect: Dialect) -> Option<String> {
    if dialect.language() != Language::Sql
        || !is_one_statement(base, dialect)
        || !crate::sql::is_plain_read(base, dialect)
    {
        return None;
    }
    let name = quote_name(column, dialect, None);
    let direction = if descending { "DESC" } else { "ASC" };
    // Each part starts a line, so a line comment at the end of the query stays inside.
    let sql = format!("SELECT * FROM (\n{base}\n) sqln_sort\nORDER BY {name} {direction}");
    is_one_statement(&sql, dialect).then_some(sql)
}

/// Returns the text that a click on a column header gives: ascending, then
/// descending, then no order.
pub fn clicked_order(current: &str, column: &str, dialect: Dialect) -> String {
    let name = quote_name(column, dialect, None);
    let ascending = format!("{name} ASC");
    let descending = format!("{name} DESC");
    if same_order(current, &ascending) {
        descending
    } else if same_order(current, &descending) {
        String::new()
    } else {
        ascending
    }
}
