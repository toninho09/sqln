//! Resolves the table, column, or object name under the cursor in the loaded catalog.

use std::fmt;
use std::ops::Range;

use super::context::{Reference, identifier, is_identifier, visible_references};
use crate::catalog::{Catalog, Columns, Object, Relation, RelationKind, Schema};
use crate::definition::Target;
use crate::sql::{Dialect, Statement, TokenKind, tokenize};
use crate::text;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolved {
    Relation {
        schema: String,
        relation: String,
        view: bool,
    },
    Column {
        schema: String,
        relation: String,
        view: bool,
        /// The column name as the text writes it.
        column: String,
    },
    Object(Target),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookupError {
    NotName,
    NotFound,
    Ambiguous,
    TooQualified,
}

impl fmt::Display for LookupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotName => text::OBJECT_NOT_NAME,
            Self::NotFound => text::OBJECT_NOT_FOUND,
            Self::Ambiguous => text::OBJECT_AMBIGUOUS,
            Self::TooQualified => text::OBJECT_TOO_QUALIFIED,
        })
    }
}

impl std::error::Error for LookupError {}

fn region(sql: &str, statements: &[Statement], cursor: usize) -> Range<usize> {
    let mut start = 0;
    for statement in statements {
        if !statement.terminated {
            break;
        }
        if statement.end_with_delimiter > cursor {
            return start..statement.end;
        }
        start = statement.end_with_delimiter;
    }
    start..sql.len()
}

fn same(left: &str, right: &str) -> bool {
    left.eq_ignore_ascii_case(right)
}

fn find_named<'a, T>(items: &'a [T], name: &str, key: impl Fn(&T) -> &String) -> Option<&'a T> {
    items
        .iter()
        .find(|item| key(item) == name)
        .or_else(|| items.iter().find(|item| same(key(item), name)))
}

fn relations_named<'a>(
    catalog: &'a Catalog,
    schema: Option<&str>,
    name: &str,
) -> Vec<(&'a Schema, &'a Relation)> {
    match schema {
        Some(schema_name) => schema_named(catalog, schema_name)
            .and_then(|found| {
                find_named(&found.relations, name, |relation| &relation.name)
                    .map(|relation| vec![(found, relation)])
            })
            .unwrap_or_default(),
        None => catalog
            .schemas
            .iter()
            .filter_map(|found| {
                find_named(&found.relations, name, |relation| &relation.name)
                    .map(|relation| (found, relation))
            })
            .collect(),
    }
}

fn schema_named<'a>(catalog: &'a Catalog, name: &str) -> Option<&'a Schema> {
    find_named(&catalog.schemas, name, |schema| &schema.name)
}

fn objects_named<'a>(
    catalog: &'a Catalog,
    schema: Option<&str>,
    name: &str,
) -> Vec<(&'a Schema, &'a Object)> {
    match schema {
        Some(name) => schema_named(catalog, name)
            .and_then(|found| {
                find_named(&found.objects, name, |object| &object.name)
                    .map(|object| vec![(found, object)])
            })
            .unwrap_or_default(),
        None => catalog
            .schemas
            .iter()
            .filter_map(|found| {
                find_named(&found.objects, name, |object| &object.name)
                    .map(|object| (found, object))
            })
            .collect(),
    }
}

fn columns_hold(relation: &Relation, column: &str) -> Option<bool> {
    match &relation.columns {
        Columns::NotLoaded => None,
        Columns::Loaded(columns) => Some(columns.iter().any(|name| same(name, column))),
    }
}

fn relation_result(schema: &Schema, relation: &Relation) -> Resolved {
    Resolved::Relation {
        schema: schema.name.clone(),
        relation: relation.name.clone(),
        view: relation.kind == RelationKind::View,
    }
}

fn column_result(schema: &Schema, relation: &Relation, column: &str) -> Resolved {
    Resolved::Column {
        schema: schema.name.clone(),
        relation: relation.name.clone(),
        view: relation.kind == RelationKind::View,
        column: column.to_owned(),
    }
}

fn resolve_reference<'a>(
    catalog: &'a Catalog,
    reference: &Reference,
) -> Option<(&'a Schema, &'a Relation)> {
    let name = reference.name.as_deref()?;
    let found = relations_named(catalog, reference.schema.as_deref(), name);
    if found.len() == 1 {
        return found.into_iter().next();
    }
    // An unqualified name of a query resolves like the database: the current schema first.
    catalog.relation(reference.schema.as_deref(), name)
}

fn scope_relations<'a>(
    catalog: &'a Catalog,
    references: &[Reference],
) -> Vec<(&'a Schema, &'a Relation)> {
    let mut found = Vec::new();
    for reference in references {
        if let Some((schema, relation)) = resolve_reference(catalog, reference)
            && !found
                .iter()
                .any(|(seen_schema, seen): &(&Schema, &Relation)| {
                    seen.name == relation.name && seen_schema.name == schema.name
                })
        {
            found.push((schema, relation));
        }
    }
    found
}

fn qualified_column(
    catalog: &Catalog,
    qualifier: &str,
    name: &str,
    references: &[Reference],
) -> Result<Resolved, LookupError> {
    let found = schema_named(catalog, qualifier).and_then(|schema| {
        find_named(&schema.relations, name, |relation| &relation.name)
            .map(|relation| (schema, relation))
    });
    if let Some((schema, relation)) = found {
        return Ok(relation_result(schema, relation));
    }
    let reference = references.iter().find(|reference| {
        reference
            .alias
            .as_deref()
            .is_some_and(|alias| same(alias, qualifier))
            || reference
                .name
                .as_deref()
                .is_some_and(|name| same(name, qualifier))
    });
    if let Some(reference) = reference
        && let Some((schema, relation)) = resolve_reference(catalog, reference)
    {
        if columns_hold(relation, name) == Some(false) {
            return Err(LookupError::NotFound);
        }
        return Ok(column_result(schema, relation, name));
    }
    Err(LookupError::NotFound)
}

/// Resolves the identifier under the cursor to a relation, a column, or an object.
pub fn resolve(
    sql: &str,
    statements: &[Statement],
    cursor: usize,
    dialect: Dialect,
    catalog: &Catalog,
) -> Result<Resolved, LookupError> {
    let region = region(sql, statements, cursor);
    let text = &sql[region.clone()];
    let offset = cursor.saturating_sub(region.start).min(text.len());
    let tokens = tokenize(text, dialect);
    let is_name = |token: &crate::sql::Token| {
        matches!(token.kind, TokenKind::Word | TokenKind::QuotedIdentifier)
            && is_identifier(text, *token)
    };
    let at = tokens
        .iter()
        .position(|token| is_name(token) && token.start() < offset && offset <= token.end())
        .or_else(|| {
            tokens
                .iter()
                .position(|token| is_name(token) && token.start() == offset && offset < token.end())
        })
        .ok_or(LookupError::NotName)?;
    let name = identifier(text, tokens[at]);
    let mut head = at;
    let mut qualifiers = Vec::new();
    while head >= 2
        && tokens[head - 1].kind == TokenKind::Punctuation
        && text.as_bytes().get(tokens[head - 1].start()) == Some(&b'.')
        && is_name(&tokens[head - 2])
    {
        qualifiers.push(identifier(text, tokens[head - 2]));
        head -= 2;
    }
    qualifiers.reverse();
    if qualifiers.len() > 2 {
        return Err(LookupError::TooQualified);
    }
    let references = visible_references(&tokens, text, at, None);
    if qualifiers.len() == 2 {
        let schema = schema_named(catalog, &qualifiers[0]).ok_or(LookupError::NotFound)?;
        let relation = find_named(&schema.relations, &qualifiers[1], |relation| &relation.name)
            .ok_or(LookupError::NotFound)?;
        if columns_hold(relation, &name) == Some(false) {
            return Err(LookupError::NotFound);
        }
        return Ok(column_result(schema, relation, &name));
    }
    if qualifiers.len() == 1 {
        return qualified_column(catalog, &qualifiers[0], &name, &references);
    }
    let relations = relations_named(catalog, None, &name);
    if relations.len() > 1 {
        return Err(LookupError::Ambiguous);
    }
    if let Some((schema, relation)) = relations.first() {
        return Ok(relation_result(schema, relation));
    }
    let objects = objects_named(catalog, None, &name);
    if objects.len() > 1 {
        return Err(LookupError::Ambiguous);
    }
    if let Some((schema, object)) = objects.first() {
        return Ok(Resolved::Object(Target::object(&schema.name, object)));
    }
    let scope = scope_relations(catalog, &references);
    let holding: Vec<_> = scope
        .iter()
        .copied()
        .filter(|(_, relation)| columns_hold(relation, &name) == Some(true))
        .collect();
    if holding.len() > 1 {
        return Err(LookupError::Ambiguous);
    }
    if let Some((schema, relation)) = holding.first() {
        return Ok(column_result(schema, relation, &name));
    }
    if scope.len() == 1 && columns_hold(scope[0].1, &name).is_none() {
        let (schema, relation) = scope[0];
        return Ok(column_result(schema, relation, &name));
    }
    Err(LookupError::NotFound)
}
