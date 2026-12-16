//! Redis in the interface: form, live results, key tabs, consoles, and TLS.

use super::*;

#[test]
fn the_form_of_an_open_connection_marks_a_database_and_the_tree_follows() {
    use sqln::navigator::{RowKind, RowNote};
    for uri in uris() {
        let mut h = open(&uri);
        h.run_ok(&[
            "SELECT 13",
            "FLUSHDB",
            "SET marked:a 1",
            "EXPIRE marked:a 120",
        ]);
        let mut screen = Screen::open(&uri);
        run_on_screen(&mut screen, "PING");
        let app = &mut screen.app;
        crate::common::select_row(app, 0, &[RowKind::Connection], "cache");
        app.on_event(Event::Key(crate::common::key(KeyCode::Char('e'))));
        assert!(app.form().unwrap().display_only);
        crate::common::focus_form_field(app, Field::Schemas);
        app.on_event(Event::Key(ctrl('o')));
        let deadline = Instant::now() + Duration::from_secs(20);
        while app.form().unwrap().test.is_some() {
            app.drain_events();
            assert!(Instant::now() < deadline, "the names did not arrive");
            std::thread::sleep(Duration::from_millis(1));
        }
        let open = app.form().unwrap().schema_list.as_ref().expect("the list");
        assert!(open.list.list().items().contains(&"13".to_owned()));
        for code in [KeyCode::Char('1'), KeyCode::Char('3'), KeyCode::Char(' ')] {
            app.on_event(Event::Key(crate::common::key(code)));
        }
        app.on_event(Event::Key(crate::common::key(KeyCode::Enter)));
        assert_eq!(app.form().unwrap().text(Field::Schemas), "13");
        crate::common::focus_form_field(app, Field::Save);
        app.on_event(Event::Key(crate::common::key(KeyCode::Enter)));
        assert!(app.form().is_none());
        let definition = app.connections()[0].definition().unwrap();
        assert_eq!(definition.schemas, ["13"]);
        wait_for_catalog(app);
        assert_eq!(catalog_names(app), ["0", "13"]);
        let rows = app.navigator().rows(app.connections());
        let row = rows
            .iter()
            .find(|row| row.kind == RowKind::Connection)
            .unwrap();
        assert_eq!(
            app.navigator().suffix(row, app.connections()),
            Some(RowNote::Filtered)
        );
        h.run_ok(&["SELECT 13", "FLUSHDB"]);
    }
}

#[test]
fn a_live_result_shows_its_state_and_rows_on_a_small_screen() {
    for uri in uris() {
        let mut screen = Screen::open(&uri);
        let app = &mut screen.app;
        app.on_event(Event::Key(ctrl('a')));
        app.on_event(Event::Paste("SUBSCRIBE live:ui".to_owned()));
        app.on_event(Event::Key(crate::common::key(KeyCode::F(5))));
        screen.wait_for_at(80, 24, "0 rows received. Live.");
        let shown = screen.screen_at(80, 24);
        let status = shown.lines().rev().nth(1).unwrap();
        assert!(status.contains("Live"), "{shown}");

        open(&uri).run_ok(&["PUBLISH live:ui shown-row"]);
        screen.wait_for_at(80, 24, "1 row received. Live.");
        let shown = screen.screen_at(80, 24);
        assert!(shown.contains("│ message │ NULL"), "{shown}");

        let app = &mut screen.app;
        app.on_event(Event::Key(ctrl('w')));
        app.on_event(Event::Key(crate::common::key(KeyCode::Char('x'))));
        let deadline = Instant::now() + Duration::from_secs(20);
        while app.console().is_busy() {
            app.drain_events();
            assert!(Instant::now() < deadline, "the stream did not stop");
            std::thread::sleep(Duration::from_millis(1));
        }
        let shown = screen.screen_at(80, 24);
        assert!(shown.contains("1 row received."), "{shown}");
        assert!(!shown.contains("Live"), "{shown}");
        assert!(shown.contains("│ message │ NULL"), "the rows stay: {shown}");
    }
}

#[test]
fn a_key_opens_in_a_tab_without_sql_fields() {
    for uri in uris() {
        let mut h = open(&uri);
        h.run_ok(&[
            "SELECT 1",
            "FLUSHDB",
            "RPUSH tab:list first second",
            "SET \"\\xff\" hidden",
        ]);

        let mut screen = Screen::open(&uri.replace("/0", "/1"));
        crate::common::open_table(&mut screen.app, 0, "tab:list");
        screen.wait_for("second");
        let shown = screen.screen();
        assert!(shown.contains("tab:list (key)"), "{shown}");
        assert!(shown.contains("Reload"), "{shown}");
        assert!(shown.contains("(partial list)"), "{shown}");
        for absent in ["WHERE", "ORDER BY", "Clear"] {
            assert!(!shown.contains(absent), "{absent}:\n{shown}");
        }

        // A click or a key cannot move the focus to a field that is not on the screen.
        screen
            .app
            .on_event(Event::Key(crate::common::key(KeyCode::Up)));
        assert_eq!(screen.app.table().unwrap().focus, TableFocus::Grid);
        h.run_ok(&["SELECT 1", "FLUSHDB"]);
    }
}

#[test]
fn a_console_runs_commands_and_ignores_the_manual_mode() {
    for uri in uris() {
        let mut screen = Screen::open(&uri);
        assert_eq!(screen.app.console().editor.dialect(), Dialect::Redis);

        screen.app.on_event(Event::Key(ctrl('w')));
        screen
            .app
            .on_event(Event::Key(crate::common::key(KeyCode::Char('m'))));
        assert!(screen.app.console().manual);

        for c in "ECHO hello-console".chars() {
            let event = crate::common::key(KeyCode::Char(c));
            screen.app.on_event(Event::Key(event));
        }
        screen.app.on_event(Event::Key(ctrl('w')));
        screen
            .app
            .on_event(Event::Key(crate::common::key(KeyCode::Char('e'))));
        screen.wait_for("hello-console");
        screen.wait_for("1 row");
    }
}

/// Reads the catalog through a command before the connection. Nothing but the command
/// reaches `server`. `plain` is true when `server` has no TLS.
fn connect_through(definition: &mut Definition, server: u16, plain: bool) {
    definition.pre_connect = Some(sqln_testkit::forwarding_command(server));
    let connector = sqln::connector::open(definition);
    runtime().block_on(async {
        // A command before the connection counts as remote, so the test server without
        // TLS needs the acceptance of a connection without TLS.
        if plain {
            let refusal = connector.connect().await.err().unwrap();
            assert_eq!(refusal.fix, Some(sqln::connector::Fix::PlainFallback));
            connector.allow_plain_tls();
        }
        let mut session = connector.connect().await.unwrap();
        session.read_catalog().await.unwrap();
    });
}

#[test]
fn a_command_before_the_connection_carries_the_session() {
    for uri in uris() {
        let mut target = parse_uri(&uri).unwrap();
        let Address::Tcp { host, port } = &mut target.address else {
            panic!("the test server has a port");
        };
        let server = *port;
        // The host does not exist. The automatic TLS mode also sends its probe to the
        // local port, and then connects without TLS.
        *host = "db.invalid".into();
        assert_eq!(target.tls, Tls::Auto);
        connect_through(
            &mut Definition::new("tunnel", Source::Network(target)),
            server,
            true,
        );
    }
}

#[test]
fn a_command_before_the_connection_keeps_the_host_name_for_tls() {
    let (Ok(port), Ok(folder), Ok(_)) = (
        std::env::var("SQLN_REDIS_TLS_PORT"),
        std::env::var("SQLN_CERTS"),
        std::env::var("SQLN_TEST_TLS"),
    ) else {
        println!("skipped: SQLN_TEST_TLS is not set");
        return;
    };
    // Nothing listens on port 1, and the certificate names only `localhost`.
    let uri = format!("rediss://:spike@localhost:1/0?sslrootcert={folder}/ca.crt");
    let target = parse_uri(&uri).unwrap();
    connect_through(
        &mut Definition::new("tunnel", Source::Network(target)),
        port.parse().unwrap(),
        false,
    );
}

#[test]
fn tls_verifies_the_server() {
    let (Ok(port), Ok(folder)) = (
        std::env::var("SQLN_REDIS_TLS_PORT"),
        std::env::var("SQLN_CERTS"),
    ) else {
        println!("skipped: SQLN_REDIS_TLS_PORT is not set");
        return;
    };
    if std::env::var("SQLN_TEST_TLS").is_err() {
        println!("skipped: SQLN_TEST_TLS is not set");
        return;
    }
    let good = format!("{folder}/ca.crt");
    let other = format!("{folder}/other-ca.crt");
    let text = |host: &str, ca: &str| format!("rediss://:spike@{host}:{port}/0?sslrootcert={ca}");

    assert!(try_connect(&text("localhost", &good)).is_ok());

    let error = try_connect(&text("localhost", &other)).err().unwrap();
    assert!(!error.password_refused, "{error:?}");
    let error = try_connect(&text("127.0.0.1", &good)).err().unwrap();
    assert!(error.message.contains("certificate"), "{error:?}");

    let client = format!(
        "{}&sslcert={folder}/client.crt&sslkey={folder}/client.pk8.key",
        text("localhost", &good)
    );
    assert!(try_connect(&client).is_ok());

    // Without a choice, the local address tries with TLS after the refusal of the
    // probe. The test CA is not in the system roots, so both causes stay.
    let plain = format!("redis://:spike@localhost:{port}/0");
    let error = try_connect(&plain).err().unwrap();
    assert!(error.message.starts_with("Without TLS: "), "{error:?}");
    assert!(error.message.contains(". With TLS: "), "{error:?}");

    let plain = format!("redis://:spike@localhost:{port}/0?sslmode=disable");
    assert!(try_connect(&plain).is_err());
}

#[test]
fn a_stop_before_the_start_writes_nothing() {
    use sqln_testkit::stop::{first_cell, refuse_stopped};
    for uri in uris() {
        let connector = network_connector(parse_uri(&uri).unwrap());
        runtime().block_on(async {
            let mut session = connector.connect().await.unwrap();
            let session = session.as_mut();
            first_cell(session, "DEL sqln:stop-start").await;
            refuse_stopped(session, "SET sqln:stop-start 1", &[]).await;
            let found = first_cell(session, "EXISTS sqln:stop-start").await;
            assert_eq!(found.as_deref(), Some("0"));
        });
    }
}
