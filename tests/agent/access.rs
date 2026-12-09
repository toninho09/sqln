//! Access notifications and sessions.

use super::*;

#[test]
fn pending_access_notification_survives_typing_without_changing_focus() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut h = Harness::mode("access-notice", mode);
        if mode == KeyboardMode::Vim {
            h.key(KeyCode::Char('i'));
        }
        let active = h.app.console().id;
        let cursor = h.app.console().editor.cursor();
        h.access();
        assert_eq!(h.app.console().id, active);
        assert_eq!(h.app.console().editor.cursor(), cursor);
        h.key(KeyCode::Char('x'));
        let screen = h.draw(80, 24);
        assert!(screen.contains("MCP  1 access request"), "{screen}");
        assert!(screen.contains("F8: sessions"), "{screen}");
        // The card shows the request, and the access dialog stays closed.
        assert!(screen.contains("asks for access to SQLN."), "{screen}");
        assert!(screen.contains("[Later]"), "{screen}");
        assert!(!screen.contains("[Allow]"), "{screen}");
        assert_eq!(h.app.console().editor.text(), "x");
        assert_eq!(h.app.console().id, active);
        h.app.on_event(Event::Key(crossterm::event::KeyEvent::new(
            KeyCode::Char('s'),
            crossterm::event::KeyModifiers::CONTROL,
        )));
        assert!(h.draw(80, 24).contains("MCP  1 access request"));
        h.app.on_event(Event::Key(crossterm::event::KeyEvent::new(
            KeyCode::Char('w'),
            crossterm::event::KeyModifiers::CONTROL,
        )));
        h.click_label("[Review]");
        let screen = h.draw(80, 24);
        assert!(screen.contains("MCP access request"), "{screen}");
        assert!(screen.contains("[Allow all]"), "{screen}");
        assert!(screen.contains("[Full access]"), "{screen}");
        h.key(KeyCode::Char('x'));
        assert_eq!(h.app.console().editor.text(), "x");
        assert_eq!(
            h.tool(json!({"method":"get_context"})).unwrap_err().code,
            "access_required"
        );
        h.key(KeyCode::Right);
        h.key(KeyCode::Enter);
        assert_eq!(h.access()["status"], "authorized");
        assert_eq!(h.access()["access"], "propose");
        h.key(KeyCode::Char('x'));
        assert_eq!(h.app.console().editor.text(), "xx");
        let screen = h.draw(80, 24);
        assert!(!screen.contains("access request"), "{screen}");
        assert!(screen.contains("MCP 1"), "{screen}");
        assert!(!screen.contains("MCP 1 all"), "{screen}");
    }
}

#[test]
fn pending_access_notification_supports_home_mouse_resize_and_custom_shortcuts() {
    for shortcut in ["ctrl+w :", "f6"] {
        let keymap = Keymap::with_overrides(
            KeyboardMode::Conventional,
            &HashMap::from([(Action::OpenPalette.name().into(), vec![shortcut.into()])]),
        )
        .unwrap();
        let mut h = Harness::options(
            Options {
                start_home: true,
                keymap: Some(keymap),
                ..Default::default()
            },
            KeyboardMode::Conventional,
        );
        h.key(KeyCode::F(1));
        h.access();
        h.key(KeyCode::Esc);
        h.draw(120, 40);
        let screen = h.draw(80, 24);
        assert!(screen.contains("MCP  1 access request"), "{screen}");
        let label = sqln::ui::text::key_label(shortcut);
        assert!(
            screen.contains(&format!("{label} > Agent sessions")),
            "{screen}"
        );
        h.click_label("[Review]");
        assert!(h.draw(80, 24).contains("MCP access request"));
        h.key(KeyCode::Enter);
        assert_eq!(h.access()["status"], "denied");
        assert!(!h.draw(80, 24).contains("access request"));
    }
}

#[test]
fn pending_access_notification_counts_clients_and_clears_on_disconnect() {
    let mut h = Harness::new("access-notice-clients");
    h.access();
    let first = h.client.take();
    h.client = Some(
        h.runtime
            .block_on(Client::connect(&h.instance, "second client"))
            .unwrap(),
    );
    h.access();
    let second = h.client.replace(first.unwrap()).unwrap();
    assert!(h.draw(80, 24).contains("MCP  2 access requests"));
    drop(second);
    let deadline = Instant::now() + Duration::from_secs(5);
    while h.draw(80, 24).contains("MCP  2 access requests") {
        h.app.drain_events();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(h.draw(80, 24).contains("MCP  1 access request"));
    h.client.take();
    while h.draw(80, 24).contains("access request") {
        h.app.drain_events();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(h.app.console().editor.text().is_empty());
}

#[test]
fn a_session_requires_user_approval_and_never_changes_focus() {
    let mut h = Harness::new("access");
    assert_eq!(
        h.tool(json!({"method":"get_context","limit":100}))
            .unwrap_err()
            .code,
        "access_required"
    );
    let active = h.app.console().id;
    h.authorize();
    let context = h.tool(json!({"method":"get_context"})).unwrap();
    assert_eq!(context["access"], "propose");
    assert_eq!(context["database_access"], "read_only");
    assert_eq!(context["connections"][0]["connection_id"], h.connection());
    assert_eq!(context["tabs"][0]["console_id"], active.to_string());
    let own = h.own();
    let connection = h.connection();
    let same = h
        .tool(json!({"method":"query","connection_id":connection,"schema":"main","sql":"SELECT 2"}))
        .unwrap();
    assert_eq!(same["tab_ids"][0], own);
    h.wait_job(same["job_id"].as_str().unwrap());
    assert_eq!(h.app.consoles().len(), 2);
    assert_ne!(own, active.to_string());
    assert_eq!(h.app.console().id, active);
    assert!(
        h.app
            .consoles()
            .iter()
            .find(|c| c.id.to_string() == own)
            .unwrap()
            .name
            .starts_with("MCP · ")
    );
    let found = h
        .runtime
        .block_on(agent::ipc::discover(&h.directory))
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].instance_id, h.instance.instance_id);
    let job = h.query("SELECT id, name, data FROM things ORDER BY id");
    let reply = h.wait_job(&job);
    assert_eq!(reply["status"], "completed");
    assert_eq!(h.app.console().id, active);
    // The task reply holds the first rows, so the agent needs no other read.
    assert_eq!(reply["results"][0]["rows"][1]["cells"][1]["value"], "two");
    assert_eq!(reply["statements"][0]["status"], "success");
    let result = h
        .tool(json!({"method":"read_result","tab_id":own}))
        .unwrap();
    assert_eq!(
        result["rows"][0]["cells"][0],
        json!({"kind":"number","value":"1"})
    );
    assert_eq!(
        result["rows"][0]["cells"][2],
        json!({"kind":"binary","base64":"AP8="})
    );
    assert_eq!(
        result["rows"][1]["cells"][2],
        json!({"kind":"null","value":null})
    );
}

#[test]
fn a_user_console_executes_only_its_current_text_and_rejects_writes() {
    let mut h = Harness::new("current");
    h.authorize();
    let id = h.app.console().id.to_string();
    h.app
        .on_event(Event::Paste("SELECT name FROM things ORDER BY id;".into()));
    let revision = h.app.console().editor.revision();
    let job = h
        .tool(json!({"method":"run_console","console_id":id,"revision":revision}))
        .unwrap()["job_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(h.wait_job(&job)["status"], "completed");
    assert_eq!(
        h.app.console().results[0].table.rows[0].text(0).as_deref(),
        Some("one")
    );
    assert_eq!(
        h.tool(json!({"method":"run_console","console_id":id,"revision":revision + 1}))
            .unwrap_err()
            .code,
        "revision_conflict"
    );
    let own = h.own();
    let job = h.query("SELECT 1; DELETE FROM things;");
    assert_eq!(h.wait_job(&job)["status"], "failed");
    let job = h.query("SELECT count(*) FROM things");
    assert_eq!(h.wait_job(&job)["status"], "completed");
    let page = h
        .tool(json!({"method":"read_result","tab_id":own,"limit":10}))
        .unwrap();
    assert_eq!(page["rows"][0]["cells"][0]["value"], "2");
    // The validation worker splits the raw text into one result per statement.
    let job = h.query("SELECT 1; SELECT 2;");
    assert_eq!(h.wait_job(&job)["status"], "completed");
    let console = h
        .app
        .consoles()
        .iter()
        .find(|console| console.id.to_string() == own)
        .unwrap();
    assert_eq!(console.results.len(), 2);
}

#[test]
fn proposals_need_review_and_direct_edits_need_a_user_option() {
    let mut h = Harness::new("proposal");
    h.authorize();
    let proposal = h.proposal("SELECT '猫';");
    assert_eq!(h.wait_proposal(&proposal)["status"], "pending");
    assert!(h.app.console().editor.text().is_empty());
    h.key(KeyCode::F(9));
    h.key(KeyCode::Enter);
    // The change shows in the editor, with the bar of the review.
    let screen = h.draw(80, 24);
    assert!(screen.contains("+ SELECT '猫"), "{screen}");
    assert!(screen.contains("1/1 change"), "{screen}");
    assert!(screen.contains("[a Accept]"), "{screen}");
    assert!(screen.contains("± console-1"), "{screen}");
    // Enter decides nothing.
    h.key(KeyCode::Enter);
    assert!(h.app.console().editor.text().is_empty());
    h.key(KeyCode::Char('a'));
    assert_eq!(h.app.console().editor.text(), "SELECT '猫';");
    let applied = h.wait_proposal(&proposal);
    assert_eq!(applied["status"], "applied");
    assert_eq!(applied["accepted_changes"], 1);
    assert_eq!(applied["rejected_changes"], 0);
    assert!(!h.draw(80, 24).contains("± console-1"));
    assert_eq!(
        applied["console_revision"],
        h.app.console().editor.revision()
    );
    h.app.on_event(Event::Key(crate::common::ctrl('z')));
    assert!(h.app.console().editor.text().is_empty());
    let console = h.app.console().id.to_string();
    let revision = h.app.console().editor.revision();
    let direct = json!({"method":"edit_console","console_id":console,"revision":revision,
        "edits":[insert("SELECT 2;")],"mode":"direct"});
    assert_eq!(
        h.tool(direct.clone()).unwrap_err().code,
        "direct_edit_not_allowed"
    );
    h.key(KeyCode::F(10));
    h.key(KeyCode::Right);
    h.key(KeyCode::Enter);
    assert_eq!(h.tool(direct).unwrap()["status"], "applied");
    assert_eq!(h.app.console().editor.text(), "SELECT 2;");
    assert!(h.app.console().results.is_empty());
}

#[test]
fn revisions_invalidate_proposals_without_replacing_user_text() {
    let mut h = Harness::new("conflict");
    h.authorize();
    let proposal = h.proposal("SELECT 1;");
    h.wait_proposal(&proposal);
    h.app.on_event(Event::Paste("user text".into()));
    h.app.drain_events();
    assert_eq!(h.job_status(&proposal), "revision_conflict");
    assert_eq!(h.app.console().editor.text(), "user text");
    assert!(h.draw(120, 24).contains("Agent edit discarded"));
}
