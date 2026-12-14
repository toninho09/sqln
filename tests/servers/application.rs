//! The application on real servers.

use super::*;

#[test]
fn the_application_runs_a_script_and_completes_real_names() {
    for server in servers() {
        let mut s = Screen::open(&server);
        s.wait_for("test server");
        s.run_script(
            "DROP TABLE IF EXISTS app_orders;\n\
             CREATE TABLE app_orders (id int, customer_name varchar(30));\n\
             INSERT INTO app_orders VALUES (1, 'Ana'), (2, 'Bruno');\n\
             SELECT * FROM app_orders ORDER BY id;",
        );
        s.wait_for("customer_name");
        s.wait_for("Bruno");
        s.wait_for("2 rows");

        s.replace_text("SELECT * FROM app_ord");
        s.app.console_mut().focus = sqln::console::Focus::Editor;
        s.press(key(KeyCode::Char('e')));
        s.wait_for("tbl app_orders");
        s.press(key(KeyCode::Esc));

        // A DELETE without WHERE asks first, and the focus starts on Cancel.
        s.run_script("BEGIN;\nDELETE FROM app_orders;");
        s.wait_for("Confirm the run");
        s.press(key(KeyCode::Tab));
        s.press(key(KeyCode::Enter));
        s.wait_until(|s| !s.app.console().is_busy());
        s.wait_for("Transaction open");
        s.prefix('R');
        s.wait_for("No transaction");
        s.run_script("SELECT count(*) AS total FROM app_orders;");
        s.wait_for("total");

        s.run_script("DROP TABLE app_orders;");
        s.app.shutdown();
    }
}

#[test]
fn the_mysql_delimiter_creates_a_routine_from_the_editor() {
    let Some(server) = only(Kind::MySql) else {
        return;
    };
    let mut s = Screen::open(&server);
    s.run_script(
        "DROP PROCEDURE IF EXISTS app_delimited;\n\
         DELIMITER $$\n\
         CREATE PROCEDURE app_delimited()\n\
         BEGIN\n\
           SELECT 'one' AS first_set;\n\
           SELECT 'two' AS second_set;\n\
         END$$\n\
         DELIMITER ;\n\
         CALL app_delimited();",
    );
    s.wait_for(" #3.2 ");
    s.wait_for("second_set");
    s.press(key(KeyCode::Char('[')));
    s.prefix('j');
    s.press(key(KeyCode::Char('[')));
    s.wait_for("first_set");
    s.run_script("DROP PROCEDURE app_delimited;");
    s.app.shutdown();
}

fn create_namespace(server: &Server) -> &'static str {
    match server.kind {
        Kind::Postgres => "CREATE SCHEMA IF NOT EXISTS app_choice",
        Kind::MySql => "CREATE DATABASE IF NOT EXISTS app_choice",
    }
}

#[test]
fn the_schema_choice_changes_where_a_name_resolves() {
    for server in servers() {
        let mut s = Screen::with_definition(&server);
        s.run_script(&format!(
            "{};\n\
             DROP TABLE IF EXISTS app_choice.only_there;\n\
             CREATE TABLE app_choice.only_there (a int);\n\
             INSERT INTO app_choice.only_there VALUES (41);",
            create_namespace(&server),
        ));
        s.wait_until(|s| s.app.connections()[0].catalog().is_some());
        s.choose_schema(Some("app_choice"));
        s.wait_for("real › app_choice › console-1");

        let query = "SELECT a + 1 AS shown FROM only_there;";
        s.run_script(query);
        s.wait_for("42");

        // A new physical connection receives the same choice.
        s.prefix('h');
        s.code(KeyCode::Char('D'));
        s.wait_for("Disconnected.");
        s.prefix('l');
        s.run_script(query);
        s.wait_for("42");

        s.choose_schema(None);
        s.run_script(query);
        s.wait_for("only_there");
        assert!(s.screen().contains('✗'), "{}", s.screen());
        s.app.shutdown();
    }
}

#[test]
fn the_control_of_the_schema_uses_the_word_of_the_database() {
    for server in servers() {
        let mut s = Screen::with_definition(&server);
        let word = match server.kind {
            Kind::Postgres => "Schema: [-]",
            Kind::MySql => "Database: [-]",
        };
        s.wait_for(word);
    }
}

#[test]
fn the_navigator_reads_a_real_catalog() {
    for server in servers() {
        let mut s = Screen::with_definition(&server);
        s.run_script(&format!(
            "{};\n\
             DROP TABLE IF EXISTS app_choice.tree_table;\n\
             CREATE TABLE app_choice.tree_table (first_column int);",
            create_namespace(&server),
        ));
        s.prefix('h');
        s.code(KeyCode::Right);
        s.wait_until(|s| s.app.connections()[0].catalog().is_some());
        let catalog = s.app.connections()[0].catalog().unwrap();
        let index = catalog
            .schemas
            .iter()
            .position(|item| item.name == "app_choice")
            .unwrap();
        for _ in 0..=index {
            s.code(KeyCode::Down);
        }
        s.code(KeyCode::Right);
        s.wait_for("tree_table");
        s.code(KeyCode::Down);
        s.code(KeyCode::Right);
        s.wait_for("first_column");
        s.app.shutdown();
    }
}

#[test]
fn a_connected_definition_changes_only_its_name() {
    for server in servers() {
        let mut s = Screen::with_definition(&server);
        s.run_script("SELECT 1;");
        s.wait_for("● real");
        s.prefix('h');
        s.code(KeyCode::Char('e'));
        assert!(s.app.form().unwrap().display_only);
        s.wait_for("This connection is connected.");
        s.type_text("-renamed");
        s.focus_form(Field::Save);
        s.code(KeyCode::Enter);
        assert!(s.app.form().is_none());
        s.wait_for("● real-renamed");
        assert_eq!(
            s.app.connections()[0].definition().unwrap().name,
            "real-renamed"
        );
        s.app.shutdown();
    }
}

#[test]
fn the_unlocked_form_keeps_the_custom_themes() {
    use sqln::store::{Root, Store, themes};
    use sqln::ui::schemes;
    for server in servers() {
        let base = crate::common::temp_dir!("servers-unlock-themes");
        let store = Store {
            global: Root::global(base.join("global")),
            project: None,
        };
        themes::save(
            &store.global,
            "mine",
            "Mine",
            &schemes::GRUVBOX.to_colors(),
            None,
        )
        .unwrap();
        let target = parse_uri(&server.uri).unwrap();
        let options = Options {
            store: Some(store),
            connections: vec![Definition::new("real", Source::Network(target))],
            ..Options::default()
        };
        let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
        let mut s = Screen {
            app: App::new(options, clipboard, Theme::plain()),
        };
        s.run_script("SELECT 1;");
        s.wait_for("● real");
        s.prefix('h');
        s.code(KeyCode::Char('e'));
        assert!(s.app.form().unwrap().themes.get("mine").is_some());
        s.focus_form(Field::Disconnect);
        s.code(KeyCode::Enter);
        s.wait_until(|s| !s.app.form().unwrap().display_only);
        assert!(s.app.form().unwrap().themes.get("mine").is_some());
        s.app.shutdown();
    }
}

#[test]
fn the_form_of_a_connected_definition_disconnects_and_changes_the_pool() {
    for server in servers() {
        let mut s = Screen::with_definition(&server);
        s.run_script("SELECT 1;");
        s.wait_for("● real");
        s.prefix('h');
        s.code(KeyCode::Char('e'));
        s.focus_form(Field::Disconnect);
        s.code(KeyCode::Enter);
        s.wait_until(|s| !s.app.form().unwrap().display_only);
        s.focus_form(Field::Pool);
        s.code(KeyCode::Backspace);
        s.type_text("2");
        s.focus_form(Field::Save);
        s.code(KeyCode::Enter);
        assert!(s.app.form().is_none(), "{}", s.screen());
        s.prefix('l');
        s.run_script("SELECT 7 AS seven;");
        s.wait_for("seven");
        s.wait_for("Pool 0/2");
        s.app.shutdown();
    }
}

#[test]
fn the_disconnect_waits_for_a_transaction() {
    for server in servers() {
        let mut s = Screen::with_definition(&server);
        s.run_script("BEGIN;");
        s.wait_for("Transaction open");
        s.prefix('h');
        s.code(KeyCode::Char('D'));
        s.wait_for("console-1 has an execution or a transaction");
        s.wait_for("Transaction open");
        s.prefix('l');
        s.prefix('R');
        s.wait_for("No transaction");
        s.app.shutdown();
    }
}

#[test]
fn two_consoles_keep_separate_transactions() {
    for server in servers() {
        let mut s = Screen::with_definition(&server);
        s.run_script(
            "DROP TABLE IF EXISTS app_two;\n\
             CREATE TABLE app_two (a int);",
        );
        s.run_script("BEGIN;\nINSERT INTO app_two VALUES (1);");
        s.wait_for("Transaction open");
        s.prefix('h');
        s.code(KeyCode::Char('n'));
        assert_eq!(s.app.consoles().len(), 2);
        s.run_script("SELECT count(*) AS other_view FROM app_two;");
        s.wait_for("other_view");
        s.wait_for("No transaction");
        s.prefix('p');
        s.wait_for("Transaction open");
        s.prefix('C');
        s.wait_for("No transaction");
        s.run_script("DROP TABLE app_two;");
        s.app.shutdown();
    }
}

#[test]
fn the_exit_commits_the_answer_of_each_console_on_its_own_session() {
    for server in servers() {
        let mut s = Screen::with_definition(&server);
        s.run_script(
            "DROP TABLE IF EXISTS app_exit;\n\
             CREATE TABLE app_exit (a int);",
        );
        s.run_script("BEGIN;\nINSERT INTO app_exit VALUES (1);");
        s.prefix('h');
        s.code(KeyCode::Char('n'));
        s.run_script("BEGIN;\nINSERT INTO app_exit VALUES (2);");
        s.wait_for("Transaction open");
        s.prefix('q');
        s.wait_for("console-1: This console has an open transaction");
        s.code(KeyCode::Tab);
        s.code(KeyCode::Tab);
        s.code(KeyCode::Enter);
        s.wait_for("console-2: This console has an open transaction");
        s.code(KeyCode::Tab);
        s.code(KeyCode::Enter);
        s.wait_until(|s| s.app.should_quit());
        s.app.shutdown();

        let mut h = Harness::open(&server, Settings::default());
        assert_eq!(
            h.count("app_exit"),
            "1",
            "commit in the first console, rollback in the second"
        );
        h.run_ok(&["DROP TABLE app_exit"]);
    }
}

#[test]
fn the_form_tests_a_real_server_and_a_wrong_password_stays_hidden() {
    for server in servers() {
        let mut s = Screen::open(&server);
        s.prefix('h');
        s.code(KeyCode::Char('a'));
        if server.kind == Kind::MySql {
            s.code(KeyCode::Right);
        }
        s.code(KeyCode::Tab);
        s.type_text("tested");
        s.focus_form(Field::Entry);
        s.code(KeyCode::Right);
        s.focus_form(Field::Uri);
        s.app.on_event(Event::Paste(server.uri.clone()));
        s.focus_form(Field::Test);
        s.code(KeyCode::Enter);
        s.wait_for("The connection works.");

        s.focus_form(Field::Uri);
        for _ in 0..server.uri.chars().count() {
            s.code(KeyCode::Backspace);
        }
        let wrong = server.uri.replace(":spike@", ":hunter2-secret@");
        s.app.on_event(Event::Paste(wrong));
        s.focus_form(Field::Test);
        s.code(KeyCode::Enter);
        s.wait_until(|s| s.app.form().unwrap().test.is_none());
        let screen = s.screen();
        assert!(!screen.contains("hunter2-secret"), "{screen}");
        assert!(!screen.contains("The connection works."), "{screen}");
        s.app.shutdown();
    }
}

#[test]
fn a_change_of_schema_by_sql_ends_with_its_execution() {
    for server in servers() {
        let settings = Settings {
            max_connections: 1,
            ..Settings::default()
        };
        let mut h = Harness::open(&server, settings);
        h.run_ok(&[create_namespace(&server)]);
        let (change, read, expected) = match server.kind {
            Kind::Postgres => (
                "SET search_path TO app_choice",
                "SHOW search_path",
                "\"$user\", public",
            ),
            Kind::MySql => ("USE app_choice", "SELECT DATABASE()", "spike"),
        };
        let run = h.run(&[change, read]);
        assert_eq!(run.text(0, 0), "app_choice");
        let backend = h.run(&[server.backend_id()]).text(0, 0);
        assert_eq!(h.run(&[read]).text(0, 0), expected, "{:?}", server.kind);
        assert_eq!(
            h.run(&[server.backend_id()]).text(0, 0),
            backend,
            "the same session stays in use"
        );
    }
}

#[test]
fn a_mysql_session_without_a_database_closes_after_a_use() {
    let Some(server) = only(Kind::MySql) else {
        return;
    };
    let uri = server.uri.replace("/spike", "");
    let definition = Server {
        kind: Kind::MySql,
        uri,
    };
    let settings = Settings {
        max_connections: 1,
        ..Settings::default()
    };
    let mut h = Harness::open(&definition, settings);
    let first = h.run(&["USE spike", server.backend_id()]).text(0, 0);
    let run = h.run(&["SELECT DATABASE()", server.backend_id()]);
    assert!(
        matches!(run.rows[0].get(0).unwrap(), Value::Null),
        "{run:?}"
    );
    assert_ne!(
        run.text(1, 0),
        first,
        "MySQL cannot leave a database, so the session closes"
    );
}

#[test]
fn an_export_reads_past_the_row_cap_and_stops_on_request() {
    for server in servers() {
        let settings = Settings {
            row_cap: 10,
            max_connections: 1,
            // A debug build needs time to drain the MySQL rows already in transit.
            stop_grace: Duration::from_secs(50),
            ..Settings::default()
        };
        let mut h = Harness::open(&server, settings);
        server.prepare_huge_read(&mut h);
        let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("servers-export")
            .join(format!("{:?}.csv", server.kind));
        let options = |writer: &ExportWriter| RunOptions {
            export: Some(writer.clone()),
            ..RunOptions::default()
        };

        let read = match server.kind {
            Kind::Postgres => "SELECT generate_series(1, 5000) AS x",
            Kind::MySql => "SELECT a.x FROM t_huge a, t_huge b LIMIT 5000",
        };
        let writer = ExportWriter::create(&path, ExportOptions::default()).unwrap();
        let execution = h
            .manager
            .run(h.console, vec![read.to_owned()], options(&writer));
        let run = h.collect(execution);
        assert_eq!(
            run.end,
            Some(ExecutionEnd::Completed),
            "{:?}: {run:?}",
            server.kind
        );
        assert!(run.rows.is_empty());
        assert_eq!(writer.rows(), 5000);
        writer.promote(&path).unwrap();
        let lines = std::fs::read_to_string(&path).unwrap().lines().count();
        assert_eq!(lines, 5001, "{:?}", server.kind);

        let writer = ExportWriter::create(&path, ExportOptions::default()).unwrap();
        let sql = vec![server.huge_read().to_owned()];
        let execution = h.manager.run(h.console, sql, options(&writer));
        let deadline = Instant::now() + Duration::from_secs(30);
        while writer.rows() < 1000 {
            assert!(Instant::now() < deadline, "{:?}", server.kind);
            std::thread::sleep(Duration::from_millis(1));
        }
        h.manager.stop(h.console);
        let run = h.collect(execution);
        assert_eq!(
            run.end,
            Some(ExecutionEnd::Stopped),
            "{:?}: {run:?}",
            server.kind
        );
        writer.discard();
        assert_eq!(h.run_ok(&["SELECT 7"]).text(0, 0), "7");
    }
}

#[test]
fn the_palette_offers_the_schema_command_of_a_namespace_source() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let mut s = Screen::open(&server);
    s.type_text("SELECT 1;");
    s.press(ctrl('p'));
    s.app.on_event(Event::Paste("chooseSchema".into()));
    let screen = s.screen();
    assert!(screen.contains("Choose the schema or database"), "{screen}");
    s.code(KeyCode::Esc);
}

#[test]
fn results_carry_the_column_types_of_the_database() {
    for server in servers() {
        let mut h = Harness::open(&server, Settings::default());
        let run = h.run_ok(&["SELECT CAST(1 AS DECIMAL(5,2)) AS amount, 'a' AS label"]);
        let types = &run.types[0];
        assert_eq!(types.len(), 2, "{run:?}");
        let (amount, label) = (types[0].as_deref(), types[1].as_deref());
        match server.kind {
            Kind::Postgres => {
                assert_eq!(amount, Some("numeric"));
                assert_eq!(label, Some("text"));
            }
            Kind::MySql => {
                assert_eq!(amount, Some("decimal"));
                assert_eq!(label, Some("varchar"));
                // The server sends ENUM and SET as text columns with a flag.
                h.run_ok(&[
                    "DROP TABLE IF EXISTS t_enum_types",
                    "CREATE TABLE t_enum_types (s ENUM('new', 'paid'), f SET('a', 'b'))",
                    "INSERT INTO t_enum_types VALUES ('new', 'a,b')",
                ]);
                let run = h.run_ok(&["SELECT s, f FROM t_enum_types"]);
                let types = &run.types[0];
                assert_eq!(types[0].as_deref(), Some("enum"), "{run:?}");
                assert_eq!(types[1].as_deref(), Some("set"), "{run:?}");
                h.run_ok(&["DROP TABLE t_enum_types"]);
            }
        }
    }
}

#[test]
fn a_copy_from_stdin_asks_for_its_file_and_runs_alone() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let mut s = Screen::open(&server);
    s.wait_for("test server");
    s.run_script("CREATE TEMP TABLE app_copy (a int);\nCOPY app_copy FROM STDIN");
    s.wait_for("runs alone");

    s.run_script("COPY app_copy FROM STDIN");
    s.wait_for("Choose the file");
    s.press(key(KeyCode::Esc));
    s.wait_until(|s| !s.screen().contains("Choose the file"));
    assert!(!s.app.console().is_busy());
    s.app.shutdown();
}
