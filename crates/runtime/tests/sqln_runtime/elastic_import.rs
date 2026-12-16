//! The import of a file into an Elasticsearch index: one `_bulk` request for each batch,
//! and the documents that the server refuses one by one.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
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
        conflict: Default::default(),
    };
    ImportJob {
        path: path.to_owned(),
        read: ReadOptions::default(),
        columns,
        target,
        create: None,
        mode,
        batch: 100,
        error_limit: 1000,
        log: log_path(path, "2026-11-28-1200"),
        progress: Arc::new(ImportProgress::default()),
    }
}

/// Runs an import and returns its end and its message.
fn import(server: &HttpServer, job: ImportJob) -> (ExecutionEnd, Option<String>) {
    import_until(server, job, None)
}

/// The state of a `_bulk` request that waits for the stop of the import.
#[derive(Default)]
struct Gate {
    arrived: AtomicBool,
    stopped: AtomicBool,
}

/// Runs an import. With a gate, it stops the import when the request arrives.
fn import_until(
    server: &HttpServer,
    job: ImportJob,
    gate: Option<&Gate>,
) -> (ExecutionEnd, Option<String>) {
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
        if let Some(gate) = gate
            && gate.arrived.load(Ordering::Relaxed)
            && !gate.stopped.load(Ordering::Relaxed)
        {
            manager.stop(console);
            gate.stopped.store(true, Ordering::Relaxed);
        }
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
    assert!(bulks[0].contains("{\"create\":{\"_id\":\"2\"}}\n{\"name\":\"Bob\",\"age\":\"old\"}"));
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
    assert_eq!(
        message,
        "The batch of lines 2 to 4 failed: Line 3: document_parsing_exception: bad age"
    );
    // The server saved the other documents of the batch.
    assert_eq!(progress.rows(), 2);
}

#[test]
fn the_batch_mode_stops_at_a_refusal_outside_the_batch() {
    // Regression: a refusal at a place without a row of the batch did not stop the import.
    let (end, message) = import_with_outside_refusal("elastic-import-outside", ImportMode::ByBatch);
    assert_eq!(end, ExecutionEnd::Failed);
    assert_eq!(
        message.unwrap(),
        "The batch of lines 2 to 4 failed: bad_place: no row"
    );
}

#[test]
fn the_log_mode_stops_at_a_refusal_outside_the_batch() {
    // Regression: the log mode dropped a refusal that names no line of the batch.
    let (end, message) =
        import_with_outside_refusal("elastic-import-outside-log", ImportMode::LogErrors);
    assert_eq!(end, ExecutionEnd::Failed);
    assert_eq!(
        message.unwrap(),
        "The batch of lines 2 to 4 failed: bad_place: no row"
    );
}

/// Imports a file through a server whose answer has one refusal more than the batch.
fn import_with_outside_refusal(name: &str, mode: ImportMode) -> (ExecutionEnd, Option<String>) {
    let server = HttpServer::start(
        |request| {
            if request_line(request) == ("GET", "/") {
                return (200, br#"{"version":{"number":"9.2.0"}}"#.to_vec());
            }
            let count = body(request).lines().count() / 2;
            let mut items = vec![r#"{"index":{"status":201}}"#; count];
            items
                .push(r#"{"index":{"status":400,"error":{"type":"bad_place","reason":"no row"}}}"#);
            let answer = format!("{{\"errors\":true,\"items\":[{}]}}", items.join(","));
            (200, answer.into_bytes())
        },
        Duration::ZERO,
    );
    let path = file(name);
    import(&server, job(&path, mode))
}

fn bulks(server: &HttpServer) -> usize {
    let requests = server.requests.lock().unwrap();
    requests
        .iter()
        .filter(|request| request_line(request).1 == "/people/_bulk")
        .count()
}

#[test]
fn a_failed_request_stops_the_import_and_does_not_go_again() {
    for (mode, name) in [
        (ImportMode::LogErrors, "elastic-import-504-log"),
        (ImportMode::ByBatch, "elastic-import-504-batch"),
    ] {
        let server = HttpServer::start(
            |request| match request_line(request) {
                ("GET", "/") => (200, br#"{"version":{"number":"9.2.0"}}"#.to_vec()),
                _ => (504, b"gateway timeout".to_vec()),
            },
            Duration::ZERO,
        );
        let job = job(&file(name), mode);
        let progress = job.progress.clone();
        let (end, message) = import(&server, job);
        assert_eq!(end, ExecutionEnd::Failed);
        let message = message.unwrap();
        assert!(message.contains("504"), "{message}");
        assert!(
            message.ends_with("The server can have saved some documents of lines 2 to 4."),
            "{message}"
        );
        assert_eq!(bulks(&server), 1);
        assert_eq!((progress.rows(), progress.errors()), (0, 0));
    }
}

#[test]
fn a_stop_during_a_request_tells_that_its_documents_have_an_unknown_state() {
    let gate = Arc::new(Gate::default());
    let held = gate.clone();
    let server = HttpServer::start(
        move |request| match request_line(request) {
            ("GET", "/") => (200, br#"{"version":{"number":"9.2.0"}}"#.to_vec()),
            ("GET", _) => (200, br#"{"nodes":{}}"#.to_vec()),
            _ => {
                held.arrived.store(true, Ordering::Relaxed);
                let deadline = Instant::now() + Duration::from_secs(10);
                while !held.stopped.load(Ordering::Relaxed) && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(1));
                }
                // The task reads the stop before the answer.
                std::thread::sleep(Duration::from_millis(300));
                (500, b"stopped".to_vec())
            }
        },
        Duration::ZERO,
    );
    let job = job(&file("elastic-import-stop"), ImportMode::ByBatch);
    let (end, message) = import_until(&server, job, Some(&gate));
    assert_eq!(end, ExecutionEnd::Stopped);
    assert_eq!(
        message.as_deref(),
        Some("The server can have saved some documents of lines 2 to 4.")
    );
    assert_eq!(bulks(&server), 1);
}

#[test]
fn a_file_with_new_columns_stops_before_the_first_request() {
    let server = server();
    let path = file("elastic-import-columns");
    let job = job(&path, ImportMode::LogErrors);
    std::fs::write(&path, "id,age,name\n1,30,Ann\n").unwrap();
    let (end, message) = import(&server, job);
    assert_eq!(end, ExecutionEnd::Failed);
    assert_eq!(
        message.as_deref(),
        Some(sqln_core::text::IMPORT_COLUMNS_CHANGED)
    );
    assert_eq!(bulks(&server), 0);
}
