//! Tests of the Loki connector against a fake HTTP API. `tail.rs` tests the live tail
//! with a local socket server, and `server.rs` runs against a real server.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failure.

mod server;
mod tail;

use std::sync::Arc;
use std::time::Duration;

use sqln_core::catalog::RelationKind;
use sqln_core::chart::ChartHint;
use sqln_core::grid::{Budget, Row, Value};
use sqln_core::sink::{ResultSink, SinkEvent, StatementKey};
use sqln_core::text;
use sqln_loki::LokiConnector;
use sqln_session::connector::target::parse_uri;
use sqln_session::connector::{Connector, ErrorKind, Session, SessionContext};
use sqln_sql::sql::parameters::{Kind, Parameter};
use sqln_sql::sql::window;
use sqln_testkit::http::{Answer, HttpServer, body, request_line};
use tokio::sync::mpsc::{Receiver, channel};

const BUILD_INFO: &str = r#"{"version":"3.5.1","revision":"abc"}"#;
const LINES: &str = r#"{"resultType":"streams","result":[
    {"stream":{"job":"api","host":"a"},"values":[["1700000003000000000","line two"],["1700000000000000001","line one"]]},
    {"stream":{"job":"web"},"values":[["1700000002000000000","line three"]]}
]}"#;
/// The answer of Loki 3 to a log query on the instant endpoint.
const INSTANT_REFUSAL: &str = r#"{"status":"error","errorType":"bad_data","error":"log queries are not supported as an instant query type, please change your query to a range query type"}"#;

/// Answers the build information. `route` answers the other requests with the method,
/// the path, and the body.
fn fake(route: impl Fn(&str, &str, &str) -> Answer + Send + 'static) -> HttpServer {
    HttpServer::start(
        move |request| {
            let (method, path) = request_line(request);
            if method == "GET" && path == "/loki/api/v1/status/buildinfo" {
                return (200, BUILD_INFO.as_bytes().to_vec());
            }
            route(method, path, body(request))
        },
        Duration::ZERO,
    )
}

fn connector(server: &HttpServer, text: &str) -> LokiConnector {
    let uri = format!("loki://{text}127.0.0.1:{}", server.port);
    LokiConnector::new(parse_uri(&uri).unwrap())
}

async fn open(server: &HttpServer) -> Box<dyn Session> {
    connector(server, "").connect().await.unwrap()
}

pub(crate) fn new_sink(cap: usize) -> (ResultSink, Receiver<SinkEvent>) {
    sink_with_limit(cap, 1 << 30)
}

fn sink_with_limit(cap: usize, limit: usize) -> (ResultSink, Receiver<SinkEvent>) {
    let (events, inbox) = channel(1024);
    let key = StatementKey {
        console: 1,
        execution: 1,
        index: 0,
    };
    (
        ResultSink::new(key, events, Arc::new(Budget::new(limit)), cap),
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

pub(crate) fn cells(row: &Row) -> Vec<Option<String>> {
    row.cells()
        .map(|value| match value {
            Value::Null => None,
            other => Some(other.display()),
        })
        .collect()
}

/// Runs a statement and returns its columns and its rows.
pub(crate) async fn run(
    session: &mut Box<dyn Session>,
    text: &str,
) -> (Vec<String>, Vec<Vec<Option<String>>>) {
    let (sink, mut inbox) = new_sink(100);
    session
        .run(text, sink)
        .await
        .unwrap_or_else(|error| panic!("{text}: {}", error.message));
    let (columns, rows, _) = received(&mut inbox);
    (columns, rows.iter().map(cells).collect())
}

fn success(data: &str) -> Answer {
    (
        200,
        format!(r#"{{"status":"success","data":{data}}}"#).into_bytes(),
    )
}

fn lines() -> Answer {
    success(LINES)
}

#[tokio::test]
async fn a_log_expression_without_a_window_reads_the_hour_that_ends_now() {
    let server = fake(|method, path, body| {
        match (method, path) {
            ("POST", "/loki/api/v1/query") => {
                assert!(
                    body.starts_with("query=%7Bjob%3D%22api%22%7D%20%7C%3D%20%22line%22&time=20"),
                    "{body}"
                );
                (400, INSTANT_REFUSAL.as_bytes().to_vec())
            }
            ("POST", "/loki/api/v1/query_range") => {
                assert!(
                    body.starts_with("query=%7Bjob%3D%22api%22%7D%20%7C%3D%20%22line%22&start="),
                    "{body}"
                );
                let (start, end) = times(body);
                assert_eq!(end - start, 3600.0);
                // No step and no limit: the server selects them.
                assert!(
                    !body.contains("step=") && !body.contains("limit="),
                    "{body}"
                );
                lines()
            }
            _ => panic!("unexpected request {method} {path}"),
        }
    });
    let mut session = open(&server).await;
    let (columns, rows) = run(&mut session, r#"{job="api"} |= "line""#).await;
    assert_eq!(columns, ["host", "job", "time", "line"]);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0][0].as_deref(), Some("a"));
    assert_eq!(rows[0][1].as_deref(), Some("api"));
    assert_eq!(
        rows[2][2].as_deref(),
        Some("2023-11-14T22:13:20.000000001Z")
    );
    assert_eq!(rows[0][3].as_deref(), Some("line two"));
    // A label with no value in a stream is NULL.
    assert_eq!(rows[1][0], None);
    assert_eq!(rows[1][1].as_deref(), Some("web"));
    assert_eq!(rows[1][3].as_deref(), Some("line three"));
    assert_eq!(rows[2][3].as_deref(), Some("line one"));
    // A limit goes to the range query.
    let server = fake(|_, path, body| match path {
        "/loki/api/v1/query" => (400, INSTANT_REFUSAL.as_bytes().to_vec()),
        "/loki/api/v1/query_range" => {
            assert!(body.ends_with("&limit=100"), "{body}");
            lines()
        }
        other => panic!("unexpected path {other}"),
    });
    let mut session = open(&server).await;
    run(&mut session, r#"{job="api"} LIMIT 100"#).await;
}

/// Reads `start` and `end` of a form body as Unix seconds.
fn times(body: &str) -> (f64, f64) {
    let value = |name: &str| {
        let part = body.split(&format!("&{name}=")).nth(1).unwrap();
        let text = part.split('&').next().unwrap();
        window::parse_time(&text.replace("%3A", ":")).unwrap()
    };
    (value("start"), value("end"))
}

#[tokio::test]
async fn a_metric_expression_sends_an_instant_query() {
    let server = fake(|method, path, body| {
        assert_eq!((method, path), ("POST", "/loki/api/v1/query"));
        assert!(
            body.contains("query=count_over_time%28%7Bjob%3D%22api%22%7D%5B5m%5D%29"),
            "{body}"
        );
        success(
            r#"{"resultType":"vector","result":[{"metric":{"job":"api","host":"a"},"value":[1700000000,"2"]}]}"#,
        )
    });
    let mut session = open(&server).await;
    // The grid of a metric result is the grid of Prometheus.
    let (columns, rows) = run(&mut session, r#"count_over_time({job="api"}[5m])"#).await;
    assert_eq!(columns, ["__name__", "host", "job", "time", "value"]);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0][0], None, "the metric has no name");
    assert_eq!(rows[0][3].as_deref(), Some("2023-11-14T22:13:20Z"));
    assert_eq!(rows[0][4].as_deref(), Some("2"));
    // An instant query sends its limit.
    let server = fake(|_, _, body| {
        assert!(body.ends_with("&limit=10"), "{body}");
        success(r#"{"resultType":"vector","result":[]}"#)
    });
    let mut session = open(&server).await;
    let (columns, rows) = run(&mut session, r#"count_over_time({job="api"}[5m]) LIMIT 10"#).await;
    assert_eq!(columns, ["__name__", "time", "value"]);
    assert!(rows.is_empty());
}

#[tokio::test]
async fn an_at_clause_sends_the_time_in_rfc_3339() {
    let server = fake(|_, path, body| {
        assert_eq!(path, "/loki/api/v1/query");
        assert!(
            body.contains("query=scalar%281%29&time=2023-11-14T22%3A13%3A20Z"),
            "{body}"
        );
        success(r#"{"resultType":"scalar","result":[1700000000,"1"]}"#)
    });
    let mut session = open(&server).await;
    let (columns, rows) = run(&mut session, "scalar(1) AT 1700000000").await;
    assert_eq!(columns, ["time", "value"]);
    assert_eq!(rows[0][1].as_deref(), Some("1"));
    for text in [
        "scalar(1) AT soon",
        "scalar(1) AT 1e20",
        "{job=\"api\"} OVER 0..1e20",
        "{job=\"api\"} LIMIT 0",
        "{job=\"api\"} LIMIT many",
        "{job=\"api\"} AT 1700000000 TAIL",
        "{job=\"api\"} STEP 1m",
        "{job=\"api\"} TAIL OVER 1h",
    ] {
        let error = session.run(text, new_sink(10).0).await.unwrap_err();
        assert_eq!(error.kind, ErrorKind::Syntax, "{text}");
    }
    assert_eq!(server.requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn a_log_query_at_a_time_reads_the_hour_that_ends_there() {
    let server = fake(|method, path, body| match path {
        "/loki/api/v1/query" => {
            assert!(
                body.ends_with("&time=2023-11-14T22%3A13%3A20Z&limit=5"),
                "{body}"
            );
            (400, INSTANT_REFUSAL.as_bytes().to_vec())
        }
        "/loki/api/v1/query_range" => {
            assert_eq!(method, "POST");
            assert!(body.contains("&start=2023-11-14T21%3A13%3A20Z"), "{body}");
            assert!(body.contains("&end=2023-11-14T22%3A13%3A20Z"), "{body}");
            assert!(body.ends_with("&limit=5"), "{body}");
            lines()
        }
        _ => panic!("unexpected request {method} {path}"),
    });
    let mut session = open(&server).await;
    let (_, rows) = run(&mut session, r#"{job="api"} AT 1700000000 LIMIT 5"#).await;
    assert_eq!(rows.len(), 3);
}

#[tokio::test]
async fn a_window_sends_a_range_query_with_its_start_end_and_step() {
    let server = fake(|method, path, body| {
        assert_eq!((method, path), ("POST", "/loki/api/v1/query_range"));
        assert!(
            body.starts_with("query=count_over_time%28%7Bjob%3D%22api%22%7D%5B5m%5D%29&start=20"),
            "{body}"
        );
        assert!(body.contains("&end=20"), "{body}");
        assert!(body.ends_with("&step=1m&limit=1000"), "{body}");
        success(r#"{"resultType":"matrix","result":[]}"#)
    });
    let mut session = open(&server).await;
    let (columns, rows) = run(
        &mut session,
        r#"count_over_time({job="api"}[5m]) OVER 1h STEP 1m LIMIT 1000"#,
    )
    .await;
    assert_eq!(columns, ["__name__", "time", "value"]);
    assert!(rows.is_empty());
}

/// Returns the chart hint that reached the sink with the columns.
fn chart_hint(inbox: &mut Receiver<SinkEvent>) -> Option<ChartHint> {
    let mut hint = None;
    while let Ok(event) = inbox.try_recv() {
        if let SinkEvent::Columns { chart, .. } = event {
            hint = chart;
        }
    }
    hint
}

#[tokio::test]
async fn log_lines_hint_a_volume_chart_and_a_metric_range_hints_a_line_chart() {
    let server = fake(|_, path, _| match path {
        "/loki/api/v1/query" => (400, INSTANT_REFUSAL.as_bytes().to_vec()),
        _ => lines(),
    });
    let mut session = open(&server).await;
    let (sink, mut inbox) = new_sink(100);
    session.run(r#"{job="api"}"#, sink).await.unwrap();
    // The columns are host, job, time, and line.
    assert_eq!(chart_hint(&mut inbox), Some(ChartHint::Events { time: 2 }));

    let server = fake(|_, _, _| {
        success(
            r#"{"resultType":"matrix","result":[
            {"metric":{"job":"api"},"values":[[1,"1"],[2,"2"]]}
        ]}"#,
        )
    });
    let mut session = open(&server).await;
    let (sink, mut inbox) = new_sink(100);
    session
        .run(r#"count_over_time({job="api"}[5m]) OVER 1h STEP 1m"#, sink)
        .await
        .unwrap();
    let hint = chart_hint(&mut inbox).unwrap();
    assert!(hint.opens_chart(), "{hint:?}");
}

#[tokio::test]
async fn a_request_shows_its_answer_as_a_table_or_as_one_row() {
    let server = fake(|method, path, _| {
        assert_eq!((method, path), ("GET", "/loki/api/v1/labels"));
        success(r#"["host","job"]"#)
    });
    let mut session = open(&server).await;
    let (columns, rows) = run(&mut session, "GET /loki/api/v1/labels").await;
    assert_eq!(columns, ["value"]);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1][0].as_deref(), Some("job"));

    // A request with a log answer shows the log grid.
    let server = fake(|method, path, body| {
        assert_eq!(
            (method, path, body),
            (
                "POST",
                "/loki/api/v1/query_range",
                "query=%7Bjob%3D%22api%22%7D"
            )
        );
        lines()
    });
    let mut session = open(&server).await;
    let (columns, rows) = run(
        &mut session,
        "POST /loki/api/v1/query_range\n{\"query\":\"{job=\\\"api\\\"}\"}",
    )
    .await;
    assert_eq!(columns, ["host", "job", "time", "line"]);
    assert_eq!(rows.len(), 3);

    // A comment before the request is valid.
    let server = fake(|_, path, _| {
        assert_eq!(path, "/loki/api/v1/index/stats");
        success(r#"{"streams":1,"chunks":2,"bytes":30,"entries":4}"#)
    });
    let mut session = open(&server).await;
    let (columns, rows) = run(
        &mut session,
        "# The volume of the index\nGET /loki/api/v1/index/stats",
    )
    .await;
    assert_eq!(columns, ["bytes", "chunks", "entries", "streams"]);
    assert_eq!(rows[0][3].as_deref(), Some("1"));

    // A plain answer shows one row.
    let server = fake(|_, _, _| (200, b"ready".to_vec()));
    let mut session = open(&server).await;
    let (columns, rows) = run(&mut session, "GET /ready").await;
    assert_eq!(columns, ["response"]);
    assert_eq!(rows[0][0].as_deref(), Some("ready"));
}

#[tokio::test]
async fn a_head_request_reports_http_errors_without_rows() {
    let server = fake(|_, path, _| {
        assert_eq!(path, "/loki/api/v1/label/nope/values");
        (404, b"404 page not found".to_vec())
    });
    let mut session = open(&server).await;
    let error = session
        .run("HEAD /loki/api/v1/label/nope/values", new_sink(10).0)
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Syntax);
    // A HEAD request has no body, so the error gives the status.
    assert_eq!(error.message, "The server answered with HTTP status 404.");
}

#[tokio::test]
async fn an_invalid_logql_query_shows_the_reason_from_loki() {
    let reason = "parse error at line 1, col 2: syntax error";
    let server = fake(move |_, path, _| match path {
        "/loki/api/v1/query" => (400, format!("{reason}\n").into_bytes()),
        other => panic!("unexpected path {other}"),
    });
    let mut session = open(&server).await;
    let (sink, _inbox) = new_sink(1000);
    let error = session.run("{", sink).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Syntax);
    assert_eq!(error.message, reason);
}

#[tokio::test]
async fn an_error_of_the_server_gives_its_type_reason_and_kind() {
    let bad = fake(|_, _, _| {
        (
            400,
            br#"{"status":"error","errorType":"bad_data","error":"parse error at line 1, col 2: syntax error: unexpected $end, expecting IDENTIFIER or }"}"#
                .to_vec(),
        )
    });
    let mut bad_session = open(&bad).await;
    let error = bad_session.run("{", new_sink(10).0).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Syntax);
    assert!(
        error.message.contains("unexpected $end"),
        "{}",
        error.message
    );
    let slow = fake(|_, _, _| {
        (
            504,
            br#"{"status":"error","errorType":"timeout","error":"query timed out"}"#.to_vec(),
        )
    });
    let mut timed_out = open(&slow).await;
    let error = timed_out
        .run("{job=\"api\"}", new_sink(10).0)
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Timeout);
    assert_eq!(error.message, "query timed out");
    // A server error without an envelope gives its status.
    let server = fake(|_, _, _| (500, b"boom".to_vec()));
    let mut broken = open(&server).await;
    let error = broken
        .run("{job=\"api\"}", new_sink(10).0)
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Other);
    assert_eq!(error.message, "The server answered with HTTP status 500.");
}

#[tokio::test]
async fn a_result_stops_at_the_sink_row_cap() {
    let server = fake(|_, _, _| lines());
    let mut session = open(&server).await;
    for text in [r#"{job="api"} OVER 1h"#, "GET /loki/api/v1/series"] {
        let (sink, mut inbox) = new_sink(1);
        let end = session.run(text, sink).await.unwrap();
        assert_eq!(end.limit, sqln_core::sink::ReadLimit::RowCap, "{text}");
        assert_eq!(received(&mut inbox).1.len(), 1, "{text}");
    }
}

#[tokio::test]
async fn a_small_body_can_exceed_the_memory_limit_when_decoded() {
    let limit = 16 * 1024;
    let payload = format!("[{}null]", "null,".repeat(2000));
    let answer = success(&payload);
    assert!(answer.1.len() < limit);
    let server = fake(move |_, _, _| answer.clone());
    let mut session = open(&server).await;
    let error = session
        .run("GET /loki/api/v1/labels", sink_with_limit(10, limit).0)
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Resource);
    assert_eq!(error.message, text::LOKI_TOO_LARGE);
}

#[tokio::test]
async fn the_credentials_go_in_the_authorization_header() {
    let server = fake(|_, _, _| success("[]"));
    connector(&server, "ann:secret@").connect().await.unwrap();
    let uri = format!("loki://:token@127.0.0.1:{}?auth=bearer", server.port);
    LokiConnector::new(parse_uri(&uri).unwrap())
        .connect()
        .await
        .unwrap();
    let uri = format!(
        "loki://:Custom%20x@127.0.0.1:{}?auth=header&header=X-Scope-OrgID%3A%20team",
        server.port
    );
    LokiConnector::new(parse_uri(&uri).unwrap())
        .connect()
        .await
        .unwrap();
    let requests = server.requests.lock().unwrap();
    let lower = |text: &str| text.to_ascii_lowercase();
    // Basic YW5uOnNlY3JldA== is `ann:secret`.
    assert!(lower(&requests[0]).contains("authorization: basic yw5uonnly3jlda=="));
    // The client sends the names of the headers in lower case.
    assert!(lower(&requests[1]).contains("authorization: bearer token"));
    assert!(lower(&requests[2]).contains("authorization: custom x"));
    assert!(lower(&requests[2]).contains("x-scope-orgid: team"));
    assert!(!request_line(&requests[1]).1.contains("token"));
}

#[tokio::test]
async fn a_refused_password_asks_for_another_one() {
    let server = HttpServer::start(
        |_| {
            (
                401,
                br#"{"status":"error","error":"authentication failed"}"#.to_vec(),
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
    assert_eq!(error.message, text::LOKI_REFUSED);
}

#[tokio::test]
async fn a_server_that_is_not_loki_is_refused() {
    let server = HttpServer::start(|_| (200, br#"{"name":"other"}"#.to_vec()), Duration::ZERO);
    let error = connector(&server, "").connect().await.err().unwrap();
    assert_eq!(error.message, text::LOKI_NOT_SERVER);
    // An account without the right to read the version connects with a note.
    let server = HttpServer::start(|_| (403, b"forbidden".to_vec()), Duration::ZERO);
    let mut session = connector(&server, "").connect().await.unwrap();
    let (sink, mut inbox) = new_sink(10);
    assert_eq!(
        session.run("scalar(1)", sink).await.unwrap_err().kind,
        ErrorKind::Permission
    );
    let (_, _, notices) = received(&mut inbox);
    assert_eq!(notices, [text::LOKI_NO_VERSION]);
}

#[tokio::test]
async fn a_read_only_session_refuses_a_write_before_the_server() {
    let server = fake(|_, _, _| panic!("a read-only session sends no write"));
    let mut session = open(&server).await;
    session
        .apply_context(&SessionContext {
            read_only: true,
            ..SessionContext::default()
        })
        .await
        .unwrap();
    for text in [
        "POST /loki/api/v1/push",
        "DELETE /loki/api/v1/query",
        "GET /loki/api/v1/tail?query=%7Bjob%3D%22api%22%7D",
        "POST /loki/api/v1/format_query",
    ] {
        let error = session.run(text, new_sink(10).0).await.unwrap_err();
        assert_eq!(error.kind, ErrorKind::Permission, "{text}");
        assert_eq!(error.message, text::LOKI_READ_ONLY, "{text}");
    }
    // A read request passes.
    let server = fake(|_, _, _| success("[]"));
    let mut session = open(&server).await;
    session
        .apply_context(&SessionContext {
            read_only: true,
            ..SessionContext::default()
        })
        .await
        .unwrap();
    for text in [
        "GET /loki/api/v1/labels",
        "GET /loki/api/v1/status/buildinfo",
        "POST /loki/api/v1/query\n{\"query\":\"1\"}",
        "POST /loki/api/v1/series",
        "GET /prometheus/api/v1/rules",
        "GET /loki/api/v1/label/job/values",
        "GET /loki/api/v1/index/stats",
    ] {
        run(&mut session, text).await;
    }
}

#[tokio::test]
async fn parameters_and_transactions_are_refused() {
    let server = fake(|_, _, _| lines());
    let mut session = open(&server).await;
    let parameter = Parameter {
        name: "p".to_owned(),
        kind: Kind::Number,
        value: "1".to_owned(),
    };
    let error = session
        .run_parameters(r#"{job="api"}"#, &[parameter], new_sink(10).0)
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Unsupported);
    assert_eq!(error.message, text::LOKI_NO_PARAMETERS);
    let error = session
        .control(sqln_session::connector::TransactionCommand::Begin)
        .await
        .unwrap_err();
    assert_eq!(error.message, text::LOKI_NO_TRANSACTIONS);
}

#[tokio::test]
async fn the_catalog_lists_streams_labels_rules_and_alerts() {
    let server = fake(|_, path, _| match path {
        "/loki/api/v1/labels" => success(r#"["host","job"]"#),
        "/loki/api/v1/series" => {
            success(r#"[{"job":"api","host":"a"},{"job":"api","host":"b"},{"job":"web"}]"#)
        }
        "/prometheus/api/v1/rules" => success(
            r#"{"groups":[{"name":"count.json","rules":[{"name":"job:count","query":"count_over_time({job=~\".+\"}[5m])"}]}]}"#,
        ),
        "/prometheus/api/v1/alerts" => success(
            r#"{"alerts":[{"labels":{"alertname":"HighRate","instance":"a"}},{"labels":{"alertname":"HighRate","instance":"b"}}]}"#,
        ),
        other => panic!("unexpected path {other}"),
    });
    let mut session = open(&server).await;
    let catalog = session.read_catalog().await.unwrap();
    let names = |schema: &str| {
        catalog
            .schemas
            .iter()
            .find(|schema_| schema_.name == schema)
            .unwrap()
            .relations
            .iter()
            .map(|relation| (relation.name.as_str(), relation.kind))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names("streams"),
        [
            (r#"{host="a", job="api"}"#, RelationKind::View),
            (r#"{host="b", job="api"}"#, RelationKind::View),
            (r#"{job="web"}"#, RelationKind::View)
        ]
    );
    assert_eq!(
        names("labels"),
        [("host", RelationKind::View), ("job", RelationKind::View)]
    );
    assert_eq!(names("rules"), [("job:count", RelationKind::View)]);
    assert_eq!(
        names("alerts"),
        [
            ("HighRate/a", RelationKind::View),
            ("HighRate/b", RelationKind::View)
        ]
    );
    assert_eq!(
        session.read_schema_names().await.unwrap(),
        ["streams", "labels", "rules", "alerts"]
    );

    // A list that the server cannot answer is empty, and the others stay.
    let server = fake(|_, path, _| match path {
        "/loki/api/v1/labels" => success(r#"[]"#),
        "/prometheus/api/v1/rules" => (500, b"boom".to_vec()),
        "/prometheus/api/v1/alerts" => (404, b"no ruler".to_vec()),
        _ => success("[]"),
    });
    let mut session = open(&server).await;
    let catalog = session.read_catalog().await.unwrap();
    assert!(
        catalog
            .schemas
            .iter()
            .all(|schema| schema.relations.is_empty()),
        "{:?}",
        catalog.schemas
    );
}

#[tokio::test]
async fn the_columns_of_a_stream_are_its_labels() {
    let server = fake(|_, path, _| match path {
        "/loki/api/v1/series?match[]=%7Bhost%3D%22a%22%2C%20job%3D%22api%22%7D" => {
            success(r#"[{"job":"api","host":"a","pod":"x"}]"#)
        }
        "/loki/api/v1/label/host/values" => success(r#"["a","b"]"#),
        "/prometheus/api/v1/rules" => success(LINES_RULES),
        "/prometheus/api/v1/alerts" => success(
            r#"{"alerts":[{"labels":{"alertname":"HighRate","instance":"a"},"state":"firing","value":"42"}]}"#,
        ),
        other => panic!("unexpected path {other}"),
    });
    let mut session = open(&server).await;
    let (columns, notes) = session
        .read_noted_columns("streams", r#"{host="a", job="api"}"#)
        .await
        .unwrap();
    assert_eq!(columns, ["host", "job", "pod", "time", "line"]);
    assert_eq!(
        notes
            .iter()
            .map(|note| note.detail.as_str())
            .collect::<Vec<_>>(),
        ["label", "label", "label", "", ""]
    );
    let (columns, notes) = session.read_noted_columns("labels", "host").await.unwrap();
    assert_eq!(columns, ["a", "b"]);
    assert_eq!(
        notes
            .iter()
            .map(|note| note.detail.as_str())
            .collect::<Vec<_>>(),
        ["value", "value"]
    );
    let (columns, _) = session
        .read_noted_columns("rules", "job:count")
        .await
        .unwrap();
    assert_eq!(columns, ["name", "rules.name", "rules.query"]);
    let (columns, notes) = session
        .read_noted_columns("alerts", "HighRate/a")
        .await
        .unwrap();
    assert!(columns.iter().any(|column| column == "state"));
    assert!(notes.iter().any(|note| note.detail == "firing"));
    let error = session
        .read_noted_columns("rules", "nope")
        .await
        .unwrap_err();
    assert_eq!(error.message, text::LOKI_ITEM_NOT_FOUND);
}

const LINES_RULES: &str = r#"{"groups":[{"name":"count.json","rules":[{"name":"job:count","query":"count_over_time({job=~\".+\"}[5m])"}]}]}"#;

#[tokio::test]
async fn a_stop_closes_the_request() {
    let server = HttpServer::start(
        |_| (200, BUILD_INFO.as_bytes().to_vec()),
        Duration::from_secs(3),
    );
    let mut session = connector(&server, "").connect().await.unwrap();
    let canceller = session.canceller();
    let run = tokio::spawn(async move {
        let result = session.run(r#"{job="api"}"#, new_sink(10).0).await;
        (session, result)
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    canceller.cancel().await.unwrap();
    let (_, result) = run.await.unwrap();
    let error = result.expect_err("a stopped request fails");
    assert_eq!(error.kind, ErrorKind::Canceled);
    assert_eq!(error.message, text::LOKI_CANCEL_CLOSED);
}

#[tokio::test]
async fn a_stop_closes_the_read_of_the_catalog() {
    let server = HttpServer::start(
        |_| (200, BUILD_INFO.as_bytes().to_vec()),
        Duration::from_secs(3),
    );
    let mut session = connector(&server, "").connect().await.unwrap();
    let canceller = session.canceller();
    let run = tokio::spawn(async move {
        let result = session.read_catalog().await;
        (session, result)
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    canceller.cancel().await.unwrap();
    let (_, result) = run.await.unwrap();
    let error = result.expect_err("a stopped catalog read fails");
    assert_eq!(error.kind, ErrorKind::Canceled);
    assert_eq!(error.message, text::LOKI_CANCEL_CLOSED);
}

#[tokio::test]
async fn a_sink_stop_closes_the_request() {
    let server = HttpServer::start(
        |_| (200, BUILD_INFO.as_bytes().to_vec()),
        Duration::from_secs(3),
    );
    let mut session = connector(&server, "").connect().await.unwrap();
    let (sink, _inbox) = new_sink(10);
    let stop = sink.stop_token();
    let (result, ()) = tokio::join!(session.run(r#"{job="api"}"#, sink), async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        stop.cancel();
    });
    assert_eq!(result.unwrap_err().kind, ErrorKind::Canceled);
}

#[tokio::test]
async fn a_stop_before_the_start_sends_no_request() {
    let server = fake(|_, _, _| panic!("a stopped statement sends no request"));
    let session = open(&server).await;
    let mut session = session;
    sqln_testkit::stop::refuse_stopped(session.as_mut(), r#"{job="api"}"#, &[]).await;
    sqln_testkit::stop::refuse_stopped(session.as_mut(), "GET /loki/api/v1/labels", &[]).await;
    assert_eq!(server.requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_cancel_without_a_request_does_nothing() {
    let server = fake(|_, _, _| success("[]"));
    let session = open(&server).await;
    session.canceller().cancel().await.unwrap();
}
