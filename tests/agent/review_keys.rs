//! Review keys and the palette.

use super::*;

#[test]
fn each_change_has_its_own_decision_undo_step_and_count() {
    let mut h = Harness::new("partial-review");
    h.authorize();
    let before = "SELECT 1;\nSELECT 2;\nSELECT 3;\nSELECT 4;\nSELECT 5;";
    h.app.on_event(Event::Paste(before.into()));
    let console = h.app.console().id.to_string();
    let revision = h.app.console().editor.revision();
    let reply = h
        .tool(
            json!({"method":"edit_console","console_id":console,"revision":revision,
            "edits":[replace(0, 7, 8, "10"), replace(4, 7, 8, "50")]}),
        )
        .unwrap();
    let proposal = reply["job_id"].as_str().unwrap().to_owned();
    assert_eq!(h.wait_proposal(&proposal)["status"], "pending");
    h.key(KeyCode::F(9));
    h.key(KeyCode::Enter);
    let screen = h.draw(80, 24);
    assert!(screen.contains("1/2 changes"), "{screen}");
    assert!(screen.contains("- SELECT 1;"), "{screen}");
    assert!(screen.contains("+ SELECT 10;"), "{screen}");
    // The first change goes into the text at once.
    h.key(KeyCode::Char('a'));
    let first = "SELECT 10;\nSELECT 2;\nSELECT 3;\nSELECT 4;\nSELECT 5;";
    assert_eq!(h.app.console().editor.text(), first);
    assert!(h.draw(80, 24).contains("1/1 change"));
    // Later keeps the decision and the proposal. Review opens the remaining change.
    h.key(KeyCode::Esc);
    assert_eq!(h.job_status(&proposal), "pending");
    h.key(KeyCode::F(9));
    h.key(KeyCode::Enter);
    let screen = h.draw(80, 24);
    assert!(screen.contains("1/1 change"), "{screen}");
    assert!(screen.contains("+ SELECT 50;"), "{screen}");
    h.key(KeyCode::Char('r'));
    let done = h.wait_proposal(&proposal);
    assert_eq!(done["status"], "partial");
    assert_eq!(done["accepted_changes"], 1);
    assert_eq!(done["rejected_changes"], 1);
    assert_eq!(h.app.console().editor.text(), first);
    assert!(h.draw(120, 24).contains("partly applied"));
    // The editor stays, and the text is free again.
    assert!(h.app.console().editor.review().is_none());
    h.app.on_event(Event::Key(crate::common::ctrl('z')));
    assert_eq!(h.app.console().editor.text(), before);
}

#[test]
fn custom_review_keys_show_in_the_bar_and_the_old_keys_are_text() {
    let overrides = HashMap::from([
        ("agentSessions".into(), vec!["f8".into()]),
        ("agentReview".into(), vec!["f9".into()]),
        ("reviewAccept".into(), vec!["y".into()]),
        ("reviewClose".into(), vec!["q".into()]),
    ]);
    let mode = KeyboardMode::Conventional;
    let options = Options {
        database: Some(seeded_db("review-keys")),
        keymap: Some(Keymap::with_overrides(mode, &overrides).unwrap()),
        ..Default::default()
    };
    let mut h = Harness::options(options, mode);
    h.authorize();
    let proposal = h.proposal("SELECT 8;");
    h.wait_proposal(&proposal);
    h.key(KeyCode::F(9));
    h.key(KeyCode::Enter);
    let screen = h.draw(80, 24);
    assert!(screen.contains("[y Accept]"), "{screen}");
    assert!(screen.contains("[q"), "{screen}");
    // The Ctrl+W panel menu lists the review commands.
    h.app.on_event(Event::Key(crate::common::ctrl('w')));
    h.key(KeyCode::Char(' '));
    let menu = h.draw(80, 24);
    assert!(menu.contains("Ctrl+W · Review"), "{menu}");
    assert!(menu.contains("y    Accept change"), "{menu}");
    h.key(KeyCode::Esc);
    h.key(KeyCode::Char('a'));
    assert!(h.app.console().editor.text().is_empty());
    h.key(KeyCode::Char('q'));
    assert_eq!(h.job_status(&proposal), "pending");
    h.key(KeyCode::F(9));
    h.key(KeyCode::Enter);
    h.key(KeyCode::Char('y'));
    assert_eq!(h.job_status(&proposal), "applied");
    assert_eq!(h.app.console().editor.text(), "SELECT 8;");
}

#[test]
fn the_palette_offers_every_command_of_the_agent_and_its_review() {
    let mut h = Harness::new("palette-all");
    h.authorize();
    for action in [Action::AgentDirect, Action::AgentSessions] {
        assert!(palette_has(&mut h, action), "{action:?} missing");
    }
    // The console of the agent: its session, its SQL, and a task that waits for the user.
    let connection = h.connection();
    let reply = h
        .tool(json!({"method":"edit_console","connection_id":connection,"sql":"SELECT 1;"}))
        .unwrap();
    assert_eq!(reply["status"], "placed");
    h.click_label("MCP · test agent");
    for action in [
        Action::AgentDirect,
        Action::AgentSession,
        Action::AgentSqlToConsole,
        Action::AgentSqlClear,
    ] {
        assert!(palette_has(&mut h, action), "{action:?} missing");
    }
    // A running task of that console: the stop commands of the session.
    let joins = (0..40)
        .map(|index| format!("things t{index}"))
        .collect::<Vec<_>>()
        .join(", ");
    let job = h.query(&format!("SELECT count(*) FROM {joins}"));
    let deadline = Instant::now() + Duration::from_secs(10);
    while h.job_status(&job) != "running" {
        assert!(Instant::now() < deadline);
    }
    for action in [Action::AgentStop, Action::AgentTasks] {
        assert!(palette_has(&mut h, action), "{action:?} missing");
    }
    h.tool(json!({"method":"job","job_id":job,"cancel":true}))
        .unwrap();
    assert_eq!(h.wait_job(&job)["status"], "cancelled");
    // A pending proposal, then its inline review.
    let proposal = h.proposal("SELECT 3;");
    assert_eq!(h.wait_proposal(&proposal)["status"], "pending");
    assert!(palette_has(&mut h, Action::AgentReview), "missing");
    h.key(KeyCode::F(9));
    h.key(KeyCode::Enter);
    for action in [
        Action::ReviewAccept,
        Action::ReviewReject,
        Action::ReviewAcceptAll,
        Action::ReviewRejectAll,
        Action::ReviewNext,
        Action::ReviewPrevious,
        Action::ReviewClose,
    ] {
        let has = palette_has(&mut h, action);
        let review = h.app.console().editor.review().is_some();
        let ghosts = h.app.console().editor.has_ghosts();
        assert!(has, "{action:?} missing (review={review} ghosts={ghosts})");
    }
}
