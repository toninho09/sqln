use std::fs;

use sqln_store::store::config::{self, Preferences};
use sqln_store::store::{Root, Scope};
use sqln_testkit::temp_dir;

#[cfg(unix)]
#[test]
fn a_save_writes_through_a_linked_configuration() {
    let dir = temp_dir!("config-link");
    let dotfiles = dir.join("dotfiles");
    fs::create_dir_all(&dotfiles).unwrap();
    let target = dotfiles.join("config.json");
    fs::write(&target, "{\"version\": 1}\n").unwrap();
    let root = Root::global(dir.join("global"));
    fs::create_dir_all(root.config_file().parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&target, root.config_file()).unwrap();
    let preferences = Preferences {
        page_size: Some(777),
        ..Preferences::default()
    };
    let (_, known) = config::preferences_and_hash(&root, Scope::Global).unwrap();
    config::change_preferences(&root, Scope::Global, preferences, known).unwrap();
    let link = fs::symlink_metadata(root.config_file()).unwrap();
    assert!(link.file_type().is_symlink(), "the link stays");
    let text = fs::read_to_string(&target).unwrap();
    assert!(text.contains("777"), "{text}");
}

#[test]
fn the_max_scan_of_the_project_wins_over_the_global_value() {
    let dir = temp_dir!("config-max-scan");
    let store = sqln_store::store::Store {
        global: Root::global(dir.join("global")),
        project: Some(Root::project(&dir.join("repo"))),
    };
    let write = |root: &Root, text: &str| {
        fs::create_dir_all(&root.dir).unwrap();
        fs::write(root.config_file(), text).unwrap();
    };
    let project = store.project.clone().unwrap();
    write(
        &store.global,
        r#"{"version":1,"preferences":{"maxScan":300}}"#,
    );
    write(&project, r#"{"version":1}"#);
    assert_eq!(config::load(&store).config.unwrap().max_scan, Some(300));
    write(&project, r#"{"version":1,"preferences":{"maxScan":200}}"#);
    assert_eq!(config::load(&store).config.unwrap().max_scan, Some(200));
    write(&project, r#"{"version":1,"preferences":{"maxScan":0}}"#);
    let error = config::load(&store).config.unwrap_err();
    assert!(error.message.contains("maxScan"), "{}", error.message);
}

#[test]
fn the_batch_of_the_preferences_reaches_a_kafka_connection_that_sets_none() {
    use sqln_store::store::connection::Source;

    let dir = temp_dir!("config-batch-preferences");
    let store = sqln_store::store::Store {
        global: Root::global(dir.join("global")),
        project: Some(Root::project(&dir.join("project"))),
    };
    for root in [&store.global, store.project.as_ref().unwrap()] {
        fs::create_dir_all(&root.dir).unwrap();
    }
    let global = r#"{"version":1,"preferences":{"batchMessages":64},"connections":[
        {"id":"k","name":"orders","kind":"kafka","host":"localhost","port":9092},
        {"id":"o","name":"other","kind":"kafka","host":"localhost","port":9092,"batchMessages":8},
        {"id":"p","name":"app","kind":"postgres","host":"localhost","username":"u"}]}"#;
    fs::write(store.global.config_file(), global).unwrap();
    let project = store.project.as_ref().unwrap();
    fs::write(
        project.config_file(),
        r#"{"version":1,"preferences":{"batchBytes":4096}}"#,
    )
    .unwrap();
    let config = config::load(&store).config.unwrap();
    // The project wins over the global value, field by field.
    assert_eq!(
        (config.batch_messages, config.batch_bytes),
        (Some(64), Some(4096))
    );
    let batch = |index: usize| match &config.connections[index].definition.source {
        Source::Network(target) => target.kafka.batch(),
        _ => panic!("network"),
    };
    assert_eq!(batch(0), (64, 4096));
    assert_eq!(
        batch(1),
        (8, 4096),
        "the connection wins over the preferences"
    );
    fs::write(
        project.config_file(),
        r#"{"version":1,"preferences":{"batchMessages":0}}"#,
    )
    .unwrap();
    let error = config::load(&store).config.unwrap_err();
    assert!(error.message.contains("batchMessages"), "{}", error.message);
}

#[test]
fn an_elasticsearch_entry_keeps_its_cloud_id_and_api_key_choice() {
    use sqln_session::connector::target::{Address, Tls};
    use sqln_store::store::connection::Source;

    let dir = temp_dir!("config-elastic");
    let store = sqln_store::store::Store {
        global: Root::global(dir.join("global")),
        project: None,
    };
    fs::create_dir_all(&store.global.dir).unwrap();
    // `us-east-1.aws.found.io$abc123$kib456` in Base64.
    let cloud = "dep:dXMtZWFzdC0xLmF3cy5mb3VuZC5pbyRhYmMxMjMka2liNDU2";
    let text = format!(
        r#"{{"version":1,"connections":[{{"id":"e","name":"search","kind":"elasticsearch","elasticAuth":"apiKey","cloudId":"{cloud}"}}]}}"#
    );
    fs::write(store.global.config_file(), text).unwrap();
    let config = config::load(&store).config.unwrap();
    let Source::Network(target) = &config.connections[0].definition.source else {
        panic!("network")
    };
    assert!(target.elastic.api_key);
    assert_eq!(target.elastic.cloud_id.as_deref(), Some(cloud));
    assert_eq!(
        target.address,
        Address::Tcp {
            host: "abc123.us-east-1.aws.found.io".into(),
            port: 443
        }
    );
    assert!(matches!(target.tls, Tls::Verify(_)));
    let entry = config::to_entry("e", &config.connections[0].definition);
    let saved = serde_json::to_string(&entry).unwrap();
    assert!(saved.contains("\"kind\":\"elasticsearch\""), "{saved}");
    assert!(saved.contains("\"elasticAuth\":\"apiKey\""), "{saved}");
    assert!(
        saved.contains(&format!("\"cloudId\":\"{cloud}\"")),
        "{saved}"
    );

    fs::write(
        store.global.config_file(),
        r#"{"version":1,"connections":[{"id":"p","name":"pg","kind":"postgres","host":"h","username":"u","elasticAuth":"apiKey"}]}"#,
    )
    .unwrap();
    let error = config::load(&store).config.unwrap_err();
    assert!(error.message.contains("elasticAuth"), "{}", error.message);
}

#[test]
fn a_kafka_entry_keeps_its_batch_and_refuses_a_zero_or_another_engine() {
    use sqln_store::store::connection::Source;

    let dir = temp_dir!("config-kafka-batch");
    let store = sqln_store::store::Store {
        global: Root::global(dir.join("global")),
        project: None,
    };
    fs::create_dir_all(&store.global.dir).unwrap();
    let write = |text: &str| fs::write(store.global.config_file(), text).unwrap();
    write(
        r#"{"version":1,"connections":[{"id":"k","name":"orders","kind":"kafka","host":"localhost","port":9092,"batchMessages":16,"batchBytes":4096}]}"#,
    );
    let config = config::load(&store).config.unwrap();
    let Source::Network(target) = &config.connections[0].definition.source else {
        panic!("network")
    };
    assert_eq!(target.kafka.batch(), (16, 4096));
    let entry = config::to_entry("k", &config.connections[0].definition);
    let saved = serde_json::to_string(&entry).unwrap();
    assert!(saved.contains("\"batchMessages\":16"), "{saved}");
    assert!(saved.contains("\"batchBytes\":4096"), "{saved}");
    write(
        r#"{"version":1,"connections":[{"id":"k","name":"orders","kind":"kafka","host":"localhost","port":9092,"batchMessages":0}]}"#,
    );
    let error = config::load(&store).config.unwrap_err();
    assert!(error.message.contains("batchMessages"), "{}", error.message);
    write(
        r#"{"version":1,"connections":[{"id":"p","name":"app","kind":"postgres","host":"localhost","username":"u","batchMessages":16}]}"#,
    );
    let error = config::load(&store).config.unwrap_err();
    assert!(
        error.message.contains("valid only for kafka"),
        "{}",
        error.message
    );
}
