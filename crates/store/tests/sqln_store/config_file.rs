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

#[cfg(unix)]
#[test]
fn a_project_save_refuses_a_link_outside_the_project() {
    // Regression: a cloned project could link its settings file to a file outside it, and
    // a save replaced that file.
    let dir = temp_dir!("config-project-link");
    let outside = dir.join("outside.json");
    fs::write(&outside, "{\"version\": 1}\n").unwrap();
    let project = dir.join("project");
    let root = Root::project(&project);
    fs::create_dir_all(&root.dir).unwrap();
    std::os::unix::fs::symlink(&outside, root.config_file()).unwrap();
    let preferences = Preferences {
        page_size: Some(777),
        ..Preferences::default()
    };
    let (_, known) = config::preferences_and_hash(&root, Scope::Project).unwrap();
    let error =
        config::change_preferences(&root, Scope::Project, preferences.clone(), known).unwrap_err();
    assert_eq!(error, config::ChangeError::OutsideProject);
    assert!(error.to_string().contains("outside the project"), "{error}");
    assert_eq!(fs::read_to_string(&outside).unwrap(), "{\"version\": 1}\n");
    // A link inside the project still works.
    fs::remove_file(root.config_file()).unwrap();
    let inside = project.join("settings.json");
    fs::write(&inside, "{\"version\": 1}\n").unwrap();
    std::os::unix::fs::symlink(&inside, root.config_file()).unwrap();
    let (_, known) = config::preferences_and_hash(&root, Scope::Project).unwrap();
    config::change_preferences(&root, Scope::Project, preferences, known).unwrap();
    assert!(fs::read_to_string(&inside).unwrap().contains("777"));
    // A new project without its folder saves.
    let fresh = Root::project(&dir.join("fresh"));
    fs::create_dir_all(&fresh.base).unwrap();
    let (_, known) = config::preferences_and_hash(&fresh, Scope::Project).unwrap();
    config::change_preferences(&fresh, Scope::Project, Preferences::default(), known).unwrap();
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

#[cfg(unix)]
#[test]
fn a_prometheus_entry_keeps_its_auth_and_its_header() {
    use sqln_session::connector::target::{Address, HttpAuth, HttpOptions};
    use sqln_store::store::connection::Source;

    let dir = temp_dir!("config-prometheus");
    let store = sqln_store::store::Store {
        global: Root::global(dir.join("global")),
        project: None,
    };
    fs::create_dir_all(&store.global.dir).unwrap();
    fs::write(
        store.global.config_file(),
        r#"{"version":1,"connections":[{"id":"m","name":"metrics","kind":"prometheus","host":"h","promAuth":"bearer","promHeader":"X-Scope-OrgID: team"}]}"#,
    )
    .unwrap();
    let config = config::load(&store).config.unwrap();
    let Source::Network(target) = &config.connections[0].definition.source else {
        panic!("network")
    };
    assert_eq!(target.http.auth, HttpAuth::Bearer);
    assert_eq!(target.http.header.as_deref(), Some("X-Scope-OrgID: team"));
    assert!(matches!(target.address, Address::Tcp { port: 9090, .. }));
    let entry = config::to_entry("m", &config.connections[0].definition);
    let saved = serde_json::to_string(&entry).unwrap();
    assert!(saved.contains("\"kind\":\"prometheus\""), "{saved}");
    assert!(saved.contains("\"promAuth\":\"bearer\""), "{saved}");
    assert!(
        saved.contains("\"promHeader\":\"X-Scope-OrgID: team\""),
        "{saved}"
    );

    // A file without the fields gives Basic and no header.
    fs::write(
        store.global.config_file(),
        r#"{"version":1,"connections":[{"id":"m","name":"metrics","kind":"prometheus","host":"h"}]}"#,
    )
    .unwrap();
    let config = config::load(&store).config.unwrap();
    let Source::Network(target) = &config.connections[0].definition.source else {
        panic!("network")
    };
    assert_eq!(target.http, HttpOptions::default());

    // The fields are valid only for prometheus, and the header must be well formed.
    fs::write(
        store.global.config_file(),
        r#"{"version":1,"connections":[{"id":"p","name":"pg","kind":"postgres","host":"h","username":"u","promAuth":"bearer"}]}"#,
    )
    .unwrap();
    let error = config::load(&store).config.unwrap_err();
    assert!(error.message.contains("promAuth"), "{}", error.message);
    fs::write(
        store.global.config_file(),
        r#"{"version":1,"connections":[{"id":"m","name":"metrics","kind":"prometheus","host":"h","promHeader":"broken"}]}"#,
    )
    .unwrap();
    let error = config::load(&store).config.unwrap_err();
    assert!(error.message.contains("promHeader"), "{}", error.message);
}

#[test]
fn a_prometheus_entry_refuses_cleartext_authorization() {
    let dir = temp_dir!("config-prometheus-auth");
    let store = sqln_store::store::Store {
        global: Root::global(dir.join("global")),
        project: None,
    };
    fs::create_dir_all(&store.global.dir).unwrap();
    fs::write(
        store.global.config_file(),
        r#"{"version":1,"connections":[{"id":"m","name":"metrics","kind":"prometheus","host":"h","promAuth":"header","promHeader":"aUtHoRiZaTiOn: test-secret"}]}"#,
    )
    .unwrap();
    let error = config::load(&store).config.unwrap_err();
    assert!(error.message.contains("auth=header"), "{}", error.message);
    assert!(!error.message.contains("test-secret"));
}

#[test]
fn a_duckdb_entry_keeps_the_storage_keys_and_never_the_secret() {
    use sqln_session::connector::duckdb::{DataScheme, DuckdbSource};
    use sqln_store::store::connection::Source;

    let dir = temp_dir!("config-duckdb-storage");
    let store = sqln_store::store::Store {
        global: Root::global(dir.join("global")),
        project: None,
    };
    fs::create_dir_all(&store.global.dir).unwrap();
    let write = |text: &str| fs::write(store.global.config_file(), text).unwrap();
    write(
        r#"{"version":1,"connections":[{"id":"d","name":"sales","kind":"duckdb","file":"s3://KEY@bucket.example/sales.parquet.gz","storage":{"accessKey":"KEY","region":"us-east-1","endpoint":"https://minio.example"},"credential":"vault"}]}"#,
    );
    let config = config::load(&store).config.unwrap();
    let mut definition = config.connections[0].definition.clone();
    assert_eq!(definition.name, "sales");
    let Source::Duckdb(target) = &definition.source else {
        panic!("duckdb")
    };
    let DuckdbSource::DataUrl(url) = &target.source else {
        panic!("data url")
    };
    assert_eq!(url.scheme, DataScheme::S3);
    assert_eq!(url.stem(), "sales");
    assert_eq!(url.file_name(), "sales.parquet.gz");
    let storage = target.storage.as_ref().unwrap();
    assert_eq!(storage.access_key, "KEY");
    assert_eq!(storage.region.as_deref(), Some("us-east-1"));
    assert_eq!(storage.endpoint.as_deref(), Some("https://minio.example"));
    assert!(storage.secret.is_none());
    // The trust prompt names the endpoint, which receives the secret.
    assert_eq!(
        definition.summary(),
        "DuckDB view of s3://bucket.example/sales.parquet.gz via https://minio.example"
    );
    assert!(definition.has_credentials());
    definition.set_password(Some(sqln_session::connector::target::Secret::new("SECRET")));
    assert_eq!(
        definition
            .password()
            .map(|secret| secret.expose().to_owned())
            .as_deref(),
        Some("SECRET")
    );
    let entry = config::to_entry("d", &definition);
    let saved = serde_json::to_string(&entry).unwrap();
    assert!(
        saved.contains("\"storage\":{\"accessKey\":\"KEY\""),
        "{saved}"
    );
    assert!(!saved.contains("SECRET"), "{saved}");
    assert!(
        saved.contains("\"file\":\"s3://bucket.example/sales.parquet.gz\""),
        "{saved}"
    );
    assert!(!saved.contains("KEY@"), "{saved}");

    // The keys need a bucket URL, and the access key cannot be empty.
    for (file, storage, reason) in [
        (
            "https://h/a.csv",
            r#","storage":{"accessKey":"KEY"}"#,
            "storage: Only a DuckDB connection with an s3, gs, or azure URL takes storage keys.",
        ),
        (
            "s3://bucket.example/a.csv",
            r#","storage":{"accessKey":""}"#,
            "storage: The access key is empty.",
        ),
        (
            "sftp://h/a.csv",
            "",
            "file: The scheme sftp does not read a data file. Use http, https, s3, gs, azure, or hf.",
        ),
        (
            "https://h/a.gz",
            "",
            "file: The address has no data suffix (csv, tsv, json, jsonl, ndjson, parquet, each with or without .gz or .zst).",
        ),
    ] {
        write(&format!(
            r#"{{"version":1,"connections":[{{"id":"d","name":"sales","kind":"duckdb","file":"{file}"{storage}}}]}}"#
        ));
        let error = config::load(&store).config.unwrap_err();
        assert!(error.message.contains(reason), "{file}: {}", error.message);
    }
    // A compressed local file and a plain URL stay valid without keys. A file without a
    // data suffix stays a database file.
    for file in [
        "data/sales.csv.gz",
        "data/sales.parquet.ZST",
        "https://h/sales.csv",
        "app.gz",
    ] {
        write(&format!(
            r#"{{"version":1,"connections":[{{"id":"d","name":"sales","kind":"duckdb","file":"{file}"}}]}}"#
        ));
        let config = config::load(&store).config.unwrap();
        let entry = config::to_entry("d", &config.connections[0].definition);
        assert_eq!(entry.file.as_deref(), Some(file));
        assert!(entry.storage.is_none());
    }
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

#[test]
fn the_command_before_a_connection_stays_in_the_file_and_bad_choices_are_refused() {
    let dir = temp_dir!("config-pre-connect");
    let store = sqln_store::store::Store {
        global: Root::global(dir.join("global")),
        project: None,
    };
    fs::create_dir_all(&store.global.dir).unwrap();
    let load = |connection: &str| {
        let text = format!(r#"{{"version":1,"connections":[{connection}]}}"#);
        fs::write(store.global.config_file(), text).unwrap();
        config::load(&store).config
    };
    let command = "ssh -N -L $SQLN_LOCAL_PORT:$SQLN_HOST:$SQLN_PORT bastion";
    let config = load(&format!(
        r#"{{"id":"p","name":"pg","kind":"postgres","host":"db","username":"u","preConnect":"{command}"}}"#
    ))
    .unwrap();
    let definition = &config.connections[0].definition;
    assert_eq!(definition.pre_connect.as_deref(), Some(command));
    let entry = config::to_entry("p", definition);
    assert_eq!(entry.pre_connect.as_deref(), Some(command));
    let plain = load(r#"{"id":"p","name":"pg","kind":"postgres","host":"db","username":"u"}"#);
    let entry = config::to_entry("p", &plain.unwrap().connections[0].definition);
    assert!(
        !serde_json::to_string(&entry)
            .unwrap()
            .contains("preConnect")
    );
    for connection in [
        r#"{"id":"s","name":"s","kind":"sqlite","file":"a.db","preConnect":"x $SQLN_LOCAL_PORT"}"#,
        r#"{"id":"k","name":"k","kind":"kafka","host":"b","preConnect":"x $SQLN_LOCAL_PORT"}"#,
        r#"{"id":"p","name":"p","kind":"postgres","host":"db","username":"u","preConnect":"ssh -L 1:db:2 b"}"#,
        r#"{"id":"c","name":"c","kind":"clickhouse","host":"10.0.0.1","username":"u","preConnect":"x $SQLN_LOCAL_PORT"}"#,
        r#"{"id":"q","name":"q","kind":"cassandra","host":"db","preConnect":"x $SQLN_LOCAL_PORT"}"#,
    ] {
        let error = load(connection).unwrap_err();
        assert!(error.message.contains("preConnect"), "{}", error.message);
    }
}

#[test]
fn a_cassandra_entry_keeps_its_keyspace_and_refuses_a_socket() {
    use sqln_session::connector::target::{Address, Engine};
    use sqln_store::store::connection::Source;

    let dir = temp_dir!("config-cassandra");
    let store = sqln_store::store::Store {
        global: Root::global(dir.join("global")),
        project: None,
    };
    fs::create_dir_all(&store.global.dir).unwrap();
    let load = |connection: &str| {
        let text = format!(r#"{{"version":1,"connections":[{connection}]}}"#);
        fs::write(store.global.config_file(), text).unwrap();
        config::load(&store).config
    };
    let config =
        load(r#"{"id":"q","name":"cluster","kind":"cassandra","host":"db","database":"shop"}"#)
            .unwrap();
    let definition = &config.connections[0].definition;
    let Source::Network(target) = &definition.source else {
        panic!("network")
    };
    assert_eq!(target.engine, Engine::Cassandra);
    assert_eq!(target.database.as_deref(), Some("shop"));
    assert_eq!(
        target.address,
        Address::Tcp {
            host: "db".into(),
            port: 9042
        }
    );
    let saved = serde_json::to_string(&config::to_entry("q", definition)).unwrap();
    assert!(saved.contains("\"kind\":\"cassandra\""), "{saved}");
    assert!(saved.contains("\"database\":\"shop\""), "{saved}");
    for connection in [
        r#"{"id":"q","name":"q","kind":"cassandra","host":"/tmp/socket"}"#,
        r#"{"id":"q","name":"q","kind":"cassandra","host":"db","database":"bad-name"}"#,
    ] {
        assert!(load(connection).is_err(), "{connection}");
    }
}

#[cfg(unix)]
#[test]
fn a_loki_entry_uses_its_own_http_keys() {
    use sqln_session::connector::target::{Address, HttpAuth};
    use sqln_store::store::connection::Source;

    let dir = temp_dir!("config-loki");
    let store = sqln_store::store::Store {
        global: Root::global(dir.join("global")),
        project: None,
    };
    fs::create_dir_all(&store.global.dir).unwrap();
    fs::write(store.global.config_file(), r#"{"version":1,"connections":[{"id":"l","name":"logs","kind":"loki","host":"h","lokiAuth":"header","lokiHeader":"X-Scope-OrgID: team"}]}"#).unwrap();
    let config = config::load(&store).config.unwrap();
    let definition = &config.connections[0].definition;
    let Source::Network(target) = &definition.source else {
        panic!("network")
    };
    assert_eq!(target.http.auth, HttpAuth::Header);
    assert!(matches!(target.address, Address::Tcp { port: 3100, .. }));
    let saved = serde_json::to_value(config::to_entry("l", definition)).unwrap();
    assert_eq!(saved["lokiAuth"], "header");
    assert_eq!(saved["lokiHeader"], "X-Scope-OrgID: team");
    assert!(saved.get("promAuth").is_none());
}

#[test]
fn a_save_refuses_a_file_that_another_program_changed_after_the_read() {
    let dir = temp_dir!("config-changed");
    let root = Root::global(dir.join("global"));
    fs::create_dir_all(root.config_file().parent().unwrap()).unwrap();
    fs::write(root.config_file(), "{\"version\": 1}\n").unwrap();
    let (_, known) = config::preferences_and_hash(&root, Scope::Global).unwrap();
    let outside = "{\"version\": 1, \"preferences\": {\"pageSize\": 5}}\n";
    fs::write(root.config_file(), outside).unwrap();
    let preferences = Preferences {
        page_size: Some(777),
        ..Preferences::default()
    };
    let error = config::change_preferences(&root, Scope::Global, preferences, known).unwrap_err();
    assert!(matches!(error, config::ChangeError::Changed(_)), "{error}");
    assert_eq!(error.to_string(), sqln_core::text::SETTINGS_CHANGED_OUTSIDE);
    assert_eq!(fs::read_to_string(root.config_file()).unwrap(), outside);
}

#[test]
fn the_password_command_stays_in_the_file_and_bad_choices_are_refused() {
    let dir = temp_dir!("config-password-command");
    let store = sqln_store::store::Store {
        global: Root::global(dir.join("global")),
        project: None,
    };
    fs::create_dir_all(&store.global.dir).unwrap();
    let load = |connection: &str| {
        let text = format!(r#"{{"version":1,"connections":[{connection}]}}"#);
        fs::write(store.global.config_file(), text).unwrap();
        config::load(&store).config
    };
    let command = "aws rds generate-db-auth-token --hostname $SQLN_HOST --port $SQLN_PORT --username $SQLN_USER";
    let config = load(&format!(
        r#"{{"id":"p","name":"pg","kind":"postgres","host":"db","username":"u","passwordCommand":"{command}"}}"#
    ))
    .unwrap();
    let definition = &config.connections[0].definition;
    assert_eq!(definition.password_command.as_deref(), Some(command));
    assert_eq!(
        definition.trusted_command().as_deref(),
        Some(format!("password: {command}").as_str())
    );
    let entry = config::to_entry("p", definition);
    assert_eq!(entry.password_command.as_deref(), Some(command));
    let plain = load(r#"{"id":"p","name":"pg","kind":"postgres","host":"db","username":"u"}"#);
    let entry = config::to_entry("p", &plain.unwrap().connections[0].definition);
    assert!(
        !serde_json::to_string(&entry)
            .unwrap()
            .contains("passwordCommand")
    );
    for connection in [
        r#"{"id":"s","name":"s","kind":"sqlite","file":"a.db","passwordCommand":"echo x"}"#,
        r#"{"id":"r","name":"r","kind":"redis","host":"db","passwordCommand":"echo x"}"#,
        r#"{"id":"e","name":"e","kind":"postgres","host":"db","username":"u","passwordCommand":"  "}"#,
        r#"{"id":"b","name":"b","kind":"postgres","host":"db","username":"u","passwordCommand":"echo x","preConnect":"ssh -L $SQLN_LOCAL_PORT:db:1 b"}"#,
    ] {
        let error = load(connection).unwrap_err();
        assert!(
            error.message.contains("passwordCommand"),
            "{}",
            error.message
        );
    }
}

#[test]
fn each_command_field_has_its_own_trust() {
    // Regression: a command before the connection that started with the prefix of a
    // password had the key of that password.
    let dir = temp_dir!("config-command-trust");
    let store = sqln_store::store::Store {
        global: Root::global(dir.join("global")),
        project: None,
    };
    fs::create_dir_all(&store.global.dir).unwrap();
    let trusted = |fields: &str| {
        let comma = if fields.is_empty() { "" } else { "," };
        let text = format!(
            r#"{{"version":1,"connections":[{{"id":"p","name":"pg","kind":"postgres","host":"db","username":"u"{comma}{fields}}}]}}"#
        );
        fs::write(store.global.config_file(), text).unwrap();
        config::load(&store).config.unwrap().connections[0]
            .definition
            .trusted_command()
            .map(|command| command.into_owned())
    };
    let command = "ssh -L $SQLN_LOCAL_PORT:db:5432 b";
    assert_eq!(
        trusted(&format!(r#""preConnect":"{command}""#)).as_deref(),
        Some(command),
        "a command before the connection keeps its key"
    );
    assert_eq!(
        trusted(&format!(r#""passwordCommand":"{command}""#)).as_deref(),
        Some(format!("password: {command}").as_str())
    );
    let prefixed = format!("password: {command}");
    assert_eq!(
        trusted(&format!(r#""preConnect":"{prefixed}""#)).as_deref(),
        Some(format!("before: {prefixed}").as_str())
    );
    assert_eq!(trusted(""), None);
}

#[test]
fn the_hidden_columns_stay_in_the_file_and_a_bad_list_is_refused() {
    let dir = temp_dir!("config-mask-columns");
    let store = sqln_store::store::Store {
        global: Root::global(dir.join("global")),
        project: None,
    };
    fs::create_dir_all(&store.global.dir).unwrap();
    let load = |connection: &str| {
        let text = format!(r#"{{"version":1,"connections":[{connection}]}}"#);
        fs::write(store.global.config_file(), text).unwrap();
        config::load(&store).config
    };
    let config = load(
        r#"{"id":"p","name":"pg","kind":"postgres","host":"db","username":"u","maskColumns":["email","card_*"]}"#,
    )
    .unwrap();
    let definition = &config.connections[0].definition;
    assert_eq!(definition.mask_columns, ["email", "card_*"]);
    let entry = config::to_entry("p", definition);
    assert_eq!(entry.mask_columns, ["email", "card_*"]);
    assert!(definition.settings(&Default::default()).mask.is_some());
    let plain = load(r#"{"id":"p","name":"pg","kind":"postgres","host":"db","username":"u"}"#);
    let entry = config::to_entry("p", &plain.unwrap().connections[0].definition);
    assert!(
        !serde_json::to_string(&entry)
            .unwrap()
            .contains("maskColumns")
    );
    let long = format!(
        r#"{{"id":"p","name":"pg","kind":"postgres","host":"db","username":"u","maskColumns":["{}"]}}"#,
        "x".repeat(129)
    );
    let error = load(&long).unwrap_err();
    assert!(error.message.contains("maskColumns"), "{}", error.message);
    let file = format!(
        r#"{{"id":"f","name":"db","kind":"sqlite","file":"/tmp/db.sqlite","maskColumns":["{}"]}}"#,
        "x".repeat(129)
    );
    let error = load(&file).unwrap_err();
    assert!(error.message.contains("maskColumns"), "{}", error.message);
    let control = load(
        r#"{"id":"p","name":"pg","kind":"postgres","host":"db","username":"u","maskColumns":["a\u0007b"]}"#,
    )
    .unwrap_err();
    assert!(
        control.message.contains("maskColumns"),
        "{}",
        control.message
    );
}

#[test]
fn the_startup_sql_stays_in_the_file_and_a_source_or_a_guard_refuses_it() {
    let dir = temp_dir!("config-startup-sql");
    let store = sqln_store::store::Store {
        global: Root::global(dir.join("global")),
        project: None,
    };
    fs::create_dir_all(&store.global.dir).unwrap();
    let load = |connection: &str| {
        let text = format!(r#"{{"version":1,"connections":[{connection}]}}"#);
        fs::write(store.global.config_file(), text).unwrap();
        config::load(&store).config
    };
    let config = load(
        r#"{"id":"p","name":"pg","kind":"postgres","host":"db","username":"u","startupSql":"SET search_path = app"}"#,
    )
    .unwrap();
    let definition = &config.connections[0].definition;
    assert_eq!(
        definition.startup_sql.as_deref(),
        Some("SET search_path = app")
    );
    assert_eq!(
        config::to_entry("p", definition).startup_sql.as_deref(),
        Some("SET search_path = app")
    );
    assert_eq!(
        definition
            .settings(&Default::default())
            .startup_sql
            .as_deref(),
        Some("SET search_path = app")
    );
    let redis = load(r#"{"id":"r","name":"r","kind":"redis","host":"db","startupSql":"PING"}"#)
        .unwrap_err();
    assert!(
        redis.message.contains("Startup SQL applies"),
        "{}",
        redis.message
    );
    let guarded = load(
        r#"{"id":"p","name":"pg","kind":"postgres","host":"db","username":"u","readOnly":true,"startupSql":"SET search_path = app; DELETE FROM t"}"#,
    )
    .unwrap_err();
    assert!(guarded.message.contains("read-only"), "{}", guarded.message);
    let settings = load(
        r#"{"id":"p","name":"pg","kind":"postgres","host":"db","username":"u","production":true,"startupSql":"SET search_path = app"}"#,
    );
    assert!(
        settings.is_ok(),
        "a production connection keeps a session setting"
    );
}
