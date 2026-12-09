//! Cards and the review.

use super::*;

#[test]
fn a_task_reply_stays_within_the_response_limit() {
    let mut h = Harness::new("reply-limit");
    // The read policy does not know printf, so this test uses full access.
    h.grant(3);
    // Three results of 1,000 rows with 1 KiB each are larger than one reply.
    let sql = "WITH RECURSIVE n(value) AS (SELECT 1 UNION ALL SELECT value + 1 FROM n WHERE value < 1000) \
         SELECT value, printf('%.1000c', 'x') FROM n";
    let connection = h.connection();
    let job = h
        .tool(
            json!({"method":"query","connection_id":connection,"rows":1000,
            "sql":format!("{sql}; {sql}; {sql};")}),
        )
        .unwrap()["job_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let reply = h.wait_job(&job);
    assert_eq!(reply["status"], "completed", "{reply}");
    assert!(serde_json::to_vec(&reply).unwrap().len() < agent::PAGE_BYTES);
    let results = reply["results"].as_array().unwrap();
    assert_eq!(results.len(), 3);
    assert!(
        results[0]["next_offset"].is_u64(),
        "{}",
        results[0]["next_offset"]
    );
    assert_eq!(results[2]["rows_omitted"], true);
    // rows: 0 returns only the references.
    let job = h
        .tool(json!({"method":"query","connection_id":connection,"rows":0,"sql":"SELECT 1"}))
        .unwrap()["job_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let reply = h.wait_job(&job);
    assert_eq!(reply["results"][0]["rows_omitted"], true);
}

#[test]
fn network_full_access_writes_and_never_leaves_a_transaction() {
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
            connections: vec![Definition::new(
                variable,
                sqln::connection::Source::Network(*target),
            )],
            ..Default::default()
        };
        // One session: each run must clean the context of the previous run.
        options.settings.max_connections = 1;
        let mut h = Harness::options(options, KeyboardMode::Conventional);
        h.grant(3);
        let dialect = h.app.connections()[0].dialect;
        let run = |h: &mut Harness, sql: &str| {
            let job = h.query(sql);
            h.wait_job(&job)
        };
        if dialect == Dialect::Redis {
            let key = format!("sqln_agent_{}", uuid::Uuid::new_v4().simple());
            let reply = run(&mut h, &format!("SET {key} agent_value"));
            assert_eq!(reply["status"], "completed", "{variable}: {reply}");
            let reply = run(&mut h, &format!("GET {key}"));
            assert_eq!(
                reply["results"][0]["rows"][0]["cells"][0]["value"], "agent_value",
                "{variable}: {reply}"
            );
            run(&mut h, &format!("DEL {key}"));
            continue;
        }
        let table = format!("sqln_agent_{}", uuid::Uuid::new_v4().simple());
        let reply = run(&mut h, &format!("CREATE TABLE {table}(id INT)"));
        assert_eq!(reply["status"], "completed", "{variable}: {reply}");
        let reply = run(&mut h, &format!("INSERT INTO {table} VALUES (1)"));
        assert_eq!(
            reply["statements"][0]["changed_rows"], 1,
            "{variable}: {reply}"
        );
        let reply = run(&mut h, &format!("BEGIN; INSERT INTO {table} VALUES (2);"));
        assert_eq!(reply["status"], "failed", "{variable}: {reply}");
        assert_eq!(reply["message"], sqln::ui::text::AGENT_ROLLED_BACK);
        let reply = run(&mut h, &format!("SELECT count(*) FROM {table}"));
        assert_eq!(
            reply["results"][0]["rows"][0]["cells"][0]["value"], "1",
            "{variable}: {reply}"
        );
        let read = match dialect {
            Dialect::Postgres => "SHOW default_transaction_read_only",
            _ => "SELECT @@transaction_read_only",
        };
        let reply = run(&mut h, read);
        let value = reply["results"][0]["rows"][0]["cells"][0]["value"].clone();
        assert!(value == "off" || value == "0", "{variable}: {value}");
        let reply = run(&mut h, &format!("DROP TABLE {table}"));
        assert_eq!(reply["status"], "completed", "{variable}: {reply}");
    }
}

#[test]
fn the_access_card_rings_once_and_later_keeps_only_the_mcp_row() {
    let mut h = Harness::new("access-card");
    h.app.on_event(Event::Paste("SELECT 1;".into()));
    let cursor = h.app.console().editor.cursor();
    assert!(!h.app.take_bell());
    h.access();
    assert!(h.app.take_bell());
    // A second read of the same request does not ring again.
    h.access();
    assert!(!h.app.take_bell());
    let screen = h.draw(80, 24);
    assert!(screen.contains("MCP access request"), "{screen}");
    assert!(screen.contains("test agent"), "{screen}");
    // A click inside the card, outside its buttons, does not move the editor cursor.
    h.click_label("asks for access");
    assert_eq!(h.app.console().editor.cursor(), cursor);
    for size in [(120, 40), (80, 24)] {
        assert!(h.draw(size.0, size.1).contains("[Later]"));
    }
    h.click_label("[Later]");
    let screen = h.draw(80, 24);
    assert!(!screen.contains("asks for access"), "{screen}");
    assert!(screen.contains("MCP  1 access request"), "{screen}");
    // A new request shows the card again, with its place in the queue.
    let first = h.client.take();
    h.client = Some(
        h.runtime
            .block_on(Client::connect(&h.instance, "second client"))
            .unwrap(),
    );
    h.access();
    assert!(h.app.take_bell());
    let screen = h.draw(80, 24);
    assert!(
        screen.contains("second client asks for access to SQLN. (2 of 2)"),
        "{screen}"
    );
    // Review opens the request of the card.
    h.click_label("[Review]");
    let screen = h.draw(80, 24);
    assert!(screen.contains("second client"), "{screen}");
    assert!(screen.contains("[Full access]"), "{screen}");
    h.key(KeyCode::Right);
    h.key(KeyCode::Enter);
    assert_eq!(h.access()["status"], "authorized");
    assert!(!h.draw(80, 24).contains("asks for access"));
    // A remembered client does not ring.
    h.client.take();
    h.client = Some(
        h.runtime
            .block_on(Client::connect(&h.instance, "second client"))
            .unwrap(),
    );
    assert_eq!(h.access()["status"], "authorized");
    assert!(!h.app.take_bell());
    drop(first);
}

#[test]
fn a_review_closes_when_its_proposal_is_discarded() {
    let mut h = Harness::new("review-discarded");
    h.authorize();
    let proposal = h.proposal("SELECT 1;");
    h.wait_proposal(&proposal);
    h.key(KeyCode::F(9));
    h.key(KeyCode::Enter);
    assert!(h.draw(80, 24).contains("[a Accept]"));
    // Another change to the console, such as a direct edit of another agent, invalidates it.
    h.app.console_mut().editor.on_paste("user text");
    h.app.drain_events();
    let screen = h.draw(120, 24);
    assert!(!screen.contains("[a Accept]"), "{screen}");
    assert!(screen.contains("Agent edit discarded"), "{screen}");
    assert_eq!(h.job_status(&proposal), "revision_conflict");
}

#[test]
fn a_key_in_the_same_batch_before_the_review_refuses_the_old_proposal() {
    let mut h = Harness::new("review-same-batch");
    h.authorize();
    let proposal = h.proposal("SELECT 1;");
    h.wait_proposal(&proposal);
    // The edit and the review keys arrive before the next check of the proposals.
    h.app.console_mut().editor.on_paste("user text");
    h.key(KeyCode::F(9));
    h.key(KeyCode::Enter);
    let screen = h.draw(120, 24);
    assert!(!screen.contains("[a Accept]"), "{screen}");
    assert_eq!(h.app.console().editor.text(), "user text");
}

#[test]
fn proposal_cards_wait_behind_access_cards_and_open_their_review() {
    let mut h = Harness::new("proposal-card");
    h.authorize();
    let proposal = h.proposal("SELECT 7;");
    h.wait_proposal(&proposal);
    let screen = h.draw(80, 24);
    assert!(screen.contains("Edit proposal"), "{screen}");
    assert!(screen.contains("edits console-1: +1 −0 lines."), "{screen}");
    assert!(screen.contains("F9: review"), "{screen}");
    // An access request is more urgent, so its card comes first.
    let first = h.client.take();
    h.client = Some(
        h.runtime
            .block_on(Client::connect(&h.instance, "second client"))
            .unwrap(),
    );
    h.access();
    let screen = h.draw(80, 24);
    assert!(screen.contains("second client asks for access"), "{screen}");
    assert!(!screen.contains("edits console-1"), "{screen}");
    h.click_label("[Later]");
    let screen = h.draw(80, 24);
    assert!(screen.contains("edits console-1"), "{screen}");
    // Later hides the proposal card. The MCP row keeps both items.
    h.click_label("[Later]");
    let screen = h.draw(80, 24);
    assert!(!screen.contains("edits console-1"), "{screen}");
    assert!(
        screen.contains("1 access request · 1 edit proposal"),
        "{screen}"
    );
    h.client.take();
    h.client = first;
    // A new proposal shows a card again. Review opens it.
    h.key(KeyCode::F(9));
    h.key(KeyCode::Enter);
    h.key(KeyCode::Char('A'));
    assert_eq!(h.job_status(&proposal), "applied");
    let proposal = h.proposal("-- next\n");
    h.wait_proposal(&proposal);
    h.click_label("[Review]");
    let screen = h.draw(80, 24);
    assert!(screen.contains("[a Accept]"), "{screen}");
    assert!(screen.contains("+ -- next"), "{screen}");
    // The card of a proposal under review does not show.
    assert!(!screen.contains("edits console-1"), "{screen}");
}

#[test]
fn a_long_task_card_stops_its_task() {
    let mut h = Harness::new("task-card-stop");
    h.app.set_task_card_delay(Duration::from_millis(100));
    h.authorize();
    let job = h.query(&slow_sql());
    // A short task shows no card.
    assert!(!h.draw(80, 24).contains("Agent task running"));
    wait_card(&mut h);
    let screen = h.draw(80, 24);
    assert!(screen.contains("Query"), "{screen}");
    assert!(screen.contains("[Hide]"), "{screen}");
    // Stop in the card stops its task. Access stays.
    h.click_in_row("[Stop]", "[Hide]");
    let reply = h.wait_job(&job);
    assert_eq!(reply["status"], "cancelled", "{reply}");
    assert_eq!(reply["message"], sqln::ui::text::AGENT_STOP_REASON);
    assert_eq!(h.access()["status"], "authorized");
    let own = reply["tab_ids"][0].as_str().unwrap().to_owned();
    h.wait_busy(&own, false);
}

#[test]
fn hiding_a_long_task_card_keeps_its_task() {
    let mut h = Harness::new("task-card-hide");
    h.app.set_task_card_delay(Duration::from_millis(100));
    h.authorize();
    let own = h.own();
    let job = h.query(&slow_sql());
    wait_card(&mut h);
    // Hide removes the card. The MCP row keeps the task and its Stop button.
    h.click_label("[Hide]");
    let screen = h.draw(80, 24);
    assert!(!screen.contains("Agent task running"), "{screen}");
    assert!(screen.contains("1 task running"), "{screen}");
    h.tool(json!({"method":"job","job_id":job,"cancel":true}))
        .unwrap();
    let reply = h.wait_job(&job);
    assert_eq!(reply["status"], "cancelled", "{reply}");
    h.wait_busy(&own, false);
}
