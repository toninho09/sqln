//! The request input and the commands of the AI completion.

use super::*;

#[test]
fn the_request_field_travels_only_when_present() {
    let server = Server::new("1", Duration::ZERO);
    let p = server.provider();
    let plain = ai::prepare(&p, &context(), &snapshot(Vec::new())).unwrap();
    let user = plain.body["messages"][1]["content"].as_str().unwrap();
    assert!(!user.contains("\"request\":"));
    let mut ctx = context();
    ctx.instruction = Some("add ORDER BY id".into());
    let prepared = ai::prepare(&p, &ctx, &snapshot(Vec::new())).unwrap();
    let user = prepared.body["messages"][1]["content"].as_str().unwrap();
    assert!(user.contains("\"request\":\"add ORDER BY id\""), "{user}");
    let system = prepared.body["messages"][0]["content"].as_str().unwrap();
    assert!(system.contains("context.request"), "{system}");
}

#[test]
fn a_long_request_counts_against_the_context_limit() {
    let server = Server::new("1", Duration::ZERO);
    let p = server.provider();
    let mut ctx = context();
    ctx.instruction = Some("x".repeat(40_000));
    assert!(ai::prepare(&p, &ctx, &snapshot(Vec::new())).is_err());
}

#[test]
fn a_typed_request_travels_to_the_model() {
    let server = Server::new("42", Duration::ZERO);
    let mut app = app("ai-request", server.provider());
    app.on_event(Event::Paste("SELECT ".into()));
    open_request(&mut app);
    for c in "add ORDER BY id".chars() {
        app.on_event(Event::Key(key(KeyCode::Char(c))));
    }
    // The input is a dialog: the keys stay out of the editor.
    assert_eq!(app.console().editor.text(), "SELECT ");
    app.on_event(Event::Key(key(KeyCode::Enter)));
    approve(&mut app);
    let shown = pump(&mut app, ghost);
    assert!(shown.contains("SELECT 42"), "{shown}");
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(
        requests[0].contains("add ORDER BY id") && requests[0].contains("\\\"request\\\""),
        "{}",
        requests[0]
    );
}

#[test]
fn an_empty_request_sends_a_plain_completion() {
    let server = Server::new("42", Duration::ZERO);
    let mut app = app("ai-request-empty", server.provider());
    app.on_event(Event::Paste("SELECT ".into()));
    open_request(&mut app);
    app.on_event(Event::Key(key(KeyCode::Enter)));
    approve(&mut app);
    let shown = pump(&mut app, ghost);
    assert!(shown.contains("SELECT 42"), "{shown}");
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(!requests[0].contains("\\\"request\\\""));
}

#[test]
fn escape_closes_the_request_input_without_a_request() {
    let server = Server::new("42", Duration::ZERO);
    let mut app = app("ai-request-escape", server.provider());
    app.on_event(Event::Paste("SELECT ".into()));
    open_request(&mut app);
    app.on_event(Event::Key(key(KeyCode::Esc)));
    let shown = pump(&mut app, |screen| {
        !screen.contains("Complete with AI with a request")
    });
    assert!(!ghost(&shown));
    assert_eq!(server.requests.lock().unwrap().len(), 0);
}

#[test]
fn the_request_input_accepts_paste() {
    let server = Server::new("42", Duration::ZERO);
    let mut app = app("ai-request-paste", server.provider());
    app.on_event(Event::Paste("SELECT ".into()));
    open_request(&mut app);
    app.on_event(Event::Paste("ORDER BY id".into()));
    assert!(screen(&mut app).contains("ORDER BY id"));
}

#[test]
fn the_palette_offers_the_request_command_and_opens_its_input() {
    let server = Server::new("42", Duration::ZERO);
    let mut app = app("ai-request-palette", server.provider());
    app.on_event(Event::Paste("SELECT ".into()));
    app.on_event(Event::Key(ctrl('p')));
    app.on_event(Event::Paste("with a request".into()));
    let shown = pump(&mut app, |screen| {
        screen.contains("Complete with AI with a request")
    });
    assert!(shown.contains("Complete with AI"), "{shown}");
    app.on_event(Event::Key(key(KeyCode::Enter)));
    pump(&mut app, |screen| screen.contains("Request: "));
}

#[test]
fn an_open_palette_keeps_focus_when_a_response_arrives() {
    let server = Server::new("42", Duration::from_millis(150));
    let mut app = app("ai-modal", server.provider());
    app.on_event(Event::Paste("SELECT ".into()));
    request(&mut app);
    approve(&mut app);
    pump(&mut app, |s| s.contains("AI thinking"));
    app.on_event(Event::Key(ctrl('p')));
    assert!(
        screen(&mut app).contains("Commands"),
        "{}",
        screen(&mut app)
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while !app.console().editor.has_ghosts() {
        assert!(Instant::now() < deadline);
        app.drain_events();
        std::thread::sleep(Duration::from_millis(2));
    }
    // The ghost text waits in the editor. The palette keeps the keys.
    app.on_event(Event::Key(key(KeyCode::Char('x'))));
    assert!(screen(&mut app).contains("Commands"));
    app.on_event(Event::Key(key(KeyCode::Esc)));
    assert!(ghost(&screen(&mut app)));
    assert_eq!(app.console().editor.text(), "SELECT ");
}

#[test]
fn the_palette_offers_every_command_of_the_ai_completion() {
    // The editor with text: the two ways to ask for a completion.
    let server = Server::new("42", Duration::ZERO);
    let mut first = app("ai-palette-all", server.provider());
    first.on_event(Event::Paste("SELECT ".into()));
    for action in [Action::EditorAiComplete, Action::EditorAiCompleteRequest] {
        assert!(palette_has(&mut first, action), "{action:?} missing");
    }
    // A completion that waits: the cancel of the run, then its ghost.
    let slow = Server::new("42", Duration::from_millis(400));
    let mut app = app("ai-palette-run", slow.provider());
    app.on_event(Event::Paste("SELECT ".into()));
    request(&mut app);
    approve(&mut app);
    pump(&mut app, |s| s.contains("AI thinking"));
    assert!(palette_has(&mut app, Action::EditorAiCancel), "missing");
    pump(&mut app, ghost);
    for action in [Action::EditorAiAccept, Action::EditorAiReject] {
        assert!(palette_has(&mut app, action), "{action:?} missing");
    }
}
