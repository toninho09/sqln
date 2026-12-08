//! Tests with real Elasticsearch and OpenSearch servers. Start them with
//! `compose.test.yaml` and load `scripts/test-env.sh`. Without the variables, a test
//! prints "skipped".

use std::time::{Duration, Instant};

use sqln_core::catalog::RelationKind;
use sqln_core::grid::{Row, Value};
use sqln_core::text;
use sqln_elasticsearch::ElasticConnector;
use sqln_session::connector::target::parse_uri;
use sqln_session::connector::{Connector, ErrorKind, Session};
use sqln_sql::sql::parameters::{Kind, Parameter};

use crate::{new_sink, received};

/// The servers of the environment: a name and a connection text.
fn servers() -> Vec<(&'static str, String)> {
    let mut found = Vec::new();
    for (name, variable) in [
        ("elasticsearch", "SQLN_TEST_ELASTICSEARCH"),
        ("opensearch", "SQLN_TEST_OPENSEARCH"),
    ] {
        match std::env::var(variable) {
            Ok(uri) => found.push((name, uri)),
            Err(_) => println!("skipped: {variable} is not set"),
        }
    }
    found
}

fn connector(uri: &str) -> ElasticConnector {
    ElasticConnector::new(parse_uri(uri).unwrap())
}

fn cells(row: &Row) -> Vec<Option<String>> {
    row.cells()
        .map(|value| match value {
            Value::Null => None,
            other => Some(other.display()),
        })
        .collect()
}

/// Runs a statement and returns its columns and its rows.
async fn run(
    session: &mut Box<dyn Session>,
    text: &str,
    cap: usize,
) -> (Vec<String>, Vec<Vec<Option<String>>>) {
    let (sink, mut inbox) = new_sink(cap);
    session
        .run(text, sink)
        .await
        .unwrap_or_else(|error| panic!("{text}: {}", error.message));
    let (columns, rows, _) = received(&mut inbox);
    (columns, rows.iter().map(cells).collect())
}

/// Makes a new index with `count` documents: `id`, `name`, and `age`.
async fn people(session: &mut Box<dyn Session>, index: &str, count: usize) {
    let _ = session
        .run(&format!("DELETE /{index}"), new_sink(10).0)
        .await;
    run(
        session,
        &format!(
            "PUT /{index}\n{{\"mappings\": {{\"properties\": {{\"id\": {{\"type\": \"long\"}}, \"name\": {{\"type\": \"keyword\"}}, \"age\": {{\"type\": \"integer\"}}}}}}}}"
        ),
        10,
    )
    .await;
    for chunk in (0..count).collect::<Vec<_>>().chunks(500) {
        let mut text = format!("POST /{index}/_bulk?refresh=true\n");
        for id in chunk {
            text.push_str(&format!(
                "{{\"index\": {{\"_id\": \"{id}\"}}}}\n{{\"id\": {id}, \"name\": \"p{id}\", \"age\": {}}}\n",
                id % 90
            ));
        }
        run(session, &text, 10).await;
    }
}

#[tokio::test]
async fn search_count_aggregations_and_cat_answers_fill_the_grid() {
    for (name, uri) in servers() {
        let mut session = connector(&uri).connect().await.unwrap();
        let index = "sqln_search";
        people(&mut session, index, 30).await;
        let (columns, rows) = run(
            &mut session,
            &format!("GET /{index}/_search\n{{\"size\": 2, \"sort\": [{{\"id\": \"asc\"}}], \"aggs\": {{\"top\": {{\"max\": {{\"field\": \"age\"}}}}}}}}"),
            100,
        )
        .await;
        assert_eq!(columns, ["_index", "_id", "_source"], "{name}");
        assert_eq!(rows.len(), 3, "{name}");
        assert_eq!(rows[0][1].as_deref(), Some("0"), "{name}");
        assert_eq!(rows[2][1].as_deref(), Some("aggregations"), "{name}");
        assert!(rows[2][2].as_deref().unwrap().contains("\"top\""), "{name}");
        let (columns, rows) = run(&mut session, &format!("GET /{index}/_count?q=age:1"), 10).await;
        assert_eq!(columns, ["count"], "{name}");
        assert_eq!(rows, [vec![Some("1".to_owned())]], "{name}");
        let (columns, rows) = run(
            &mut session,
            &format!("GET _cat/indices/{index}?format=json&h=index,docs.count"),
            10,
        )
        .await;
        assert_eq!(columns, ["index", "docs.count"], "{name}");
        assert_eq!(rows[0][1].as_deref(), Some("30"), "{name}");
    }
}

#[tokio::test]
async fn sql_reads_more_than_one_page_and_stops_at_the_cap() {
    for (name, uri) in servers() {
        let mut session = connector(&uri).connect().await.unwrap();
        let index = "sqln_sql_pages";
        people(&mut session, index, 1500).await;
        let (columns, rows) = run(&mut session, &format!("SELECT id FROM {index}"), 5000).await;
        assert_eq!(columns, ["id"], "{name}");
        assert_eq!(rows.len(), 1500, "{name}: all rows of an SQL answer");
        let (sink, mut inbox) = new_sink(1200);
        let end = session
            .run(&format!("SELECT id FROM {index}"), sink)
            .await
            .unwrap();
        assert!(end.reached_limit(), "{name}");
        assert_eq!(received(&mut inbox).1.len(), 1200, "{name}");
    }
}

#[tokio::test]
async fn sql_parameters_bind_their_values() {
    for (name, uri) in servers() {
        let mut session = connector(&uri).connect().await.unwrap();
        let index = "sqln_sql_parameters";
        people(&mut session, index, 20).await;
        let (sink, mut inbox) = new_sink(100);
        let parameters = [
            Parameter {
                name: "name".to_owned(),
                kind: Kind::Text,
                value: "p7".to_owned(),
            },
            Parameter {
                name: "age".to_owned(),
                kind: Kind::Number,
                value: "7".to_owned(),
            },
        ];
        session
            .run_parameters(
                &format!("SELECT id FROM {index} WHERE name = ? AND age = ?"),
                &parameters,
                sink,
            )
            .await
            .unwrap_or_else(|error| panic!("{name}: {}", error.message));
        let rows = received(&mut inbox).1;
        assert_eq!(rows.len(), 1, "{name}");
        assert_eq!(cells(&rows[0]), [Some("7".to_owned())], "{name}");
    }
}

#[tokio::test]
async fn the_catalog_lists_indices_aliases_and_data_streams() {
    for (name, uri) in servers() {
        let mut session = connector(&uri).connect().await.unwrap();
        people(&mut session, "sqln_catalog", 1).await;
        run(
            &mut session,
            "POST /_aliases\n{\"actions\": [{\"add\": {\"index\": \"sqln_catalog\", \"alias\": \"sqln_catalog_alias\"}}]}",
            10,
        )
        .await;
        run(
            &mut session,
            "PUT /_index_template/sqln-logs\n{\"index_patterns\": [\"sqln-logs*\"], \"data_stream\": {}, \"priority\": 500}",
            10,
        )
        .await;
        let _ = session
            .run("PUT /_data_stream/sqln-logs", new_sink(10).0)
            .await;
        let catalog = session.read_catalog().await.unwrap();
        let relations = &catalog.schemas[0].relations;
        let kind = |wanted: &str| {
            relations
                .iter()
                .find(|relation| relation.name == wanted)
                .map(|relation| relation.kind)
        };
        assert_eq!(kind("sqln_catalog"), Some(RelationKind::Table), "{name}");
        assert_eq!(
            kind("sqln_catalog_alias"),
            Some(RelationKind::View),
            "{name}"
        );
        assert_eq!(kind("sqln-logs"), Some(RelationKind::View), "{name}");
        assert!(
            relations
                .iter()
                .all(|relation| !relation.name.starts_with('.')),
            "{name}"
        );
        let columns = session
            .read_columns("indices", "sqln_catalog")
            .await
            .unwrap();
        assert_eq!(columns, ["age", "id", "name"], "{name}");
    }
}

#[tokio::test]
async fn a_bulk_keeps_the_documents_that_the_server_refused() {
    for (name, uri) in servers() {
        let mut session = connector(&uri).connect().await.unwrap();
        let index = "sqln_bulk";
        people(&mut session, index, 0).await;
        let end = session
            .run(
                &format!("POST /{index}/_bulk?refresh=true\n{{\"index\":{{}}}}\n{{\"age\":\"1\"}}\n{{\"index\":{{}}}}\n{{\"age\":\"old\"}}"),
                new_sink(10).0,
            )
            .await
            .unwrap();
        assert_eq!(end.changed, Some(1), "{name}");
        let rejected = session.take_rejected();
        assert_eq!(rejected.len(), 1, "{name}");
        assert_eq!(rejected[0].0, 1, "{name}");
    }
}

#[tokio::test]
async fn stop_cancels_the_task_on_the_server() {
    for (name, uri) in servers() {
        let mut session = connector(&uri).connect().await.unwrap();
        let index = "sqln_cancel";
        people(&mut session, index, 1500).await;
        let canceller = session.canceller();
        let slow = format!(
            "GET /{index}/_search\n{{\"size\": 1, \"sort\": [{{\"_script\": {{\"type\": \"number\", \"order\": \"asc\", \"script\": {{\"source\": \"long x = 0; for (int i = 0; i < 900000; i++) {{ x += i % 7; }} return x + doc['id'].value;\"}}}}}}]}}"
        );
        let started = Instant::now();
        let run = tokio::spawn(async move {
            let result = session.run(&slow, new_sink(10).0).await;
            (session, result)
        });
        tokio::time::sleep(Duration::from_millis(400)).await;
        if run.is_finished() {
            println!("skipped: {name}: the search ended before the cancel");
            continue;
        }
        canceller.cancel().await.unwrap();
        let (_, result) = run.await.unwrap();
        let error = result.expect_err("a cancelled search fails");
        assert_eq!(error.kind, ErrorKind::Canceled, "{name}: {}", error.message);
        // The task list finds the opaque id, so the server cancels the task, and SQLN
        // does not close the connection.
        assert_eq!(error.message, text::ELASTIC_CANCELED, "{name}");
        assert!(started.elapsed() < Duration::from_secs(20), "{name}");
    }
}

#[tokio::test]
async fn elasticsearch_signs_in_with_an_api_key_and_refuses_a_bad_password() {
    let Ok(uri) = std::env::var("SQLN_TEST_ELASTICSEARCH") else {
        println!("skipped: SQLN_TEST_ELASTICSEARCH is not set");
        return;
    };
    let mut session = connector(&uri).connect().await.unwrap();
    let (_, rows) = run(
        &mut session,
        "POST /_security/api_key\n{\"name\": \"sqln-test\"}",
        10,
    )
    .await;
    let answer: serde_json::Value = serde_json::from_str(rows[0][0].as_deref().unwrap()).unwrap();
    let encoded = answer["encoded"].as_str().unwrap();
    let target = parse_uri(&uri).unwrap();
    let sqln_session::connector::target::Address::Tcp { port, .. } = target.address else {
        panic!("a TCP address");
    };
    let with_key = format!("elasticsearch://:{encoded}@127.0.0.1:{port}?auth=apikey");
    let mut keyed = connector(&with_key).connect().await.unwrap();
    run(&mut keyed, "GET /_security/_authenticate", 10).await;
    let wrong = format!("elasticsearch://elastic:wrong@127.0.0.1:{port}");
    let error = connector(&wrong).connect().await.err().unwrap();
    assert!(error.password_refused);
}

#[tokio::test]
async fn elasticsearch_tls_verifies_the_server_with_the_ca_file() {
    let port = std::env::var("SQLN_ELASTIC_TLS_PORT").ok();
    let certs = std::env::var("SQLN_CERTS").ok();
    let (Some(port), Some(certs), Some(_)) = (port, certs, std::env::var("SQLN_TEST_TLS").ok())
    else {
        println!("skipped: SQLN_TEST_TLS, SQLN_ELASTIC_TLS_PORT, or SQLN_CERTS is not set");
        return;
    };
    let base = format!("elasticsearch://elastic:spike@localhost:{port}");
    let trusted = format!("{base}?sslmode=verify-full&sslrootcert={certs}/ca.crt");
    let mut session = connector(&trusted).connect().await.unwrap();
    run(&mut session, "GET /_cluster/health", 10).await;
    // The system roots do not hold the test authority.
    let untrusted = format!("{base}?sslmode=verify-full");
    assert!(connector(&untrusted).connect().await.is_err());
}

#[tokio::test]
async fn an_import_does_not_replace_a_document() {
    use sqln_rest_lang::elasticsearch::{bulk_head, bulk_item};
    for (name, uri) in servers() {
        let mut session = connector(&uri).connect().await.unwrap();
        let index = "sqln_create";
        people(&mut session, index, 1).await;
        let find = format!("GET /{index}/_doc/0");
        let old = run(&mut session, &find, 10).await;
        let text = format!(
            "{}{}\n{}",
            bulk_head(index),
            bulk_item(Some("0"), &[("name", Some("new"))]),
            bulk_item(Some("new"), &[("name", Some("new"))])
        );
        let end = session.run(&text, new_sink(10).0).await.unwrap();
        assert_eq!(end.changed, Some(1), "{name}");
        let rejected = session.take_rejected();
        assert_eq!(rejected.len(), 1, "{name}: {rejected:?}");
        assert_eq!(rejected[0].0, 0, "{name}");
        assert!(
            rejected[0].1.contains("version_conflict"),
            "{name}: {rejected:?}"
        );
        assert_eq!(run(&mut session, &find, 10).await, old, "{name}");
    }
}

/// The parts of the paths of `no_path_of_the_read_list_writes`: the endpoints that read,
/// the ones that write, and names.
const PATH_PARTS: &[&str] = &[
    READS_INDEX,
    "1",
    "_all",
    "_search",
    "%5Fsearch",
    "_msearch",
    "_count",
    "_mget",
    "_field_caps",
    "_validate",
    "query",
    "_explain",
    "_query",
    "_sql",
    "_plugins",
    "_ppl",
    "template",
    "translate",
    "scroll",
    "async",
    "close",
    "_bulk",
    "%5Fbulk",
    "_doc",
    "_create",
    "_update",
    "_update_by_query",
    "_delete_by_query",
    "_reindex",
    "_rollover",
    "_close",
    "_aliases",
    "_scripts",
    "_snapshot",
    "_datasources",
    "_security",
];

const READS_INDEX: &str = "sqln_reads";

/// Bodies that write on an endpoint that accepts them. The name of the index is in each
/// item, so a `_bulk` writes under any path.
fn write_bodies() -> Vec<String> {
    [
        r#"{"index": {"_index": "INDEX", "_id": "new"}}
{"x": 2}"#,
        r#"{"x": 2}"#,
        r#"{"doc": {"x": 2}}"#,
        r#"{"query": {"match_all": {}}}"#,
        r#"{"query": "DELETE FROM INDEX"}"#,
        r#"{"source": {"index": "INDEX"}, "dest": {"index": "INDEX_copy"}}"#,
        r#"{"actions": [{"add": {"index": "INDEX", "alias": "INDEX_alias"}}]}"#,
        r#"{"name": "INDEX", "connector": "prometheus", "allowedRoles": [], "properties": {"prometheus.uri": "http://127.0.0.1:1"}}"#,
    ]
    .map(|body| body.replace("INDEX", READS_INDEX))
    .to_vec()
}

/// What a write of the test can change: the indices, the aliases, the documents with
/// their versions, and the data sources of OpenSearch.
async fn reads_state(session: &mut Box<dyn Session>, name: &str) -> Vec<String> {
    let index = READS_INDEX;
    let mut reads = vec![
        format!("GET /_cat/indices/{index}*?format=json&h=index,status,docs.count&s=index"),
        format!("GET /_cat/aliases/{index}*?format=json&h=alias,index&s=alias"),
        format!("GET /{index}*/_search?size=100"),
        format!("GET /{index}/_doc/1"),
    ];
    if name == "opensearch" {
        reads.push("GET /_plugins/_query/_datasources".to_owned());
    }
    run(session, &format!("POST /{index}*/_refresh"), 10).await;
    let mut state = Vec::new();
    for read in reads {
        let (_, mut rows) = run(session, &read, 100).await;
        rows.sort();
        state.push(format!("{read}: {rows:?}"));
    }
    state
}

async fn make_reads_index(session: &mut Box<dyn Session>) {
    let _ = session
        .run(&format!("DELETE /{READS_INDEX}"), new_sink(10).0)
        .await;
    let document = format!("PUT /{READS_INDEX}/_doc/1?refresh=true\n{{\"x\": 1}}");
    run(session, &document, 10).await;
}

/// A server can read a path in another way than the read rule. This test sends each path
/// that a read-only session accepts, with bodies that write, and looks for a change.
#[tokio::test]
async fn no_path_of_the_read_list_writes() {
    use sqln_rest_lang::elasticsearch::is_known_read;
    use sqln_session::connector::SessionContext;
    let bodies = write_bodies();
    let mut paths: Vec<String> = Vec::new();
    for first in PATH_PARTS {
        paths.push(format!("/{first}"));
        for second in PATH_PARTS {
            paths.push(format!("/{first}/{second}"));
            for third in PATH_PARTS {
                paths.push(format!("/{first}/{second}/{third}"));
            }
        }
    }
    let text = |path: &str, body: &str| format!("POST {path}\n{body}");
    paths.retain(|path| bodies.iter().any(|body| is_known_read(&text(path, body))));
    for read in ["/_search", "/sqln_reads/_count", "/_plugins/_ppl"] {
        assert!(paths.iter().any(|path| path == read), "{read}: {paths:?}");
    }

    for (name, uri) in servers() {
        let connector = connector(&uri);
        let mut session = connector.connect().await.unwrap();
        make_reads_index(&mut session).await;

        // The control: without the read rule, the first body writes under this path.
        let before = reads_state(&mut session, name).await;
        run(&mut session, &text("/_count/_bulk", &bodies[0]), 10).await;
        let after = reads_state(&mut session, name).await;
        assert_ne!(after, before, "{name}: the test cannot see a write");
        make_reads_index(&mut session).await;

        let mut read_only = connector.connect().await.unwrap();
        let context = SessionContext {
            read_only: true,
            ..SessionContext::default()
        };
        read_only.apply_context(&context).await.unwrap();
        let before = reads_state(&mut session, name).await;
        for path in &paths {
            for body in &bodies {
                // Most of the bodies are not valid for a read, so an error is normal.
                let _ = read_only.run(&text(path, body), new_sink(100).0).await;
            }
            let after = reads_state(&mut session, name).await;
            assert_eq!(after, before, "{name}: POST {path} writes");
        }
        println!("{name}: {} paths, {} bodies", paths.len(), bodies.len());
    }
}
