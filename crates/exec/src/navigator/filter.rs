//! The filter of the tree and the rows that match it.

use super::*;

/// The filter of the tree. With text, the tree lists only the relations that match, from
/// the catalogs in memory. The filter never opens a connection.
#[derive(Debug)]
pub(super) struct TreeFilter {
    pub(super) input: LineInput,
    /// True while the keys write in the field. False while they act on the filtered tree.
    pub(super) editing: bool,
    /// The cursor before the filter. `Esc` in the field returns to it.
    pub(super) before: Key,
    /// The count of the items that each long list shows, by connection and schema. A new
    /// text of the filter clears it.
    pub(super) shown: HashMap<(ConnectionId, String), Shown>,
}

/// Returns true for a row that the filter of the tree can find: a relation or an object.
pub(super) fn is_match(row: &Row) -> bool {
    is_relation(row) || matches!(row.kind, RowKind::Object(_))
}

/// Adds the rows of the groups of a schema. A group holds the objects for which `keep` is
/// true, and it lists the first `shown` of them when `open` is true for it. A group
/// without such objects stays out.
pub(super) fn push_groups(
    rows: &mut Vec<Row>,
    parent: Row,
    schema: &Schema,
    open: impl Fn(Group) -> bool,
    keep: impl Fn(&Object) -> bool,
    shown: impl Fn(Group) -> usize,
) {
    for group in Group::ALL {
        let objects: Vec<usize> = schema
            .objects_of(group)
            .filter(|(_, object)| keep(object))
            .map(|(relation, _)| relation)
            .collect();
        if objects.is_empty() {
            continue;
        }
        let group_index = rows.len();
        rows.push(Row {
            kind: RowKind::Group(group),
            ..parent
        });
        if open(group) {
            let more = Row {
                kind: RowKind::More(Some(group)),
                ..parent
            };
            let count = objects.len();
            rows[group_index].cut = push_cut(
                rows,
                count,
                shown(group),
                more,
                objects.into_iter(),
                |rows, relation| {
                    rows.push(Row {
                        kind: RowKind::Object(group),
                        relation,
                        ..parent
                    });
                },
            );
        }
    }
}

/// Lists the relations and the objects that match, under their connections, schemas, and
/// groups. It ignores the open items, because a match can stand under a closed schema.
/// `shown` gives the count of the items of a list of a schema.
pub(super) fn filtered_rows(
    connections: &[Connection],
    words: &[String],
    shown: impl Fn(usize, &str, &ListKey) -> usize,
) -> Vec<Row> {
    let mut rows = Vec::new();
    for (connection, item) in connections.iter().enumerate() {
        let Some(catalog) = &item.catalog() else {
            continue;
        };
        let parent = Row {
            kind: RowKind::Connection,
            connection,
            schema: 0,
            relation: 0,
            column: 0,
            in_folder: false,
            in_prefix: false,
            cut: None,
        };
        let first = rows.len();
        for (schema, schema_item) in catalog.schemas.iter().enumerate() {
            if hidden_schema(item.dialect.language(), &schema_item.name) {
                continue;
            }
            let holds = |name: &str| holds_words(&[name, &schema_item.name], words);
            let matches: Vec<usize> = schema_item
                .relations
                .iter()
                .enumerate()
                .filter(|(_, relation)| holds(&relation.name))
                .map(|(relation, _)| relation)
                .collect();
            let start = rows.len();
            let schema_row = Row {
                kind: RowKind::Schema,
                schema,
                ..parent
            };
            let more = Row {
                kind: RowKind::More(None),
                ..schema_row
            };
            let name = schema_item.name.as_str();
            let count = matches.len();
            let relations_shown = shown(connection, name, &ListKey::Relations);
            let cut = push_cut(
                &mut rows,
                count,
                relations_shown,
                more,
                matches.into_iter(),
                |rows, relation| {
                    rows.push(Row {
                        kind: row_kind(schema_item.relations[relation].kind),
                        relation,
                        ..schema_row
                    });
                },
            );
            let keep = |object: &Object| holds(&object.name);
            let group_shown = |group| shown(connection, name, &ListKey::Group(group));
            push_groups(
                &mut rows,
                schema_row,
                schema_item,
                |_| true,
                keep,
                group_shown,
            );
            if rows.len() > start {
                rows.insert(start, Row { cut, ..schema_row });
            }
        }
        if rows.len() > first {
            rows.insert(first, parent);
        }
    }
    rows
}

pub(super) fn row_kind(kind: RelationKind) -> RowKind {
    match kind {
        RelationKind::Table => RowKind::Table,
        RelationKind::View => RowKind::View,
    }
}
