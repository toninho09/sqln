// Tests of the connection text. They need no server.

use std::path::PathBuf;

use sqln_session::connector::target::{
    Address, ClientCertificate, Engine, Secret, Tls, TlsFiles, cloud_id_address, parse_uri,
};

#[test]
fn a_full_text_gives_each_part() {
    let target = parse_uri("postgres://app:s3cret@db.example.test:6543/sales").unwrap();
    assert_eq!(target.engine, Engine::Postgres);
    assert_eq!(
        target.address,
        Address::Tcp {
            host: "db.example.test".into(),
            port: 6543
        }
    );
    assert_eq!(target.user, "app");
    assert_eq!(target.password, Some(Secret::new("s3cret")));
    assert_eq!(target.database.as_deref(), Some("sales"));
}

#[test]
fn prometheus_prompts_only_when_authentication_needs_a_secret() {
    for (uri, password, prompt) in [
        ("prometheus://host", false, None),
        ("prometheus://user@host", true, None),
        (
            "prometheus://host?auth=bearer",
            true,
            Some("Prometheus token: "),
        ),
        (
            "prometheus://host?auth=header",
            true,
            Some("Prometheus Authorization header value: "),
        ),
        ("prometheus://host?header=X-Scope-OrgID:team", false, None),
        ("prometheus://host?auth=bearer&auth=basic", false, None),
    ] {
        let target = parse_uri(uri).unwrap();
        assert_eq!(target.needs_password(), password, "{uri}");
        assert_eq!(target.secret_prompt().as_deref(), prompt, "{uri}");
    }
}

#[test]
fn loki_prompts_for_the_authorization_secret() {
    let target = parse_uri("loki://host?auth=header&header=X-Scope-OrgID%3A%20team").unwrap();
    assert!(target.needs_password());
    assert_eq!(
        target.secret_prompt().as_deref(),
        Some("Loki Authorization header value: ")
    );
    assert_eq!(target.http.header.as_deref(), Some("X-Scope-OrgID: team"));
    assert!(parse_uri("loki://host/database").is_err());
    assert!(parse_uri("loki://host?header=invalid").is_err());
}

#[test]
fn each_engine_has_its_scheme_and_port() {
    for (uri, engine, port) in [
        ("postgres://u@h", Engine::Postgres, 5432),
        ("postgresql://u@h", Engine::Postgres, 5432),
        ("mysql://u@h", Engine::MySql, 3306),
        ("mariadb://u@h", Engine::MySql, 3306),
        ("redis://u@h", Engine::Redis, 6379),
        ("valkey://u@h", Engine::Redis, 6379),
        ("loki://h", Engine::Loki, 3100),
    ] {
        let target = parse_uri(uri).unwrap();
        assert_eq!(target.engine, engine);
        assert_eq!(
            target.address,
            Address::Tcp {
                host: "h".into(),
                port
            }
        );
        assert_eq!(target.password, None);
        assert_eq!(target.database, None);
    }
}

#[test]
fn percent_codes_keep_special_characters() {
    let target = parse_uri("mysql://a%40b:p%40ss%3Aw%2Frd@h/d%20b").unwrap();
    assert_eq!(target.user, "a@b");
    assert_eq!(target.password, Some(Secret::new("p@ss:w/rd")));
    assert_eq!(target.database.as_deref(), Some("d b"));
}

#[test]
fn an_ipv6_address_uses_brackets() {
    let target = parse_uri("postgres://u@[::1]:7000/d").unwrap();
    assert_eq!(
        target.address,
        Address::Tcp {
            host: "::1".into(),
            port: 7000
        }
    );
    assert_eq!(target.tls, Tls::Auto);
}

#[test]
fn a_socket_comes_from_a_parameter() {
    let target = parse_uri("postgres://u@/d?host=%2Fvar%2Frun%2Fpostgresql").unwrap();
    assert_eq!(
        target.address,
        Address::Socket("/var/run/postgresql".into())
    );
    let target = parse_uri("mysql://u@/d?socket=/tmp/mysql.sock").unwrap();
    assert_eq!(target.address, Address::Socket("/tmp/mysql.sock".into()));
    assert_eq!(target.tls, Tls::Auto);
    assert_eq!(target.first_tls(), Tls::Disabled);
    assert!(parse_uri("mysql://u@h/d?socket=/tmp/mysql.sock").is_err());
}

#[test]
fn without_a_choice_local_addresses_try_no_tls_first_and_remote_addresses_verify() {
    for host in ["localhost", "LOCALHOST", "127.0.0.1", "127.1.2.3", "[::1]"] {
        let target = parse_uri(&format!("postgres://u@{host}/d")).unwrap();
        assert_eq!(target.tls, Tls::Auto, "{host}");
        assert_eq!(target.first_tls(), Tls::Disabled, "{host}");
        // Regression: a command before the connection forwards the port to another
        // machine, but it tried without TLS first.
        let mut forwarded = target.clone();
        forwarded.local_port = Some(40_000);
        assert_eq!(
            forwarded.first_tls(),
            Tls::Verify(TlsFiles::default()),
            "{host}"
        );
    }
    for host in [
        "db.example.test",
        "10.0.0.5",
        "128.0.0.1",
        "[2001:db8::1]",
        "localhost.example.test",
    ] {
        let target = parse_uri(&format!("mysql://u@{host}/d")).unwrap();
        assert_eq!(target.tls, Tls::Auto, "{host}");
        assert_eq!(
            target.first_tls(),
            Tls::Verify(TlsFiles::default()),
            "{host}"
        );
    }
}

#[test]
fn tls_files_without_sslmode_ask_for_tls() {
    let target = parse_uri("postgres://u@localhost/d?sslrootcert=/c/ca.pem").unwrap();
    assert_eq!(
        target.tls,
        Tls::Verify(TlsFiles {
            ca: Some(PathBuf::from("/c/ca.pem")),
            client: None,
        })
    );
}

#[test]
fn only_an_explicit_value_removes_tls_from_a_remote_address() {
    let target = parse_uri("postgres://u@db.example.test/d?sslmode=disable").unwrap();
    assert_eq!(target.tls, Tls::Disabled);
    let target = parse_uri("postgres://u@localhost/d?sslmode=require").unwrap();
    assert_eq!(target.tls, Tls::Verify(TlsFiles::default()));
}

#[test]
fn modes_with_a_fallback_to_plain_text_fail() {
    for mode in ["prefer", "allow", "PREFER"] {
        let error = parse_uri(&format!("postgres://u@h/d?sslmode={mode}")).unwrap_err();
        assert!(error.contains("fall back"), "{error}");
        assert!(error.contains("omit sslmode"), "{error}");
    }
}

#[test]
fn tls_files_go_to_the_target() {
    let target = parse_uri(
        "postgres://u@h/d?sslmode=verify-full&sslrootcert=/c/ca.pem&sslcert=/c/a.pem&sslkey=/c/a.key",
    )
    .unwrap();
    assert_eq!(
        target.tls,
        Tls::Verify(TlsFiles {
            ca: Some(PathBuf::from("/c/ca.pem")),
            client: Some(ClientCertificate {
                certificate: "/c/a.pem".into(),
                key: "/c/a.key".into(),
            }),
        })
    );
}

#[test]
fn incomplete_or_contradictory_tls_files_fail() {
    assert!(parse_uri("postgres://u@h/d?sslcert=/a").is_err());
    assert!(parse_uri("postgres://u@h/d?sslkey=/a").is_err());
    assert!(parse_uri("postgres://u@h/d?sslmode=disable&sslrootcert=/a").is_err());
}

#[test]
fn bad_texts_fail_with_a_message() {
    for uri in [
        "",
        "plain text",
        "oracle://u@h/d",
        "postgres://h/d",
        "postgres://u@/d",
        "postgres://u@h:port/d",
        "postgres://u@h:99999/d",
        "postgres://u@[::1/d",
        "postgres://u@h/d?unknown=1",
        "postgres://u%zz@h/d",
    ] {
        assert!(parse_uri(uri).is_err(), "{uri}");
    }
}

#[test]
fn no_error_or_debug_text_shows_the_password() {
    let password = "hunter2-secret";
    for uri in [
        format!("oracle://u:{password}@h/d"),
        format!("postgres://u:{password}@h:port/d"),
        format!("postgres://u:{password}@h/d?unknown=1"),
        format!("postgres://u:{password}%zz@h/d"),
        format!("postgres://u:{password}@/d"),
        format!("postgres:u:{password}@h"),
    ] {
        let error = parse_uri(&uri).unwrap_err();
        assert!(!error.contains(password), "{error}");
    }
    let target = parse_uri(&format!("postgres://u:{password}@h/d")).unwrap();
    assert!(!format!("{target:?}").contains(password));
    assert!(!target.label().contains(password));
}

#[test]
fn the_label_names_the_place() {
    assert_eq!(parse_uri("postgres://u:p@h:1/d").unwrap().label(), "h:1/d");
    assert_eq!(parse_uri("mysql://u@h").unwrap().label(), "h:3306");
    assert_eq!(parse_uri("mysql://u@/d?socket=/s").unwrap().label(), "/s/d");
}

#[test]
fn a_hidden_connection_text_keeps_its_length_and_its_other_parts() {
    use sqln_session::connector::target::hide_uri_password;
    let hide = |uri: &str| hide_uri_password(uri, '*');
    assert_eq!(
        hide("postgres://u:pass@host/db"),
        "postgres://u:****@host/db"
    );
    assert_eq!(
        hide("postgres://u:p@ss@host/db"),
        "postgres://u:****@host/db"
    );
    assert_eq!(hide("postgres://u@host/db"), "postgres://u@host/db");
    assert_eq!(hide("postgres://host:5432/db"), "postgres://host:5432/db");
    assert_eq!(hide("postgres://u:pa"), "postgres://u:**");
    assert_eq!(hide("not a uri"), "not a uri");
    assert_eq!(hide("postgres://u:ab/cd@h/d"), "postgres://u:*****@h/d");
    assert_eq!(hide("postgres://u:pa?ss@h/d"), "postgres://u:*****@h/d");
    assert_eq!(hide("postgres://u:12/34@h/d"), "postgres://u:*****@h/d");
    assert_eq!(hide("postgres://u:12?34@h/d"), "postgres://u:*****@h/d");
    assert_eq!(hide("postgres://u:pa/ss"), "postgres://u:*****");
    assert_eq!(hide("postgres://u:pa?ss"), "postgres://u:*****");
    assert_eq!(hide("postgres://h:5432/d?x=1"), "postgres://h:5432/d?x=1");
    assert_eq!(
        hide("postgres://h:5432/d?application_name=a@b"),
        "postgres://h:5432/d?application_name=a@b"
    );
    assert_eq!(hide("postgres://u:12"), "postgres://u:**");
    assert_eq!(
        hide("elasticsearch://h:9200?auth=apikey"),
        "elasticsearch://h:9200?auth=apikey"
    );
    let uri = "mysql://ação:日本語@host/db?sslmode=disable";
    assert_eq!(hide(uri).chars().count(), uri.chars().count());
    assert!(!hide(uri).contains("日本語"));
}

#[test]
fn the_mask_hides_the_password_that_the_reading_finds() {
    use sqln_session::connector::target::hide_uri_password;
    for uri in [
        "postgres://u:pass@host/db",
        "postgres://u:p@ss@host/db",
        "postgres://u:12@h:5432/d?sslmode=disable",
        "mysql://u:a%2Fb@h/d",
        "redis://:s3cret@127.0.0.1/3",
        "mongodb://u:9200@a:1/d",
        "elasticsearch://u:secret@h:9200?auth=basic",
    ] {
        let password = parse_uri(uri).unwrap().password.unwrap();
        let hidden = hide_uri_password(uri, '*');
        let masked = uri.chars().filter(|c| *c != '*').count()
            - hidden.chars().filter(|c| *c != '*').count();
        let raw = uri.split_once("://").unwrap().1.rsplit_once('@').unwrap().0;
        let raw = raw.split_once(':').unwrap().1;
        assert_eq!(masked, raw.chars().count(), "{uri}");
        assert!(!hidden.contains(raw), "{uri}");
        assert!(!password.expose().is_empty());
    }
}

#[test]
fn redis_works_without_a_user() {
    let target = parse_uri("redis://:s3cret@127.0.0.1/3").unwrap();
    assert_eq!(target.user, "");
    assert_eq!(target.password, Some(Secret::new("s3cret")));
    assert_eq!(target.database.as_deref(), Some("3"));
    assert_eq!(target.tls, Tls::Auto);

    let target = parse_uri("redis://127.0.0.1").unwrap();
    assert_eq!(target.password, None);
    assert_eq!(target.database, None);
}

#[test]
fn a_redis_database_is_a_number() {
    let error = parse_uri("redis://h/sales").unwrap_err();
    assert!(error.contains("must be a number"), "{error}");
}

#[test]
fn a_remote_redis_address_verifies_tls_first() {
    let target = parse_uri("redis://cache.example.test").unwrap();
    assert_eq!(target.tls, Tls::Auto);
    assert_eq!(target.first_tls(), Tls::Verify(TlsFiles::default()));

    let target = parse_uri("redis://cache.example.test?sslmode=disable").unwrap();
    assert_eq!(target.tls, Tls::Disabled);
}

#[test]
fn the_tls_schemes_always_use_tls() {
    for uri in ["rediss://127.0.0.1", "valkeys://127.0.0.1"] {
        let target = parse_uri(uri).unwrap();
        assert_eq!(target.engine, Engine::Redis);
        assert_eq!(target.tls, Tls::Verify(TlsFiles::default()));
    }
    let error = parse_uri("rediss://h?sslmode=disable").unwrap_err();
    assert!(error.contains("always uses TLS"), "{error}");
}

#[test]
fn a_databricks_text_gives_the_token_the_catalog_and_the_warehouse() {
    let target =
        parse_uri("databricks://:dapi-token@adb-1.azuredatabricks.net/main?warehouse=abc123")
            .unwrap();
    assert_eq!(target.engine, Engine::Databricks);
    assert_eq!(target.user, "");
    assert_eq!(target.password, Some(Secret::new("dapi-token")));
    assert_eq!(target.database.as_deref(), Some("main"));
    assert_eq!(target.databricks.warehouse, "abc123");
    assert_eq!(
        target.address,
        Address::Tcp {
            host: "adb-1.azuredatabricks.net".into(),
            port: 443
        }
    );
    assert_eq!(target.tls, Tls::Auto);

    let target = parse_uri("databricks://h?warehouse=abc").unwrap();
    assert_eq!(target.database, None);
}

#[test]
fn a_databricks_warehouse_is_required_and_belongs_only_to_databricks() {
    for uri in [
        "databricks://:t@h/main",
        "databricks://:t@h/main?warehouse=",
        // The id goes into the path of a request.
        "databricks://:t@h/main?warehouse=a%2F..",
        "databricks://:t@h?warehouse=a&socket=/tmp/s",
        "postgres://u@h/d?warehouse=abc",
    ] {
        assert!(parse_uri(uri).is_err(), "{uri}");
    }
}

#[test]
fn a_clickhouse_text_gives_the_user_the_database_and_the_http_port() {
    let target = parse_uri("clickhouse://sqln:secret@ch.example.com/sales").unwrap();
    assert_eq!(target.engine, Engine::ClickHouse);
    assert_eq!(target.user, "sqln");
    assert_eq!(target.password, Some(Secret::new("secret")));
    assert_eq!(target.database.as_deref(), Some("sales"));
    assert_eq!(
        target.address,
        Address::Tcp {
            host: "ch.example.com".into(),
            port: 8123
        }
    );
    assert!(parse_uri("clickhouse://h").is_err(), "a user is required");
    assert!(parse_uri("clickhouse://u@?socket=/tmp/s").is_err());
}

#[test]
fn a_trino_text_gives_the_user_the_catalog_and_the_http_port() {
    let target = parse_uri("trino://sqln:secret@trino.example.com/hive").unwrap();
    assert_eq!(target.engine, Engine::Trino);
    assert_eq!(target.user, "sqln");
    assert_eq!(target.database.as_deref(), Some("hive"));
    assert_eq!(
        target.address,
        Address::Tcp {
            host: "trino.example.com".into(),
            port: 8080
        }
    );
    assert!(parse_uri("trino://h").is_err(), "a user is required");
    assert!(parse_uri("trino://u@?socket=/tmp/s").is_err());
    assert!(Engine::Trino.accepts_password_command());
}

#[test]
fn a_libsql_text_gives_the_token_and_has_no_database() {
    let target = parse_uri("libsql://:tok@db-org.turso.io").unwrap();
    assert_eq!(target.engine, Engine::Libsql);
    assert_eq!(target.user, "");
    assert_eq!(target.password, Some(Secret::new("tok")));
    assert_eq!(
        target.address,
        Address::Tcp {
            host: "db-org.turso.io".into(),
            port: 443
        }
    );
    // A local `sqld` has no authentication.
    let target = parse_uri("libsql://127.0.0.1:8080").unwrap();
    assert_eq!(target.password, None);
    let error = parse_uri("libsql://h/main").unwrap_err();
    assert_eq!(error, sqln_core::text::LIBSQL_NO_DATABASE);
    assert!(parse_uri("libsql://?socket=/tmp/s").is_err());
}

#[test]
fn the_command_line_reads_the_connection_options_of_the_text() {
    use sqln_session::connector::target::parse_uri_options;
    use std::time::Duration;
    let (target, options) = parse_uri_options(
        "postgres://u@h/d?read_only=true&production=on&pool=2&connect_timeout=9&sql_timeout=0&idle_timeout=60",
    )
    .unwrap();
    assert_eq!(target.engine, Engine::Postgres);
    assert_eq!(options.read_only, Some(true));
    assert_eq!(options.production, Some(true));
    assert_eq!(options.pool, Some(2));
    assert_eq!(options.connect_timeout, Some(Duration::from_secs(9)));
    assert_eq!(options.sql_timeout, Some(None), "0 removes the limit");
    assert_eq!(options.idle_timeout, Some(Some(Duration::from_secs(60))));

    let (_, options) = parse_uri_options(
        "kafka://h?registry=https://r.test&registry_user=a%40b&max_scan=50&batch_messages=16&batch_bytes=4096",
    )
    .unwrap();
    assert_eq!(options.registry_user.as_deref(), Some("a@b"));
    assert_eq!(options.max_scan, Some(50));
    assert_eq!(
        (options.batch_messages, options.batch_bytes),
        (Some(16), Some(4096))
    );
}

#[test]
fn a_bad_connection_option_names_the_parameter_and_not_the_value() {
    use sqln_session::connector::target::parse_uri_options;
    for (text, message) in [
        (
            "postgres://u@h/d?pool=0",
            "pool needs a number greater than 0.",
        ),
        ("postgres://u@h/d?pool=many", "pool needs a number."),
        (
            "postgres://u@h/d?connect_timeout=0",
            "connect_timeout needs a number greater than 0.",
        ),
        (
            "postgres://u@h/d?read_only=maybe",
            "read_only needs true, false, on, or off.",
        ),
        ("postgres://u@h/d?pool=1&pool=2", "Use pool only once."),
        (
            "kafka://h?max_scan=0",
            "max_scan needs a number greater than 0.",
        ),
        (
            "kafka://h?batch_bytes=0",
            "batch_bytes needs a number greater than 0.",
        ),
        (
            "kafka://h?registry_user=",
            "registry_user needs a user name.",
        ),
        (
            "postgres://u@h/d?busy_timeout=1",
            "Unknown connection parameter: busy_timeout",
        ),
    ] {
        assert_eq!(parse_uri_options(text).unwrap_err(), message, "{text}");
    }
}

#[test]
fn the_form_text_refuses_the_options_of_the_command_line() {
    let error = parse_uri("postgres://u@h/d?pool=2").unwrap_err();
    assert_eq!(
        error,
        "pool is valid only on the command line. Use the form fields."
    );
    assert!(parse_uri("kafka://h?max_scan=5").is_err());
}

#[test]
fn an_option_in_the_text_and_in_its_flag_is_refused() {
    use sqln_session::connector::target::{ConnectionOptions, OptionName};
    let mut flags = ConnectionOptions::default();
    flags.set(OptionName::Pool, "3", "--pool").unwrap();
    flags
        .set(OptionName::ReadOnly, "true", "--read-only")
        .unwrap();
    assert_eq!(
        flags.set(OptionName::Pool, "4", "--pool").unwrap_err(),
        "Use --pool only once."
    );
    let mut uri = ConnectionOptions::default();
    uri.set(OptionName::Pool, "2", "pool").unwrap();
    assert_eq!(
        flags.clone().merge(uri).unwrap_err(),
        "Set pool in the URI or in --pool, not both."
    );
    let mut uri = ConnectionOptions::default();
    uri.set(OptionName::SqlTimeout, "5", "sql_timeout").unwrap();
    let merged = flags.merge(uri).unwrap();
    assert_eq!(merged.pool, Some(3));
    assert_eq!(merged.read_only, Some(true));
    assert!(merged.sql_timeout.is_some());
}

#[test]
fn a_mongodb_text_keeps_the_driver_parameters() {
    let target = parse_uri(
        "mongodb://app:p%40ss@db.example.test/shop?authSource=admin&replicaSet=rs0&appName=x",
    )
    .unwrap();
    assert_eq!(target.engine, Engine::Mongodb);
    assert_eq!(target.password, Some(Secret::new("p@ss")));
    assert_eq!(target.database.as_deref(), Some("shop"));
    assert_eq!(
        target.address,
        Address::Tcp {
            host: "db.example.test".into(),
            port: 27017
        }
    );
    assert!(!target.mongodb.srv);
    assert_eq!(target.mongodb.param("authSource"), Some("admin"));
    assert_eq!(target.mongodb.param("replicaSet"), Some("rs0"));
    assert_eq!(target.tls, Tls::Auto);
    // A server without accounts needs no user.
    assert_eq!(parse_uri("mongodb://localhost").unwrap().user, "");
}

#[test]
fn a_mongodb_srv_text_uses_tls_and_has_no_port() {
    let target =
        parse_uri("mongodb+srv://u:p@cluster0.abc.mongodb.net/?retryWrites=true&w=majority")
            .unwrap();
    assert!(target.mongodb.srv);
    assert_eq!(target.tls, Tls::Verify(TlsFiles::default()));
    assert_eq!(target.mongodb.param("w"), Some("majority"));
    let target = parse_uri("mongodb+srv://u:p@cluster0.example.net/?tls=false").unwrap();
    assert_eq!(target.tls, Tls::Disabled);
    let error = parse_uri("mongodb+srv://u:p@cluster0.example.net:27017/").unwrap_err();
    assert!(error.contains("no port"), "{error}");
}

#[test]
fn mongodb_texts_that_sqln_cannot_use_give_a_reason() {
    for (uri, reason) in [
        ("mongodb://h1:27017,h2:27017/db", "one host"),
        ("mongodb://h/a.b", "database name"),
        (
            "mongodb://h/db?maxPoolSize=5",
            "Unknown connection parameter",
        ),
        ("mongodb://h/db?tls=yes", "true or false"),
        ("mongodb://h/db?tls=true&sslmode=disable", "not both"),
        ("postgres://u@h/d?authSource=admin", "only for mongodb"),
        ("mongodb://h/db?host=/tmp/mongodb.sock", "not a socket"),
    ] {
        let error = parse_uri(uri).unwrap_err();
        assert!(error.contains(reason), "{uri}: {error}");
    }
}

#[test]
fn both_search_schemes_open_elasticsearch_without_a_user() {
    for uri in [
        "elasticsearch://127.0.0.1",
        "opensearch://search.example.test",
    ] {
        let target = parse_uri(uri).unwrap();
        assert_eq!(target.engine, Engine::Elasticsearch);
        assert!(matches!(target.address, Address::Tcp { port: 9200, .. }));
        assert!(!target.elastic.api_key);
    }
    let target = parse_uri("elasticsearch://:a2V5@h?auth=apikey").unwrap();
    assert!(target.elastic.api_key);
    assert_eq!(target.password, Some(Secret::new("a2V5")));
    assert!(
        parse_uri("elasticsearch://h/orders").is_err(),
        "no database"
    );
    assert!(parse_uri("postgres://u@h?auth=apikey").is_err());
    assert!(parse_uri("elasticsearch://h?auth=token").is_err());
}

#[test]
fn auth_basic_is_valid_only_for_elasticsearch_prometheus_and_loki() {
    for uri in [
        "elasticsearch://u@h?auth=basic",
        "prometheus://host?auth=basic",
        "loki://host?auth=basic",
    ] {
        assert!(parse_uri(uri).is_ok(), "{uri}");
    }
    assert_eq!(
        parse_uri("postgres://u@h?auth=basic").err().as_deref(),
        Some("auth=basic is valid only for elasticsearch, prometheus, and loki.")
    );
}

#[test]
fn a_cloud_id_gives_the_host_and_always_uses_tls() {
    assert_eq!(
        cloud_id_address("my-deployment:dXMtZWFzdC0xLmF3cy5mb3VuZC5pbyRhYmMxMjMka2liNDU2").unwrap(),
        ("abc123.us-east-1.aws.found.io".to_owned(), 443)
    );
    assert_eq!(
        cloud_id_address("x:ZXUuZXhhbXBsZS5jbG91ZDo5MjQzJGVzOSRrYjk=").unwrap(),
        ("es9.eu.example.cloud".to_owned(), 9243)
    );
    assert!(cloud_id_address("x:not base64!").is_err());
    let target = parse_uri("elasticsearch://elastic:pw@?cloud_id=my-deployment:dXMtZWFzdC0xLmF3cy5mb3VuZC5pbyRhYmMxMjMka2liNDU2").unwrap();
    assert_eq!(
        target.address,
        Address::Tcp {
            host: "abc123.us-east-1.aws.found.io".into(),
            port: 443
        }
    );
    assert_eq!(target.tls, Tls::Verify(TlsFiles::default()));
    assert!(target.elastic.cloud_id.is_some());
    assert!(parse_uri("elasticsearch://h?cloud_id=my-deployment:dXMtZWFzdC0xLmF3cy5mb3VuZC5pbyRhYmMxMjMka2liNDU2").is_err());
    assert!(parse_uri("elasticsearch://?cloud_id=my-deployment:dXMtZWFzdC0xLmF3cy5mb3VuZC5pbyRhYmMxMjMka2liNDU2&sslmode=disable").is_err());
}

#[test]
fn both_cql_schemes_open_cassandra_with_an_optional_user_and_a_keyspace() {
    for uri in ["cassandra://127.0.0.1", "scylladb://nodes.example.test"] {
        let target = parse_uri(uri).unwrap();
        assert_eq!(target.engine, Engine::Cassandra);
        assert!(matches!(target.address, Address::Tcp { port: 9042, .. }));
        assert_eq!(target.user, "");
    }
    let target = parse_uri("scylladb://sqln:secret@h:19042/shop_1").unwrap();
    assert_eq!(target.user, "sqln");
    assert_eq!(target.password, Some(Secret::new("secret")));
    assert_eq!(target.database.as_deref(), Some("shop_1"));
    assert!(matches!(target.address, Address::Tcp { port: 19042, .. }));
    assert!(
        parse_uri("cassandra://h/bad-name").is_err(),
        "a bad keyspace"
    );
    assert!(
        parse_uri(&format!("cassandra://h/{}", "k".repeat(49))).is_err(),
        "a keyspace of more than 48 characters"
    );
    assert!(
        parse_uri("cassandra://h?socket=/tmp/s").is_err(),
        "no socket"
    );
}

#[test]
fn only_some_engines_take_a_socket_or_a_command_before_the_connection() {
    for (engine, socket, pre_connect) in [
        (Engine::Postgres, true, true),
        (Engine::MySql, true, true),
        (Engine::Redis, true, true),
        (Engine::Kafka, false, false),
        (Engine::Databricks, false, true),
        (Engine::ClickHouse, false, true),
        (Engine::Libsql, false, true),
        (Engine::Mongodb, false, false),
        (Engine::Elasticsearch, false, true),
        (Engine::Cassandra, false, false),
    ] {
        assert_eq!(engine.accepts_socket(), socket, "{engine:?}");
        assert_eq!(engine.accepts_pre_connect(), pre_connect, "{engine:?}");
    }
    for uri in [
        "kafka://h?socket=/tmp/s",
        "mongodb://h?socket=/tmp/s",
        "clickhouse://u@h?socket=/tmp/s",
    ] {
        let error = parse_uri(uri).unwrap_err();
        assert!(
            error.ends_with("needs a host name, not a socket."),
            "{error}"
        );
    }
    assert!(parse_uri("postgres://u@/d?host=/tmp").is_ok());
}

#[test]
fn an_at_sign_in_a_database_name_needs_the_percent_form() {
    let error = parse_uri("mongodb://h:27017/a@b").unwrap_err();
    assert!(error.contains("%40"), "{error}");
    assert!(parse_uri("mongodb://h:27017/a%40b").is_ok());
}

#[test]
fn a_password_with_a_slash_or_a_question_mark_is_refused_without_its_text() {
    for uri in [
        "postgres://u:pa?xyz@host9/d",
        "postgres://u:ab/qwz@host9/d",
        "postgres://u:12/qwz@host9/d",
        "postgres://u:12?xyz@host9/d",
    ] {
        let error = parse_uri(uri).unwrap_err();
        assert!(error.contains("%2F"), "{error}");
        for part in ["xyz", "qwz", "host9"] {
            assert!(!error.contains(part), "{error}");
        }
    }
    assert!(parse_uri("postgres://u:pa%3Fss@h/d").is_ok());
}
