//! Execution and the policy.

use super::*;

#[test]
fn disconnect_cancels_its_query_and_not_the_next_user_query() {
    let mut h = Harness::new("disconnect");
    h.authorize();
    let own = h.own();
    // The read policy refuses a CTE column list such as `n(x)`, because it reads like an
    // unknown function, so the long read names its column inside the CTE.
    let job = h.query("WITH RECURSIVE n AS (SELECT 1 AS x UNION ALL SELECT x+1 FROM n WHERE x<1000000000) SELECT count(*) FROM n");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !h
        .app
        .consoles()
        .iter()
        .find(|c| c.id.to_string() == own)
        .unwrap()
        .is_busy()
    {
        h.app.drain_events();
        assert!(Instant::now() < deadline);
    }
    // A console waits before the validation ends, so the job state shows the real run.
    loop {
        let status = h.tool(json!({"method":"job","job_id":job})).unwrap();
        match status["status"].as_str().unwrap() {
            "running" => break,
            "failed" | "completed" | "cancelled" => panic!("the read did not run: {status:?}"),
            _ => {}
        }
        assert!(Instant::now() < deadline, "{status:?}");
        std::thread::sleep(Duration::from_millis(1));
    }
    h.client.take();
    while h
        .app
        .consoles()
        .iter()
        .find(|c| c.id.to_string() == own)
        .unwrap()
        .is_busy()
    {
        h.app.drain_events();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    h.app.on_event(Event::Paste("SELECT 42".into()));
    h.key(KeyCode::F(5));
    while h.app.console().is_busy() {
        h.app.drain_events();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(
        h.app.console().results[0].table.rows[0].text(0).as_deref(),
        Some("42")
    );
}

#[test]
fn ddl_diagrams_and_comparisons_reuse_the_existing_models() {
    let mut h = Harness::new("analysis");
    h.authorize();
    let connection = h.connection();
    let active = h.app.console().id;
    let catalog = h
        .tool(json!({"method":"describe","connection_id":connection}))
        .unwrap();
    let catalog = if catalog["job_id"].is_string() {
        let job = h.wait_job(catalog["job_id"].as_str().unwrap());
        serde_json::from_str(job["artifact"]["text"].as_str().unwrap()).unwrap()
    } else {
        catalog
    };
    assert!(catalog.to_string().contains("things"), "{catalog}");
    assert_eq!(
        h.tool(json!({"method":"describe","connection_id":connection,
            "object":{"name":"things","kind":"table"}}))
            .unwrap_err()
            .code,
        "schema_required"
    );
    let reply = h
        .tool(
            json!({"method":"describe","connection_id":connection,"schema":"main",
            "object":{"name":"things","kind":"table"}}),
        )
        .unwrap();
    let ddl = reply["job_id"].as_str().unwrap().to_owned();
    let tab = reply["tab_ids"][0].as_str().unwrap().to_owned();
    let done = h.wait_job(&ddl);
    assert_eq!(done["status"], "completed");
    // The DDL reply holds the text, not the internal catalog rows.
    assert!(
        done["artifact"]["text"]
            .as_str()
            .unwrap()
            .contains("CREATE TABLE")
    );
    assert!(done["results"].as_array().unwrap().is_empty());
    // The DDL text reads the rows in place, and the grid keeps them.
    let console = h
        .app
        .consoles()
        .iter()
        .find(|console| console.id.to_string() == tab)
        .unwrap();
    assert!(
        console
            .results
            .iter()
            .any(|grid| !grid.table.rows.is_empty())
    );
    let artifact = h
        .tool(json!({"method":"job","job_id":ddl,"artifact_offset":0}))
        .unwrap();
    assert!(
        artifact["artifact"]["text"]
            .as_str()
            .unwrap()
            .contains("CREATE TABLE")
    );
    let diagram = h
        .tool(json!({"method":"describe","connection_id":connection,"schema":"main","er_diagram":true}))
        .unwrap()["job_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let done = h.wait_job(&diagram);
    assert_eq!(done["status"], "completed");
    assert!(
        done["artifact"]["text"]
            .as_str()
            .unwrap()
            .contains("erDiagram")
    );
    let side = json!({"connection_id":connection,"schema":"main","table":"things"});
    for kind in ["structure", "data"] {
        let job = h
            .tool(json!({"method":"compare","kind":kind,"source":side,"target":side}))
            .unwrap()["job_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let result = h.wait_job(&job);
        assert_eq!(result["status"], "completed", "{result:?}");
    }
    assert_eq!(h.app.console().id, active);
}

#[test]
fn transactions_refuse_agent_execution_without_changing_the_user_session() {
    let mut h = Harness::new("transaction");
    h.authorize();
    h.user_sql("BEGIN;");
    assert_eq!(
        h.app.console().transaction,
        sqln::connector::TransactionState::Open
    );
    let console = h.app.console().id.to_string();
    let revision = h.app.console().editor.revision();
    assert_eq!(
        h.tool(json!({"method":"run_console","console_id":console,"revision":revision}))
            .unwrap_err()
            .code,
        "transaction_active"
    );
    let job = h.query("SELECT 8");
    assert_eq!(h.wait_job(&job)["status"], "completed");
    assert_eq!(
        h.app.console().transaction,
        sqln::connector::TransactionState::Open
    );
    h.user_sql("ROLLBACK;");
    assert_eq!(
        h.app.console().transaction,
        sqln::connector::TransactionState::None
    );
    for state in [
        sqln::connector::TransactionState::Failed,
        sqln::connector::TransactionState::Unknown,
    ] {
        h.app.console_mut().set_transaction(state);
        let revision = h.app.console().editor.revision();
        assert_eq!(
            h.tool(json!({"method":"run_console","console_id":console,"revision":revision}))
                .unwrap_err()
                .code,
            "transaction_active"
        );
    }
    h.app
        .console_mut()
        .set_transaction(sqln::connector::TransactionState::None);
}

#[test]
fn result_generations_and_large_cells_keep_values_exact() {
    let mut h = Harness::new("pages");
    h.authorize();
    let own = h.own();
    let job = h.query("SELECT id, name, data FROM things ORDER BY id");
    let completed = h.wait_job(&job);
    assert_eq!(completed["status"], "completed");
    let generation = completed["results"][0]["generation"]
        .as_str()
        .unwrap()
        .to_owned();
    let first = h
        .tool(json!({"method":"read_result","tab_id":own,"limit":1,"generation":generation}))
        .unwrap();
    assert_eq!(first["next_offset"], 1);
    let second = h
        .tool(json!({"method":"read_result","tab_id":own,"offset":1,"limit":1,"generation":generation}))
        .unwrap();
    assert_eq!(second["rows"][0]["cells"][1]["value"], "two");
    let job = h.query("SELECT 'replacement'");
    h.wait_job(&job);
    assert_eq!(
        h.tool(json!({"method":"read_result","tab_id":own,"limit":1,"generation":generation}))
            .unwrap_err()
            .code,
        "result_changed"
    );
    let text = "猫\u{0}\n".repeat(10000);
    let connection = h.connection();
    let job = h
        .tool(
            json!({"method":"query","connection_id":connection,"sql":"SELECT :value",
            "parameters":[{"name":"value","kind":"text","value":text}]}),
        )
        .unwrap()["job_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let completed = h.wait_job(&job);
    assert_eq!(completed["status"], "completed");
    let generation = completed["results"][0]["generation"]
        .as_str()
        .unwrap()
        .to_owned();
    // A large cell stays a reference in the task reply.
    assert_eq!(
        completed["results"][0]["rows"][0]["cells"][0]["needs_cell_read"],
        true
    );
    let mut actual = String::new();
    let mut offset = 0;
    loop {
        let page = h
            .tool(
                json!({"method":"read_result","tab_id":own,"row":0,"column":0,
                "generation":generation,"offset":offset}),
            )
            .unwrap();
        actual.push_str(page["text"].as_str().unwrap());
        match page["next_offset"].as_u64() {
            Some(next) => offset = next as usize,
            None => break,
        }
    }
    assert_eq!(actual, text);
    h.user_sql("INSERT INTO things(id,name) VALUES(3,'user write after agent read');");
    let job = h.query("SELECT count(*) FROM things");
    h.wait_job(&job);
    assert_eq!(
        h.tool(json!({"method":"read_result","tab_id":own,"limit":1}))
            .unwrap()["rows"][0]["cells"][0]["value"],
        "3"
    );
}

#[test]
fn mouse_acceptance_applies_a_proposal_without_executing_sql() {
    let mut h = Harness::new("mouse-review");
    h.authorize();
    let proposal = h.proposal("SELECT 99;");
    h.wait_proposal(&proposal);
    h.key(KeyCode::F(9));
    h.key(KeyCode::Enter);
    let screen = h.draw(80, 24);
    let (x, y) = screen
        .lines()
        .enumerate()
        .find_map(|(y, line)| {
            line.find("[a Accept]")
                .map(|byte| (line[..byte].chars().count() + 1, y))
        })
        .unwrap();
    h.app.on_event(Event::Mouse(crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column: x as u16,
        row: y as u16,
        modifiers: crossterm::event::KeyModifiers::NONE,
    }));
    assert_eq!(h.app.console().editor.text(), "SELECT 99;");
    assert!(h.app.console().results.is_empty());
    assert_eq!(h.job_status(&proposal), "applied");
}

#[test]
fn revocation_cancels_the_sessions_work_and_blocks_further_reads() {
    let mut h = Harness::new("revoke");
    h.authorize();
    let own = h.own();
    h.query("WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM n WHERE x<1000000000) SELECT count(*) FROM n");
    h.key(KeyCode::F(8));
    h.key(KeyCode::Enter);
    // Revoke is the last option, after the other access levels.
    h.key(KeyCode::Left);
    h.key(KeyCode::Enter);
    assert_eq!(h.access()["status"], "revoked");
    assert_eq!(
        h.tool(json!({"method":"get_context"})).unwrap_err().code,
        "access_required"
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while h
        .app
        .consoles()
        .iter()
        .find(|console| console.id.to_string() == own)
        .unwrap()
        .is_busy()
    {
        h.app.drain_events();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(h.draw(80, 24).contains("MCP off"));
}

#[test]
fn both_editor_modes_review_proposals_in_the_editor_and_put_them_off() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut h = Harness::mode(&format!("review-{mode:?}"), mode);
        h.authorize();
        let proposal = h.proposal("SELECT 11;");
        h.wait_proposal(&proposal);
        h.key(KeyCode::F(9));
        h.key(KeyCode::Enter);
        assert!(h.draw(80, 24).contains("[r Reject]"));
        h.draw(100, 30);
        assert!(h.draw(80, 24).contains("[r Reject]"));
        // Keys that edit text do not change it. Esc puts the proposal off.
        h.key(KeyCode::Char('x'));
        h.key(KeyCode::Backspace);
        assert!(h.app.console().editor.text().is_empty());
        assert!(h.draw(80, 24).contains("read only during the review"));
        h.key(KeyCode::Esc);
        assert_eq!(h.job_status(&proposal), "pending");
        assert!(h.app.console().editor.review().is_none());
        assert!(h.draw(80, 24).contains("Edit proposal"));
        h.key(KeyCode::F(9));
        h.key(KeyCode::Enter);
        h.key(KeyCode::Char('r'));
        assert_eq!(h.job_status(&proposal), "rejected");
        assert!(h.app.console().editor.text().is_empty());
    }
}

#[test]
fn a_new_session_cannot_read_or_cancel_another_sessions_jobs() {
    let mut h = Harness::new("sessions");
    h.authorize();
    let job = h.query("SELECT 17");
    h.wait_job(&job);
    let first = h.client.take().unwrap();
    h.client = Some(
        h.runtime
            .block_on(Client::connect(&h.instance, "second client"))
            .unwrap(),
    );
    assert_eq!(
        h.tool(json!({"method":"job","job_id":job}))
            .unwrap_err()
            .code,
        "access_required"
    );
    let requested = h.access();
    // The first session is authorized and the second is pending. Select its row by its reported label.
    h.key(KeyCode::F(8));
    h.key(KeyCode::Enter);
    h.key(KeyCode::Right);
    h.key(KeyCode::Enter);
    assert_eq!(h.access()["status"], "authorized", "{requested}");
    assert_eq!(
        h.tool(json!({"method":"job","job_id":job}))
            .unwrap_err()
            .code,
        "invalid_target"
    );
    assert_eq!(
        h.tool(json!({"method":"job","job_id":job,"cancel":true}))
            .unwrap_err()
            .code,
        "invalid_target"
    );
    drop(first);
}

#[test]
fn network_connectors_apply_and_clean_the_agent_read_only_context() {
    for variable in [
        "SQLN_TEST_POSTGRES",
        "SQLN_TEST_MYSQL",
        "SQLN_TEST_REDIS",
        "SQLN_TEST_VALKEY",
    ] {
        let Ok(url) = std::env::var(variable) else {
            eprintln!("SKIP {variable}: database integration environment is absent");
            continue;
        };
        let sqln::connector::target::OpenTarget::Network { target, .. } =
            sqln::connector::target::open_target(&url).unwrap()
        else {
            panic!("network target expected")
        };
        let mut options = Options {
            connections: vec![sqln::connection::Definition::new(
                variable,
                sqln::connection::Source::Network(*target),
            )],
            ..Default::default()
        };
        options.settings.max_connections = 1;
        let mut h = Harness::options(options, KeyboardMode::Conventional);
        h.authorize();
        let own = h.own();
        let dialect = h.app.connections()[0].dialect;
        let read = match dialect {
            Dialect::Postgres => "SHOW default_transaction_read_only",
            Dialect::MySql => "SELECT @@transaction_read_only",
            Dialect::Redis => "GET sqln_agent_missing",
            _ => unreachable!(),
        };
        let job = h.query(read);
        let completed = h.wait_job(&job);
        assert_eq!(completed["status"], "completed", "{variable}: {completed}");
        if dialect != Dialect::Redis {
            let console = h
                .app
                .consoles()
                .iter()
                .find(|console| console.id.to_string() == own)
                .unwrap();
            let value = console.results[0].table.rows[0].text(0).unwrap();
            assert!(matches!(value.as_str(), "on" | "1"), "{variable}: {value}");
            h.user_sql(read);
            let value = h.app.console().results[0].table.rows[0].text(0).unwrap();
            assert!(
                matches!(value.as_str(), "off" | "0"),
                "{variable}: leaked read-only context: {value}"
            );
            let table = format!("sqln_agent_{}", uuid::Uuid::new_v4().simple());
            h.user_sql(&format!("CREATE TABLE {table}(id INT);"));
            h.user_sql(&format!("INSERT INTO {table} VALUES (1);"));
            let denied = h.query(&format!("DELETE FROM {table}"));
            assert_eq!(h.wait_job(&denied)["status"], "failed");
            let job = h.query(&format!("SELECT count(*) FROM {table}"));
            assert_eq!(h.wait_job(&job)["status"], "completed");
            assert_eq!(
                h.app
                    .consoles()
                    .iter()
                    .find(|console| console.id.to_string() == own)
                    .unwrap()
                    .results[0]
                    .table
                    .rows[0]
                    .text(0)
                    .as_deref(),
                Some("1")
            );
            h.user_sql(&format!("DROP TABLE {table};"));
        } else {
            let key = format!("sqln_agent_{}", uuid::Uuid::new_v4().simple());
            h.user_sql(&format!("SET {key} user_value"));
            let job = h.query(&format!("GET {key}"));
            assert_eq!(h.wait_job(&job)["status"], "completed");
            let denied = h.query(&format!("SET {key} agent_value"));
            assert_eq!(h.wait_job(&denied)["status"], "failed");
            h.user_sql(&format!("DEL {key}"));
        }
    }
}

#[test]
fn the_policy_rejects_session_changes_hidden_writes_unknown_calls_and_file_reads() {
    let bad = [
        "DELETE FROM things",
        "SELECT nextval('x')",
        "WITH changed AS (DELETE FROM things RETURNING *) SELECT * FROM changed",
        "SELECT * INTO new_table FROM things",
        "SELECT * FROM things FOR UPDATE",
        "SET default_transaction_read_only=off",
        "SELECT 1; DELETE FROM things",
        "SELECT * FROM evil()",
        "SELECT load_extension('x')",
        "SELECT 1 /*! INTO OUTFILE '/tmp/evil' */",
    ];
    for dialect in [Dialect::Postgres, Dialect::MySql, Dialect::Sqlite] {
        for sql in bad {
            assert!(
                agent::policy::validate(&[sql.into()], dialect).is_err(),
                "{dialect:?}: {sql}"
            );
        }
    }
    for dialect in [Dialect::Postgres, Dialect::MySql, Dialect::Sqlite] {
        for sql in [
            "SELECT 1",
            "SELECT count(*) FROM things",
            "WITH x AS (SELECT id FROM things) SELECT * FROM x",
            "SELECT :name",
        ] {
            assert!(
                agent::policy::validate(&[sql.into()], dialect).is_ok(),
                "{dialect:?}: {sql}"
            );
        }
    }
    // A quoted name that is a file or a URL reads it, outside the database.
    for (dialect, sql) in [
        (Dialect::DuckDb, "SELECT * FROM '/etc/passwd'"),
        (
            Dialect::DuckDb,
            "SELECT * FROM 'https://example.invalid/x.csv'",
        ),
        (Dialect::DuckDb, "SELECT * FROM \"data.parquet\""),
        (
            Dialect::DuckDb,
            "SELECT * FROM things JOIN \"/tmp/x\" ON true",
        ),
        (
            Dialect::DuckDb,
            "SELECT * FROM (SELECT * FROM 'x.csv') AS t",
        ),
        (Dialect::DuckDb, "DESCRIBE 'x.csv'"),
        (Dialect::Databricks, "SELECT * FROM csv.`/tmp/x`"),
        (
            Dialect::Databricks,
            "SELECT * FROM delta.`s3://bucket/table`",
        ),
        (Dialect::Databricks, "SELECT * FROM parquet.`export`"),
        (
            Dialect::DuckDb,
            "SELECT $$'$$, * FROM read_text('/etc/hosts')",
        ),
        (Dialect::Postgres, "SELECT * FROM 'things'"),
    ] {
        assert!(
            agent::policy::validate(&[sql.into()], dialect).is_err(),
            "{dialect:?}: {sql}"
        );
    }
    for (dialect, sql) in [
        (Dialect::DuckDb, "SELECT * FROM things"),
        (Dialect::DuckDb, "SELECT * FROM main.\"My Things\""),
        (Dialect::DuckDb, "SELECT * FROM db.main.things"),
        (
            Dialect::Databricks,
            "SELECT * FROM main.default.`my things`",
        ),
        (Dialect::Postgres, "SELECT * FROM \"odd.name\""),
    ] {
        assert!(
            agent::policy::validate(&[sql.into()], dialect).is_ok(),
            "{dialect:?}: {sql}"
        );
    }
    for command in ["SET a b", "MULTI", "EXEC", "SELECT 2", "EVAL_RO x 0"] {
        assert!(
            agent::policy::validate(&[command.into()], Dialect::Redis).is_err(),
            "{command}"
        );
    }
}

#[test]
fn character_edits_preserve_cursor_and_undo_in_both_modes() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut f = crate::common::Fixture::new("猫abc\nSELECT 1;", mode);
        f.editor.set_cursor(edtui::Index2::new(1, 3));
        let revision = f.editor.revision();
        f.editor
            .apply_agent_edits(
                revision,
                &[Edit {
                    start: Position { line: 0, column: 1 },
                    end: Position { line: 0, column: 2 },
                    text: "XYZ".into(),
                }],
            )
            .unwrap();
        assert_eq!(f.editor.text(), "猫XYZbc\nSELECT 1;");
        assert_eq!(f.editor.cursor(), edtui::Index2::new(1, 3));
        f.editor.on_command(Action::EditorUndo, None);
        assert_eq!(f.editor.text(), "猫abc\nSELECT 1;");
    }
}
