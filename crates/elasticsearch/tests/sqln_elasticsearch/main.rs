//! Tests of the Elasticsearch connector against a fake REST API, and against real
//! servers in `server.rs`.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failure.

mod server;

use std::sync::Arc;
use std::time::Duration;

use sqln_core::catalog::RelationKind;
use sqln_core::grid::{Budget, Row, Value};
use sqln_core::sink::{ResultSink, SinkEvent, StatementKey};
use sqln_core::text;
use sqln_elasticsearch::convert::{Cell, response};
use sqln_elasticsearch::{Distribution, ElasticConnector, server_info};
use sqln_rest_lang::elasticsearch::{Statement, parse};
use sqln_session::connector::target::{Address, parse_uri};
use sqln_session::connector::{Connector, ErrorKind, Session, SessionContext};
use sqln_sql::sql::parameters::{Kind, Parameter};
use sqln_testkit::http::{Answer, HttpServer, body, request_line};
use tokio::sync::mpsc::{Receiver, channel};

const ELASTIC_INFO: &str = r#"{"name":"n","version":{"number":"9.2.0","build_flavor":"default"},"tagline":"You Know, for Search"}"#;
const OPENSEARCH_INFO: &str =
    r#"{"name":"n","version":{"distribution":"opensearch","number":"3.3.0"}}"#;

/// Answers `GET /` with `info`. `route` answers the other requests with the method,
/// the path, and the body.
fn server(
    info: &'static str,
    route: impl Fn(&str, &str, &str) -> Answer + Send + 'static,
) -> HttpServer {
    HttpServer::start(
        move |request| {
            let (method, path) = request_line(request);
            if method == "GET" && path == "/" {
                return (200, info.as_bytes().to_vec());
            }
            route(method, path, body(request))
        },
        Duration::ZERO,
    )
}

fn connector(server: &HttpServer, text: &str) -> ElasticConnector {
    let uri = format!("elasticsearch://{text}127.0.0.1:{}", server.port);
    ElasticConnector::new(parse_uri(&uri).unwrap())
}

async fn session(server: &HttpServer) -> Box<dyn Session> {
    connector(server, "").connect().await.unwrap()
}

pub(crate) fn new_sink(cap: usize) -> (ResultSink, Receiver<SinkEvent>) {
    let (events, inbox) = channel(1024);
    let key = StatementKey {
        console: 1,
        execution: 1,
        index: 0,
    };
    (
        ResultSink::new(key, events, Arc::new(Budget::new(1 << 30)), cap),
        inbox,
    )
}

/// Returns the columns, the rows, and the notices that reached the sink.
pub(crate) fn received(inbox: &mut Receiver<SinkEvent>) -> (Vec<String>, Vec<Row>, Vec<String>) {
    let (mut columns, mut rows, mut notices) = (Vec::new(), Vec::new(), Vec::new());
    while let Ok(event) = inbox.try_recv() {
        match event {
            SinkEvent::Columns { columns: names, .. } => columns = names,
            SinkEvent::Rows { rows: batch, .. } => rows.extend(batch),
            SinkEvent::Notice { text, .. } => notices.push(text),
            _ => {}
        }
    }
    (columns, rows, notices)
}

fn texts(row: &Row) -> Vec<Option<String>> {
    row.cells()
        .map(|value| match value {
            Value::Null => None,
            other => Some(other.display()),
        })
        .collect()
}

fn rest(text: &str) -> sqln_rest_lang::elasticsearch::Request {
    match parse(text).unwrap() {
        Statement::Rest(request) => request,
        Statement::Sql(_) => panic!("not a request"),
    }
}

#[test]
fn the_info_tells_the_product_and_an_old_version() {
    assert_eq!(
        server_info(ELASTIC_INFO.as_bytes()),
        Some((Distribution::Elasticsearch, None))
    );
    assert_eq!(
        server_info(OPENSEARCH_INFO.as_bytes()),
        Some((Distribution::OpenSearch, None))
    );
    let (product, note) =
        server_info(br#"{"version":{"number":"7.10.2","distribution":"opensearch"}}"#).unwrap();
    assert_eq!(product, Distribution::OpenSearch);
    assert!(
        note.is_none(),
        "OpenSearch 7.10 does not exist, but 1.x and 7.x pass 2"
    );
    let (_, note) = server_info(br#"{"version":{"number":"7.17.0"}}"#).unwrap();
    assert!(note.unwrap().contains("7.17.0"));
}

#[test]
fn hits_show_index_id_and_source_with_aggregations_and_a_note() {
    let body = br#"{"hits":{"total":{"value":120,"relation":"eq"},"hits":[
        {"_index":"orders","_id":"1","_source":{"z": 1, "a": "x"}},
        {"_index":"orders","_id":"2"}]},
        "aggregations":{"by":{"buckets":[]}}}"#;
    let table = response(&rest("GET /orders/_search"), 200, body);
    assert_eq!(table.columns, ["_index", "_id", "_source"]);
    assert_eq!(
        table.rows,
        [
            vec![
                Cell::Text("orders".into()),
                Cell::Text("1".into()),
                Cell::Text("{\"z\":1,\"a\":\"x\"}".into())
            ],
            vec![
                Cell::Text("orders".into()),
                Cell::Text("2".into()),
                Cell::Null
            ],
            vec![
                Cell::Null,
                Cell::Text("aggregations".into()),
                Cell::Text("{\"by\":{\"buckets\":[]}}".into())
            ],
        ]
    );
    assert_eq!(table.notes, [text::elastic_hits_note(2, 120, false)]);
}

#[test]
fn sql_esql_and_ppl_answers_are_tables() {
    let es = br#"{"columns":[{"name":"a","type":"long"},{"name":"b","type":"text"}],"rows":[[1,"x"],[null,"y"]]}"#;
    let esql = br#"{"columns":[{"name":"a","type":"long"}],"values":[[2]]}"#;
    let jdbc = br#"{"schema":[{"name":"a","type":"long"}],"datarows":[[3]],"total":1,"size":1,"status":200}"#;
    let table = response(&rest("POST /_sql"), 200, es);
    assert_eq!(table.columns, ["a", "b"]);
    assert_eq!(table.rows[1], [Cell::Null, Cell::Text("y".into())]);
    assert_eq!(
        response(&rest("POST /_query"), 200, esql).rows,
        [vec![Cell::Number("2".into())]]
    );
    assert_eq!(
        response(&rest("POST /_plugins/_ppl"), 200, jdbc).rows,
        [vec![Cell::Number("3".into())]]
    );
}

#[test]
fn flat_lists_keep_their_key_order_and_other_answers_are_one_row() {
    let cat =
        br#"[{"index":"b","health":"green","docs.count":"3"},{"index":"a","health":"yellow"}]"#;
    let table = response(&rest("GET _cat/indices?format=json"), 200, cat);
    assert_eq!(table.columns, ["index", "health", "docs.count"]);
    assert_eq!(table.rows[1][2], Cell::Null);
    let health = br#"{"cluster_name":"c", "status":"green"}"#;
    let table = response(&rest("GET _cluster/health"), 200, health);
    assert_eq!(table.columns, ["response"]);
    assert_eq!(
        table.rows,
        [vec![Cell::Text(
            "{\"cluster_name\":\"c\",\"status\":\"green\"}".into()
        )]]
    );
    let lines = b"green open orders\ngreen open people\n";
    assert_eq!(
        response(&rest("GET _cat/indices"), 200, lines).rows.len(),
        2
    );
    let count = br#"{"count":7,"_shards":{"total":1}}"#;
    let table = response(&rest("GET /a/_count"), 200, count);
    assert_eq!(table.columns, ["count"]);
    assert_eq!(table.rows, [vec![Cell::Number("7".into())]]);
}

#[test]
fn a_mapping_gives_its_fields_and_subfields() {
    let mapping = br#"{"people":{"mappings":{"properties":{
        "name":{"type":"text","fields":{"keyword":{"type":"keyword"}}},
        "address":{"properties":{"city":{"type":"keyword"}}},
        "age":{"type":"integer"}}}}}"#;
    let table = response(&rest("GET /people/_mapping"), 200, mapping);
    assert_eq!(table.columns, ["name", "type", "index"]);
    let fields: Vec<&Cell> = table.rows.iter().map(|row| &row[0]).collect();
    assert_eq!(
        fields,
        [
            &Cell::Text("address.city".into()),
            &Cell::Text("age".into()),
            &Cell::Text("name".into()),
            &Cell::Text("name.keyword".into()),
        ]
    );
}

#[test]
fn a_bulk_answer_gives_the_saved_and_the_refused_documents() {
    let answer = br#"{"took":1,"errors":true,"items":[
        {"index":{"_id":"1","status":201}},
        {"index":{"_id":"2","status":400,"error":{"type":"document_parsing_exception","reason":"bad age"}}},
        {"index":{"_id":"3","status":201}}]}"#;
    let table = response(&rest("POST /a/_bulk\n{\"index\":{}}\n{}"), 200, answer);
    assert_eq!(table.changed, Some(2));
    assert_eq!(
        table.rejected,
        [(1, "document_parsing_exception: bad age".to_owned())]
    );
    assert_eq!(table.notes, [text::elastic_bulk_rejected(1, 3)]);
}

#[tokio::test]
async fn a_request_sends_its_body_and_shows_the_hits() {
    let server = server(ELASTIC_INFO, |method, path, body| {
        assert_eq!(method, "POST");
        assert_eq!(path, "/orders/_search");
        assert_eq!(body, "{\"size\":1}");
        (
            200,
            br#"{"hits":{"total":{"value":1,"relation":"eq"},"hits":[{"_index":"orders","_id":"9","_source":{"a":1}}]}}"#.to_vec(),
        )
    });
    let mut session = session(&server).await;
    let (sink, mut inbox) = new_sink(100);
    let end = session
        .run("POST orders/_search\n{\n  \"size\": 1\n}", sink)
        .await
        .unwrap();
    assert_eq!(end.rows, 1);
    let (columns, rows, _) = received(&mut inbox);
    assert_eq!(columns, ["_index", "_id", "_source"]);
    assert_eq!(texts(&rows[0])[1].as_deref(), Some("9"));
    // Each request carries the opaque id that a cancel uses.
    let requests = server.requests.lock().unwrap();
    assert!(
        requests[1]
            .to_ascii_lowercase()
            .contains("x-opaque-id: sqln-")
    );
}

#[tokio::test]
async fn the_credentials_go_in_the_authorization_header() {
    let server = server(ELASTIC_INFO, |_, _, _| (200, b"{}".to_vec()));
    connector(&server, "ann:secret@").connect().await.unwrap();
    let uri = format!(
        "elasticsearch://:a2V5OnZhbHVl@127.0.0.1:{}?auth=apikey",
        server.port
    );
    ElasticConnector::new(parse_uri(&uri).unwrap())
        .connect()
        .await
        .unwrap();
    let requests = server.requests.lock().unwrap();
    let lower = |text: &str| text.to_ascii_lowercase();
    // Basic YW5uOnNlY3JldA== is `ann:secret`.
    assert!(lower(&requests[0]).contains("authorization: basic yw5uonnly3jlda=="));
    assert!(requests[1].contains("ApiKey a2V5OnZhbHVl"));
    assert!(!request_line(&requests[0]).1.contains("secret"));
}

#[tokio::test]
async fn a_refused_password_asks_for_another_one() {
    let server = HttpServer::start(
        |_| {
            (
                401,
                br#"{"error":{"type":"security_exception","reason":"bad"}}"#.to_vec(),
            )
        },
        Duration::ZERO,
    );
    let error = connector(&server, "ann:bad@")
        .connect()
        .await
        .err()
        .unwrap();
    assert!(error.password_refused);
    assert_eq!(error.message, text::ELASTIC_REFUSED);
}

#[tokio::test]
async fn an_error_of_the_server_gives_its_type_reason_and_kind() {
    let server = server(ELASTIC_INFO, |_, _, _| {
        (
            400,
            br#"{"error":{"root_cause":[{"type":"parsing_exception","reason":"unknown query [mach]"}],"type":"parsing_exception","reason":"unknown query [mach]"},"status":400}"#.to_vec(),
        )
    });
    let mut session = session(&server).await;
    let error = session
        .run("GET /a/_search\n{\"query\":{\"mach\":{}}}", new_sink(10).0)
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Syntax);
    assert_eq!(error.message, "parsing_exception: unknown query [mach]");
}

#[tokio::test]
async fn sql_reads_its_pages_and_closes_the_cursor_at_the_cap() {
    let server = server(ELASTIC_INFO, |_, path, body| match (path, body) {
        ("/_sql?format=json", body) if body.contains("\"query\"") => {
            assert!(body.contains("\"fetch_size\":1000"), "{body}");
            assert!(body.contains("\"params\":[\"x\",2]"), "{body}");
            (
                200,
                br#"{"columns":[{"name":"a","type":"long"}],"rows":[[1],[2]],"cursor":"c1"}"#
                    .to_vec(),
            )
        }
        ("/_sql?format=json", body) if body.contains("c1") => {
            (200, br#"{"rows":[[3],[4]],"cursor":"c2"}"#.to_vec())
        }
        ("/_sql/close", body) => {
            assert!(body.contains("c2"));
            (200, br#"{"succeeded":true}"#.to_vec())
        }
        other => panic!("unexpected request {other:?}"),
    });
    let mut session = session(&server).await;
    let (sink, mut inbox) = new_sink(3);
    let parameters = [
        Parameter {
            name: "b".to_owned(),
            kind: Kind::Text,
            value: "x".to_owned(),
        },
        Parameter {
            name: "c".to_owned(),
            kind: Kind::Number,
            value: "2".to_owned(),
        },
    ];
    let end = session
        .run_parameters("SELECT a FROM t WHERE b = ? AND c = ?", &parameters, sink)
        .await
        .unwrap();
    assert!(end.reached_limit());
    let (columns, rows, _) = received(&mut inbox);
    assert_eq!(columns, ["a"]);
    assert_eq!(rows.len(), 3);
    let requests = server.requests.lock().unwrap();
    assert!(request_line(requests.last().unwrap()).1 == "/_sql/close");
}

#[tokio::test]
async fn opensearch_sql_uses_its_endpoint_and_typed_parameters() {
    let server = server(OPENSEARCH_INFO, |_, path, body| {
        assert_eq!(path, "/_plugins/_sql?format=jdbc");
        assert!(
            body.contains(r#""parameters":[{"type":"long","value":5}]"#),
            "{body}"
        );
        (
            200,
            br#"{"schema":[{"name":"a","type":"long"}],"datarows":[[5]],"total":1,"size":1,"status":200}"#.to_vec(),
        )
    });
    let mut session = session(&server).await;
    let (sink, mut inbox) = new_sink(10);
    let parameter = Parameter {
        name: "a".to_owned(),
        kind: Kind::Number,
        value: "5".to_owned(),
    };
    session
        .run_parameters("SELECT a FROM t WHERE a = ?", &[parameter], sink)
        .await
        .unwrap();
    assert_eq!(received(&mut inbox).1.len(), 1);
}

#[tokio::test]
async fn opensearch_sql_reads_again_without_pages_when_the_engine_refuses_them() {
    let server = server(OPENSEARCH_INFO, |_, _, body| {
        if body.contains("fetch_size") {
            return (
                400,
                br#"{"error":{"reason":"Invalid SQL query","details":"fetch_size is not supported","type":"IllegalArgumentException"},"status":400}"#.to_vec(),
            );
        }
        (
            200,
            br#"{"schema":[{"name":"n","type":"long"}],"datarows":[[1]],"status":200}"#.to_vec(),
        )
    });
    let mut session = session(&server).await;
    let (sink, mut inbox) = new_sink(10);
    session
        .run("SELECT COUNT(*) AS n FROM t GROUP BY a", sink)
        .await
        .unwrap();
    assert_eq!(received(&mut inbox).0, ["n"]);
}

#[tokio::test]
async fn a_read_only_session_refuses_a_write_before_the_server() {
    let server = server(ELASTIC_INFO, |_, _, _| {
        panic!("no request may reach the server")
    });
    let mut session = session(&server).await;
    session
        .apply_context(&SessionContext {
            read_only: true,
            schema: None,
            only_schema: false,
        })
        .await
        .unwrap();
    for text in [
        "DELETE /orders",
        "POST /_count/_bulk\n{\"index\": {\"_index\": \"orders\"}}\n{\"x\": 1}",
        "POST /_plugins/_query/_datasources\n{\"name\": \"x\"}",
    ] {
        let error = session.run(text, new_sink(10).0).await.unwrap_err();
        assert_eq!(error.kind, ErrorKind::Permission, "{text}");
        assert_eq!(error.message, text::ELASTIC_READ_ONLY);
    }
}

#[tokio::test]
async fn parameters_in_a_request_are_refused() {
    let server = server(ELASTIC_INFO, |_, _, _| {
        panic!("no request may reach the server")
    });
    let mut session = session(&server).await;
    let parameter = Parameter {
        name: "a".to_owned(),
        kind: Kind::Text,
        value: "x".to_owned(),
    };
    let error = session
        .run_parameters("GET /a/_search", &[parameter], new_sink(10).0)
        .await
        .unwrap_err();
    assert_eq!(error.message, text::ELASTIC_PARAMETERS_REST);
}

#[tokio::test]
async fn a_bulk_keeps_its_refused_documents_for_the_import() {
    let server = server(ELASTIC_INFO, |_, path, body| {
        assert_eq!(path, "/people/_bulk");
        assert!(body.ends_with('\n'));
        (
            200,
            br#"{"errors":true,"items":[{"index":{"status":201}},{"index":{"status":400,"error":{"type":"x","reason":"y"}}}]}"#.to_vec(),
        )
    });
    let mut session = session(&server).await;
    let end = session
        .run(
            "POST /people/_bulk\n{\"index\":{}}\n{\"a\":\"1\"}\n{\"index\":{}}\n{\"a\":\"b\"}",
            new_sink(10).0,
        )
        .await
        .unwrap();
    assert_eq!(end.changed, Some(1));
    assert_eq!(session.take_rejected(), [(1, "x: y".to_owned())]);
    assert!(session.take_rejected().is_empty());
}

#[tokio::test]
async fn the_catalog_lists_indices_aliases_and_streams_without_hidden_names() {
    let server = server(ELASTIC_INFO, |_, path, _| {
        match path.split('?').next().unwrap() {
            "/_cat/indices" => (
                200,
                br#"[{"index":"orders"},{"index":".kibana_1"},{"index":".ds-logs-1"}]"#.to_vec(),
            ),
            "/_cat/aliases" => (
                200,
                br#"[{"alias":"current"},{"alias":".hidden"}]"#.to_vec(),
            ),
            "/_data_stream" => (
                200,
                br#"{"data_streams":[{"name":"logs"},{"name":"hidden-logs","hidden":true}]}"#
                    .to_vec(),
            ),
            "/orders/_mapping" => (
                200,
                br#"{"orders":{"mappings":{"properties":{"id":{"type":"long"}}}}}"#.to_vec(),
            ),
            other => panic!("unexpected path {other}"),
        }
    });
    let mut session = session(&server).await;
    let catalog = session.read_catalog().await.unwrap();
    let schema = &catalog.schemas[0];
    let names: Vec<(&str, RelationKind)> = schema
        .relations
        .iter()
        .map(|relation| (relation.name.as_str(), relation.kind))
        .collect();
    assert_eq!(
        names,
        [
            ("current", RelationKind::View),
            ("logs", RelationKind::View),
            ("orders", RelationKind::Table),
        ]
    );
    assert_eq!(
        session.read_columns(&schema.name, "orders").await.unwrap(),
        ["id"]
    );
}

#[tokio::test]
async fn a_cancel_without_a_request_does_nothing() {
    let server = server(ELASTIC_INFO, |_, _, _| {
        panic!("no request may reach the server")
    });
    let session = session(&server).await;
    session.canceller().cancel().await.unwrap();
}

#[tokio::test]
async fn an_account_without_the_monitor_privilege_still_connects() {
    let server = HttpServer::start(
        |request| match request_line(request) {
            ("GET", "/") => (
                403,
                br#"{"error":{"type":"security_exception","reason":"no"}}"#.to_vec(),
            ),
            // Elasticsearch refuses `_plugins` as an index name.
            ("POST", path) if path.starts_with("/_plugins/") => (
                400,
                br#"{"error":{"type":"invalid_index_name_exception","reason":"no"}}"#.to_vec(),
            ),
            _ => (200, br#"{"count":1,"_shards":{}}"#.to_vec()),
        },
        Duration::ZERO,
    );
    let mut session = connector(&server, "ann:x@").connect().await.unwrap();
    let (sink, mut inbox) = new_sink(10);
    session.run("GET /a/_count", sink).await.unwrap();
    let (_, _, notices) = received(&mut inbox);
    assert_eq!(notices, [text::ELASTIC_NO_VERSION]);
}

#[tokio::test]
async fn an_opensearch_account_without_the_monitor_privilege_uses_the_opensearch_sql() {
    // Regression: a refused `GET /` chose the Elasticsearch endpoint, so each SQL
    // statement of OpenSearch failed.
    let server = HttpServer::start(
        |request| {
            match request_line(request) {
            ("GET", "/") => (
                403,
                br#"{"error":{"type":"security_exception","reason":"no"}}"#.to_vec(),
            ),
            ("POST", path) if path.starts_with("/_plugins/_sql") => (
                200,
                br#"{"schema":[{"name":"1","type":"integer"}],"datarows":[[1]],"total":1,"size":1,"status":200}"#.to_vec(),
            ),
            _ => (404, br#"{"error":{"type":"no_handler","reason":"no"}}"#.to_vec()),
        }
        },
        Duration::ZERO,
    );
    let mut session = connector(&server, "ann:x@").connect().await.unwrap();
    let (sink, mut inbox) = new_sink(10);
    session.run("SELECT 1", sink).await.unwrap();
    let (_, rows, notices) = received(&mut inbox);
    assert_eq!(notices, [text::ELASTIC_NO_VERSION_OPENSEARCH]);
    assert_eq!(rows.len(), 1);
    let requests = server.requests.lock().unwrap();
    assert!(
        requests
            .iter()
            .filter(|request| request_line(request).0 == "POST")
            .all(|request| request_line(request).1.starts_with("/_plugins/_sql")),
        "{requests:?}"
    );
}

#[test]
fn an_answer_without_a_part_of_its_data_has_a_note() {
    let notes = |path: &str, body: &[u8]| response(&rest(path), 200, body).notes;
    assert_eq!(
        notes(
            "GET /a/_search",
            br#"{"timed_out":true,"_shards":{"total":3,"failed":1},"hits":{"hits":[]}}"#
        ),
        [
            text::elastic_failed_shards(1),
            text::ELASTIC_TIMED_OUT.to_owned()
        ]
    );
    assert_eq!(
        notes("GET /a/_count", br#"{"count":4,"_shards":{"failed":2}}"#),
        [text::elastic_failed_shards(2)]
    );
    assert_eq!(
        notes(
            "POST /_query",
            br#"{"is_partial":true,"columns":[{"name":"a"}],"values":[[1]]}"#
        ),
        [text::ELASTIC_PARTIAL]
    );
    for (path, body) in [
        (
            "GET /a/_search",
            br#"{"timed_out":false,"_shards":{"failed":0},"hits":{"hits":[]}}"#.as_slice(),
        ),
        ("GET /a/_count", br#"{"count":4,"_shards":{"failed":0}}"#),
    ] {
        assert!(notes(path, body).is_empty(), "{path}");
    }
}

#[tokio::test]
async fn a_sql_request_with_more_rows_has_a_note_and_closes_its_cursor() {
    let server = server(ELASTIC_INFO, |_, path, _| match path {
        "/_sql?format=json" => (
            200,
            br#"{"columns":[{"name":"a"}],"rows":[[1]],"cursor":"c1"}"#.to_vec(),
        ),
        _ => (200, br#"{"succeeded":true}"#.to_vec()),
    });
    let mut session = session(&server).await;
    let (sink, mut inbox) = new_sink(10);
    session
        .run(
            "POST /_sql?format=json\n{\"query\": \"SELECT a FROM t\"}",
            sink,
        )
        .await
        .unwrap();
    let (_, rows, notices) = received(&mut inbox);
    assert_eq!(rows.len(), 1);
    assert_eq!(notices, [text::ELASTIC_FIRST_PAGE]);
    let requests = server.requests.lock().unwrap();
    let last = requests.last().unwrap();
    assert_eq!(request_line(last), ("POST", "/_sql/close"));
    assert_eq!(body(last), r#"{"cursor":"c1"}"#);
}

#[tokio::test]
async fn a_host_that_the_url_splits_gets_no_credentials() {
    for host in [
        "good.test%40evil.test",
        "good.test%2Fx",
        "good.test%3Fx",
        "a%5Cb",
    ] {
        let uri = format!("elasticsearch://elastic:pw@{host}:9200?sslmode=disable");
        let connector = ElasticConnector::new(parse_uri(&uri).unwrap());
        let error = connector.connect().await.err().unwrap();
        assert!(error.message.contains("not valid in a host"), "{host}");
    }
    // The form and `config.json` give the host without a percent form.
    for host in [
        "a@evil.test",
        "a/b",
        "a?b",
        "a#b",
        r"a\b",
        "a b",
        "[::1]",
        "a%40b",
    ] {
        let mut target = parse_uri("elasticsearch://elastic:pw@good.test").unwrap();
        target.address = Address::Tcp {
            host: host.to_owned(),
            port: 9200,
        };
        let error = ElasticConnector::new(target).connect().await.err().unwrap();
        assert!(error.message.contains("not valid in a host"), "{host}");
    }
}

#[tokio::test]
async fn a_stopped_write_tells_that_documents_can_have_changed() {
    let server = server(ELASTIC_INFO, |_, _, _| (504, b"timeout".to_vec()));
    let mut session = session(&server).await;
    for (sql, notices) in [
        ("POST /a/_update_by_query", vec![text::WRITE_STOPPED]),
        ("POST /a/_search", Vec::new()),
    ] {
        let (sink, mut inbox) = new_sink(10);
        let error = session.run(sql, sink).await.unwrap_err();
        assert_eq!(error.kind, ErrorKind::Timeout);
        assert_eq!(received(&mut inbox).2, notices, "{sql}");
    }
}

#[tokio::test]
async fn the_notes_arrive_when_the_grid_takes_only_a_part_of_the_hits() {
    let server = server(ELASTIC_INFO, |_, _, _| {
        (
            200,
            br#"{"timed_out":true,"hits":{"hits":[{"_id":"1"},{"_id":"2"},{"_id":"3"}]}}"#.to_vec(),
        )
    });
    let mut session = session(&server).await;
    let (sink, mut inbox) = new_sink(1);
    let end = session.run("GET /a/_search", sink).await.unwrap();
    assert!(end.reached_limit());
    let (_, rows, notices) = received(&mut inbox);
    assert_eq!(rows.len(), 1);
    assert_eq!(notices, [text::ELASTIC_TIMED_OUT]);
}

#[tokio::test]
async fn a_stop_before_the_start_sends_no_request() {
    let server = server(ELASTIC_INFO, |_, _, _| {
        panic!("no request may reach the server")
    });
    let mut session = session(&server).await;
    let sent = || server.requests.lock().unwrap().len();
    let before = sent();
    sqln_testkit::stop::refuse_stopped(session.as_mut(), "DELETE /orders", &[]).await;
    sqln_testkit::stop::refuse_stopped(session.as_mut(), "SELECT 1", &[]).await;
    assert_eq!(sent(), before);
}
