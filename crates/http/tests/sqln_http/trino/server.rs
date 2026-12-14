//! Tests with a real Trino server. Start it with `compose.test.yaml` and load
//! `scripts/test-env.sh`. Without the variable, a test prints "skipped".

use sqln_core::catalog::RelationKind;
use sqln_core::grid::Value;
use sqln_http::trino::TrinoConnector;
use sqln_session::connector::target::parse_uri;
use sqln_session::connector::{Connector, ErrorKind, Session, SessionContext};

use super::{new_sink, received};

fn trino() -> Option<TrinoConnector> {
    match std::env::var("SQLN_TEST_TRINO") {
        Ok(uri) => Some(TrinoConnector::new(parse_uri(&uri).unwrap())),
        Err(_) => {
            println!("skipped: SQLN_TEST_TRINO is not set");
            None
        }
    }
}

async fn run(session: &mut Box<dyn Session>, sql: &str) {
    session.run(sql, new_sink(1000).0).await.unwrap();
}

#[tokio::test]
async fn trino_returns_each_value_with_its_type() {
    let Some(connector) = trino() else { return };
    let mut session = connector.connect().await.unwrap();
    let (sink, mut inbox) = new_sink(1000);
    let end = session
        .run(
            "SELECT CAST(7 AS bigint) AS id, 'a' AS name, CAST(NULL AS varchar) AS missing, \
             CAST('1.50' AS decimal(10, 2)) AS price",
            sink,
        )
        .await
        .unwrap();
    assert_eq!(end.rows, 1);
    let (columns, types, rows) = received(&mut inbox);
    assert_eq!(columns, ["id", "name", "missing", "price"]);
    assert_eq!(types[0].as_deref(), Some("bigint"));
    assert_eq!(rows[0].get(0), Some(Value::Number("7")));
    assert_eq!(rows[0].get(1), Some(Value::Text("a")));
    assert_eq!(rows[0].get(2), Some(Value::Null));
}

#[tokio::test]
async fn trino_shows_the_error_of_a_statement_and_stays_usable() {
    let Some(connector) = trino() else { return };
    let mut session = connector.connect().await.unwrap();
    let error = session.run("SELEC 1", new_sink(10).0).await.err().unwrap();
    assert_eq!(error.kind, ErrorKind::Syntax);
    run(&mut session, "SELECT 1").await;
}

#[tokio::test]
async fn trino_lists_the_tables_of_the_catalog_and_reads_a_large_result() {
    let Some(connector) = trino() else { return };
    let mut session = connector.connect().await.unwrap();
    let context = SessionContext {
        schema: Some("default".to_owned()),
        ..SessionContext::default()
    };
    session.apply_context(&context).await.unwrap();
    run(&mut session, "DROP TABLE IF EXISTS sqln_t").await;
    run(
        &mut session,
        "CREATE TABLE sqln_t (id bigint, name varchar)",
    )
    .await;
    run(
        &mut session,
        "INSERT INTO sqln_t VALUES (1, 'a'), (2, NULL)",
    )
    .await;
    let catalog = session.read_catalog().await.unwrap();
    let schema = catalog
        .schemas
        .iter()
        .find(|schema| schema.name == "default")
        .unwrap();
    let table = schema
        .relations
        .iter()
        .find(|relation| relation.name == "sqln_t")
        .unwrap();
    assert_eq!(table.kind, RelationKind::Table);
    assert_eq!(
        session.read_columns("default", "sqln_t").await.unwrap(),
        ["id", "name"]
    );
    let (sink, mut inbox) = new_sink(100_000);
    let end = session
        .run("SELECT x FROM UNNEST(sequence(1, 9000)) AS t(x)", sink)
        .await
        .unwrap();
    assert_eq!(end.rows, 9_000);
    assert_eq!(received(&mut inbox).2.len(), 9_000);
    run(&mut session, "DROP TABLE sqln_t").await;
}
