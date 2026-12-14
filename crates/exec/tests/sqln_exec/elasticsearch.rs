//! The Elasticsearch completion, the read rule of the agents, and the `_bulk` text of an
//! import.

use sqln_agent::policy::validate;
use sqln_core::catalog::{Catalog, Columns, Relation, RelationKind, RelationRef, Schema};
use sqln_exec::complete::suggest;
use sqln_exec::dialect::{ImportStyle, features};
use sqln_exec::import::statement::{Target, TargetColumn};
use sqln_sql::sql::Dialect;

fn catalog(columns: Columns) -> Catalog {
    let relation = |name: &str, kind, columns| Relation {
        name: name.to_owned(),
        kind,
        columns,
        ..Relation::default()
    };
    Catalog {
        schemas: vec![Schema {
            name: "indices".to_owned(),
            relations: vec![
                relation("orders", RelationKind::Table, columns),
                relation("orders-alias", RelationKind::View, Columns::NotLoaded),
            ],
            ..Schema::default()
        }],
        current_schema: Some("indices".to_owned()),
    }
}

fn inserts(sql: &str, catalog: &Catalog) -> Vec<String> {
    suggest(sql, sql.len(), Dialect::Elasticsearch, Some(catalog))
        .items
        .into_iter()
        .map(|item| item.insert)
        .collect()
}

#[test]
fn the_first_word_offers_the_methods_and_the_sql_reads() {
    let catalog = catalog(Columns::NotLoaded);
    let items = inserts("ge", &catalog);
    assert_eq!(items, ["get"]);
    let items = inserts("S", &catalog);
    assert!(items.contains(&"SELECT".to_owned()), "{items:?}");
    assert!(items.contains(&"SHOW".to_owned()), "{items:?}");
}

#[test]
fn a_path_offers_the_indices_then_the_endpoints() {
    let catalog = catalog(Columns::NotLoaded);
    let items = inserts("GET ord", &catalog);
    assert_eq!(items, ["orders", "orders-alias"]);
    let items = inserts("GET /orders/_sea", &catalog);
    assert_eq!(items, ["_search"]);
    let items = inserts("GET _cat/ind", &catalog);
    assert_eq!(items, ["indices?format=json"]);
    let items = inserts("GET _co", &catalog);
    assert_eq!(items, ["_count"]);
}

#[test]
fn a_body_offers_the_fields_of_the_index_and_the_dsl_keys() {
    let loaded = catalog(Columns::Loaded(vec![
        "status".to_owned(),
        "total".to_owned(),
    ]));
    let items = inserts("GET /orders/_search\n{\"query\": {\"term\": {\"st", &loaded);
    assert_eq!(items, ["status"]);
    let items = inserts("GET /orders/_search\n{ma", &loaded);
    assert!(items.contains(&"\"match\"".to_owned()), "{items:?}");
    assert!(items.contains(&"\"match_all\"".to_owned()), "{items:?}");
    // The fields of an index that the cache does not hold yet get a read.
    let missing = catalog(Columns::NotLoaded);
    let text = "GET /orders/_search\n{\"query\": {\"";
    let completion = suggest(text, text.len(), Dialect::Elasticsearch, Some(&missing));
    assert_eq!(
        completion.missing_columns,
        [RelationRef {
            schema: "indices".to_owned(),
            relation: "orders".to_owned()
        }]
    );
}

#[test]
fn a_sql_statement_completes_its_tables() {
    let catalog = catalog(Columns::NotLoaded);
    let items = inserts("GET /orders/_count\nSELECT * FROM ord", &catalog);
    assert!(
        items.iter().any(|item| item.contains("orders")),
        "{items:?}"
    );
}

#[test]
fn an_agent_runs_only_the_reads_of_the_list() {
    let dialect = Dialect::Elasticsearch;
    let run = |text: &str| validate(&[text.to_owned()], dialect);
    assert!(run("GET /orders/_search").is_ok());
    assert!(run("POST /orders/_search\n{\"size\": 1}").is_ok());
    assert!(run("SELECT * FROM orders").is_ok());
    assert!(run("DELETE /orders").is_err());
    assert!(run("POST /orders/_doc\n{}").is_err());
    assert!(run("POST /_count/_bulk\n{\"index\": {\"_index\": \"a\"}}\n{\"x\": 1}").is_err());
    assert!(run("POST /_plugins/_query/_datasources\n{\"name\": \"x\"}").is_err());
    let error = run("POST /orders/_search\n{\"size\": }").unwrap_err();
    assert!(format!("{error:?}").contains("invalid_sql"), "{error:?}");
}

#[test]
fn an_import_of_documents_writes_one_bulk_request() {
    assert_eq!(
        features(Dialect::Elasticsearch).import(),
        Some(ImportStyle::Documents)
    );
    assert_eq!(features(Dialect::Mongodb).import(), None);
    assert_eq!(
        features(Dialect::Postgres).import(),
        Some(ImportStyle::Rows)
    );
    let target = Target {
        table: "people".to_owned(),
        columns: [("_id", 0), ("name", 1)]
            .map(|(name, source)| TargetColumn {
                name: name.to_owned(),
                binary: false,
                source,
            })
            .to_vec(),
        dialect: Dialect::Elasticsearch,
        base64: false,
        conflict: Default::default(),
    };
    assert_eq!(target.head(), "POST /people/_bulk\n");
    assert_eq!(target.separator(), "\n");
    assert_eq!(
        target
            .values(&[Some("7".to_owned()), Some("Ann".to_owned())])
            .unwrap(),
        "{\"create\":{\"_id\":\"7\"}}\n{\"name\":\"Ann\"}"
    );
    assert_eq!(
        target.values(&[None, None]).unwrap(),
        "{\"index\":{}}\n{\"name\":null}"
    );
    assert!(target.values(&[None, Some("a\0b".to_owned())]).is_err());
}

#[test]
fn a_catalog_with_many_indices_completes_at_once() {
    let mut catalog = catalog(Columns::NotLoaded);
    catalog.schemas[0].relations = (0..50_000)
        .map(|index| Relation {
            name: format!("logs-{index:05}"),
            kind: RelationKind::Table,
            columns: Columns::NotLoaded,
            ..Relation::default()
        })
        .collect();
    let started = std::time::Instant::now();
    let items = inserts("GET /logs", &catalog);
    assert_eq!(items.len(), 50);
    assert_eq!(items[0], "logs-00000");
    assert!(started.elapsed().as_secs() < 2, "{:?}", started.elapsed());
}
