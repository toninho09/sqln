//! The import of a file into an Elasticsearch index: one `_bulk` request for each batch,
//! and the documents that the server refuses one by one.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sqln_connector::connector::elasticsearch::ElasticConnector;
use sqln_core::grid::Budget;
use sqln_exec::import::statement::{Target, TargetColumn};
use sqln_exec::import::{ImportJob, ImportMode, ImportProgress, ReadOptions, log_path};
use sqln_runtime::exec::{ExecEvent, ExecutionEnd, Manager, Settings};
use sqln_session::connector::target::parse_uri;
use sqln_sql::sql::Dialect;
use sqln_testkit::http::{HttpServer, body, request_line};
use sqln_testkit::temp_dir;

/// A server that refuses the document of each `bulk` line with `"age":"old"`.
fn server() -> HttpServer {
    HttpServer::start(
        |request| {
            if request_line(request) == ("GET", "/") {
                return (200, br#"{"version":{"number":"9.2.0"}}"#.to_vec());
            }
            let documents: Vec<&str> = body(request).lines().skip(1).step_by(2).collect();
            let items: Vec<String> = documents
                .iter()
                .map(|document| {
                    if document.contains("\"old\"") {
                        r#"{"index":{"status":400,"error":{"type":"document_parsing_exception","reason":"bad age"}}}"#.to_owned()
                    } else {
                        r#"{"index":{"status":201}}"#.to_owned()
                    }
                })
                .collect();
            let errors = documents
                .iter()
                .any(|document| document.contains("\"old\""));
            let answer = format!("{{\"errors\":{errors},\"items\":[{}]}}", items.join(","));
            (200, answer.into_bytes())
        },
        Duration::ZERO,
    )
}

fn file(name: &str) -> PathBuf {
    let path = temp_dir!(name).join("people.csv");
    std::fs::write(&path, "id,name,age\n1,Ann,30\n2,Bob,old\n3,Cid,40\n").unwrap();
    path
}

fn job(path: &Path, mode: ImportMode) -> ImportJob {
    let columns: Vec<String> = ["id", "name", "age"].map(str::to_owned).to_vec();
    let target = Target {
        table: "people".to_owned(),
        columns: [("_id", 0), ("name", 1), ("age", 2)]
            .map(|(name, source)| TargetColumn {
                name: name.to_owned(),
                binary: false,
                source,
            })
            .to_vec(),
        dialect: Dialect::Elasticsearch,
        base64: false,
    };
    ImportJob {
        path: path.to_owned(),
        read: ReadOptions::default(),
        columns,
        target,
        mode,
        batch: 100,
        error_limit: 1000,
        log: log_path(path, "2026-11-28-1200"),
        progress: Arc::new(ImportProgress::default()),
    }
}

/// Runs an import and returns its end and its message.
fn import(server: &HttpServer, job: ImportJob) -> (ExecutionEnd, Option<String>) {
    let target = parse_uri(&format!("elasticsearch://127.0.0.1:{}", server.port)).unwrap();
    let settings = Settings::default();
    let budget = Arc::new(Budget::new(settings.budget_bytes));
    let (mut manager, mut events) = Manager::new(budget).unwrap();
    let connection = manager.add_connection(Arc::new(ElasticConnector::new(target)), settings);
    let console = manager.open_console(connection).unwrap();
    let execution = manager.import(console, job);
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        assert!(Instant::now() < deadline, "no event arrived");
        match events.try_recv() {
            Ok(ExecEvent::ExecutionFinished {
                execution: id,
                end,
                message,
                ..
            }) if id == execution => return (end, message.map(|text| text.to_string())),
            Ok(_) => {}
            Err(_) => std::thread::sleep(Duration::from_millis(1)),
        }
    }
}

#[test]
fn the_log_mode_writes_the_refused_documents_without_a_second_request() {
    let server = server();
    let path = file("elastic-import-log");
    let job = job(&path, ImportMode::LogErrors);
    let (progress, log) = (job.progress.clone(), job.log.clone());
    let (end, message) = import(&server, job);
    assert_eq!(end, ExecutionEnd::Completed, "{message:?}");
    assert_eq!(progress.rows(), 2);
    assert_eq!(progress.errors(), 1);
    let logged = std::fs::read_to_string(log).unwrap();
    assert!(
        logged.starts_with("Line 3: document_parsing_exception: bad age"),
        "{logged}"
    );
    let requests = server.requests.lock().unwrap();
    let bulks: Vec<&String> = requests
        .iter()
        .filter(|request| request_line(request).1 == "/people/_bulk")
        .collect();
    assert_eq!(bulks.len(), 1);
    // The `_id` column gives the id of each document, and the other values go as text.
    assert!(bulks[0].contains("{\"index\":{\"_id\":\"2\"}}\n{\"name\":\"Bob\",\"age\":\"old\"}"));
}

#[test]
fn the_batch_mode_stops_at_the_refused_documents_with_their_lines() {
    let server = server();
    let path = file("elastic-import-batch");
    let job = job(&path, ImportMode::ByBatch);
    let progress = job.progress.clone();
    let (end, message) = import(&server, job);
    assert_eq!(end, ExecutionEnd::Failed);
    let message = message.unwrap();
    assert!(
        message.contains('3') && message.contains("bad age"),
        "{message}"
    );
    // The server saved the other documents of the batch.
    assert_eq!(progress.rows(), 2);
}
