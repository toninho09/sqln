//! Connection failures and TLS.

use super::*;

#[test]
fn a_wrong_password_fails_at_once_and_shows_no_password() {
    for server in servers() {
        let uri = server.uri.replacen(":spike@", ":wrong-secret-value@", 1);
        let bad = Server {
            kind: server.kind,
            uri,
        };
        let mut h = Harness::open(&bad, Settings::default());
        let execution = h.start(&["SELECT 1"], false);
        h.wait_event(|event| match event {
            ExecEvent::ExecutionFinished {
                execution: finished,
                end,
                message,
                ..
            } if finished == execution => {
                assert_eq!(end, ExecutionEnd::Failed);
                let message = message.unwrap();
                println!("{:?}: {message}", server.kind);
                assert!(!message.contains("wrong-secret-value"), "{message}");
                Some(())
            }
            _ => None,
        });
    }
}

#[test]
fn a_silent_server_ends_at_the_connection_time_limit() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    for scheme in ["postgres", "mysql"] {
        let uri = format!("{scheme}://u:p@127.0.0.1:{port}/d");
        let settings = Settings {
            connect_timeout: Duration::from_millis(300),
            ..Settings::default()
        };
        let budget = Arc::new(Budget::new(settings.budget_bytes));
        let connector = network_connector(parse_uri(&uri).unwrap());
        let (mut manager, mut events) = Manager::new(budget).unwrap();
        let connection = manager.add_connection(connector, settings);
        let console = manager.open_console(connection).unwrap();
        let started = Instant::now();
        manager.run(console, vec!["SELECT 1".to_owned()], RunOptions::default());
        loop {
            if let Ok(ExecEvent::ExecutionFinished { end, message, .. }) = events.try_recv() {
                assert_eq!(end, ExecutionEnd::Failed);
                assert!(message.unwrap().contains("time limit"));
                break;
            }
            assert!(started.elapsed() < Duration::from_secs(3), "{scheme}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

pub(super) struct TlsServer {
    pub(super) scheme: &'static str,
    pub(super) port: u16,
    user_key: &'static str,
}

pub(super) fn tls_servers() -> Vec<TlsServer> {
    let port = |name: &str| {
        std::env::var(name)
            .ok()
            .and_then(|value| value.parse().ok())
    };
    let mut found = Vec::new();
    if let Some(port) = port("SQLN_PG_TLS_PORT") {
        found.push(TlsServer {
            scheme: "postgres",
            port,
            user_key: "client.pk8.key",
        });
    }
    if let Some(port) = port("SQLN_MYSQL_TLS_PORT") {
        found.push(TlsServer {
            scheme: "mysql",
            port,
            user_key: "client.rsa.key",
        });
    }
    found
}

pub(super) fn certs() -> Option<std::path::PathBuf> {
    let folder = std::env::var("SQLN_CERTS")
        .ok()
        .map(std::path::PathBuf::from);
    folder.filter(|folder| folder.join("ca.crt").exists() && std::env::var("SQLN_TEST_TLS").is_ok())
}

fn try_connect(uri: &str) -> Result<Box<dyn Session>, String> {
    let connector = network_connector(parse_uri(uri).unwrap());
    runtime().block_on(async {
        let session = connector.connect().await;
        session.map_err(|error| error.message)
    })
}

pub(super) fn user_of(server: &TlsServer) -> &'static str {
    if server.scheme == "postgres" {
        "postgres"
    } else {
        "root"
    }
}

#[test]
fn tls_verifies_the_certificate_and_the_name() {
    let Some(folder) = certs() else {
        println!("skipped: SQLN_TEST_TLS is not set");
        return;
    };
    let ca = folder.join("ca.crt");
    let other = folder.join("other-ca.crt");
    for server in tls_servers() {
        let TlsServer { scheme, port, .. } = server;
        let user = user_of(&server);
        let good = format!(
            "{scheme}://{user}:spike@localhost:{port}/spike?sslmode=verify-full&sslrootcert={}",
            ca.display()
        );
        let runtime = runtime();
        let connector = network_connector(parse_uri(&good).unwrap());
        runtime.block_on(async {
            let mut session = connector.connect().await.unwrap();
            let sql = if scheme == "postgres" {
                "SELECT ssl FROM pg_stat_ssl WHERE pid = pg_backend_pid()".to_owned()
            } else {
                "SHOW SESSION STATUS LIKE 'Ssl_cipher'".to_owned()
            };
            one_value(&mut session, &sql).await.unwrap();
            // The cancel request uses a new connection with the same TLS rules.
            session.canceller().cancel().await.unwrap();
        });

        let wrong_ca = format!(
            "{scheme}://{user}:spike@localhost:{port}/spike?sslmode=verify-full&sslrootcert={}",
            other.display()
        );
        let error = connect_error(&wrong_ca);
        println!("{scheme}, wrong CA: {}", error.message);
        assert_certificate_fix(&error, scheme);

        let wrong_name = format!(
            "{scheme}://{user}:spike@127.0.0.1:{port}/spike?sslmode=verify-full&sslrootcert={}",
            ca.display()
        );
        let error = connect_error(&wrong_name);
        println!("{scheme}, wrong name: {}", error.message);
        assert_eq!(error.fix, Some(Fix::CertificateName), "{scheme}: {error:?}");
    }
}

#[test]
fn tls_refuses_a_server_without_tls() {
    let Some(folder) = certs() else { return };
    let ca = folder.join("ca.crt");
    for server in servers() {
        let (scheme, port, user) = match server.kind {
            Kind::Postgres => ("postgres", 54329, "postgres"),
            Kind::MySql => ("mysql", 33069, "root"),
        };
        let uri = format!(
            "{scheme}://{user}:spike@127.0.0.1:{port}/spike?sslmode=verify-full&sslrootcert={}",
            ca.display()
        );
        let error = connect_error(&uri);
        println!("{scheme}, server without TLS: {}", error.message);
        // The MySQL image makes its own certificate, so it has TLS and the error is a
        // certificate error.
        let expected = match server.kind {
            Kind::Postgres => Some(TlsRefusal::ServerHasNoTls),
            Kind::MySql => None,
        };
        assert_eq!(error.tls_refused, expected, "{scheme}: {error:?}");
        // The explicit TLS mode asks for the other mode, or for the CA of the server.
        let fix = match server.kind {
            Kind::Postgres => Some(Fix::TlsOff),
            Kind::MySql => Some(Fix::CertificateIssuer),
        };
        assert_eq!(error.fix, fix, "{scheme}: {error:?}");
    }
}

#[test]
fn a_connection_failure_names_the_field_to_change() {
    for server in servers() {
        let (scheme, port, user) = match server.kind {
            Kind::Postgres => ("postgres", 54329, "postgres"),
            Kind::MySql => ("mysql", 33069, "root"),
        };
        let absent = format!("{scheme}://{user}:spike@127.0.0.1:{port}/absent_database");
        let error = connect_error(&absent);
        assert_eq!(error.fix, Some(Fix::Database), "{scheme}: {error:?}");
        // Nothing listens on port 1.
        let closed = format!("{scheme}://{user}:spike@127.0.0.1:1/spike");
        let error = connect_error(&closed);
        assert_eq!(error.fix, Some(Fix::Port), "{scheme}: {error:?}");
    }
}

/// `localhost` has two addresses. A driver can report the refusal of `::1` and hide the
/// certificate error of `127.0.0.1`: then no hint is right, but a port hint is wrong.
fn assert_certificate_fix(error: &ConnectError, scheme: &str) {
    assert!(
        matches!(error.fix, Some(Fix::CertificateIssuer) | None),
        "{scheme}: {error:?}"
    );
    if !error.message.contains("refused") {
        assert_eq!(
            error.fix,
            Some(Fix::CertificateIssuer),
            "{scheme}: {error:?}"
        );
    }
}

fn connect_error(uri: &str) -> ConnectError {
    let connector = network_connector(parse_uri(uri).unwrap());
    match runtime().block_on(connector.connect()) {
        Ok(_) => panic!("the connection worked"),
        Err(error) => error,
    }
}

#[test]
fn a_certificate_error_is_not_a_server_without_tls() {
    let Some(_) = certs() else {
        println!("skipped: SQLN_TEST_TLS is not set");
        return;
    };
    for server in tls_servers() {
        // The system roots do not know the test CA.
        let uri = format!(
            "{}://{}:spike@localhost:{}/spike?sslmode=verify-full",
            server.scheme,
            user_of(&server),
            server.port
        );
        let error = connect_error(&uri);
        assert_eq!(error.tls_refused, None, "{}: {error:?}", server.scheme);
        assert_certificate_fix(&error, server.scheme);
    }
}

#[test]
fn a_postgres_rule_that_needs_tls_refuses_a_plain_attempt() {
    let Some(_) = certs() else {
        println!("skipped: SQLN_TEST_TLS is not set");
        return;
    };
    let Some(server) = tls_servers().into_iter().find(|s| s.scheme == "postgres") else {
        return;
    };
    // `pg_hba.conf` rejects `certuser` without TLS.
    let plain = format!(
        "postgres://certuser@localhost:{}/spike?sslmode=disable",
        server.port
    );
    let error = connect_error(&plain);
    assert_eq!(
        error.tls_refused,
        Some(TlsRefusal::ServerNeedsTls),
        "{error:?}"
    );
    // `28000` is a rule of the server: the hint names the user and the TLS mode.
    assert_eq!(error.fix, Some(Fix::ServerRule), "{error:?}");

    // Without a choice, the local address tries with TLS after the refusal. The test CA
    // is not in the system roots, so the second attempt fails and both causes stay.
    let auto = format!("postgres://certuser@localhost:{}/spike", server.port);
    let error = connect_error(&auto);
    assert!(error.message.starts_with("Without TLS: "), "{error:?}");
    assert!(error.message.contains(". With TLS: "), "{error:?}");
}

/// The text of a connection of `certuser`. A full path in `key` replaces the folder.
fn client_uri(
    server: &TlsServer,
    folder: &std::path::Path,
    certificate: &str,
    key: &str,
) -> String {
    format!(
        "{}://certuser@localhost:{}/spike?sslmode=verify-full&sslrootcert={}&sslcert={}&sslkey={}",
        server.scheme,
        server.port,
        folder.join("ca.crt").display(),
        folder.join(certificate).display(),
        folder.join(key).display(),
    )
}

fn mysql_tls_servers() -> Vec<TlsServer> {
    let mut found = tls_servers();
    found.retain(|server| server.scheme == "mysql");
    found
}

#[test]
fn tls_accepts_a_client_certificate() {
    let Some(folder) = certs() else { return };
    for server in tls_servers() {
        let uri = client_uri(&server, &folder, "client.crt", server.user_key);
        let TlsServer { scheme, port, .. } = server;
        assert!(try_connect(&uri).is_ok(), "{scheme}");
        let without = format!(
            "{scheme}://certuser@localhost:{port}/spike?sslmode=verify-full&sslrootcert={}",
            folder.join("ca.crt").display(),
        );
        assert!(try_connect(&without).is_err(), "{scheme}");
    }
}

#[test]
fn tls_accepts_each_form_of_a_client_key_on_mysql() {
    let Some(folder) = certs() else { return };
    let forms = [
        ("client.crt", "client.rsa.key", "RSA PRIVATE KEY"),
        ("client.crt", "client.pk8.key", "PRIVATE KEY"),
        ("client-ec.crt", "client-ec.key", "EC PRIVATE KEY"),
    ];
    for server in mysql_tls_servers() {
        for (certificate, key, form) in forms {
            let text = std::fs::read_to_string(folder.join(key)).unwrap();
            assert!(text.contains(&format!("-----BEGIN {form}-----")), "{key}");
            let uri = client_uri(&server, &folder, certificate, key);
            assert_eq!(try_connect(&uri).err(), None, "{key}");
        }
    }
}

#[test]
fn a_bad_client_key_on_mysql_is_a_connection_error() {
    let Some(folder) = certs() else { return };
    let bad = std::env::temp_dir().join(format!("sqln-key-{}.pem", std::process::id()));
    let files = [
        ("no key", "no key in this file\n"),
        (
            "bad key",
            "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----\n",
        ),
    ];
    for server in mysql_tls_servers() {
        for (name, text) in files {
            std::fs::write(&bad, text).unwrap();
            let uri = client_uri(&server, &folder, "client.crt", &bad.display().to_string());
            let error = try_connect(&uri).err().unwrap();
            println!("{name}: {error}");
        }
        let uri = client_uri(&server, &folder, "client.crt", "missing.key");
        let error = try_connect(&uri).err().unwrap();
        println!("missing key: {error}");
    }
    let _ = std::fs::remove_file(bad);
}

#[test]
fn a_missing_certificate_file_is_a_clear_error() {
    for scheme in ["postgres", "mysql"] {
        let uri = format!(
            "{scheme}://u@db.example.test/d?sslmode=verify-full&sslrootcert=/missing/ca.crt"
        );
        let error = try_connect(&uri).err().unwrap();
        assert!(error.contains("/missing/ca.crt"), "{error}");
    }
}
