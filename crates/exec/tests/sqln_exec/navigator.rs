//! The rows of the navigator tree: opening, closing, the filter, and the cursor.

use std::sync::Arc;

use sqln_core::catalog::{Catalog, Columns, Relation, RelationKind, Schema};
use sqln_exec::connection::Connection;
use sqln_exec::navigator::{Navigator, Row, RowKind};
use sqln_sql::sql::Dialect;
use sqln_testkit::mock::MockConnector;

fn relation(name: &str, kind: RelationKind, columns: &[&str]) -> Relation {
    Relation {
        name: name.to_owned(),
        kind,
        columns: if columns.is_empty() {
            Columns::NotLoaded
        } else {
            Columns::Loaded(columns.iter().map(|&column| column.to_owned()).collect())
        },
        ..Relation::default()
    }
}

/// One connection with the schema `public`: two tables and a view.
fn connections() -> Vec<Connection> {
    let connector = MockConnector::new(
        Dialect::Postgres,
        Arc::new(|_, _| Box::pin(async { unreachable!("no statement runs") })),
    );
    let mut connection = Connection::new(1, "local".to_owned(), None, &connector);
    connection.set_catalog(Catalog {
        schemas: vec![Schema {
            name: "public".to_owned(),
            relations: vec![
                relation("customers", RelationKind::Table, &["id", "name"]),
                relation("orders", RelationKind::Table, &[]),
                relation("v_orders", RelationKind::View, &[]),
            ],
            ..Schema::default()
        }],
        current_schema: Some("public".to_owned()),
    });
    vec![connection]
}

fn names(navigator: &Navigator, connections: &[Connection]) -> Vec<(RowKind, String)> {
    navigator
        .rows(connections)
        .iter()
        .map(|row| (row.kind, row.name(connections).to_owned()))
        .collect()
}

fn row(navigator: &Navigator, connections: &[Connection], name: &str) -> Row {
    navigator
        .rows(connections)
        .into_iter()
        .find(|row| row.name(connections) == name)
        .unwrap()
}

/// Opens the connection and its schema.
fn opened(connections: &[Connection]) -> Navigator {
    let mut navigator = Navigator::default();
    navigator.expand(&row(&navigator, connections, "local"), connections);
    navigator.expand(&row(&navigator, connections, "public"), connections);
    navigator
}

#[test]
fn a_closed_connection_gives_one_row_and_each_open_level_adds_its_children() {
    let connections = connections();
    let mut navigator = Navigator::default();
    assert_eq!(
        names(&navigator, &connections),
        [(RowKind::Connection, "local".to_owned())]
    );

    navigator.expand(&row(&navigator, &connections, "local"), &connections);
    assert_eq!(
        names(&navigator, &connections),
        [
            (RowKind::Connection, "local".to_owned()),
            (RowKind::Schema, "public".to_owned()),
        ]
    );

    navigator.expand(&row(&navigator, &connections, "public"), &connections);
    navigator.expand(&row(&navigator, &connections, "customers"), &connections);
    assert_eq!(
        names(&navigator, &connections),
        [
            (RowKind::Connection, "local".to_owned()),
            (RowKind::Schema, "public".to_owned()),
            (RowKind::Table, "customers".to_owned()),
            (RowKind::Column, "id".to_owned()),
            (RowKind::Column, "name".to_owned()),
            (RowKind::Table, "orders".to_owned()),
            (RowKind::View, "v_orders".to_owned()),
        ]
    );
}

#[test]
fn a_collapsed_schema_hides_its_relations_and_keeps_the_connection_open() {
    let connections = connections();
    let mut navigator = opened(&connections);
    navigator.collapse(&row(&navigator, &connections, "public"), &connections);
    assert_eq!(
        names(&navigator, &connections),
        [
            (RowKind::Connection, "local".to_owned()),
            (RowKind::Schema, "public".to_owned()),
        ]
    );
}

#[test]
fn the_filter_lists_the_matching_relations_with_their_parents_and_moves_the_cursor() {
    let connections = connections();
    let mut navigator = Navigator::default();
    navigator.open_filter();
    navigator.paste_in_filter("ord", &connections);
    assert!(navigator.is_filtered());
    assert_eq!(
        names(&navigator, &connections),
        [
            (RowKind::Connection, "local".to_owned()),
            (RowKind::Schema, "public".to_owned()),
            (RowKind::Table, "orders".to_owned()),
            (RowKind::View, "v_orders".to_owned()),
        ]
    );
    let current = navigator.current(&connections).unwrap();
    assert_eq!(current.name(&connections), "orders");

    navigator.step_relation(true, &connections);
    let current = navigator.current(&connections).unwrap();
    assert_eq!(current.name(&connections), "v_orders");
}

#[test]
fn a_canceled_filter_returns_the_cursor_and_a_cleared_filter_keeps_it_with_its_parents_open() {
    let connections = connections();
    let mut navigator = Navigator::default();
    navigator.open_filter();
    navigator.paste_in_filter("v_ord", &connections);
    navigator.cancel_filter();
    assert!(!navigator.is_filtered());
    let current = navigator.current(&connections).unwrap();
    assert_eq!(current.kind, RowKind::Connection);

    navigator.open_filter();
    navigator.paste_in_filter("v_ord", &connections);
    navigator.clear_filter(&connections);
    let current = navigator.current(&connections).unwrap();
    assert_eq!(current.name(&connections), "v_orders");
    assert_eq!(navigator.rows(&connections).len(), 5);
}

#[test]
fn a_filter_without_a_match_gives_no_row() {
    let connections = connections();
    let mut navigator = Navigator::default();
    navigator.open_filter();
    navigator.paste_in_filter("invoices", &connections);
    assert!(navigator.rows(&connections).is_empty());
    assert_eq!(navigator.current(&connections), None);
}

#[test]
fn the_parent_of_a_table_is_its_schema() {
    let connections = connections();
    let mut navigator = opened(&connections);
    let table = row(&navigator, &connections, "orders");
    navigator.select_parent(&table, &connections);
    let current = navigator.current(&connections).unwrap();
    assert_eq!(current.kind, RowKind::Schema);
}

#[test]
fn an_empty_connection_list_gives_no_row() {
    let navigator = Navigator::default();
    assert!(navigator.rows(&[]).is_empty());
    assert_eq!(navigator.current(&[]), None);
}

#[test]
fn the_filter_ignores_the_case_of_ascii_and_of_accented_names() {
    let mut connections = connections();
    connections[0].set_catalog(Catalog {
        schemas: vec![Schema {
            name: "Public".to_owned(),
            relations: vec![
                relation("Order_Items", RelationKind::Table, &[]),
                relation("AÇÃO_Log", RelationKind::Table, &[]),
                relation("customers", RelationKind::Table, &[]),
            ],
            ..Schema::default()
        }],
        current_schema: Some("Public".to_owned()),
    });
    let tables = |text: &str| {
        let mut navigator = Navigator::default();
        navigator.open_filter();
        navigator.paste_in_filter(text, &connections);
        let rows = names(&navigator, &connections);
        let tables = rows.into_iter().filter(|(kind, _)| *kind == RowKind::Table);
        tables.map(|(_, name)| name).collect::<Vec<_>>()
    };
    assert_eq!(tables("ORD"), ["Order_Items"]);
    assert_eq!(tables("ação"), ["AÇÃO_Log"]);
    // A word can match the schema, and each word must match.
    assert_eq!(tables("public items"), ["Order_Items"]);
    assert!(tables("items ação").is_empty());
}
