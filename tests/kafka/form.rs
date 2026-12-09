//! The Kafka connection form, its saved fields, and its settings.

use super::*;

#[test]
fn the_form_saves_the_consumer_group_in_both_entry_modes() {
    let mut form = kafka_form();
    assert!(form.fields().contains(&Field::ConsumerGroup));
    form.focus_on(Field::ConsumerGroup);
    form.on_paste("  team-a.reader ");
    let definition = form.definition().unwrap();
    let Source::Network(target) = &definition.source else {
        panic!("not a network source");
    };
    assert_eq!(target.kafka.group.as_deref(), Some("team-a.reader"));
    let edited = ConnectionForm::editing(1, &definition, false);
    assert_eq!(edited.definition().unwrap(), definition);

    let mut form = kafka_form();
    form.use_uri = true;
    form.focus_on(Field::Uri);
    form.on_paste("kafka://127.0.0.1?group=from-text");
    assert!(form.fields().contains(&Field::ConsumerGroup));
    let group = |form: &ConnectionForm| match form.definition().unwrap().source {
        Source::Network(target) => target.kafka.group,
        _ => panic!("not a network source"),
    };
    assert_eq!(group(&form).as_deref(), Some("from-text"));
    form.focus_on(Field::ConsumerGroup);
    form.on_paste("from-field");
    assert_eq!(
        group(&form).as_deref(),
        Some("from-field"),
        "the field wins"
    );

    let mut form = kafka_form();
    form.focus_on(Field::ConsumerGroup);
    form.on_paste("team a");
    let error = form.definition().unwrap_err();
    assert_eq!(error.field, Field::ConsumerGroup);
    assert!(error.message.contains("space"), "{}", error.message);
}

#[test]
fn the_form_saves_the_max_scan_of_the_connection() {
    let form = kafka_form();
    assert!(form.fields().contains(&Field::MaxScan));
    let definition = form.definition().unwrap();
    let base = Settings {
        max_scan: 300,
        ..Settings::default()
    };
    assert_eq!(
        definition.settings(&base).max_scan,
        300,
        "empty keeps the settings"
    );
    assert!(
        !serde_json::to_string(&to_entry("k1", &definition))
            .unwrap()
            .contains("maxScan")
    );

    let mut form = kafka_form();
    form.focus_on(Field::MaxScan);
    form.on_paste("5000");
    let definition = form.definition().unwrap();
    assert_eq!(
        definition.settings(&base).max_scan,
        5000,
        "the connection wins"
    );
    let edited = ConnectionForm::editing(1, &definition, false);
    assert_eq!(edited.definition().unwrap(), definition);
    let entry = to_entry("k1", &definition);
    let json = serde_json::to_string(&entry).unwrap();
    assert!(json.contains(r#""maxScan":5000"#), "{json}");
    let mut read = to_definition(&entry, "/base".into());
    read.base = None;
    assert_eq!(read, definition.without_password());

    for text in ["0", "many"] {
        let mut form = kafka_form();
        form.focus_on(Field::MaxScan);
        form.on_paste(text);
        assert_eq!(form.definition().unwrap_err().field, Field::MaxScan);
    }
}

#[test]
fn the_consumer_group_and_max_scan_fields_show_in_the_smallest_screen() {
    for (field, label, value) in [
        (Field::ConsumerGroup, "Consumer group", "team-a.reader"),
        (Field::MaxScan, "Max scan", "5000"),
    ] {
        let mut form = kafka_form();
        form.focus_on(field);
        form.on_paste(value);
        form.select_section(field.group());
        form.focus_on(field);
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal
            .draw(|frame| {
                sqln::ui::form::draw_form(frame, &form, &Theme::plain());
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let shown: String = buffer
            .content
            .chunks(usize::from(buffer.area.width))
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>() + "\n")
            .collect();
        assert!(shown.contains(label), "{shown}");
        assert!(shown.contains(value), "{shown}");
    }
}

#[test]
fn the_options_of_kafka_have_no_sql_names_and_no_read_only() {
    let mut form = kafka_form();
    form.select_section(Field::SqlTimeout.group());
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal
        .draw(|frame| {
            sqln::ui::form::draw_form(frame, &form, &Theme::plain());
        })
        .unwrap();
    let buffer = terminal.backend().buffer();
    let shown: String = buffer
        .content
        .chunks(usize::from(buffer.area.width))
        .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>() + "\n")
        .collect();
    assert!(shown.contains("Statement (s, 0 = none)"), "{shown}");
    assert!(!shown.contains("SQL"), "{shown}");
    assert!(!shown.contains("Read only"), "{shown}");
    assert!(!form.fields().contains(&Field::ReadOnly));
}

#[test]
fn the_form_of_kafka_has_sasl_and_registry_fields_and_no_database() {
    let form = kafka_form();
    let fields = form.fields();
    for field in [
        Field::Sasl,
        Field::RegistryUrl,
        Field::RegistryUser,
        Field::RegistryPassword,
    ] {
        assert!(fields.contains(&field), "{field:?}");
    }
    assert!(!fields.contains(&Field::Database));
    assert!(!fields.contains(&Field::Schemas));
    let definition = form.definition().unwrap();
    let Source::Network(target) = &definition.source else {
        panic!("not a network source");
    };
    assert_eq!(target.engine, Engine::Kafka);
    assert!(target.address.is_local());
    assert_eq!(definition.summary(), "Kafka 127.0.0.1:9092 · auto TLS");
}

#[test]
fn the_form_keeps_the_registry_and_its_session_password() {
    let mut form = kafka_form();
    form.focus_on(Field::Sasl);
    form.on_key(crate::common::key(crossterm::event::KeyCode::Right), false);
    assert_eq!(
        form.sasl,
        Sasl::Plain,
        "the choice turns after the last item"
    );
    form.focus_on(Field::RegistryUrl);
    form.on_paste("http://sr:8081");
    form.focus_on(Field::RegistryUser);
    form.on_paste("key");
    form.focus_on(Field::RegistryPassword);
    form.on_paste("secret");
    let definition = form.definition().unwrap();
    let Source::Network(target) = &definition.source else {
        panic!("not a network source");
    };
    let registry = target.kafka.registry.as_ref().unwrap();
    assert_eq!(registry.user, "key");
    assert_eq!(
        registry.password.as_ref().map(Secret::expose),
        Some("secret")
    );
    let edited = ConnectionForm::editing(1, &definition, false);
    assert_eq!(edited.definition().unwrap(), definition);
    let stored = definition.without_password();
    let Source::Network(stored) = &stored.source else {
        panic!("not a network source");
    };
    assert_eq!(stored.kafka.registry.as_ref().unwrap().password, None);
}

#[test]
fn the_form_refuses_a_registry_without_a_web_address() {
    let mut form = kafka_form();
    form.focus_on(Field::RegistryUrl);
    form.on_paste("sr:8081");
    let error = form.definition().unwrap_err();
    assert_eq!(error.field, Field::RegistryUrl);
    let mut form = kafka_form();
    form.focus_on(Field::RegistryUser);
    form.on_paste("key");
    assert_eq!(form.definition().unwrap_err().field, Field::RegistryUrl);
}

#[test]
fn a_saved_kafka_connection_keeps_sasl_and_registry_without_secrets() {
    let mut form = kafka_form();
    form.focus_on(Field::RegistryUrl);
    form.on_paste("http://sr:8081");
    form.focus_on(Field::RegistryUser);
    form.on_paste("key");
    form.focus_on(Field::RegistryPassword);
    form.on_paste("secret");
    let definition = form.definition().unwrap();
    let entry = to_entry("k1", &definition);
    assert_eq!(entry.kind, SourceKind::Kafka);
    let json = serde_json::to_string(&entry).unwrap();
    assert!(json.contains(r#""kind":"kafka""#), "{json}");
    assert!(json.contains(r#""sasl":"scram-sha-512""#), "{json}");
    assert!(
        json.contains(r#""schemaRegistry":{"url":"http://sr:8081","username":"key"}"#),
        "{json}"
    );
    assert!(!json.contains("secret"), "no password in the file: {json}");
    assert!(!json.contains("consumerGroup"), "no default group: {json}");
    let mut read = to_definition(&entry, "/base".into());
    read.base = None;
    assert_eq!(read, definition.without_password());

    form.focus_on(Field::ConsumerGroup);
    form.on_paste("team-a.reader");
    let definition = form.definition().unwrap();
    let entry = to_entry("k1", &definition);
    let json = serde_json::to_string(&entry).unwrap();
    assert!(
        json.contains(r#""consumerGroup":"team-a.reader""#),
        "{json}"
    );
    let mut read = to_definition(&entry, "/base".into());
    read.base = None;
    assert_eq!(read, definition.without_password());
}

#[test]
fn the_settings_refuse_kafka_fields_on_other_engines() {
    let refused = |config: &str| {
        let dir = crate::common::temp_dir!(&format!("kafka-store-{}", uuid::Uuid::new_v4()));
        let store = sqln::store::Store {
            global: sqln::store::Root::global(dir.join("global")),
            project: None,
        };
        std::fs::create_dir_all(&store.global.dir).unwrap();
        std::fs::write(store.global.config_file(), config).unwrap();
        sqln::store::config::load(&store)
            .config
            .unwrap_err()
            .message
    };
    let message = refused(
        r#"{"version":1,"connections":[{"id":"r","name":"r","kind":"redis","host":"h","sasl":"plain"}]}"#,
    );
    assert!(message.contains("only for kafka"), "{message}");
    let message = refused(
        r#"{"version":1,"connections":[{"id":"k","name":"k","kind":"kafka","host":"h","database":"1"}]}"#,
    );
    assert!(message.contains("no database"), "{message}");
    let message = refused(
        r#"{"version":1,"connections":[{"id":"k","name":"k","kind":"kafka","host":"h","schemaRegistry":{"url":"sr"}}]}"#,
    );
    assert!(message.contains("http"), "{message}");
    let message = refused(
        r#"{"version":1,"connections":[{"id":"r","name":"r","kind":"redis","host":"h","consumerGroup":"g"}]}"#,
    );
    assert!(message.contains("only for kafka"), "{message}");
    let message = refused(
        r#"{"version":1,"connections":[{"id":"k","name":"k","kind":"kafka","host":"h","consumerGroup":"a b"}]}"#,
    );
    assert!(message.contains("consumerGroup"), "{message}");
    let message = refused(
        r#"{"version":1,"connections":[{"id":"r","name":"r","kind":"redis","host":"h","maxScan":10}]}"#,
    );
    assert!(message.contains("only for kafka"), "{message}");
    let message = refused(
        r#"{"version":1,"connections":[{"id":"k","name":"k","kind":"kafka","host":"h","maxScan":0}]}"#,
    );
    assert!(message.contains("maxScan"), "{message}");
}
