//! Tests of the Prometheus connector against a fake HTTP API, and against a real
//! server in `server.rs`.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failure.

mod server;

use std::sync::Arc;
use std::time::Duration;

use sqln_core::chart::ChartHint;
use sqln_core::grid::{Budget, Row, Value};
use sqln_core::message::MessageLevel;
use sqln_core::sink::{ResultSink, SinkEvent, StatementKey};
use sqln_core::text;
use sqln_prometheus::PrometheusConnector;
use sqln_prometheus::convert::{Cell, Grid, List, item_of, query, rest as rest_grid};
use sqln_session::connector::target::parse_uri;
use sqln_session::connector::{Connector, ErrorKind, ExecError, Session, SessionContext};
use sqln_sql::sql::parameters::{Kind, Parameter};
use sqln_testkit::http::{Answer, HttpServer, body, request_line};
use tokio::sync::mpsc::{Receiver, channel};

const BUILD_INFO: &str =
    r#"{"status":"success","data":{"version":"3.13.5","revision":"abc","goversion":"go1.25"}}"#;

/// Answers the build information. `route` answers the other requests with the method,
/// the path, and the body.
fn server(route: impl Fn(&str, &str, &str) -> Answer + Send + 'static) -> HttpServer {
    HttpServer::start(
        move |request| {
            let (method, path) = request_line(request);
            if method == "GET" && path == "/api/v1/status/buildinfo" {
                return (200, BUILD_INFO.as_bytes().to_vec());
            }
            route(method, path, body(request))
        },
        Duration::ZERO,
    )
}

fn connector(server: &HttpServer, text: &str) -> PrometheusConnector {
    let uri = format!("prometheus://{text}127.0.0.1:{}", server.port);
    PrometheusConnector::new(parse_uri(&uri).unwrap())
}

async fn session(server: &HttpServer) -> Box<dyn Session> {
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

use sqln_core::catalog::RelationKind;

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

struct Table {
    columns: Vec<String>,
    rows: Vec<Vec<Cell>>,
}

fn table(grid: Grid<'_>) -> Table {
    Table {
        columns: grid.columns,
        rows: grid.rows.collect(),
    }
}

fn rest<'a>(data: &'a serde_json::Value, item: Option<(List, &str)>) -> Grid<'a> {
    rest_grid(data, item, || Ok(())).unwrap()
}

fn samples(data: &str) -> Table {
    table(query(&serde_json::from_str(data).unwrap()).unwrap())
}

fn vector() -> Answer {
    success(
        r#"{"resultType":"vector","result":[
            {"metric":{"__name__":"up","instance":"localhost:9090","job":"node"},"value":[1700000000.123,"1"]},
            {"metric":{"__name__":"up","instance":"localhost:9100","job":"node"},"value":[1700000000.123,"0"]}
        ]}"#,
    )
}

#[test]
fn an_item_of_a_list_request_keeps_its_list_and_its_name() {
    assert_eq!(
        item_of("/api/v1/targets?state=any&name=node%2Flocalhost%3A9090"),
        Some((
            sqln_prometheus::convert::List::Targets,
            "node/localhost:9090".to_owned()
        ))
    );
    assert_eq!(item_of("/api/v1/rules"), None);
    assert_eq!(item_of("/api/v1/labels?name=x"), None);
    assert_eq!(item_of("/api/v1/alerts?name="), None);
}

#[test]
fn a_vector_is_one_row_per_sample_and_the_labels_are_sorted() {
    let table = samples(
        r#"{"resultType":"vector","result":[
        {"metric":{"__name__":"up","job":"node","instance":"a:9090"},"value":[1700000000.5,"1"]},
        {"metric":{"__name__":"up","job":"node","instance":"b:9090"},"value":[1700000000.5,"0"]}
    ]}"#,
    );
    assert_eq!(
        table.columns,
        ["__name__", "instance", "job", "time", "value"]
    );
    assert_eq!(table.rows.len(), 2);
    assert_eq!(table.rows[0][0], Cell::Text("up".to_owned()));
    assert_eq!(table.rows[0][1], Cell::Text("a:9090".to_owned()));
    assert_eq!(
        table.rows[0][3],
        Cell::Text("2023-11-14T22:13:20.500Z".to_owned())
    );
    assert_eq!(table.rows[0][4], Cell::Number("1".to_owned()));
    assert_eq!(table.rows[1][4], Cell::Number("0".to_owned()));
}

#[test]
fn a_scalar_a_string_and_a_list_have_one_column() {
    let table = samples(r#"{"resultType":"scalar","result":[1700000000,"1"]}"#);
    assert_eq!(table.columns, ["time", "value"]);
    assert_eq!(table.rows[0][1], Cell::Number("1".to_owned()));
    let table = samples(r#"{"resultType":"string","result":[1700000000,"hello"]}"#);
    assert_eq!(table.rows[0][1], Cell::Text("hello".to_owned()));
    let table = samples(r#"{"resultType":"scalar","result":[1700000000,"NaN"]}"#);
    assert_eq!(
        table.rows[0],
        [
            Cell::Text("2023-11-14T22:13:20Z".to_owned()),
            Cell::Text("NaN".to_owned())
        ]
    );
    let data = serde_json::json!(["a", "b"]);
    let grid = rest(&data, None);
    assert_eq!(grid.columns, ["value"]);
    assert_eq!(grid.rows.count(), 2);
}

#[test]
fn a_list_of_objects_is_one_row_per_object_with_flat_names() {
    let data: serde_json::Value = serde_json::from_str(
        r#"{"activeTargets":[
            {"discoveredLabels":{"__address__":"a"},"labels":{"job":"node","instance":"a:9090"},"scrapePool":"pool","lastScrape":"2024-01-01T00:00:00Z"}
        ]}"#,
    )
    .unwrap();
    let grid = rest(&data, None);
    assert_eq!(
        grid.columns,
        [
            "discoveredLabels.__address__",
            "labels.instance",
            "labels.job",
            "lastScrape",
            "scrapePool"
        ]
    );
    let item = item_of("/api/v1/targets?state=any&name=node%2Fa%3A9090").unwrap();
    assert_eq!(rest(&data, Some((item.0, &item.1))).rows.count(), 1);
    assert_eq!(rest(&data, Some((item.0, "node/a:9090-2"))).rows.count(), 0);
    let mut mixed = data.clone();
    mixed["droppedTargets"] = serde_json::json!([{"discoveredLabels": {"__address__": "dropped"}}]);
    let grid = table(rest(&mixed, Some((item.0, &item.1))));
    assert_eq!(grid.rows.len(), 1);
    assert!(grid.columns.iter().any(|name| name == "labels.job"));
    assert_eq!(rest(&data, Some((item.0, "other"))).rows.count(), 0);
}

#[test]
fn a_list_of_objects_keeps_its_sibling_fields() {
    let data = serde_json::json!({"items": [{"name": "a"}, {"name": "b"}], "count": 2});
    let grid = table(rest(&data, None));
    assert_eq!(grid.columns, ["count", "items.name"]);
    assert_eq!(
        grid.rows,
        [
            [Cell::Number("2".to_owned()), Cell::Text("a".to_owned())],
            [Cell::Number("2".to_owned()), Cell::Text("b".to_owned())],
        ]
    );
}

#[test]
fn rest_keeps_literal_dots_separate_from_nested_fields() {
    let data = serde_json::json!({
        "labels": {"name": "nested"},
        "labels.name": "literal dot",
        r"labels\.name": "literal backslash",
    });
    let grid = table(rest(&data, None));
    assert_eq!(
        grid.columns,
        ["labels.name", r"labels\.name", r"labels\\\.name"]
    );
    assert_eq!(
        grid.rows,
        [[
            Cell::Text("nested".to_owned()),
            Cell::Text("literal dot".to_owned()),
            Cell::Text("literal backslash".to_owned()),
        ]]
    );
}

#[test]
fn nested_objects_and_mixed_lists_keep_all_values() {
    let data = serde_json::json!({
        "page": {"name": "x", "data": {"items": [{"id": 1}]}},
        "items": [{"id": 2}, 3, null],
    });
    let grid = table(rest(&data, None));
    assert_eq!(grid.columns, ["items", "page.data", "page.name"]);
    assert_eq!(
        grid.rows,
        [vec![
            Cell::Text(r#"[{"id":2},3,null]"#.to_owned()),
            Cell::Text(r#"{"items":[{"id":1}]}"#.to_owned()),
            Cell::Text("x".to_owned()),
        ]]
    );

    let data = serde_json::json!([{"id": 2}, 3, null]);
    let grid = table(rest(&data, None));
    assert_eq!(grid.columns, ["value"]);
    assert_eq!(
        grid.rows,
        [
            [Cell::Text(r#"{"id":2}"#.to_owned())],
            [Cell::Number("3".to_owned())],
            [Cell::Null],
        ]
    );
}

#[test]
fn rest_column_scan_stops_on_cancellation() {
    let data =
        serde_json::json!({"count": 64, "items": vec![serde_json::json!({"name": "x"}); 64]});
    let checks = std::cell::Cell::new(0);
    let checked = rest_grid(&data, None, || {
        let count = checks.get() + 1;
        checks.set(count);
        if count == 8 {
            return Err(ExecError::with_kind(ErrorKind::Canceled, "Canceled."));
        }
        Ok(())
    });
    assert_eq!(checked.err().unwrap().kind, ErrorKind::Canceled);
    assert_eq!(checks.get(), 8);
}

#[test]
fn a_list_of_groups_gives_one_row_per_rule() {
    let data: serde_json::Value = serde_json::from_str(
        r#"{"groups":[{"name":"g","rules":[{"name":"job:up:sum","type":"recording","query":"sum(up)"},{"name":"Down","type":"alerting","alerts":[]}]}]}"#,
    )
    .unwrap();
    let table = table(rest(&data, None));
    assert_eq!(table.rows.len(), 2, "one row per rule, none for the group");
    assert!(table.columns.iter().any(|column| column == "name"));
    assert!(table.columns.iter().any(|column| column == "rules.name"));
    assert!(table.columns.iter().any(|column| column == "rules.type"));
    let column_of = |name: &str| {
        table
            .columns
            .iter()
            .position(|column| column == name)
            .unwrap()
    };
    let (rule_name, rule_type, group) = (
        column_of("rules.name"),
        column_of("rules.type"),
        column_of("name"),
    );
    let rule = table
        .rows
        .iter()
        .find(|row| row[rule_name] == Cell::Text("Down".to_owned()))
        .unwrap();
    assert_eq!(rule[rule_type], Cell::Text("alerting".to_owned()));
    assert_eq!(
        rule[group],
        Cell::Text("g".to_owned()),
        "each rule keeps the fields of its group"
    );
}

#[test]
fn a_duplicate_rule_name_selects_only_the_matching_group() {
    let data = serde_json::json!({"groups": [
        {"name": "first", "file": "first.yml", "rules": [{"name": "test/down"}]},
        {"name": "second", "file": "second.yml", "rules": [{"name": "test/down"}]},
        {"name": "third", "file": "third.yml", "rules": [{"name": "test/down-2"}]},
        {"name": "fourth", "file": "fourth.yml", "rules": [{"name": "test/down-3"}]},
        {"name": "fifth", "file": "fifth.yml", "rules": [{"name": "test/down"}]}
    ]});
    for (item, group, name) in [
        ("test/down-2", "second", "test/down"),
        ("test/down-2-2", "third", "test/down-2"),
        ("test/down-3", "fourth", "test/down-3"),
        ("test/down-4", "fifth", "test/down"),
    ] {
        let grid = table(rest(&data, Some((List::Rules, item))));
        assert_eq!(grid.rows.len(), 1);
        for (column, value) in [
            ("name", group.to_owned()),
            ("file", format!("{group}.yml")),
            ("rules.name", name.to_owned()),
        ] {
            let index = grid.columns.iter().position(|name| name == column).unwrap();
            assert_eq!(grid.rows[0][index], Cell::Text(value));
        }
    }
    assert_eq!(
        rest(&data, Some((List::Rules, "test/down-9"))).rows.count(),
        0
    );
}

#[tokio::test]
async fn an_expression_sends_a_query_and_shows_its_samples() {
    let server = server(|method, path, body| {
        assert_eq!((method, path), ("POST", "/api/v1/query"));
        assert_eq!(body, "query=up");
        vector()
    });
    let mut session = session(&server).await;
    let (columns, rows) = run(&mut session, "up").await;
    assert_eq!(columns, ["__name__", "instance", "job", "time", "value"]);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0][1].as_deref(), Some("localhost:9090"));
    assert_eq!(rows[1][4].as_deref(), Some("0"));
}

#[tokio::test]
async fn a_window_sends_a_range_query_with_its_start_end_and_step() {
    let server = server(|method, path, body| {
        assert_eq!((method, path), ("POST", "/api/v1/query_range"));
        assert!(
            body.starts_with("query=sum%20by%20%28job%29%20%28rate%5B5m%5D%29&start=20"),
            "{body}"
        );
        assert!(body.contains("&end=20"), "{body}");
        assert!(body.ends_with("&step=1m"), "{body}");
        success(r#"{"resultType":"matrix","result":[]}"#)
    });
    let mut session = session(&server).await;
    let (columns, rows) = run(&mut session, "sum by (job) (rate[5m]) OVER 1h STEP 1m").await;
    assert_eq!(columns, ["__name__", "time", "value"]);
    assert!(rows.is_empty());
}

#[tokio::test]
async fn an_at_clause_sends_the_time_in_rfc_3339() {
    let server = server(|_, path, body| {
        assert_eq!(path, "/api/v1/query");
        assert!(
            body.contains("query=up&time=2023-11-14T22%3A13%3A20Z"),
            "{body}"
        );
        vector()
    });
    let mut session = session(&server).await;
    run(&mut session, "up AT 1700000000").await;
    for text in ["up AT soon", "up AT 1e20", "up OVER 0..1e20"] {
        let error = session.run(text, new_sink(10).0).await.unwrap_err();
        assert_eq!(error.kind, ErrorKind::Syntax, "{text}");
    }
    assert_eq!(server.requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn a_request_shows_its_answer_as_a_table_or_as_one_row() {
    let server = server(|method, path, _| {
        assert_eq!((method, path), ("GET", "/api/v1/labels"));
        success(r#"["__name__","job"]"#)
    });
    let mut session = session(&server).await;
    let (columns, rows) = run(&mut session, "GET /api/v1/labels").await;
    assert_eq!(columns, ["value"]);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1][0].as_deref(), Some("job"));
}

#[tokio::test]
async fn a_post_request_sends_form_fields_and_accepts_a_leading_comment() {
    let server = server(|method, path, body| {
        assert_eq!((method, path), ("POST", "/api/v1/query"));
        assert_eq!(body, "query=up%20%2B%201");
        vector()
    });
    let mut session = session(&server).await;
    let (_, rows) = run(
        &mut session,
        "# Read the metric\nPOST /api/v1/query\n{\"query\": \"up + 1\"}",
    )
    .await;
    assert_eq!(rows.len(), 2);
    assert!(
        server.requests.lock().unwrap()[1]
            .contains("content-type: application/x-www-form-urlencoded")
    );
}

#[tokio::test]
async fn a_request_keeps_non_form_json_and_displays_a_plain_answer() {
    let server = server(|method, path, body| {
        assert_eq!((method, path), ("POST", "/other"));
        assert_eq!(body, r#"{"nested":{"value":1}}"#);
        (200, b"plain text".to_vec())
    });
    let mut session = session(&server).await;
    let (columns, rows) = run(&mut session, "POST /other\n{\"nested\": {\"value\": 1}}").await;
    assert_eq!(columns, ["response"]);
    assert_eq!(rows, [vec![Some("plain text".to_owned())]]);
}

#[test]
fn histograms_and_labels_named_time_and_value_keep_their_cells() {
    let table = samples(
        r#"{"resultType":"vector","result":[
        {"metric":{"__name__":"h","time":"label t","value":"label v"},
         "histogram":[2,{"count":"2","sum":"3","buckets":[[0,"1","2","2"]]}]}
    ]}"#,
    );
    assert_eq!(
        table.columns,
        ["__name__", "time", "value", "time", "value"]
    );
    let row = &table.rows[0];
    assert_eq!(row.len(), table.columns.len());
    assert_eq!(row[1], Cell::Text("label t".to_owned()));
    assert_eq!(row[2], Cell::Text("label v".to_owned()));
    assert_eq!(row[3], Cell::Text("1970-01-01T00:00:02Z".to_owned()));
    assert!(matches!(&row[4], Cell::Text(text) if text.contains(r#""count":"2""#)));

    let table = samples(
        r#"{"resultType":"matrix","result":[
        {"metric":{"__name__":"h"},"values":[[1,"1"],[3,"3"]],
         "histograms":[[2,{"count":"2"}]]},
        {"metric":{"__name__":"only_histograms"},"histograms":[[1,{"count":"1"}]]}
    ]}"#,
    );
    assert_eq!(table.rows.len(), 4);
    assert_eq!(table.rows[0][2], Cell::Number("1".to_owned()));
    assert_eq!(table.rows[1][2], Cell::Text(r#"{"count":"2"}"#.to_owned()));
    assert_eq!(table.rows[2][2], Cell::Number("3".to_owned()));
    assert_eq!(table.rows[3][2], Cell::Text(r#"{"count":"1"}"#.to_owned()));
}

#[test]
fn a_range_result_hints_a_line_chart_and_an_instant_result_hints_bars() {
    let hint = |data: &str| query(&serde_json::from_str(data).unwrap()).unwrap().chart;
    let matrix = hint(
        r#"{"resultType":"matrix","result":[
        {"metric":{"__name__":"up","job":"api"},"values":[[1,"1"],[2,"0"]]}
    ]}"#,
    );
    assert_eq!(
        matrix,
        Some(ChartHint::Series {
            time: 2,
            value: 3,
            labels: vec![0, 1],
            instant: false,
        })
    );
    assert!(matrix.unwrap().opens_chart());
    let vector = hint(
        r#"{"resultType":"vector","result":[
        {"metric":{"job":"api"},"value":[1,"1"]}
    ]}"#,
    )
    .unwrap();
    assert!(!vector.opens_chart());
    let scalar = hint(r#"{"resultType":"scalar","result":[1,"2"]}"#).unwrap();
    assert!(!scalar.opens_chart());
}

#[tokio::test]
async fn a_result_stops_at_the_sink_row_cap() {
    let server = server(|_, _, _| vector());
    let mut session = session(&server).await;
    for text in ["up", "GET /api/v1/query?query=up"] {
        let (sink, mut inbox) = new_sink(1);
        let end = session.run(text, sink).await.unwrap();
        assert_eq!(end.limit, sqln_core::sink::ReadLimit::RowCap);
        assert_eq!(received(&mut inbox).1.len(), 1);
    }
}

#[tokio::test]
async fn the_credentials_go_in_the_authorization_header() {
    let server = server(|_, _, _| success("[]"));
    connector(&server, "ann:secret@").connect().await.unwrap();
    let uri = format!("prometheus://:token@127.0.0.1:{}?auth=bearer", server.port);
    PrometheusConnector::new(parse_uri(&uri).unwrap())
        .connect()
        .await
        .unwrap();
    let uri = format!(
        "prometheus://:Custom%20x@127.0.0.1:{}?auth=header&header=X-Scope-OrgID%3A%20team",
        server.port
    );
    PrometheusConnector::new(parse_uri(&uri).unwrap())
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
                br#"{"status":"error","errorType":"unauthorized","error":"Unauthorized"}"#.to_vec(),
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
    assert_eq!(error.message, text::PROMETHEUS_REFUSED);
}

#[tokio::test]
async fn a_server_that_is_not_prometheus_is_refused() {
    let server = HttpServer::start(|_| (200, br#"{"name":"other"}"#.to_vec()), Duration::ZERO);
    let error = connector(&server, "").connect().await.err().unwrap();
    assert_eq!(error.message, text::PROMETHEUS_NOT_SERVER);
    // An account without the right to read the version connects with a note.
    let server = HttpServer::start(|_| (403, b"forbidden".to_vec()), Duration::ZERO);
    let mut session = connector(&server, "").connect().await.unwrap();
    let (sink, mut inbox) = new_sink(10);
    assert_eq!(
        session.run("1", sink).await.unwrap_err().kind,
        ErrorKind::Permission
    );
    let (_, _, notices) = received(&mut inbox);
    assert_eq!(notices, [text::PROMETHEUS_NO_VERSION]);
}

#[tokio::test]
async fn an_error_of_the_server_gives_its_type_reason_and_kind() {
    let bad = server(|_, _, _| {
        (
            400,
            br#"{"status":"error","errorType":"bad_data","error":"parse error at char 3: unexpected \")\""}"#
                .to_vec(),
        )
    });
    let mut bad_session = session(&bad).await;
    let error = bad_session.run("up)", new_sink(10).0).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Syntax);
    assert!(
        error.message.contains("unexpected \")\""),
        "{}",
        error.message
    );
    let server = server(|_, _, _| {
        (
            504,
            br#"{"status":"error","errorType":"timeout","error":"query timed out"}"#.to_vec(),
        )
    });
    let mut timed_out = session(&server).await;
    let error = timed_out.run("up", new_sink(10).0).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Timeout);
    assert_eq!(error.message, "query timed out");
}

#[tokio::test]
async fn a_rest_error_envelope_is_an_error_even_with_http_200() {
    let server = server(|_, _, _| {
        (
            200,
            br#"{"status":"error","errorType":"bad_data","error":"Invalid selector."}"#.to_vec(),
        )
    });
    let mut session = session(&server).await;
    let error = session
        .run("GET /api/v1/query?query=up", new_sink(10).0)
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Syntax);
    assert_eq!(error.message, "Invalid selector.");
}

#[tokio::test]
async fn a_head_request_reports_http_errors_without_rows() {
    let server = server(|method, path, _| {
        assert_eq!(method, "HEAD");
        let status = match path {
            "/api/v1/status/flags" => 200,
            "/api/v1/status/config" => 403,
            _ => panic!("Unexpected path: {path}"),
        };
        (status, Vec::new())
    });
    let mut session = session(&server).await;
    let (columns, rows) = run(&mut session, "HEAD /api/v1/status/flags").await;
    assert_eq!(columns, ["response"]);
    assert_eq!(rows, [vec![Some("HTTP 200".to_owned())]]);

    let (sink, mut inbox) = new_sink(10);
    let error = session
        .run("HEAD /api/v1/status/config", sink)
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Permission);
    let (columns, rows, _) = received(&mut inbox);
    assert!(columns.is_empty() && rows.is_empty());
}

#[tokio::test]
async fn a_read_only_session_refuses_a_write_before_the_server() {
    let server = server(|_, _, _| panic!("a read-only session sends no write"));
    let mut session = session(&server).await;
    session
        .apply_context(&SessionContext {
            read_only: true,
            ..SessionContext::default()
        })
        .await
        .unwrap();
    let error = session
        .run("POST /api/v1/admin/snapshot", new_sink(10).0)
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Permission);
    assert_eq!(error.message, text::PROMETHEUS_READ_ONLY);
}

#[tokio::test]
async fn parameters_and_transactions_are_refused() {
    let server = server(|_, _, _| vector());
    let mut session = session(&server).await;
    let parameter = Parameter {
        name: "p".to_owned(),
        kind: Kind::Number,
        value: "1".to_owned(),
    };
    let error = session
        .run_parameters("up", &[parameter], new_sink(10).0)
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Unsupported);
    let error = session
        .control(sqln_session::connector::TransactionCommand::Begin)
        .await
        .unwrap_err();
    assert_eq!(error.message, text::PROMETHEUS_NO_TRANSACTIONS);
}

#[tokio::test]
async fn the_catalog_lists_metrics_targets_rules_alerts_and_labels() {
    let server = server(|_, path, _| match path {
        "/api/v1/label/__name__/values" => success(r#"["up","http_requests_total"]"#),
        "/api/v1/targets?state=any" => success(
            r#"{"activeTargets":[
                {"labels":{"job":"node","instance":"a:9090"}},
                {"labels":{"job":"node","instance":"a:9090"}},
                {"labels":{"job":"other","instance":"b:9090"}}
            ]}"#,
        ),
        "/api/v1/rules" => success(
            r#"{"groups":[{"rules":[{"name":"job:up:sum","type":"recording"},{"name":"Down","type":"alerting"}]}]}"#,
        ),
        "/api/v1/alerts" => success(
            r#"{"alerts":[{"labels":{"alertname":"Down","instance":"b:9090"}},{"labels":{"alertname":"Down","instance":"c:9090"}}]}"#,
        ),
        "/api/v1/labels" => success(r#"["job","instance"]"#),
        other => panic!("unexpected path {other}"),
    });
    let mut session = session(&server).await;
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
        names("metrics"),
        [
            ("up", RelationKind::Table),
            ("http_requests_total", RelationKind::Table)
        ]
    );
    assert_eq!(
        names("targets"),
        [
            ("node/a:9090", RelationKind::View),
            ("node/a:9090-2", RelationKind::View),
            ("other/b:9090", RelationKind::View)
        ]
    );
    assert_eq!(
        names("rules"),
        [
            ("job:up:sum", RelationKind::Table),
            ("Down", RelationKind::View)
        ]
    );
    assert_eq!(
        names("alerts"),
        [
            ("Down/b:9090", RelationKind::View),
            ("Down/c:9090", RelationKind::View)
        ]
    );
    assert_eq!(
        names("labels"),
        [
            ("job", RelationKind::View),
            ("instance", RelationKind::View)
        ]
    );
    assert_eq!(
        session.read_schema_names().await.unwrap(),
        ["metrics", "targets", "rules", "alerts", "labels"]
    );
}

#[tokio::test]
async fn the_columns_of_a_metric_are_its_labels_and_its_metadata() {
    let server = server(|_, path, _| match path {
        "/api/v1/labels?match[]=%7B__name__%3D%22http.request.duration%22%7D" => {
            success(r#"["code","handler"]"#)
        }
        "/api/v1/metadata?metric=http.request.duration" => success(
            r#"{"http.request.duration":[{"type":"counter","help":"HTTP requests.","unit":"requests"}]}"#,
        ),
        "/api/v1/targets?state=any" => success(
            r#"{"activeTargets":[{"labels":{"job":"node","instance":"a:9090"},"health":"up"},{"labels":{"job":"x","instance":"y:1"}}]}"#,
        ),
        other => panic!("unexpected path {other}"),
    });
    let mut session = session(&server).await;
    let (columns, notes) = session
        .read_noted_columns("metrics", "http.request.duration")
        .await
        .unwrap();
    assert_eq!(
        columns,
        [
            "code",
            "handler",
            "metadata.type",
            "metadata.help",
            "metadata.unit"
        ]
    );
    assert_eq!(
        notes
            .iter()
            .map(|note| note.detail.as_str())
            .collect::<Vec<_>>(),
        ["label", "label", "counter", "HTTP requests.", "requests"]
    );
    let (columns, notes) = session
        .read_noted_columns("targets", "node/a:9090")
        .await
        .unwrap();
    assert!(columns.iter().any(|column| column == "health"));
    assert!(notes.iter().any(|note| note.detail == "up"));
    let error = session
        .read_noted_columns("targets", "nope")
        .await
        .unwrap_err();
    assert_eq!(error.message, text::PROMETHEUS_ITEM_NOT_FOUND);
}

#[tokio::test]
async fn a_small_body_can_exceed_the_memory_limit_when_decoded() {
    let limit = 16 * 1024;
    let payload = format!("[{}null]", "null,".repeat(2000));
    let answer = success(&payload);
    assert!(answer.1.len() < limit);
    let server = server(move |_, _, _| answer.clone());
    let mut session = session(&server).await;
    for statement in ["GET /api/v1/labels", "up"] {
        let (sink, mut inbox) = sink_with_limit(1, limit);
        let error = session.run(statement, sink).await.unwrap_err();
        assert_eq!(error.kind, ErrorKind::Resource);
        assert_eq!(error.message, text::PROMETHEUS_TOO_LARGE);
        assert!(inbox.try_recv().is_err());
    }
}

#[tokio::test]
async fn both_request_forms_send_warnings_and_infos_with_their_levels() {
    let server = server(|_, _, _| {
        (200, br#"{"status":"success","data":{"resultType":"scalar","result":[1700000000,"1"]},"warnings":["Partial data."],"infos":["The step changed."]}"#.to_vec())
    });
    let mut session = session(&server).await;
    for statement in ["GET /api/v1/query?query=up", "up"] {
        let (sink, mut inbox) = new_sink(10);
        session.run(statement, sink).await.unwrap();
        let mut notices = Vec::new();
        let mut rows = 0;
        while let Ok(event) = inbox.try_recv() {
            match event {
                SinkEvent::Notice { level, text, .. } => notices.push((level, text)),
                SinkEvent::Rows { rows: batch, .. } => rows += batch.len(),
                _ => {}
            }
        }
        assert_eq!(rows, 1);
        assert_eq!(
            notices,
            [
                (MessageLevel::Warning, "Partial data.".to_owned()),
                (MessageLevel::Info, "The step changed.".to_owned()),
            ]
        );
    }
}

#[tokio::test]
async fn a_stop_closes_the_request() {
    let server = HttpServer::start(
        |_| (200, BUILD_INFO.as_bytes().to_vec()),
        Duration::from_secs(3),
    );
    let mut session = connector(&server, "").connect().await.unwrap();
    let canceller = session.canceller();
    let run = tokio::spawn(async move {
        let result = session.run("up", new_sink(10).0).await;
        (session, result)
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    canceller.cancel().await.unwrap();
    let (_, result) = run.await.unwrap();
    let error = result.expect_err("a stopped request fails");
    assert_eq!(error.kind, ErrorKind::Canceled);
    assert_eq!(error.message, text::PROMETHEUS_CANCEL_CLOSED);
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
    assert_eq!(error.message, text::PROMETHEUS_CANCEL_CLOSED);
}

/// Answers the catalog with `rules` for the rules and empty lists for the rest.
fn catalog_server(rules: Answer) -> HttpServer {
    server(move |_, path, _| match path {
        "/api/v1/label/__name__/values" | "/api/v1/labels" => success("[]"),
        "/api/v1/targets?state=any" => success(r#"{"activeTargets":[]}"#),
        "/api/v1/alerts" => success(r#"{"alerts":[]}"#),
        "/api/v1/rules" => rules.clone(),
        other => panic!("unexpected path {other}"),
    })
}

#[tokio::test]
async fn a_busy_server_fails_the_read_of_the_catalog() {
    let busy = br#"{"status":"error","errorType":"unavailable","error":"busy"}"#;
    let server = catalog_server((503, busy.to_vec()));
    let mut session = session(&server).await;
    let error = session
        .read_catalog()
        .await
        .expect_err("a busy server fails");
    assert_eq!(error.kind, ErrorKind::Resource);
}

#[tokio::test]
async fn a_refused_list_stays_empty_in_the_catalog() {
    let refused = br#"{"status":"error","errorType":"forbidden","error":"no"}"#;
    let server = catalog_server((403, refused.to_vec()));
    let mut session = session(&server).await;
    session
        .read_catalog()
        .await
        .expect("a refused list stays empty");
}

#[tokio::test]
async fn a_stop_before_the_start_sends_no_request() {
    let server = server(|_, _, _| panic!("a stopped statement sends no request"));
    let session = session(&server).await;
    let mut session = session;
    sqln_testkit::stop::refuse_stopped(session.as_mut(), "up", &[]).await;
    sqln_testkit::stop::refuse_stopped(session.as_mut(), "GET /api/v1/labels", &[]).await;
    assert_eq!(server.requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_cancel_without_a_request_does_nothing() {
    let server = server(|_, _, _| success("[]"));
    let session = session(&server).await;
    session.canceller().cancel().await.unwrap();
}
