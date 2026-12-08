//! Edits, the stop, and the agent console.

use super::*;

#[test]
fn allow_all_edits_directly_with_a_notice_undo_and_a_way_back() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut h = Harness::mode("allow-all", mode);
        h.authorize_all();
        let screen = h.draw(80, 24);
        assert!(screen.contains("MCP 1 all"), "{screen}");
        assert_eq!(h.direct("SELECT 1;").unwrap()["status"], "applied");
        assert_eq!(h.app.console().editor.text(), "SELECT 1;");
        let screen = h.draw(120, 24);
        assert!(screen.contains("edited"), "{screen}");
        assert!(screen.contains("undoes it"), "{screen}");
        assert!(h.app.console().results.is_empty());
        if mode == KeyboardMode::Vim {
            h.key(KeyCode::Char('u'));
        } else {
            h.app.on_event(Event::Key(crate::common::ctrl('z')));
        }
        assert!(h.app.console().editor.text().is_empty());
        h.key(KeyCode::F(8));
        h.key(KeyCode::Enter);
        let screen = h.draw(80, 24);
        assert!(screen.contains("[Keep access]"), "{screen}");
        assert!(screen.contains("[Allow]"), "{screen}");
        assert!(screen.contains("[Full access]"), "{screen}");
        assert!(screen.contains("[Revoke]"), "{screen}");
        assert!(!screen.contains("[Allow all]"), "{screen}");
        h.key(KeyCode::Right);
        h.key(KeyCode::Enter);
        assert_eq!(
            h.direct("SELECT 2;").unwrap_err().code,
            "direct_edit_not_allowed"
        );
        let screen = h.draw(80, 24);
        assert!(screen.contains("MCP 1"), "{screen}");
        assert!(!screen.contains("MCP 1 all"), "{screen}");
        // The same command raises the access again.
        h.key(KeyCode::F(8));
        h.key(KeyCode::Enter);
        let screen = h.draw(80, 24);
        assert!(screen.contains("[Allow all]"), "{screen}");
        h.key(KeyCode::Right);
        h.key(KeyCode::Enter);
        assert_eq!(h.access()["access"], "direct");
        assert_eq!(h.direct("SELECT 3;").unwrap()["status"], "applied");
        assert!(h.draw(80, 24).contains("MCP 1 all"));
    }
}

#[test]
fn the_stop_button_cancels_every_agent_task_and_keeps_access() {
    let mut h = Harness::new("stop-all");
    h.authorize();
    let own = h.own();
    // Each join doubles the rows. The read policy accepts a plain join.
    let joins = (0..40)
        .map(|index| format!("things t{index}"))
        .collect::<Vec<_>>()
        .join(", ");
    let job = h.query(&format!("SELECT count(*) FROM {joins}"));
    let deadline = Instant::now() + Duration::from_secs(10);
    while h.job_status(&job) != "running" {
        assert!(Instant::now() < deadline);
    }
    let screen = h.draw(80, 24);
    assert!(screen.contains("1 task running"), "{screen}");
    assert!(!screen.contains("[Review]"), "{screen}");
    h.click_in_row("[Stop]", " MCP ");
    let reply = h.wait_job(&job);
    assert_eq!(reply["status"], "cancelled", "{reply}");
    assert_eq!(reply["message"], sqln::ui::text::AGENT_STOP_REASON);
    assert!(h.draw(120, 24).contains("1 agent task stopped"));
    assert_eq!(h.access()["status"], "authorized");
    h.wait_busy(&own, false);
    let screen = h.draw(80, 24);
    assert!(
        !screen
            .lines()
            .any(|line| line.contains(" MCP ") && line.contains("[Stop]")),
        "{screen}"
    );
    let job = h.query("SELECT 1");
    assert_eq!(h.wait_job(&job)["status"], "completed");
}

#[test]
fn access_requests_open_one_after_another_with_their_place() {
    let mut h = Harness::new("access-queue");
    h.access();
    let first = h.client.take();
    h.client = Some(
        h.runtime
            .block_on(Client::connect(&h.instance, "second client"))
            .unwrap(),
    );
    h.access();
    h.click_label("[Review]");
    let screen = h.draw(80, 24);
    assert!(screen.contains("MCP access request (1 of 2)"), "{screen}");
    assert!(screen.contains("test agent"), "{screen}");
    assert!(screen.contains("reported, not verified"), "{screen}");
    // Enter keeps the initial choice, Reject. The next request opens.
    h.key(KeyCode::Enter);
    let screen = h.draw(80, 24);
    assert!(screen.contains("MCP access request"), "{screen}");
    assert!(!screen.contains("(1 of 2)"), "{screen}");
    assert!(screen.contains("second client"), "{screen}");
    h.key(KeyCode::Right);
    h.key(KeyCode::Enter);
    assert_eq!(h.access()["status"], "authorized");
    h.client = first;
    assert_eq!(h.access()["status"], "denied");
}

#[test]
fn the_agent_console_shows_messages_and_results_without_an_editor() {
    let mut h = Harness::new("agent-tab");
    h.authorize();
    let own = h.own();
    let job = h.query("SELECT name FROM things ORDER BY id");
    assert_eq!(h.wait_job(&job)["status"], "completed");
    h.click_label("MCP · test agent");
    assert_eq!(h.app.console().id.to_string(), own);
    let screen = h.draw(80, 24);
    assert!(screen.contains("Messages"), "{screen}");
    assert!(!screen.contains("[Run statement]"), "{screen}");
    h.key(KeyCode::Char('x'));
    h.app.on_event(Event::Paste("SELECT 2".into()));
    assert!(h.app.console().editor.text().is_empty());
    assert!(h.draw(120, 24).contains(sqln::ui::text::AGENT_NO_EDITOR),);
    for size in [(80, 24), (120, 40)] {
        let screen = h.draw(size.0, size.1);
        assert!(screen.contains("Messages"), "{screen}");
    }
}

#[test]
fn the_agent_places_sql_in_its_tab_for_the_user_to_review_and_run() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut h = Harness::mode(&format!("agent-sql-{mode:?}"), mode);
        h.authorize();
        let own = h.own();
        let active = h.app.console().id;
        let tabs = h.app.consoles().len();
        let connection = h.connection();
        let place = |h: &mut Harness, sql: &str| {
            h.tool(json!({"method":"edit_console","connection_id":connection,"sql":sql}))
                .unwrap()
        };
        let reply = place(&mut h, "CREATE TABLE made(id INTEGER);\r\n");
        assert_eq!(reply["status"], "placed");
        // The agent learns how to read the run of the user.
        let next = reply["next_action"].as_str().unwrap();
        assert!(next.contains("read_result"), "{next}");
        assert_eq!(reply["console_id"], own);
        // No new tab opens, and the focus stays.
        assert_eq!(h.app.consoles().len(), tabs);
        assert_eq!(h.app.console().id, active);
        let tab = |h: &Harness| {
            h.app
                .consoles()
                .iter()
                .find(|console| console.id.to_string() == own)
                .unwrap()
                .editor
                .text()
        };
        assert_eq!(tab(&h), "CREATE TABLE made(id INTEGER);\n");
        let screen = h.draw(120, 24);
        assert!(screen.contains("placed SQL in its tab"), "{screen}");
        assert!(screen.contains("SQL · MCP · test agent"), "{screen}");
        // Without full access, the agent cannot run the write that it placed.
        let revision = reply["revision"].as_u64().unwrap();
        let job = h
            .tool(json!({"method":"run_console","console_id":own,"revision":revision}))
            .unwrap()["job_id"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(h.wait_job(&job)["status"], "failed");
        // The user opens the tab: the mark goes, and the bar offers the SQL commands.
        h.click_label("SQL · MCP");
        assert_eq!(h.app.console().id.to_string(), own);
        let screen = h.draw(80, 24);
        assert!(!screen.contains("SQL · MCP"), "{screen}");
        assert!(screen.contains("[New console]"), "{screen}");
        assert!(screen.contains("[Clear]"), "{screen}");
        assert!(!screen.contains("[Auto]"), "{screen}");
        assert!(screen.contains("CREATE TABLE made"), "{screen}");
        // New SQL replaces SQL that the user did not change.
        place(&mut h, "CREATE TABLE made(id INTEGER, name TEXT);");
        assert_eq!(tab(&h), "CREATE TABLE made(id INTEGER, name TEXT);");
        // SQL that the user changed stays, and the new SQL waits for a review.
        h.app.on_event(Event::Paste(" ".into()));
        let changed = tab(&h);
        assert_ne!(changed, "CREATE TABLE made(id INTEGER, name TEXT);");
        let reply = place(&mut h, "CREATE TABLE made(id INTEGER, note TEXT);");
        assert_eq!(reply["kind"], "proposal");
        let proposal = reply["job_id"].as_str().unwrap().to_owned();
        assert_eq!(h.wait_proposal(&proposal)["status"], "pending");
        assert_eq!(tab(&h), changed);
        h.key(KeyCode::F(9));
        h.key(KeyCode::Enter);
        h.key(KeyCode::Char('A'));
        assert_eq!(tab(&h), "CREATE TABLE made(id INTEGER, note TEXT);");
        assert!(h.draw(120, 24).contains("applied to MCP"));
        // The user runs it. It is a user run, so the write executes.
        h.key(KeyCode::F(5));
        let deadline = Instant::now() + Duration::from_secs(10);
        while h.sql_value("SELECT count(*) FROM sqlite_master WHERE name = 'made'") == 0 {
            h.app.drain_events();
            assert!(
                Instant::now() < deadline,
                "the user run did not create the table"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        h.wait_busy(&own, false);
        // New console copies the SQL to a user console, which takes the focus.
        h.click_label("[New console]");
        assert_ne!(h.app.console().id.to_string(), own);
        assert_eq!(
            h.app.console().editor.text(),
            "CREATE TABLE made(id INTEGER, note TEXT);"
        );
        assert_eq!(h.app.consoles().len(), tabs + 1);
        // Clear empties the agent SQL, and the tab shows its results only.
        h.click_label("MCP · test agent");
        h.click_label("[Clear]");
        assert!(tab(&h).is_empty());
        let screen = h.draw(80, 24);
        assert!(!screen.contains("[New console]"), "{screen}");
        assert!(screen.contains("Agent SQL cleared"), "{screen}");
        assert_eq!(
            h.tool(json!({"method":"edit_console","connection_id":connection,"sql":"  "}))
                .unwrap_err()
                .code,
            "invalid_request"
        );
    }
}
