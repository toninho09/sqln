//! Data files, local and on the network, that DuckDB opens as views.

use super::*;

#[test]
fn a_data_file_opens_as_a_view_with_the_name_of_the_file() {
    let folder = data_folder("views");
    let expected = [
        ("1".to_owned(), "x".to_owned()),
        ("2".to_owned(), "y".to_owned()),
    ];
    let files = [
        ("it's data.csv", "a,b\n1,x\n2,y\n", "it_s_data"),
        ("2024.tsv", "a\tb\n1\tx\n2\ty\n", "t_2024"),
        ("rows.json", r#"[{"a":1,"b":"x"},{"a":2,"b":"y"}]"#, "rows"),
        (
            "lines.NDJSON",
            "{\"a\":1,\"b\":\"x\"}\n{\"a\":2,\"b\":\"y\"}\n",
            "lines",
        ),
    ];
    for (name, content, view) in files {
        let path = folder.join(name);
        std::fs::write(&path, content).unwrap();
        assert_eq!(read_view(&path, view), expected, "{name}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), content, "{name}");
    }
    let parquet = folder.join("table.parquet");
    let mut h = Harness::memory();
    let copy = format!(
        "COPY (SELECT * FROM (VALUES (1, 'x'), (2, 'y')) AS t(a, b)) TO '{}' (FORMAT parquet)",
        parquet.display()
    );
    assert_eq!(h.run(&[&copy]).statuses, success(1));
    assert_eq!(read_view(&parquet, "\"table\""), expected);
}

fn refused_data_file(path: &Path) -> String {
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(DuckdbConnector::new(DuckdbTarget::new(path)).connect())
        .err()
        .expect("the file must not open")
        .message
}

#[test]
fn a_data_file_that_duckdb_cannot_read_alone_gives_the_reason() {
    let folder = data_folder("refused");
    let message = refused_data_file(&folder.join("none.csv"));
    assert!(message.contains("does not exist"), "{message}");
    assert!(message.contains("none.csv"), "{message}");
    // `a[1].csv` as a pattern reads `a1.csv`.
    std::fs::write(folder.join("a1.csv"), "a,b\n9,z\n").unwrap();
    let pattern = folder.join("a[1].csv");
    std::fs::write(&pattern, "a,b\n1,x\n").unwrap();
    let message = refused_data_file(&pattern);
    assert!(message.contains("as a pattern"), "{message}");
}

#[test]
fn a_read_only_data_file_refuses_a_change() {
    let path = data_folder("read-only").join("data.csv");
    std::fs::write(&path, "a,b\n1,x\n").unwrap();
    let mut target = DuckdbTarget::new(&path);
    target.read_only = true;
    let mut h = Harness::with_target(target, Settings::default());
    assert_eq!(h.run(&["SELECT a FROM data"]).statuses, success(1));
    let run = h.run(&["CREATE TABLE t(a INTEGER)"]);
    assert_ne!(run.statuses, success(1), "{:?}", run.statuses);
}

#[test]
fn a_file_of_another_format_opens_through_its_reader() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(env!("CARGO_CRATE_NAME"))
        .join("external-read");
    std::fs::create_dir_all(&folder).unwrap();
    let csv = folder.join("data.csv");
    std::fs::write(&csv, "a,b\n1,x\n2,y\n").unwrap();

    let mut h = Harness::open("external-read-db", Settings::default());
    let sql = format!("SELECT a, b FROM read_csv('{}') ORDER BY a", csv.display());
    let run = h.run(&[&sql]);
    assert_eq!(run.statuses, success(1));
    assert_eq!(run.columns, [["a", "b"]]);
    assert_eq!(run.rows.len(), 2);
    assert_eq!(run.rows[0].get(0).unwrap(), number("1"));
    assert_eq!(run.rows[0].get(1).unwrap(), Value::Text("x"));
}

// A data file on the network: the question of the extension, and the copy of the file.

fn settle(app: &mut App, done: impl Fn(&str) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        app.drain_events();
        let screen = screen(app);
        if done(&screen) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the application did not arrive: {screen}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// An application with one connection that needs a DuckDB extension to read its file.
/// The dialog of the extension is open.
fn url_app(url: &str, extension: Extension) -> App {
    use crate::common::mock::{Connect, MockConnector, RunHandler};
    use sqln::connector::StatementEnd;
    use sqln::sql::Dialect;

    let run: RunHandler = Arc::new(|_, sink| {
        Box::pin(async move {
            sink.finish().await;
            Ok(StatementEnd::default())
        })
    });
    let connector = MockConnector::new(Dialect::DuckDb, run);
    connector.when_connecting(Connect::NeedsExtension(extension, url.to_owned()));
    let options = Options {
        connector: Some(Arc::new(connector)),
        label: Some("files".to_owned()),
        ..Options::default()
    };
    let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
    let mut app = App::new(options, clipboard, Theme::plain());
    // The catalog loads when the user asks for it: the key of the refresh in the explorer.
    app.on_event(Event::Key(ctrl('w')));
    app.on_event(Event::Key(key(KeyCode::Char('h'))));
    app.on_event(Event::Key(key(KeyCode::Char('r'))));
    settle(&mut app, |screen| screen.contains("Network file"));
    app
}

/// Presses the option `index` of the open dialog. The first option has the focus.
fn choose(app: &mut App, index: usize) {
    for _ in 0..index {
        app.on_event(Event::Key(key(KeyCode::Tab)));
    }
    app.on_event(Event::Key(key(KeyCode::Enter)));
}

#[test]
fn a_missing_extension_opens_a_dialog_and_cancel_keeps_the_failure() {
    let mut app = url_app("https://example.test/a.csv", Extension::Httpfs);
    let shown = screen(&mut app);
    assert!(shown.contains("Network file"), "{shown}");
    assert!(
        shown.contains("The connection reads https://example.test/a.csv."),
        "{shown}"
    );
    assert!(shown.contains("extension httpfs"), "{shown}");
    assert!(shown.contains("Download"), "{shown}");
    assert!(shown.contains("Copy the file"), "{shown}");
    assert!(shown.contains("does not inform the size"), "{shown}");

    // Cancel keeps the failure of the connection. The reason stays in the status until
    // the next key, and the row of the explorer shows the failure.
    choose(&mut app, 0);
    let shown = screen(&mut app);
    assert!(!shown.contains("Network file"), "{shown}");
    assert!(shown.contains("(failed)"), "{shown}");
    assert!(shown.contains("is not installed"), "{shown}");
}

#[test]
fn the_copy_option_copies_the_file_and_clears_the_status() {
    let server = HttpServer::start(|_| (200, b"id,name\n1,a\n".to_vec()), Duration::ZERO);
    let mut app = url_app(&format!("{}/a.csv", server.url), Extension::Httpfs);
    let shown = screen(&mut app);
    assert!(shown.contains("Size of the file: 12"), "{shown}");

    // The third option is the copy. A file of a known size under the limit needs no
    // second question.
    choose(&mut app, 2);
    settle(&mut app, |screen| {
        !screen.contains("Network file") && !screen.contains("Copying the file")
    });
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.len(), 2, "a HEAD and a GET: {requests:?}");
    assert!(requests[0].starts_with("HEAD "));
    assert!(requests[1].starts_with("GET "));
}

#[test]
fn the_size_of_a_url_with_a_user_uses_its_credentials() {
    // The server tells the size only to a request with the credentials of the URL.
    let server = HttpServer::start(
        |request| {
            if request.contains("Authorization: Basic dXNlcjpwYXNz")
                || request.contains("authorization: Basic dXNlcjpwYXNz")
            {
                (200, b"id,name\n1,a\n".to_vec())
            } else {
                (401, Vec::new())
            }
        },
        Duration::ZERO,
    );
    let place = server.url.trim_start_matches("http://");
    let mut app = url_app(
        &format!("http://user:pass@{place}/a.csv"),
        Extension::Httpfs,
    );
    let shown = screen(&mut app);
    assert!(shown.contains("Size of the file: 12"), "{shown}");
    assert!(!shown.contains("pass@"), "{shown}");
}

#[test]
fn stop_cancels_the_copy_and_removes_the_part_of_the_file() {
    let server = HttpServer::start(|_| (200, vec![b'x'; 4096]), Duration::from_millis(1500));
    let mut app = url_app(&format!("{}/stopped.csv", server.url), Extension::Httpfs);
    choose(&mut app, 2);
    settle(&mut app, |screen| screen.contains("Copying the file"));
    app.on_event(Event::Key(ctrl('w')));
    app.on_event(Event::Key(key(KeyCode::Char('x'))));
    app.on_event(Event::Key(ctrl('w')));
    app.on_event(Event::Key(key(KeyCode::Char('l'))));
    settle(&mut app, |screen| screen.contains("the user stopped it"));
    let left: Vec<_> = std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("sqln-copy-")
        })
        .filter(|entry| entry.path().join("stopped.csv").exists())
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

/// Writes a value in a field: a path field takes the choice of the file browser, and
/// another field takes a paste.
fn fill(form: &mut ConnectionForm, field: Field, text: &str) {
    form.focus_on(field);
    if field.is_path() {
        form.set_focused_path(text);
    } else {
        form.on_paste(text);
    }
}

#[test]
fn the_form_accepts_a_url_and_the_keys_of_a_bucket() {
    let mut form = ConnectionForm::new();
    form.kind = SourceKind::Duckdb;
    fill(&mut form, Field::Name, "files");
    form.focus_on(Field::File);
    form.on_paste("duckdb:https://user:pass@example.test/a.csv.gz");
    assert_eq!(
        form.text(Field::File),
        "https://user:pass@example.test/a.csv.gz"
    );
    let definition = form.definition().expect("a definition");
    assert_eq!(definition.name, "files");
    let Source::Duckdb(target) = &definition.source else {
        panic!("Expected a DuckDB target")
    };
    let DuckdbSource::DataUrl(url) = &target.source else {
        panic!("Expected a data URL")
    };
    assert_eq!(url.url, "https://example.test/a.csv.gz");
    assert_eq!(url.text(), "https://user:pass@example.test/a.csv.gz");
    assert_eq!(url.stem(), "a");
    assert!(target.storage.is_none());
    for field in [Field::StorageKey, Field::StorageSecret, Field::Credential] {
        assert!(!form.fields().contains(&field), "{field:?}");
    }

    // A bucket shows its keys.
    fill(&mut form, Field::File, "s3://bucket.example/vendas.parquet");
    for field in [
        Field::StorageRegion,
        Field::StorageEndpoint,
        Field::StorageKey,
        Field::StorageSecret,
        Field::Credential,
    ] {
        assert!(form.fields().contains(&field), "{field:?}");
    }
    let definition = form.definition().expect("a public bucket");
    let Source::Duckdb(target) = &definition.source else {
        panic!("Expected a DuckDB target")
    };
    assert!(target.storage.is_none());

    fill(&mut form, Field::StorageRegion, "us-east-1");
    let Err(invalid) = form.definition() else {
        panic!("Expected a missing access key")
    };
    assert_eq!(invalid.field, Field::StorageKey);
    fill(&mut form, Field::StorageKey, "KEY");
    fill(&mut form, Field::StorageSecret, "SECRET");
    fill(&mut form, Field::StorageEndpoint, "https://minio.local");
    let definition = form.definition().expect("a definition");
    let Source::Duckdb(target) = &definition.source else {
        panic!("Expected a DuckDB target")
    };
    let storage = target.storage.as_ref().expect("the keys of the bucket");
    assert_eq!(storage.access_key, "KEY");
    assert_eq!(storage.secret.as_ref().map(Secret::expose), Some("SECRET"));
    assert_eq!(storage.region.as_deref(), Some("us-east-1"));
    assert_eq!(storage.endpoint.as_deref(), Some("https://minio.local"));
    assert_eq!(form.credential, CredentialName::Vault);

    // An access key in the URL fills the field, and the edit of a saved connection
    // shows each key again.
    fill(
        &mut form,
        Field::File,
        "gs://KEY@bucket.example/vendas.parquet",
    );
    let definition = form.definition().expect("a definition");
    let again = ConnectionForm::editing(7, &definition, false);
    assert_eq!(again.text(Field::StorageKey), "KEY");
    assert_eq!(again.text(Field::StorageSecret), "SECRET");
    assert_eq!(again.text(Field::StorageRegion), "us-east-1");
    assert_eq!(again.text(Field::StorageEndpoint), "https://minio.local");
    // The access key left the address for its own field.
    assert_eq!(
        again.text(Field::File),
        "gs://bucket.example/vendas.parquet"
    );

    // A scheme that reads no data file, and an address without a suffix, are refused in
    // the field of the file.
    for (text, reason) in [
        ("ftp://example.test/a.csv", "does not read a data file"),
        ("https://example.test/a", "has no data suffix"),
        ("s3://KEY:SECRET@bucket.example/a.csv", "access key only"),
        ("https://example.test/a*.csv", "as a pattern"),
    ] {
        fill(&mut form, Field::File, text);
        let Err(invalid) = form.definition() else {
            panic!("{text} must be refused")
        };
        assert_eq!(invalid.field, Field::File, "{text}");
        assert!(
            invalid.message.contains(reason),
            "{text}: {}",
            invalid.message
        );
    }
    fill(&mut form, Field::File, "sales.csv.gz");
    let definition = form.definition().expect("a definition");
    let Source::Duckdb(target) = &definition.source else {
        panic!("Expected a DuckDB target")
    };
    assert!(matches!(&target.source, DuckdbSource::Data(path) if path.ends_with("sales.csv.gz")));
}
