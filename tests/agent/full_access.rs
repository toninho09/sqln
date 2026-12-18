//! Full access.

use super::*;

#[test]
fn full_access_writes_to_the_database_and_reports_changed_rows() {
    let mut h = Harness::new("full-write");
    h.access();
    h.click_label("[Review]");
    let screen = h.draw(80, 24);
    assert!(screen.contains("[Full access]"), "{screen}");
    assert!(screen.contains("without WHERE"), "{screen}");
    // Esc keeps the safe choice.
    h.key(KeyCode::Esc);
    assert_eq!(h.access()["status"], "denied");

    let mut h = Harness::new("full-write");
    h.grant(3);
    assert_eq!(h.access()["access"], "full");
    let context = h.tool(json!({"method":"get_context"})).unwrap();
    assert_eq!(context["database_access"], "read_write");
    assert!(h.draw(80, 24).contains("MCP 1 full"));
    let job = h.query("INSERT INTO things(id, name) VALUES (3, 'three'), (4, 'four')");
    let reply = h.wait_job(&job);
    assert_eq!(reply["status"], "completed", "{reply}");
    assert_eq!(reply["statements"][0]["changed_rows"], 2, "{reply}");
    assert!(reply.get("fix").is_none(), "{reply}");
    assert!(reply["statements"][0].get("fix").is_none(), "{reply}");
    assert_eq!(h.count(), 4);
    // A write with WHERE on a connection without the production mark asks nothing.
    let job = h.query("DELETE FROM things WHERE id = 4");
    assert_eq!(h.wait_job(&job)["status"], "completed");
    assert_eq!(h.count(), 3);
    // The user console runs its writes too.
    h.app.on_event(Event::Paste(
        "UPDATE things SET name = 'uno' WHERE id = 1;".into(),
    ));
    let console = h.app.console().id.to_string();
    let revision = h.app.console().editor.revision();
    let job = h
        .tool(json!({"method":"run_console","console_id":console,"revision":revision}))
        .unwrap()["job_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(h.wait_job(&job)["status"], "completed");
    assert!(h.draw(120, 24).contains("MCP test agent"));
    // Switch to proposals returns the database to read-only.
    h.key(KeyCode::F(8));
    h.key(KeyCode::Enter);
    h.key(KeyCode::Right);
    h.key(KeyCode::Enter);
    assert_eq!(h.access()["access"], "propose");
    let job = h.query("DELETE FROM things");
    let reply = h.wait_job(&job);
    assert_eq!(reply["status"], "failed");
    // The read policy of the agent refused it: no setting of the connection changes that.
    assert!(reply.get("fix").is_none(), "{reply}");
    assert_eq!(h.count(), 3);
}

#[test]
fn full_access_asks_before_a_write_without_where_and_in_production() {
    for production in [false, true] {
        let mut h = Harness::defined(&format!("full-question-{production}"), |definition| {
            definition.production = production;
        });
        h.grant(3);
        let sql = if production {
            "DELETE FROM things WHERE id = 1"
        } else {
            "DELETE FROM things"
        };
        let job = h.query(sql);
        h.wait_question(&job);
        let screen = h.draw(80, 24);
        assert!(screen.contains("asks to run this SQL"), "{screen}");
        // The first option cancels. Enter keeps it.
        h.key(KeyCode::Enter);
        let reply = h.wait_job(&job);
        assert_eq!(reply["status"], "cancelled");
        assert_eq!(reply["message"], sqln::ui::text::AGENT_RUN_REFUSED);
        assert_eq!(h.count(), 2);
        let job = h.query(sql);
        h.wait_question(&job);
        h.key(KeyCode::Right);
        h.key(KeyCode::Enter);
        assert_eq!(h.wait_job(&job)["status"], "completed");
        assert!(h.count() < 2);
    }
}

#[test]
fn full_access_asks_commit_or_rollback_above_the_production_row_limit() {
    let sql = "WITH RECURSIVE n(x) AS (SELECT 3 UNION ALL SELECT x + 1 FROM n WHERE x < 1003) \
               INSERT INTO things(id, name) SELECT x, 'n' FROM n";
    let mut h = Harness::defined("full-row-limit-rollback", |definition| {
        definition.production = true;
    });
    h.grant(3);
    let job = h.query(sql);
    h.wait_question(&job);
    h.key(KeyCode::Right);
    h.key(KeyCode::Enter);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        h.app.drain_events();
        let screen = h.draw(80, 24);
        if screen.contains(sqln::ui::text::TITLE_ROW_LIMIT) {
            break;
        }
        assert!(Instant::now() < deadline, "{screen}");
        std::thread::sleep(Duration::from_millis(1));
    }
    // Rollback is the first option.
    h.key(KeyCode::Esc);
    let reply = h.wait_job(&job);
    assert_eq!(reply["status"], "failed", "{reply}");
    assert_eq!(
        reply["message"],
        sqln::ui::text::AGENT_ROW_LIMIT_ROLLED_BACK
    );
    assert_eq!(h.count(), 2);

    let mut h = Harness::defined("full-row-limit-commit", |definition| {
        definition.production = true;
    });
    h.grant(3);
    let job = h.query(sql);
    h.wait_question(&job);
    h.key(KeyCode::Right);
    h.key(KeyCode::Enter);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        h.app.drain_events();
        let screen = h.draw(80, 24);
        if screen.contains(sqln::ui::text::TITLE_ROW_LIMIT) {
            break;
        }
        assert!(Instant::now() < deadline, "{screen}");
        std::thread::sleep(Duration::from_millis(1));
    }
    h.key(KeyCode::Right);
    h.key(KeyCode::Enter);
    let reply = h.wait_job(&job);
    assert_eq!(reply["status"], "completed", "{reply}");
    assert_eq!(h.count(), 1003);
}

#[test]
fn full_access_keeps_a_read_only_connection_read_only() {
    let mut h = Harness::defined("full-read-only", |definition| {
        definition.read_only = true;
    });
    h.grant(3);
    let job = h.query("DELETE FROM things");
    let reply = h.wait_job(&job);
    assert_eq!(reply["status"], "failed", "{reply}");
    assert_eq!(h.count(), 2);
    // The setting of the connection refused the write: the agent tells the user.
    let hint = sqln::connector::Fix::ReadOnly.hint();
    assert_eq!(reply["statements"][0]["fix"], hint.as_str(), "{reply}");
    assert_eq!(reply["fix"], hint.as_str(), "{reply}");
}

#[test]
fn a_query_that_reaches_the_time_limit_gives_its_hint() {
    let mut h = Harness::defined("agent-timeout", |definition| {
        definition.sql_timeout = Some(Duration::from_millis(100));
    });
    // The read policy refuses a recursive query, so the test uses full access.
    h.grant(3);
    let job = h.query(
        "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 1000000000) \
         SELECT count(*) FROM c",
    );
    let reply = h.wait_job(&job);
    assert_eq!(reply["status"], "failed", "{reply}");
    let hint = sqln::connector::Fix::SqlTimeout.hint();
    assert_eq!(reply["statements"][0]["fix"], hint.as_str(), "{reply}");
    assert_eq!(reply["fix"], hint.as_str(), "{reply}");
}

#[test]
fn an_agent_transaction_never_stays_open() {
    let mut h = Harness::new("full-transaction");
    h.grant(3);
    let job = h.query("BEGIN; INSERT INTO things(id, name) VALUES (5, 'five');");
    let reply = h.wait_job(&job);
    assert_eq!(reply["status"], "failed", "{reply}");
    assert_eq!(reply["message"], sqln::ui::text::AGENT_ROLLED_BACK);
    assert_eq!(h.count(), 2);
    let own = reply["tab_ids"][0].as_str().unwrap().to_owned();
    let console = h
        .app
        .consoles()
        .iter()
        .find(|console| console.id.to_string() == own)
        .unwrap();
    assert_eq!(console.transaction, sqln::connector::TransactionState::None);
    let job = h.query("BEGIN; INSERT INTO things(id, name) VALUES (5, 'five'); COMMIT;");
    assert_eq!(h.wait_job(&job)["status"], "completed");
    assert_eq!(h.count(), 3);
}

#[test]
fn a_reconnected_client_keeps_its_access_until_the_user_forgets_it() {
    let mut h = Harness::new("remembered");
    h.grant(3);
    h.client = Some(
        h.runtime
            .block_on(Client::connect(&h.instance, "test agent\u{1b}[31m"))
            .unwrap(),
    );
    let reply = h.access();
    assert_eq!(reply["status"], "authorized");
    assert_eq!(reply["access"], "full");
    let screen = h.draw(120, 24);
    assert!(screen.contains("remembered access"), "{screen}");
    assert!(!screen.contains("MCP access request"), "{screen}");
    // Another client still asks.
    let first = h.client.take();
    h.client = Some(
        h.runtime
            .block_on(Client::connect(&h.instance, "other client"))
            .unwrap(),
    );
    assert_eq!(h.access()["status"], "pending");
    h.client.take();
    h.client = first;
    // After a disconnect, the session list keeps the remembered client with Forget.
    h.client.take();
    let deadline = Instant::now() + Duration::from_secs(5);
    while h.draw(80, 24).contains("MCP 1 full") {
        h.app.drain_events();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    h.key(KeyCode::F(8));
    let screen = h.draw(80, 24);
    assert!(screen.contains("remembered"), "{screen}");
    h.key(KeyCode::Down);
    h.key(KeyCode::Enter);
    let screen = h.draw(80, 24);
    assert!(screen.contains("[Forget]"), "{screen}");
    h.key(KeyCode::Right);
    h.key(KeyCode::Enter);
    h.client = Some(
        h.runtime
            .block_on(Client::connect(&h.instance, "test agent\u{1b}[31m"))
            .unwrap(),
    );
    assert_eq!(h.access()["status"], "pending");
}
