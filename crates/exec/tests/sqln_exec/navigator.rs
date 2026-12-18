//! The rows of the navigator tree: opening, closing, the filter, and the cursor.

use std::sync::Arc;

use sqln_core::catalog::{
    Catalog, Columns, Group, Object, ObjectKind, Relation, RelationKind, Schema,
};
use sqln_exec::connection::Connection;
use sqln_exec::navigator::{LIST_STEP, Navigator, Row, RowKind, RowNote};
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

/// One connection of a dialect with one schema of the given relations and objects.
fn big_connection(dialect: Dialect, schema: &str, relations: &[String]) -> Vec<Connection> {
    let connector = MockConnector::new(
        dialect,
        Arc::new(|_, _| Box::pin(async { unreachable!("no statement runs") })),
    );
    let mut connection = Connection::new(1, "big".to_owned(), None, &connector);
    connection.set_catalog(Catalog {
        schemas: vec![Schema {
            name: schema.to_owned(),
            relations: relations
                .iter()
                .map(|name| relation(name, RelationKind::Table, &[]))
                .collect(),
            ..Schema::default()
        }],
        current_schema: Some(schema.to_owned()),
    });
    vec![connection]
}

fn numbered(count: usize) -> Vec<String> {
    (0..count).map(|index| format!("topic{index:03}")).collect()
}

fn opened_big(connections: &[Connection], schema: &str) -> Navigator {
    let mut navigator = Navigator::default();
    navigator.expand(&row(&navigator, connections, "big"), connections);
    navigator.expand(&row(&navigator, connections, schema), connections);
    navigator
}

fn more_row(navigator: &Navigator, connections: &[Connection]) -> Option<Row> {
    let rows = navigator.rows(connections);
    rows.into_iter()
        .find(|row| matches!(row.kind, RowKind::More(_)))
}

fn tables(navigator: &Navigator, connections: &[Connection]) -> Vec<String> {
    names(navigator, connections)
        .into_iter()
        .filter(|(kind, _)| *kind == RowKind::Table)
        .map(|(_, name)| name)
        .collect()
}

#[test]
fn a_long_list_shows_fifty_items_and_a_row_of_more_items_that_adds_fifty() {
    let connections = big_connection(Dialect::Postgres, "public", &numbered(120));
    let mut navigator = opened_big(&connections, "public");
    assert_eq!(tables(&navigator, &connections).len(), LIST_STEP);
    let more = more_row(&navigator, &connections).unwrap();
    assert_eq!(more.column, 70);
    assert_eq!(
        navigator.suffix(&more, &connections),
        Some(RowNote::More(70))
    );
    let schema = row(&navigator, &connections, "public");
    assert_eq!(
        navigator.suffix(&schema, &connections),
        Some(RowNote::Shown {
            shown: 50,
            total: 120
        })
    );

    navigator.select_index(navigator.rows(&connections).len() - 1, &connections);
    navigator.show_more(&more, &connections);
    assert_eq!(tables(&navigator, &connections).len(), 100);
    // The cursor stays on the place of the old row: the first new item.
    let current = navigator.current(&connections).unwrap();
    assert_eq!(current.name(&connections), "topic050");
    assert_eq!(more_row(&navigator, &connections).unwrap().column, 20);

    let more = more_row(&navigator, &connections).unwrap();
    navigator.show_more(&more, &connections);
    assert_eq!(tables(&navigator, &connections).len(), 120);
    assert_eq!(more_row(&navigator, &connections), None);
    // A list that shows all its items has no count.
    let schema = row(&navigator, &connections, "public");
    assert_eq!(navigator.suffix(&schema, &connections), None);
}

#[test]
fn a_closed_schema_forgets_the_count_of_shown_items() {
    let connections = big_connection(Dialect::Postgres, "public", &numbered(120));
    let mut navigator = opened_big(&connections, "public");
    let more = more_row(&navigator, &connections).unwrap();
    navigator.show_more(&more, &connections);
    assert_eq!(tables(&navigator, &connections).len(), 100);

    navigator.collapse(&row(&navigator, &connections, "public"), &connections);
    navigator.expand(&row(&navigator, &connections, "public"), &connections);
    assert_eq!(tables(&navigator, &connections).len(), LIST_STEP);
}

#[test]
fn a_new_catalog_forgets_the_count_of_shown_items() {
    let connections = big_connection(Dialect::Postgres, "public", &numbered(120));
    let mut navigator = opened_big(&connections, "public");
    let more = more_row(&navigator, &connections).unwrap();
    navigator.show_more(&more, &connections);
    assert_eq!(tables(&navigator, &connections).len(), 100);

    // The count of the filter of the connection resets too.
    navigator.open_filter();
    navigator.paste_in_filter("topic", &connections);
    let more = more_row(&navigator, &connections).unwrap();
    navigator.show_more(&more, &connections);
    assert_eq!(tables(&navigator, &connections).len(), 100);

    navigator.reset_counts(connections[0].id);
    assert_eq!(tables(&navigator, &connections).len(), LIST_STEP);
    navigator.cancel_filter();
    assert_eq!(tables(&navigator, &connections).len(), LIST_STEP);
}

#[test]
fn the_filter_finds_a_hidden_item_and_cuts_its_matches_at_fifty() {
    let connections = big_connection(Dialect::Kafka, "topics", &numbered(120));
    let mut navigator = opened_big(&connections, "topics");
    navigator.open_filter();
    navigator.paste_in_filter("topic110", &connections);
    assert_eq!(tables(&navigator, &connections), ["topic110"]);

    navigator.cancel_filter();
    navigator.open_filter();
    navigator.paste_in_filter("topic", &connections);
    assert_eq!(tables(&navigator, &connections).len(), LIST_STEP);
    let more = more_row(&navigator, &connections).unwrap();
    assert_eq!(more.column, 70);
    let schema = row(&navigator, &connections, "topics");
    assert_eq!(
        navigator.suffix(&schema, &connections),
        Some(RowNote::Shown {
            shown: 50,
            total: 120
        })
    );
    navigator.show_more(&more, &connections);
    assert_eq!(tables(&navigator, &connections).len(), 100);
}

#[test]
fn topics_with_the_same_prefix_up_to_a_dot_go_in_a_folder_that_shows_its_count() {
    let mut topics: Vec<String> = (0..60)
        .map(|index| format!("orders.event{index:02}"))
        .collect();
    topics.extend((0..3).map(|index| format!("payments.event{index}")));
    topics.push("audit_log".to_owned());
    topics.sort();
    let connections = big_connection(Dialect::Kafka, "topics", &topics);
    let mut navigator = opened_big(&connections, "topics");
    let prefixes: Vec<_> = names(&navigator, &connections)
        .into_iter()
        .filter(|(kind, _)| *kind == RowKind::Prefix)
        .map(|(_, name)| name)
        .collect();
    assert_eq!(prefixes, ["orders."]);
    assert_eq!(tables(&navigator, &connections).len(), 4);
    let folder = row(&navigator, &connections, "orders.");
    assert_eq!(
        navigator.suffix(&folder, &connections),
        Some(RowNote::Count(60))
    );

    navigator.expand(&folder, &connections);
    let folder = row(&navigator, &connections, "orders.");
    assert_eq!(
        navigator.suffix(&folder, &connections),
        Some(RowNote::Shown {
            shown: 50,
            total: 60
        })
    );
    assert_eq!(more_row(&navigator, &connections).unwrap().column, 10);
}

#[test]
fn a_cleared_filter_shows_the_hidden_item_of_the_cursor() {
    let connections = big_connection(Dialect::Postgres, "public", &numbered(120));
    let mut navigator = opened_big(&connections, "public");
    navigator.open_filter();
    navigator.paste_in_filter("topic110", &connections);
    navigator.clear_filter(&connections);
    let current = navigator.current(&connections).unwrap();
    assert_eq!(current.name(&connections), "topic110");
    // The list opens to the next step that holds the item.
    assert_eq!(tables(&navigator, &connections).len(), 120);
    assert_eq!(more_row(&navigator, &connections), None);
}

#[test]
fn metrics_with_the_same_prefix_go_in_a_folder_only_from_ten_metrics() {
    let mut metrics: Vec<String> = (0..12)
        .map(|index| format!("http_requests_{index:02}"))
        .collect();
    metrics.extend((0..9).map(|index| format!("go_gc_{index}")));
    metrics.push("up".to_owned());
    metrics.sort();
    let connections = big_connection(Dialect::Prometheus, "metrics", &metrics);
    let mut navigator = opened_big(&connections, "metrics");
    let rows = names(&navigator, &connections);
    let prefixes: Vec<_> = rows
        .iter()
        .filter(|(kind, _)| *kind == RowKind::Prefix)
        .map(|(_, name)| name.as_str())
        .collect();
    assert_eq!(prefixes, ["http_"]);
    // The other metrics stay in the list of the schema.
    assert_eq!(tables(&navigator, &connections).len(), 10);
    let folder = row(&navigator, &connections, "http_");
    assert_eq!(
        navigator.suffix(&folder, &connections),
        Some(RowNote::Count(12))
    );

    navigator.expand(&folder, &connections);
    assert_eq!(tables(&navigator, &connections).len(), 22);
    let inside = row(&navigator, &connections, "http_requests_00");
    assert!(inside.in_prefix);
    navigator.select_parent(&inside, &connections);
    let current = navigator.current(&connections).unwrap();
    assert_eq!(current.kind, RowKind::Prefix);
}

#[test]
fn a_cleared_filter_opens_the_prefix_folder_of_the_cursor() {
    let metrics: Vec<String> = (0..12)
        .map(|index| format!("http_requests_{index:02}"))
        .collect();
    let connections = big_connection(Dialect::Prometheus, "metrics", &metrics);
    let mut navigator = opened_big(&connections, "metrics");
    navigator.open_filter();
    navigator.paste_in_filter("requests_07", &connections);
    navigator.clear_filter(&connections);
    let current = navigator.current(&connections).unwrap();
    assert_eq!(current.name(&connections), "http_requests_07");
    assert!(current.in_prefix);
}

#[test]
fn the_objects_of_a_group_show_fifty_items_and_a_row_of_more_items() {
    let mut connections = connections();
    let objects = (0..60)
        .map(|index| Object {
            name: format!("f{index:02}"),
            kind: ObjectKind::Function,
            detail: String::new(),
            label: format!("f{index:02}"),
        })
        .collect();
    connections[0].set_catalog(Catalog {
        schemas: vec![Schema {
            name: "public".to_owned(),
            objects,
            ..Schema::default()
        }],
        current_schema: Some("public".to_owned()),
    });
    let mut navigator = opened(&connections);
    let group = navigator
        .rows(&connections)
        .into_iter()
        .find(|row| row.kind == RowKind::Group(Group::Routines))
        .unwrap();
    navigator.expand(&group, &connections);
    let rows = navigator.rows(&connections);
    let objects = rows
        .iter()
        .filter(|row| matches!(row.kind, RowKind::Object(_)))
        .count();
    assert_eq!(objects, LIST_STEP);
    let more = more_row(&navigator, &connections).unwrap();
    assert_eq!(more.kind, RowKind::More(Some(Group::Routines)));
    assert_eq!(more.column, 10);
    let group = rows
        .iter()
        .find(|row| row.kind == RowKind::Group(Group::Routines))
        .unwrap();
    assert_eq!(
        navigator.suffix(group, &connections),
        Some(RowNote::Shown {
            shown: 50,
            total: 60
        })
    );
}
