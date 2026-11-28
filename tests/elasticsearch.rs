// An Elasticsearch console in the application, against a fake REST API. The connector
// tests are in `sqln-elasticsearch`.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crossterm::event::{Event, KeyCode};
use sqln::app::{App, Options};
use sqln::clipboard::MemoryClipboard;
use sqln::connection::{Definition, Source};
use sqln::connector::target::parse_uri;
use sqln::editor::KeyboardMode;
use sqln::ui::theme::Theme;
use sqln_testkit::http::{HttpServer, body, request_line};
use sqln_testkit::{ctrl, key};

/// Answers the version, the catalog, a count, and SQL.
fn server() -> HttpServer {
    HttpServer::start(
        |request| {
            let (method, path) = request_line(request);
            let answer: &[u8] = match (method, path.split('?').next().unwrap_or("")) {
                ("GET", "/") => br#"{"version":{"number":"9.2.0"}}"#,
                ("GET", "/_cat/indices") => br#"[{"index":"orders"}]"#,
                ("GET", "/_cat/aliases") => b"[]",
                ("GET", "/_data_stream") => br#"{"data_streams":[]}"#,
                ("GET", "/orders/_count") => br#"{"count":42,"_shards":{"total":1}}"#,
                ("POST", "/_sql") if body(request).contains("SELECT") => {
                    br#"{"columns":[{"name":"status","type":"keyword"}],"rows":[["PAID"]]}"#
                }
                _ => br#"{"acknowledged":true}"#,
            };
            (200, answer.to_vec())
        },
        Duration::ZERO,
    )
}

fn app(server: &HttpServer) -> App {
    let target = parse_uri(&format!("elasticsearch://127.0.0.1:{}", server.port)).unwrap();
    let options = Options {
        keyboard: KeyboardMode::Conventional,
        connections: vec![Definition::new("search", Source::Network(target))],
        ..Options::default()
    };
    App::new(
        options,
        Rc::new(RefCell::new(MemoryClipboard::default())),
        Theme::plain(),
    )
}

fn wait(app: &mut App, test: impl Fn(&App) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !test(app) {
        app.drain_events();
        assert!(
            Instant::now() < deadline,
            "the expected state did not appear"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_console_runs_a_request_and_a_sql_statement_in_one_script() {
    let server = server();
    let mut app = app(&server);
    app.on_event(Event::Paste(
        "GET /orders/_count\nSELECT status FROM orders;".to_owned(),
    ));
    app.on_event(Event::Key(ctrl('a')));
    app.on_event(Event::Key(key(KeyCode::F(5))));
    wait(&mut app, |app| {
        !app.console().is_busy() && app.console().results.len() == 2
    });
    let results = &app.console().results;
    assert_eq!(results[0].table.columns, ["count"]);
    assert_eq!(results[0].table.rows[0].text(0).as_deref(), Some("42"));
    assert_eq!(results[1].table.columns, ["status"]);
    assert_eq!(results[1].table.rows[0].text(0).as_deref(), Some("PAID"));
    let requests = server.requests.lock().unwrap();
    assert!(
        requests
            .iter()
            .any(|request| request_line(request).1 == "/_sql?format=json"),
        "the SQL statement goes to the SQL endpoint"
    );
}

#[test]
fn the_parameters_panel_reads_only_the_sql_statements() {
    let server = server();
    let mut app = app(&server);
    app.on_event(Event::Paste(
        "GET /orders/_search\n{\"query\": {\"term\": {\"paid\":true}}}\nSELECT * FROM orders WHERE status = :status;"
            .to_owned(),
    ));
    wait(&mut app, |app| app.console().parameters.fields.len() == 1);
    assert!(app.console().results.is_empty());
}
