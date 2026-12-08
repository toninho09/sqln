//! Tests with a real MongoDB server. Start it with `compose.test.yaml` and load
//! `scripts/test-env.sh`. Without the variable, a test prints "skipped".

use std::time::{Duration, Instant};

use sqln_core::catalog::RelationKind;
use sqln_core::grid::Value;
use sqln_core::text;
use sqln_mongodb::MongoConnector;
use sqln_session::connector::target::parse_uri;
use sqln_session::connector::{Connector, ErrorKind, ResetOutcome, Session, SessionContext};

use crate::{new_sink, received};

fn uri() -> Option<String> {
    match std::env::var("SQLN_TEST_MONGODB") {
        Ok(uri) => Some(uri),
        Err(_) => {
            println!("skipped: SQLN_TEST_MONGODB is not set");
            None
        }
    }
}

/// A session on the database `name`, so that tests do not share collections.
async fn session(name: &str) -> Option<Box<dyn Session>> {
    let connector = MongoConnector::new(parse_uri(&uri()?).unwrap());
    let mut session = connector.connect().await.unwrap();
    let context = SessionContext {
        schema: Some(name.to_owned()),
        ..SessionContext::default()
    };
    session.apply_context(&context).await.unwrap();
    run(&mut session, "db.dropDatabase()").await;
    Some(session)
}

async fn run(session: &mut Box<dyn Session>, sql: &str) -> Vec<String> {
    let (sink, mut inbox) = new_sink(1000);
    session.run(sql, sink).await.unwrap();
    let (_, rows, _) = received(&mut inbox);
    rows.iter()
        .map(|row| row.text(0).unwrap_or_default())
        .collect()
}

#[tokio::test]
async fn mongodb_a_wrong_password_asks_for_another_password() {
    let Some(uri) = uri() else {
        return;
    };
    let mut target = parse_uri(&uri).unwrap();
    target.password = Some(sqln_session::connector::target::Secret::new("wrong"));
    let error = MongoConnector::new(target).connect().await.err().unwrap();
    assert!(error.password_refused, "{}", error.message);
    assert_eq!(error.message, text::MONGODB_REFUSED);
}

#[tokio::test]
async fn mongodb_reads_writes_and_counts() {
    let Some(mut session) = session("sqln_rw").await else {
        return;
    };
    let (sink, _) = new_sink(10);
    let end = session
        .run(
            "db.items.insertMany([{n: 2, tag: 'b'}, {n: 1, tag: 'a'}, {n: 3, tag: 'a'}])",
            sink,
        )
        .await
        .unwrap();
    assert!(!end.has_columns);
    assert_eq!(end.changed, Some(3));
    let rows = run(
        &mut session,
        "db.items.find({}, {_id: 0})\n  .sort({n: -1})",
    )
    .await;
    assert_eq!(
        rows,
        [
            "{\"n\": 3, \"tag\": \"a\"}",
            "{\"n\": 2, \"tag\": \"b\"}",
            "{\"n\": 1, \"tag\": \"a\"}"
        ]
    );
    assert_eq!(
        run(&mut session, "db.items.countDocuments({tag: 'a'})").await,
        ["2"]
    );
    assert_eq!(
        run(&mut session, "db.items.countDocuments({tag: 'z'})").await,
        ["0"]
    );
    assert_eq!(
        run(&mut session, "db.items.distinct('tag')").await,
        ["a", "b"]
    );
    let (sink, _) = new_sink(10);
    let end = session
        .run("db.items.updateMany({tag: 'a'}, {$inc: {n: 10}})", sink)
        .await
        .unwrap();
    assert_eq!(end.changed, Some(2));
    let (sink, _) = new_sink(10);
    let end = session
        .run(
            "db.items.updateOne({n: 99}, {$set: {n: 99}}, {upsert: true})",
            sink,
        )
        .await
        .unwrap();
    assert_eq!(end.changed, Some(1));
    let (sink, _) = new_sink(10);
    let end = session.run("db.items.deleteMany({})", sink).await.unwrap();
    assert_eq!(end.changed, Some(4));
    assert!(
        run(&mut session, "show collections")
            .await
            .contains(&"items".to_owned())
    );
}

#[tokio::test]
async fn mongodb_count_documents_applies_collation_and_hint() {
    let Some(mut session) = session("sqln_count_options").await else {
        return;
    };
    run(
        &mut session,
        "db.items.insertMany([{tag: 'a'}, {tag: 'A'}, {tag: 'b'}])",
    )
    .await;
    assert_eq!(
        run(
            &mut session,
            "db.items.countDocuments({tag: 'a'}, {collation: {locale: 'en', strength: 2}, maxTimeMS: 5000})",
        )
        .await,
        ["2"]
    );
    let (sink, _) = new_sink(10);
    let error = session
        .run("db.items.countDocuments({}, {hint: 'missing_index'})", sink)
        .await
        .unwrap_err();
    assert!(error.message.contains("hint"), "{}", error.message);
}

#[tokio::test]
async fn mongodb_the_row_cap_stops_the_cursor() {
    let Some(mut session) = session("sqln_cap").await else {
        return;
    };
    run(
        &mut session,
        "db.items.insertMany([{n: 1}, {n: 2}, {n: 3}, {n: 4}, {n: 5}])",
    )
    .await;
    let (sink, mut inbox) = new_sink(2);
    let end = session
        .run("db.items.find().sort({n: 1})", sink)
        .await
        .unwrap();
    assert!(end.reached_limit());
    let (columns, rows, _) = received(&mut inbox);
    assert_eq!(columns, ["document"]);
    assert_eq!(rows.len(), 2);
}

#[tokio::test]
async fn mongodb_errors_have_a_kind_and_a_reason() {
    let Some(mut session) = session("sqln_errors").await else {
        return;
    };
    run(&mut session, "db.items.createIndex({k: 1}, {unique: true})").await;
    run(&mut session, "db.items.insertOne({k: 1})").await;
    let (sink, _) = new_sink(10);
    let error = session
        .run("db.items.insertOne({k: 1})", sink)
        .await
        .unwrap_err();
    assert!(error.message.contains("11000"), "{}", error.message);
    let (sink, _) = new_sink(10);
    let error = session.run("use other", sink).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Syntax);
    let (sink, _) = new_sink(10);
    let error = session
        .run("db.runCommand({noSuchCommand: 1})", sink)
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Syntax, "{}", error.message);
}

#[tokio::test]
async fn mongodb_read_only_refuses_writes_and_runs_reads() {
    let Some(mut session) = session("sqln_read_only").await else {
        return;
    };
    let context = SessionContext {
        read_only: true,
        schema: Some("sqln_read_only".to_owned()),
        ..SessionContext::default()
    };
    session.apply_context(&context).await.unwrap();
    let (sink, _) = new_sink(10);
    let error = session
        .run("db.items.insertOne({a: 1})", sink)
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Permission);
    let (sink, _) = new_sink(10);
    let error = session
        .run("db.items.aggregate([{$out: 'copy'}])", sink)
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Permission);
    assert!(run(&mut session, "db.items.find()").await.is_empty());
    // The cleanup clears the rule and returns to the database of the connection.
    assert_eq!(session.reset().await, ResetOutcome::Clean);
}

#[tokio::test]
async fn mongodb_catalog_lists_collections_and_views() {
    let Some(mut session) = session("sqln_catalog").await else {
        return;
    };
    run(&mut session, "db.orders.insertOne({a: 1})").await;
    run(
        &mut session,
        "db.runCommand({create: 'big', viewOn: 'orders', pipeline: []})",
    )
    .await;
    let catalog = session.read_catalog().await.unwrap();
    assert_eq!(catalog.current_schema.as_deref(), Some("sqln_catalog"));
    let schema = catalog
        .schemas
        .iter()
        .find(|schema| schema.name == "sqln_catalog")
        .unwrap();
    let kinds: Vec<(&str, RelationKind)> = schema
        .relations
        .iter()
        .map(|relation| (relation.name.as_str(), relation.kind))
        .collect();
    assert_eq!(
        kinds,
        [("big", RelationKind::View), ("orders", RelationKind::Table)]
    );
    assert_eq!(
        session
            .read_columns("sqln_catalog", "orders")
            .await
            .unwrap(),
        ["document"]
    );
}

#[tokio::test]
async fn mongodb_stop_kills_the_operation_on_the_server() {
    let Some(mut session) = session("sqln_stop").await else {
        return;
    };
    run(&mut session, "db.items.insertOne({a: 1})").await;
    let canceller = session.canceller();
    let started = Instant::now();
    let stop = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        canceller.cancel().await
    });
    let (sink, _) = new_sink(10);
    let error = session
        .run(
            "db.items.find({$where: 'var d = new Date(); while (new Date() - d < 20000) {} return true;'})",
            sink,
        )
        .await
        .unwrap_err();
    stop.await.unwrap().unwrap();
    assert_eq!(error.kind, ErrorKind::Canceled, "{}", error.message);
    assert!(started.elapsed() < Duration::from_secs(10));
}

/// A command that keeps the server busy for `seconds`, with the comment of the user.
fn busy(seconds: u32, comment: &str) -> String {
    format!(
        "db.runCommand({{find: 'items', filter: {{$where: 'var d = new Date(); \
         while (new Date() - d < {seconds}000) {{}} return true;'}}, comment: '{comment}'}})"
    )
}

#[tokio::test]
async fn mongodb_stop_kills_only_its_own_command_when_comments_are_equal() {
    let Some(mut first) = session("sqln_stop_first").await else {
        return;
    };
    let Some(mut second) = session("sqln_stop_second").await else {
        return;
    };
    run(&mut first, "db.items.insertOne({a: 1})").await;
    run(&mut second, "db.items.insertOne({a: 1})").await;
    let other = tokio::spawn(async move {
        let (sink, _) = new_sink(10);
        second.run(&busy(3, "shared"), sink).await
    });
    let canceller = first.canceller();
    let stop = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        canceller.cancel().await
    });
    let (sink, _) = new_sink(10);
    let error = first.run(&busy(20, "shared"), sink).await.unwrap_err();
    stop.await.unwrap().unwrap();
    assert_eq!(error.kind, ErrorKind::Canceled, "{}", error.message);
    other.await.unwrap().unwrap();
}

#[tokio::test]
async fn mongodb_values_keep_their_types_in_the_value_column() {
    let Some(mut session) = session("sqln_values").await else {
        return;
    };
    run(
        &mut session,
        "db.items.insertMany([{v: 1}, {v: 'x'}, {v: null}, {v: 2.5}])",
    )
    .await;
    let (sink, mut inbox) = new_sink(10);
    session.run("db.items.distinct('v')", sink).await.unwrap();
    let (columns, rows, _) = received(&mut inbox);
    assert_eq!(columns, ["value"]);
    let cells: Vec<Value> = rows.iter().map(|row| row.get(0).unwrap()).collect();
    assert!(cells.contains(&Value::Number("1")), "{cells:?}");
    assert!(cells.contains(&Value::Number("2.5")), "{cells:?}");
    assert!(cells.contains(&Value::Text("x")), "{cells:?}");
    assert!(cells.contains(&Value::Null), "{cells:?}");
}

/// The TLS server of the `tls` profile, with the folder of the test certificates.
fn tls_server() -> Option<(String, String)> {
    let port = std::env::var("SQLN_MONGODB_TLS_PORT").ok();
    let certs = std::env::var("SQLN_CERTS").ok();
    match (port, certs, std::env::var("SQLN_TEST_TLS").ok()) {
        (Some(port), Some(certs), Some(_)) => Some((port, certs)),
        _ => {
            println!("skipped: SQLN_TEST_TLS, SQLN_MONGODB_TLS_PORT, or SQLN_CERTS is not set");
            None
        }
    }
}

#[tokio::test]
async fn mongodb_tls_verifies_the_server_with_the_ca_file() {
    let Some((port, certs)) = tls_server() else {
        return;
    };
    let base = format!("mongodb://sqln:spike@localhost:{port}/sqln?authSource=admin");
    let trusted = parse_uri(&format!(
        "{base}&sslmode=verify-full&sslrootcert={certs}/ca.crt"
    ))
    .unwrap();
    let mut session = MongoConnector::new(trusted).connect().await.unwrap();
    run(&mut session, "db.runCommand({ping: 1})").await;
    // The system roots do not hold the test authority.
    let untrusted = parse_uri(&format!("{base}&sslmode=verify-full")).unwrap();
    assert!(MongoConnector::new(untrusted).connect().await.is_err());
    // The driver reads the client certificate and its key from one file.
    let pair = parse_uri(&format!(
        "{base}&sslmode=verify-full&sslrootcert={certs}/ca.crt&sslcert={certs}/client.crt&sslkey={certs}/client.key"
    ))
    .unwrap();
    let error = MongoConnector::new(pair).connect().await.err().unwrap();
    assert_eq!(error.message, text::MONGODB_CLIENT_FILE);
}

#[tokio::test]
async fn mongodb_a_failed_write_gives_its_error_and_its_count() {
    let Some(mut session) = session("sqln_partial").await else {
        return;
    };
    for (sql, changed) in [
        ("db.a.insertMany([{_id: 1}, {_id: 1}, {_id: 2}])", 1),
        (
            "db.runCommand({insert: 'b', documents: [{_id: 1}, {_id: 2}, {_id: 2}]})",
            2,
        ),
        (
            "db.runCommand({update: 'b', updates: [{q: {_id: 1}, u: {$set: {x: 1}}}, \
             {q: {_id: 1}, u: {$bad: 1}}]})",
            1,
        ),
    ] {
        let (sink, _) = new_sink(10);
        let error = session.run(sql, sink).await.err().unwrap();
        let count = format!("Documents changed: {changed}.");
        assert!(error.message.ends_with(&count), "{sql}: {}", error.message);
    }
    assert_eq!(run(&mut session, "db.a.countDocuments()").await, ["1"]);
}

#[tokio::test]
async fn mongodb_reads_and_writes_run_with_a_read_preference() {
    let Some(uri) = uri() else {
        return;
    };
    // One server takes each preference, so the test checks that both commands run.
    let uri = format!("{uri}&readPreference=secondaryPreferred");
    let connector = MongoConnector::new(parse_uri(&uri).unwrap());
    let mut session = connector.connect().await.unwrap();
    let context = SessionContext {
        schema: Some("sqln_preference".to_owned()),
        ..SessionContext::default()
    };
    session.apply_context(&context).await.unwrap();
    run(&mut session, "db.dropDatabase()").await;
    run(&mut session, "db.a.insertOne({_id: 1})").await;
    assert_eq!(run(&mut session, "db.a.find()").await, ["{\"_id\": 1}"]);
    assert_eq!(run(&mut session, "db.a.distinct('_id')").await, ["1"]);
}

#[tokio::test]
async fn mongodb_a_stopped_write_tells_that_documents_can_have_changed() {
    let Some(mut session) = session("sqln_stop_write").await else {
        return;
    };
    run(&mut session, "db.items.insertMany([{a: 1}, {a: 2}])").await;
    let canceller = session.canceller();
    let stop = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        canceller.cancel().await
    });
    let (sink, mut inbox) = new_sink(10);
    let sql = "db.items.updateMany({$where: 'var d = new Date(); \
               while (new Date() - d < 20000) {} return true;'}, {$set: {b: 1}})";
    let error = session.run(sql, sink).await.unwrap_err();
    stop.await.unwrap().unwrap();
    assert_eq!(error.kind, ErrorKind::Canceled, "{}", error.message);
    let mut notices = Vec::new();
    while let Ok(event) = inbox.try_recv() {
        if let sqln_core::sink::SinkEvent::Notice { text, .. } = event {
            notices.push(text);
        }
    }
    assert_eq!(notices, [text::WRITE_STOPPED]);
}

#[tokio::test]
async fn mongodb_a_stop_before_the_start_writes_nothing() {
    let Some(mut session) = session("sqln_stop_start").await else {
        return;
    };
    let sql = "db.items.insertOne({a: 1})";
    sqln_testkit::stop::refuse_stopped(session.as_mut(), sql, &[]).await;
    assert_eq!(
        run(&mut session, "db.items.countDocuments({})").await,
        ["0"]
    );
}
