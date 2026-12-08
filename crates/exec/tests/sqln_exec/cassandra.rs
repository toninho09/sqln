//! The CQL completion and the read rule of the agents.

use sqln_agent::policy::validate;
use sqln_core::catalog::{Catalog, Columns, Relation, RelationKind, Schema};
use sqln_exec::complete::suggest;
use sqln_exec::dialect::features;
use sqln_sql::sql::Dialect;

fn catalog() -> Catalog {
    Catalog {
        schemas: vec![Schema {
            name: "shop".to_owned(),
            relations: vec![Relation {
                name: "orders".to_owned(),
                kind: RelationKind::Table,
                columns: Columns::Loaded(vec!["id".to_owned(), "total".to_owned()]),
                ..Relation::default()
            }],
            ..Schema::default()
        }],
        current_schema: Some("shop".to_owned()),
    }
}

fn labels(sql: &str) -> Vec<String> {
    suggest(sql, sql.len(), Dialect::Cassandra, Some(&catalog()))
        .items
        .into_iter()
        .map(|item| item.label)
        .collect()
}

#[test]
fn a_cql_statement_completes_as_sql_with_the_words_of_cql() {
    assert!(labels("SEL").contains(&"SELECT".to_owned()));
    assert!(labels("SELECT * FROM ord").contains(&"orders".to_owned()));
    assert!(labels("SELECT * FROM orders WHERE to").contains(&"total".to_owned()));
    assert!(labels("SELECT writet").contains(&"writetime".to_owned()));
    // `ALLOW FILTERING` ends a query, also after `LIMIT`. It never comes in the list of
    // `SELECT`, and never after a keyword that needs a name.
    for sql in [
        "SELECT * FROM orders ",
        "SELECT * FROM orders WHERE total > 1 ",
        "SELECT * FROM orders WHERE total > 1 LIMIT 10 ",
    ] {
        assert!(labels(sql).contains(&"ALLOW FILTERING".to_owned()), "{sql}");
    }
    for sql in [
        "SELECT id ",
        "SELECT id, ",
        "SELECT * FROM ",
        "SELECT * FROM orders WHERE ",
    ] {
        assert!(
            !labels(sql).contains(&"ALLOW FILTERING".to_owned()),
            "{sql}"
        );
    }
    assert!(features(Dialect::Cassandra).catalog_sql().is_none());
    assert!(features(Dialect::Cassandra).import().is_none());
}

#[test]
fn an_agent_runs_only_the_known_reads_of_cql() {
    let statements = |sql: &str| vec![sql.to_owned()];
    for sql in ["SELECT * FROM shop.orders", "DESCRIBE TABLES", "LIST ROLES"] {
        assert!(
            validate(&statements(sql), Dialect::Cassandra).is_ok(),
            "{sql}"
        );
    }
    for sql in [
        "INSERT INTO shop.orders (id) VALUES (1)",
        "BEGIN BATCH DELETE FROM shop.orders WHERE id = 1; APPLY BATCH",
        "USE shop",
        "DROP TABLE shop.orders",
    ] {
        assert!(
            validate(&statements(sql), Dialect::Cassandra).is_err(),
            "{sql}"
        );
    }
}
