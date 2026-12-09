//! The catalog, the topic pages, the passwords, the registry, and the topic tab of a Kafka server.

use super::*;

#[test]
fn the_catalog_lists_topics_and_groups() {
    let Some(uri) = kafka_uri() else { return };
    let topic = unique("catalog");
    create_topic(&uri, &topic, 1);
    let catalog = runtime().block_on(async {
        let mut session = network_connector(parse_uri(&uri).unwrap())
            .connect()
            .await
            .unwrap();
        session.read_catalog().await.unwrap()
    });
    let names: Vec<&str> = catalog
        .schemas
        .iter()
        .map(|schema| schema.name.as_str())
        .collect();
    assert_eq!(names, [TOPICS, GROUPS]);
    let topics = &catalog.schemas[0].relations;
    assert!(topics.iter().any(|relation| relation.name == topic));
    assert!(
        topics
            .iter()
            .all(|relation| !relation.name.starts_with("__"))
    );
}

#[test]
fn a_topic_page_reads_the_newest_matches_first() {
    let Some(uri) = kafka_uri() else { return };
    let topic = unique("page");
    create_topic(&uri, &topic, 2);
    let base = 1_700_000_000_000_i64;
    let values: Vec<String> = (0..1_200).map(|n| format!(r#"{{"n": {n}}}"#)).collect();
    let keys: Vec<String> = (0..1_200).map(|n| n.to_string()).collect();
    let messages: Vec<Out<'_>> = (0..1_200)
        .map(|n| Out {
            partition: (n % 2) as i32,
            key: Some(keys[n].as_bytes()),
            value: Some(values[n].as_bytes()),
            time: Some(base + n as i64),
            header: None,
        })
        .collect();
    produce(&uri, &topic, &messages);
    let mut h = Harness::open(&uri);
    let run = h.run_ok(&format!("SQLN.TOPIC {topic} 5"));
    assert_eq!(run.column("key"), ["1199", "1198", "1197", "1196", "1195"]);
    let run = h.run_ok(&format!("SQLN.TOPIC {topic} 5 WHERE value.n < 100"));
    assert_eq!(run.column("key"), ["99", "98", "97", "96", "95"]);
    // The matches are the oldest messages, so the page scans each message once.
    let counts = run.progress.as_ref().unwrap().snapshot();
    assert!(counts.filtered);
    assert_eq!((counts.scanned, counts.matched), (1_200, 100));
    assert_eq!((counts.percent, counts.lag), (None, None));
    let run = h.run_ok(&format!("SQLN.TOPIC {topic} 0"));
    assert!(run.rows.is_empty());
}

#[test]
fn a_wrong_sasl_password_asks_for_a_password() {
    let Ok(uri) = std::env::var("SQLN_TEST_KAFKA_SASL") else {
        println!("skipped: SQLN_TEST_KAFKA_SASL is not set");
        return;
    };
    let mut target = parse_uri(&uri).unwrap();
    target.password = Some(Secret::new("wrong"));
    let error = runtime()
        .block_on(network_connector(target.clone()).connect())
        .err()
        .expect("a refusal");
    assert!(error.password_refused, "{error:?}");
    target.password = Some(Secret::new("spike"));
    assert!(
        runtime()
            .block_on(network_connector(target).connect())
            .is_ok()
    );
}

#[test]
fn a_network_failure_is_not_a_password_refusal() {
    let Some(_) = kafka_uri() else { return };
    let target = parse_uri("kafka://127.0.0.1:1").unwrap();
    let error = runtime()
        .block_on(network_connector(target).connect())
        .err()
        .expect("a failure");
    assert!(!error.password_refused);
    assert!(!error.message.is_empty());
}

/// Registers a schema and returns its id.
fn register(
    url: &str,
    subject: &str,
    kind: &str,
    schema: &str,
    references: serde_json::Value,
) -> u32 {
    let _ = rustls::crypto::ring::default_provider().install_default();

    let body = serde_json::json!({"schema": schema, "schemaType": kind, "references": references});

    runtime().block_on(async {
        let answer: serde_json::Value = reqwest::Client::new()
            .post(format!("{url}/subjects/{subject}/versions"))
            .header("Content-Type", "application/vnd.schemaregistry.v1+json")
            .json(&body)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        u32::try_from(answer["id"].as_u64().unwrap_or_else(|| panic!("{answer}"))).unwrap()
    })
}

fn framed(id: u32, payload: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0];
    bytes.extend_from_slice(&id.to_be_bytes());
    bytes.extend_from_slice(payload);
    bytes
}

#[test]
fn the_registry_decodes_avro_protobuf_and_json_schema() {
    let (Some(uri), Some(url)) = (kafka_uri(), registry_url()) else {
        return;
    };
    let topic = unique("registry");
    create_topic(&uri, &topic, 1);
    let address = r#"{"type":"record","name":"Address","namespace":"t","fields":[{"name":"city","type":"string"}]}"#;
    let address_subject = unique("address");
    register(
        &url,
        &address_subject,
        "AVRO",
        address,
        serde_json::json!([]),
    );
    let person = r#"{"type":"record","name":"Person","namespace":"t","fields":[{"name":"name","type":"string"},{"name":"home","type":"t.Address"}]}"#;
    let avro = register(
        &url,
        &format!("{topic}-value"),
        "AVRO",
        person,
        serde_json::json!([{"name": "t.Address", "subject": address_subject, "version": 1}]),
    );
    let proto = register(
        &url,
        &unique("proto"),
        "PROTOBUF",
        r#"syntax = "proto3"; message Order { int64 id = 1; string name = 2; }"#,
        serde_json::json!([]),
    );
    let json = register(
        &url,
        &unique("json"),
        "JSON",
        r#"{"type":"object"}"#,
        serde_json::json!([]),
    );
    // Avro: name "Ana", city "RJ".
    let avro_value = framed(avro, &[6, b'A', b'n', b'a', 4, b'R', b'J']);
    // Protobuf: the first message, id 7 and name "Bia".
    let proto_value = framed(proto, &[0, 0x08, 7, 0x12, 3, b'B', b'i', b'a']);
    let json_value = framed(json, br#"{"name":"Caio"}"#);
    let unknown = framed(999_999, b"x");
    produce(
        &uri,
        &topic,
        &[
            Out::new(0, "avro", &avro_value),
            Out::new(0, "proto", &proto_value),
            Out::new(0, "json", &json_value),
            Out::new(0, "unknown", &unknown),
        ],
    );
    let target = parse_uri(&format!("{uri}?registry={url}")).unwrap();
    let mut h = Harness::with(Arc::new(KafkaConnector::new(target)));
    let run = h.run_ok(&format!("CONSUME {topic}"));
    let values = run.column("value");
    assert_eq!(values[0], r#"{"home":{"city":"RJ"},"name":"Ana"}"#);
    assert_eq!(values[1], r#"{"id":"7","name":"Bia"}"#);
    assert_eq!(values[2], r#"{"name":"Caio"}"#);
    assert_eq!(values[3], "BINARY", "an unknown schema keeps the bytes");
    let schemas = run.column("schema");
    assert_eq!(schemas[0], format!("value {avro} avro"));
    assert_eq!(schemas[1], format!("value {proto} protobuf"));
    assert_eq!(schemas[2], format!("value {json} json"));
    assert!(
        run.notices.iter().any(|notice| notice.contains("999999")),
        "{:?}",
        run.notices
    );
    let run = h.run_ok(&format!(
        "CONSUME {topic} WHERE value.name = 'Bia' OR value.home.city = 'RJ'"
    ));
    assert_eq!(run.column("key"), ["avro", "proto"]);
    let selected = h.run_ok(&format!("SELECT key, value.name AS name FROM {topic};"));
    assert_eq!(selected.column("name"), ["Ana", "Bia", "Caio", "NULL"]);
    assert!(
        selected
            .notices
            .iter()
            .any(|notice| notice.contains("999999"))
    );
}

#[test]
fn the_columns_of_a_topic_are_the_paths_of_its_latest_schemas() {
    let (Some(uri), Some(url)) = (kafka_uri(), registry_url()) else {
        return;
    };
    let topic = unique("fields");
    let address_subject = unique("address");
    register(
        &url,
        &address_subject,
        "AVRO",
        r#"{"type":"record","name":"Address","namespace":"t","fields":[{"name":"city","type":"string"}]}"#,
        serde_json::json!([]),
    );
    register(
        &url,
        &format!("{topic}-value"),
        "AVRO",
        r#"{"type":"record","name":"Person","namespace":"t","fields":[{"name":"name","type":"string"},{"name":"home","type":["null","t.Address"]},{"name":"level","type":{"type":"enum","name":"Level","symbols":["LOW","HIGH"]}}]}"#,
        serde_json::json!([{"name": "t.Address", "subject": address_subject, "version": 1}]),
    );
    register(
        &url,
        &format!("{topic}-key"),
        "PROTOBUF",
        r#"syntax = "proto3"; message Key { int64 order_id = 1; SourceKind kind = 2; } enum SourceKind { KIND_A = 0; KIND_B = 1; }"#,
        serde_json::json!([]),
    );
    let target = parse_uri(&format!("{uri}?registry={url}")).unwrap();
    let ((columns, notes), without) = runtime().block_on(async {
        let mut session = network_connector(target).connect().await.unwrap();
        let columns = session.read_noted_columns(TOPICS, &topic).await.unwrap();
        let without = session.read_columns(TOPICS, &unique("none")).await.unwrap();
        (columns, without)
    });
    assert_eq!(
        columns,
        [
            "value.name",
            "value.home",
            "value.home.city",
            "value.level",
            "key.orderId",
            "key.kind"
        ]
    );
    let details: Vec<&str> = notes.iter().map(|note| note.detail.as_str()).collect();
    assert_eq!(
        details,
        ["string", "null | record", "string", "enum", "int64", "enum"]
    );
    assert_eq!(notes[3].values, ["'LOW'", "'HIGH'"]);
    assert_eq!(notes[5].values, ["'KIND_A'", "'KIND_B'"]);
    assert!(
        without.is_empty(),
        "a topic without a subject has no fields"
    );
}

#[test]
fn a_topic_tab_shows_a_filter_without_an_order_on_a_small_screen() {
    use sqln::navigator::RowKind;
    let Some(uri) = kafka_uri() else { return };
    let topic = unique("tab");
    create_topic(&uri, &topic, 1);
    produce(&uri, &topic, &[Out::new(0, "k", b"tab-value")]);
    let mut screen = Screen::open(&uri);
    crate::common::select_row(&mut screen.app, 0, &[RowKind::Table], &topic);
    screen.app.on_event(Event::Key(crate::common::key(
        crossterm::event::KeyCode::Enter,
    )));
    let deadline = Instant::now() + Duration::from_secs(30);
    while screen.app.table().is_none_or(|tab| tab.loaded() == 0) {
        screen.app.drain_events();
        assert!(Instant::now() < deadline, "the page did not arrive");
        std::thread::sleep(Duration::from_millis(2));
    }
    let text = screen.wait_for("(topic)");
    assert!(text.contains("WHERE"), "{text}");
    assert!(!text.contains("ORDER BY"), "{text}");
    let tab = screen.app.table().unwrap();
    assert!(tab.filters && tab.filter_only);
    assert_eq!(tab.kind(), "topic");
}
