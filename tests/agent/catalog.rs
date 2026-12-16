//! The catalog and the context.

use super::*;

#[test]
fn describe_filters_the_catalog_by_schema_and_marks_loaded_columns() {
    let mut h = Harness::new("catalog-schema");
    h.authorize();
    let connection = h.connection();
    // A fresh read and a cached read refuse a schema that the catalog does not hold.
    for refresh in [true, false] {
        let error = catalog_of(
            &mut h,
            json!({"method":"describe","connection_id":connection,"schema":"nope","refresh":refresh}),
        )
        .unwrap_err();
        assert!(
            error.message.contains("no such schema") && error.message.contains("main"),
            "{refresh}: {}",
            error.message
        );
    }
    let all = catalog_of(
        &mut h,
        json!({"method":"describe","connection_id":connection}),
    )
    .unwrap();
    let main = catalog_of(
        &mut h,
        json!({"method":"describe","connection_id":connection,"schema":"main"}),
    )
    .unwrap();
    let names: Vec<_> = main["schemas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|schema| schema["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["main"], "{main}");
    assert!(all["schemas"].as_array().unwrap().len() >= names.len());
    let things = main["schemas"][0]["relations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|relation| relation["name"] == "things")
        .unwrap();
    // A relation says whether its column list is loaded, so null never reads as no columns.
    assert_eq!(
        things["columns_loaded"],
        things["columns"].is_array(),
        "{things}"
    );
}

#[test]
fn query_results_carry_the_column_types_of_the_database() {
    let mut h = Harness::new("column-types");
    h.authorize();
    let job = h.query("SELECT id, name, data, id + 1 AS next FROM things ORDER BY id");
    let done = h.wait_job(&job);
    assert_eq!(done["status"], "completed", "{done}");
    // SQLite gives the declared type of a table column, and none for an expression.
    assert_eq!(
        done["results"][0]["column_types"],
        json!(["INTEGER", "TEXT", "BLOB", null]),
        "{done}"
    );
}

#[test]
fn the_context_pages_connections_and_names_dialects() {
    let mut h = Harness::new("context-pages");
    h.authorize();
    let first = h.tool(json!({"method":"get_context"})).unwrap();
    assert_eq!(first["connections"][0]["dialect"], "Sqlite");
    assert_eq!(first["connections_total"], 1);
    assert!(first["connections_next_offset"].is_null(), "{first}");
    let after = h
        .tool(json!({"method":"get_context","connection_offset":1}))
        .unwrap();
    assert_eq!(after["connections"], json!([]));
    assert_eq!(after["connections_total"], 1);
}

#[test]
fn a_failed_read_of_the_server_mode_gives_its_reason_to_the_agent() {
    // Regression: the agent got only `server_mode_pending` after a failed read, so it
    // never learned the reason.
    use sqln::connector::StatementEnd;
    use sqln_testkit::mock::{Connect, MockConnector};
    use std::sync::Arc;
    let connector = MockConnector::new(
        Dialect::MySql,
        Arc::new(|_, _| Box::pin(async { Ok(StatementEnd::default()) })),
    );
    connector.read_dialect_on_connect(Dialect::MySqlNoBackslash);
    connector.when_connecting(Connect::Refuses("server down".to_owned()));
    let options = Options {
        connector: Some(Arc::new(connector.clone())),
        ..Default::default()
    };
    let mut h = Harness::options(options, KeyboardMode::Conventional);
    h.authorize();
    let connection = h.connection();
    let request = json!({"method":"query","connection_id":connection,"sql":"SELECT 1"});
    let first = h.tool(request.clone()).unwrap_err();
    assert_eq!(first.code, "server_mode_pending");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !h.draw(100, 30).contains("did not open") {
        h.app.drain_events();
        assert!(Instant::now() < deadline, "no failure");
        std::thread::sleep(Duration::from_millis(1));
    }
    let second = h.tool(request.clone()).unwrap_err();
    assert_eq!(second.code, "server_mode_pending");
    assert!(second.message.contains("server down"), "{}", second.message);
    // The next request reads the mode again.
    connector.when_connecting(Connect::Works);
    assert_eq!(
        h.tool(request.clone()).unwrap_err().code,
        "server_mode_pending"
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    let job = loop {
        h.app.drain_events();
        match h.tool(request.clone()) {
            Ok(reply) => break reply["job_id"].as_str().unwrap().to_owned(),
            Err(error) => assert_eq!(error.code, "server_mode_pending"),
        }
        assert!(Instant::now() < deadline, "no read");
        std::thread::sleep(Duration::from_millis(1));
    };
    assert_eq!(h.wait_job(&job)["status"], "completed");
}

#[test]
fn describe_object_leaves_no_audit_entry_while_query_does() {
    let base = crate::common::temp_dir!("agent-audit-ddl");
    let global = sqln::store::Root::global(base.join("global"));
    std::fs::create_dir_all(&global.dir).unwrap();
    let database = seeded_db("audit-ddl");
    let config = format!(
        r#"{{"version":1,"preferences":{{"auditProduction":true}},"connections":[{{"id":"g1","name":"one","kind":"sqlite","file":"{}","production":true}}]}}"#,
        database.display()
    );
    std::fs::write(global.config_file(), config).unwrap();
    let mut h = Harness::options(
        Options {
            store: Some(sqln::store::Store {
                global: global.clone(),
                project: None,
            }),
            ..Default::default()
        },
        KeyboardMode::Conventional,
    );
    assert_eq!(h.access()["status"], "pending");
    h.click_label("[Review]");
    h.key(KeyCode::Right);
    h.key(KeyCode::Enter);
    assert_eq!(h.access()["status"], "authorized");
    let connection = h.connection();
    let reply = h
        .tool(json!({
            "method": "describe",
            "connection_id": connection,
            "schema": "main",
            "object": {"name": "things", "kind": "table"}
        }))
        .unwrap();
    let ddl = reply["job_id"].as_str().unwrap().to_owned();
    let done = h.wait_job(&ddl);
    assert_eq!(done["status"], "completed", "{done}");
    assert!(
        done["artifact"]["text"]
            .as_str()
            .unwrap()
            .contains("CREATE TABLE")
    );
    let job = h.query("SELECT count(*) FROM things");
    assert_eq!(h.wait_job(&job)["status"], "completed");
    drop(h);
    let records = sqln::store::audit::load(&global);
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(records[0].sql, "SELECT count(*) FROM things");
    assert_eq!(records[0].source, sqln::store::audit::Source::Agent);
}
