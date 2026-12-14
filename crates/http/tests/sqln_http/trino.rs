//! Tests of the Trino connector against a fake server of the client protocol, and against
//! a real server in `tests/` of the application.

mod server;

use std::sync::Arc;
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::Duration;

use sqln_core::grid::Value;
use sqln_core::text;
use sqln_http::trino::TrinoConnector;
use sqln_session::connector::{Connector, ErrorKind, Session, SessionContext};
use sqln_testkit::http::{Answer, HttpServer, body, request_line};
use sqln_testkit::sink::{new_sink, received_types as received};

/// Answers each page of a statement. `route` receives the method, the path, and the body,
/// and the address of the server for the links to the next page.
fn server(route: impl Fn(&str, &str, &str, &str) -> Answer + Send + 'static) -> HttpServer {
    let port = Arc::new(AtomicU16::new(0));
    let seen = port.clone();
    let server = HttpServer::start(
        move |request| {
            let base = format!("http://127.0.0.1:{}", seen.load(Ordering::Relaxed));
            let (method, path) = request_line(request);
            if method == "POST" && body(request) == "SELECT 1" {
                return page(r#"{"columns":[{"name":"_col0","type":"integer"}],"data":[[1]]}"#);
            }
            route(method, path, body(request), &base)
        },
        Duration::ZERO,
    );
    port.store(server.port, Ordering::Relaxed);
    server
}

fn page(text: &str) -> Answer {
    (200, text.as_bytes().to_vec())
}

fn connector(server: &HttpServer, path: &str) -> TrinoConnector {
    TrinoConnector::new(crate::local(server, "trino", "sqln@", path))
}

async fn session(server: &HttpServer) -> Box<dyn Session> {
    crate::connect(connector(server, "/hive")).await
}

/// A statement of three pages: one without rows, one with the result, and the last.
fn paged(method: &str, path: &str, base: &str) -> Answer {
    match (method, path) {
        ("POST", "/v1/statement") => page(&format!(
            r#"{{"id":"q","nextUri":"{base}/v1/statement/queued/1"}}"#
        )),
        ("GET", "/v1/statement/queued/1") => page(&format!(
            r#"{{"id":"q","nextUri":"{base}/v1/statement/executing/2",
                "columns":[{{"name":"id","type":"bigint"}},{{"name":"name","type":"varchar"}},
                           {{"name":"price","type":"decimal(10,2)"}}],
                "data":[[7,"a",null],[8,"b\tc","1.50"]]}}"#
        )),
        ("GET", "/v1/statement/executing/2") => page(r#"{"id":"q","data":[[9,"z","2.00"]]}"#),
        _ => (404, Vec::new()),
    }
}

#[tokio::test]
async fn the_pages_of_a_statement_make_one_result_with_its_types_and_nulls() {
    let server = server(|method, path, _, base| paged(method, path, base));
    let mut session = session(&server).await;
    let (sink, mut inbox) = new_sink(1000);
    let end = session.run("SELECT * FROM t", sink).await.unwrap();
    assert!(end.has_columns);
    assert_eq!(end.rows, 3);
    let (columns, types, rows) = received(&mut inbox);
    assert_eq!(columns, ["id", "name", "price"]);
    assert_eq!(types[0].as_deref(), Some("bigint"));
    assert_eq!(rows[0].get(0), Some(Value::Number("7")));
    assert_eq!(rows[0].get(2), Some(Value::Null));
    assert_eq!(rows[1].get(1), Some(Value::Text("b\tc")));
    assert_eq!(rows[2].get(1), Some(Value::Text("z")));
}

#[tokio::test]
async fn each_statement_carries_the_user_the_catalog_and_the_schema() {
    let server = server(|method, path, _, base| paged(method, path, base));
    let mut session = session(&server).await;
    let context = SessionContext {
        schema: Some("sales".to_owned()),
        ..SessionContext::default()
    };
    session.apply_context(&context).await.unwrap();
    session.run("SELECT 2", new_sink(10).0).await.unwrap();
    let requests = server.requests.lock().unwrap();
    let statement = requests[1].to_ascii_lowercase();
    assert!(statement.contains("x-trino-user: sqln"), "{statement}");
    assert!(statement.contains("x-trino-catalog: hive"), "{statement}");
    assert!(statement.contains("x-trino-schema: sales"), "{statement}");
    assert!(statement.contains("x-trino-source: sqln"), "{statement}");
}

#[tokio::test]
async fn an_error_of_the_query_shows_its_message_and_name() {
    let server = server(|_, _, _, _| {
        page(
            r#"{"id":"q","error":{"message":"line 1:8: mismatched input","errorName":"SYNTAX_ERROR",
                "errorType":"USER_ERROR"}}"#,
        )
    });
    let mut session = session(&server).await;
    let error = session.run("SELEC 1", new_sink(10).0).await.err().unwrap();
    assert_eq!(error.kind, ErrorKind::Syntax);
    assert!(
        error.message.contains("mismatched input"),
        "{}",
        error.message
    );
    assert!(error.message.contains("SYNTAX_ERROR"), "{}", error.message);
}

#[tokio::test]
async fn a_refused_user_asks_for_another_password() {
    let server = HttpServer::start(|_| (401, Vec::new()), Duration::ZERO);
    let error = connector(&server, "/hive").connect().await.err().unwrap();
    assert!(error.password_refused);
    assert_eq!(error.message, text::TRINO_REFUSED);
}

#[tokio::test]
async fn a_password_does_not_go_over_a_connection_without_tls() {
    let server = server(|_, _, _, _| (200, Vec::new()));
    let target = crate::local(&server, "trino", "sqln:secret@", "/hive");
    let error = TrinoConnector::new(target).connect().await.err().unwrap();
    assert_eq!(error.message, text::TRINO_NEEDS_TLS);
    assert!(server.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_read_only_session_refuses_a_write_before_the_request() {
    let server = server(|method, path, _, base| paged(method, path, base));
    let mut session = session(&server).await;
    let context = SessionContext {
        read_only: true,
        ..SessionContext::default()
    };
    session.apply_context(&context).await.unwrap();
    let error = session
        .run("DROP TABLE t", new_sink(10).0)
        .await
        .err()
        .unwrap();
    assert_eq!(error.kind, ErrorKind::Permission);
    assert_eq!(error.message, text::TRINO_READ_ONLY);
    // Only the check of the connection reached the server.
    assert_eq!(server.requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_link_to_another_host_stops_the_statement() {
    let server = server(|method, path, _, _| match (method, path) {
        ("POST", "/v1/statement") => {
            page(r#"{"id":"q","nextUri":"http://127.0.0.2:1/v1/statement/x"}"#)
        }
        _ => (404, Vec::new()),
    });
    let mut session = session(&server).await;
    let error = session.run("SELECT 5", new_sink(10).0).await.err().unwrap();
    assert_eq!(error.message, text::TRINO_BAD_ANSWER);
}

#[tokio::test]
async fn the_catalog_lists_the_schemas_and_the_relations_of_the_catalog() {
    let server = server(|method, path, sql, _| {
        assert_eq!(method, "POST", "{path}");
        if sql.contains(".schemata") {
            page(r#"{"data":[["default"],["sales"]]}"#)
        } else if sql.contains(".tables") {
            page(r#"{"data":[["sales","orders","BASE TABLE"],["sales","recent","VIEW"]]}"#)
        } else {
            (500, Vec::new())
        }
    });
    let mut session = session(&server).await;
    let catalog = session.read_catalog().await.unwrap();
    let names: Vec<_> = catalog
        .schemas
        .iter()
        .map(|schema| schema.name.as_str())
        .collect();
    assert_eq!(names, ["default", "sales"]);
    assert_eq!(catalog.schemas[1].relations.len(), 2);
    assert_eq!(catalog.schemas[1].relations[1].name, "recent");
}

#[tokio::test]
async fn a_connection_without_a_catalog_explains_why_the_tree_is_empty() {
    let server = server(|_, _, _, _| (500, Vec::new()));
    let mut session = crate::connect(connector(&server, "")).await;
    let error = session.read_catalog().await.err().unwrap();
    assert_eq!(error.message, text::TRINO_NO_CATALOG);
}
