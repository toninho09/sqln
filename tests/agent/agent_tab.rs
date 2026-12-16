//! The agent tab.

use super::*;

#[test]
fn the_agent_tab_shows_its_session_access_and_changes_it() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut h = Harness::mode(&format!("tab-access-{mode:?}"), mode);
        h.authorize();
        let own = h.own();
        h.click_label("MCP · test agent");
        assert_eq!(h.app.console().id.to_string(), own);
        let screen = h.draw(80, 24);
        assert!(screen.contains("[Access: Allow]"), "{screen}");
        assert!(screen.contains("[Tasks 0]"), "{screen}");
        // Keep access has the initial focus.
        h.click_label("[Access: Allow]");
        let screen = h.draw(80, 24);
        assert!(screen.contains("[Keep access]"), "{screen}");
        assert!(screen.contains("[Revoke]"), "{screen}");
        h.key(KeyCode::Enter);
        assert_eq!(h.access()["access"], "propose");
        // A custom shortcut opens the same dialog. Allow all, then Full access.
        h.key(KeyCode::F(12));
        h.key(KeyCode::Right);
        h.key(KeyCode::Right);
        h.key(KeyCode::Enter);
        assert_eq!(h.access()["access"], "full");
        let screen = h.draw(80, 24);
        assert!(screen.contains("[Access: Full access]"), "{screen}");
        assert!(notes(&mut h, &own).contains("full access allowed"));
        // Revocation keeps the tab and its log, and the button shows that access ended.
        h.key(KeyCode::F(12));
        for _ in 0..3 {
            h.key(KeyCode::Right);
        }
        h.key(KeyCode::Enter);
        assert_eq!(h.access()["status"], "revoked");
        let screen = h.draw(80, 24);
        assert!(screen.contains("[Access: off]"), "{screen}");
        assert!(
            h.app
                .consoles()
                .iter()
                .any(|console| console.id.to_string() == own),
            "the agent tab stays"
        );
    }
}

#[test]
fn the_agent_tab_lists_and_stops_the_tasks_of_its_session() {
    let mut h = Harness::new("tab-tasks");
    h.authorize();
    let own = h.own();
    h.click_label("MCP · test agent");
    let running = |h: &mut Harness, job: &str| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while h.job_status(job) != "running" {
            assert!(Instant::now() < deadline);
        }
    };
    // A task that ends while the list is open cannot be stopped from it.
    let job = h.query(&slow_sql());
    running(&mut h, &job);
    h.click_label("[Tasks 1]");
    let screen = h.draw(80, 24);
    assert!(screen.contains("Agent tasks"), "{screen}");
    assert!(screen.contains("Query"), "{screen}");
    assert!(screen.contains(&job[..8]), "{screen}");
    h.tool(json!({"method":"job","job_id":job,"cancel":true}))
        .unwrap();
    assert_eq!(h.wait_job(&job)["status"], "cancelled");
    h.key(KeyCode::Enter);
    let screen = h.draw(120, 24);
    assert!(screen.contains("This agent task ended"), "{screen}");
    assert!(!screen.contains("[Keep running]"), "{screen}");
    h.wait_busy(&own, false);
    // Keep has the initial focus. Stop cancels that task only, and access stays.
    let job = h.query(&slow_sql());
    running(&mut h, &job);
    h.key(KeyCode::F(11));
    h.key(KeyCode::Enter);
    let screen = h.draw(80, 24);
    assert!(screen.contains("[Keep running]"), "{screen}");
    assert!(screen.contains(&job[..8]), "{screen}");
    h.key(KeyCode::Enter);
    assert_eq!(h.job_status(&job), "running");
    h.key(KeyCode::F(11));
    h.key(KeyCode::Enter);
    h.key(KeyCode::Right);
    h.key(KeyCode::Enter);
    let reply = h.wait_job(&job);
    assert_eq!(reply["status"], "cancelled", "{reply}");
    assert_eq!(reply["message"], sqln::ui::text::AGENT_STOP_REASON);
    assert_eq!(h.access()["status"], "authorized");
    h.wait_busy(&own, false);
    let screen = h.draw(80, 24);
    assert!(screen.contains("[Tasks 0]"), "{screen}");
    // Without tasks, the command explains that no list opens.
    h.key(KeyCode::F(11));
    let screen = h.draw(80, 24);
    assert!(
        screen.contains("Agent tasks: no pending items."),
        "{screen}"
    );
}

#[test]
fn agent_actions_on_user_consoles_go_to_the_session_messages() {
    let mut h = Harness::new("tab-log");
    h.authorize_all();
    // The session tab has no connection yet. The note goes to it, and no other tab opens.
    let tabs = h.app.consoles().len();
    assert_eq!(h.direct("SELECT 1;").unwrap()["status"], "applied");
    assert_eq!(h.app.consoles().len(), tabs);
    assert!(h.draw(120, 24).contains("edited"));
    let own = h.own();
    assert_eq!(
        h.app.consoles().len(),
        tabs,
        "the first query binds the session tab"
    );
    let user = h.app.console().id.to_string();
    assert_ne!(user, own);
    assert_eq!(h.direct("SELECT 2;\n").unwrap()["status"], "applied");
    let log = notes(&mut h, &own);
    assert!(log.contains("edited"), "{log}");
    let revision = h.app.console().editor.revision();
    let job = h
        .tool(json!({"method":"run_console","console_id":user,"revision":revision}))
        .unwrap()["job_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(h.wait_job(&job)["status"], "completed");
    let log = notes(&mut h, &own);
    assert!(log.contains("ran"), "{log}");
    // The proposal and the user's decision also enter the log.
    let proposal = h.proposal("SELECT 3;");
    assert_eq!(h.wait_proposal(&proposal)["status"], "pending");
    assert!(notes(&mut h, &own).contains("proposed an edit"));
    h.key(KeyCode::F(9));
    h.key(KeyCode::Enter);
    h.key(KeyCode::Char('R'));
    assert_eq!(h.wait_proposal(&proposal)["status"], "rejected");
    assert!(notes(&mut h, &own).contains("Agent edit rejected for"));
}

#[test]
fn the_agent_tab_with_sql_keeps_every_button_at_the_minimum_size() {
    let mut h = Harness::new("tab-sql-buttons");
    h.authorize();
    let connection = h.connection();
    let reply = h
        .tool(json!({"method":"edit_console","connection_id":connection,"sql":"SELECT 1;"}))
        .unwrap();
    assert_eq!(reply["status"], "placed");
    h.click_label("MCP · test agent");
    // The toolbar wraps at 80x24 and keeps the session controls accessible.
    for (width, height) in [(80, 24), (120, 40), (80, 24)] {
        let screen = h.draw(width, height);
        for label in [
            "[Run statement]",
            "[New console]",
            "[Clear]",
            "[Stop]",
            "[Tasks 0]",
        ] {
            assert!(
                screen.contains(label),
                "{label} at {width}x{height}:\n{screen}"
            );
        }
        assert!(screen.contains("[Access: Allow]"), "{screen}");
    }
    h.key(KeyCode::F(12));
    assert!(h.draw(80, 24).contains("[Keep access]"));
}

#[test]
fn the_agent_tab_opens_at_approval_on_the_right_and_takes_the_first_connection() {
    let mut h = Harness::new("tab-open");
    let active = h.app.console().id;
    h.access();
    assert!(agent_tabs(&h).is_empty(), "a request opens no tab");
    h.key(KeyCode::F(8));
    h.key(KeyCode::Enter);
    h.key(KeyCode::Right);
    h.key(KeyCode::Enter);
    assert_eq!(h.access()["status"], "authorized");
    // The tab opens without a connection, and the focus stays.
    let tabs = agent_tabs(&h);
    assert_eq!(tabs.len(), 1, "{tabs:?}");
    assert!(!tabs[0].1);
    assert_eq!(h.app.console().id, active);
    for width in [80, 120] {
        let screen = h.draw(width, 24);
        let row = screen.lines().next().unwrap();
        let user = row.find("console-1").unwrap();
        let agent = row.find("MCP · test agent").unwrap();
        assert!(agent > user, "{row}");
        // The agent tab stands at the right end, just before Menu and Quit.
        assert!(row[user..agent].contains("     "), "{row}");
        assert!(row.trim_end().ends_with("X  [Menu]  [Quit]"), "{row}");
    }
    // The first query binds that tab. No second tab opens.
    let own = h.own();
    let tabs = agent_tabs(&h);
    assert_eq!(tabs, vec![(own, true)]);
    // A new user console opens to the left of the agent tab.
    let consoles = h.app.consoles().len();
    h.click_label("tab-open.db");
    h.key(KeyCode::Char('n'));
    assert_eq!(h.app.consoles().len(), consoles + 1);
    let screen = h.draw(120, 24);
    let row = screen.lines().next().unwrap();
    assert!(
        row.rfind("console-").unwrap() < row.find("MCP · ").unwrap(),
        "{row}"
    );
}

#[test]
fn a_rejected_request_opens_no_agent_tab() {
    let mut h = Harness::new("tab-reject");
    h.access();
    h.key(KeyCode::F(8));
    h.key(KeyCode::Enter);
    h.key(KeyCode::Enter);
    assert_eq!(h.access()["status"], "denied");
    assert!(agent_tabs(&h).is_empty());
}

#[test]
fn the_last_agent_tab_closes_only_with_a_revocation() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut h = Harness::mode(&format!("tab-close-{mode:?}"), mode);
        h.authorize();
        let own = h.own();
        h.click_label("MCP · test agent");
        // Cancel has the initial focus and keeps the tab and the access.
        close_tab(&mut h);
        let screen = h.draw(80, 24);
        assert!(screen.contains("Close the agent tab"), "{screen}");
        assert!(screen.contains("[Revoke and close]"), "{screen}");
        h.key(KeyCode::Enter);
        assert_eq!(agent_tabs(&h).len(), 1);
        assert_eq!(h.access()["status"], "authorized");
        // Revoke and close ends the access, then the tab closes.
        close_tab(&mut h);
        h.key(KeyCode::Right);
        h.key(KeyCode::Enter);
        assert_eq!(h.access()["status"], "revoked");
        assert!(agent_tabs(&h).is_empty());
        assert!(
            !h.app
                .consoles()
                .iter()
                .any(|item| item.id.to_string() == own)
        );
    }
}

#[test]
fn a_revoked_agent_tab_stays_and_closes_without_a_question() {
    let mut h = Harness::new("tab-after");
    h.authorize();
    h.own();
    h.key(KeyCode::F(8));
    h.key(KeyCode::Enter);
    for _ in 0..3 {
        h.key(KeyCode::Right);
    }
    h.key(KeyCode::Enter);
    assert_eq!(h.access()["status"], "revoked");
    assert_eq!(agent_tabs(&h).len(), 1, "the tab stays with its log");
    assert!(h.draw(80, 24).contains("MCP off ·"));
    h.click_label("MCP off ·");
    close_tab(&mut h);
    assert!(!h.draw(80, 24).contains("Close the agent tab"));
    assert!(agent_tabs(&h).is_empty());
}
