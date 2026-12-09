//! The context, the body, and the replacement of an AI completion.

use super::*;

#[test]
fn a_replacement_preserves_unicode_and_is_one_undo_step() {
    for keyboard in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut f = crate::common::Fixture::new("SELECT café;", keyboard);
        if keyboard == KeyboardMode::Vim {
            f.press(key(KeyCode::Char('i')));
        }
        // An agent edit replaces the selected word in one undo step, and the
        // multibyte text stays whole.
        let edit = sqln::agent::Edit {
            start: sqln::agent::Position { line: 0, column: 7 },
            end: sqln::agent::Position {
                line: 0,
                column: 11,
            },
            text: "42".into(),
        };
        f.editor
            .apply_agent_edits(f.editor.revision(), &[edit])
            .unwrap();
        assert_eq!(f.text(), "SELECT 42;");
        f.editor.on_command(sqln::input::Action::EditorUndo, None);
        assert_eq!(f.text(), "SELECT café;");
    }
}

#[test]
fn an_application_uses_the_anchor_not_the_cursor() {
    let mut f = crate::common::Fixture::conventional("SELECT \nFROM t");
    f.editor.set_cursor(Index2::new(0, 7));
    let target = f.editor.ai_target(None);
    f.editor.set_cursor(Index2::new(1, 6));
    f.write("x");
    f.editor.apply_ghost(target.start, "42").unwrap();
    assert_eq!(f.text(), "SELECT 42\nFROM tx");
}

#[test]
fn the_chat_body_preserves_the_context_and_the_original() {
    let server = Server::new("1", Duration::ZERO);
    let p = server.provider();
    let mut ctx = context();
    ctx.original = "*".into();
    let prepared = ai::prepare(&p, &ctx, &snapshot(Vec::new())).unwrap();
    let user = prepared.body["messages"][1]["content"].as_str().unwrap();
    assert!(user.contains("FROM users"));
    assert!(user.contains("original"));
}

#[test]
fn context_reduction_is_deterministic_and_keeps_the_cache_complete() {
    let server = Server::new("1", Duration::ZERO);
    let mut p = server.provider();
    p.context_window_tokens = 4096;
    let objects = (0..200)
        .map(|n| Object {
            schema: "main".into(),
            name: format!("table_{n:03}"),
            kind: "Table".into(),
            metadata: vec![json!({"comment":"x".repeat(100)})],
            targets: Vec::new(),
        })
        .collect();
    let snap = snapshot(objects);
    let a = ai::prepare(&p, &context(), &snap).unwrap();
    let b = ai::prepare(&p, &context(), &snap).unwrap();
    assert!(a.reduced);
    assert_eq!(a.body, b.body);
    assert_eq!(snap.objects.len(), 200);
}

#[test]
fn the_metadata_section_stays_identical_across_requests() {
    let server = Server::new("1", Duration::ZERO);
    let mut p = server.provider();
    p.context_window_tokens = 4096;
    let objects = (0..40)
        .map(|n| Object {
            schema: "main".into(),
            name: format!("table_{n:03}"),
            kind: "Table".into(),
            metadata: vec![json!({"section":"columns","values":{"c":"x".repeat(20)}})],
            targets: Vec::new(),
        })
        .collect();
    let snap = snapshot(objects);
    let mut first = context();
    first.prefix = "SELECT c FROM table_005 ".into();
    let mut second = context();
    second.prefix = "INSERT INTO table_039 ".into();
    second.suffix = " VALUES (1)".into();
    let a = ai::prepare(&p, &first, &snap).unwrap();
    let b = ai::prepare(&p, &second, &snap).unwrap();
    let section = |prepared: &sqln::ai::Prepared| {
        let user = prepared.body["messages"][1]["content"].as_str().unwrap();
        assert!(user.starts_with("{\"metadata\":"), "{user}");
        let end = user.find(",\"context\":").unwrap();
        user[..end].to_owned()
    };
    assert_eq!(section(&a), section(&b));
}

#[test]
fn referenced_objects_keep_the_canonical_order_and_list_in_focus() {
    let server = Server::new("1", Duration::ZERO);
    let p = server.provider();
    let objects = vec![
        Object {
            schema: "main".into(),
            name: "zeta".into(),
            kind: "Table".into(),
            metadata: Vec::new(),
            targets: vec![("other".into(), "alpha".into())],
        },
        Object {
            schema: "main".into(),
            name: "beta".into(),
            kind: "Table".into(),
            metadata: Vec::new(),
            targets: Vec::new(),
        },
        Object {
            schema: "other".into(),
            name: "alpha".into(),
            kind: "Table".into(),
            metadata: Vec::new(),
            targets: Vec::new(),
        },
    ];
    let snap = snapshot(objects);
    let mut ctx = context();
    ctx.prefix = "SELECT * FROM zeta ".into();
    ctx.suffix = String::new();
    let prepared = ai::prepare(&p, &ctx, &snap).unwrap();
    let user = prepared.body["messages"][1]["content"].as_str().unwrap();
    let order = (
        user.find("\"name\":\"beta\"").unwrap(),
        user.find("\"name\":\"zeta\"").unwrap(),
        user.find("\"name\":\"alpha\"").unwrap(),
    );
    assert!(order.0 < order.1 && order.1 < order.2, "{user}");
    assert!(
        user.contains("\"focus\":[\"main.zeta\",\"other.alpha\"]"),
        "{user}"
    );
    let system = prepared.body["messages"][0]["content"].as_str().unwrap();
    assert!(system.contains("context.focus"), "{system}");
}

#[test]
fn a_warmed_schema_stays_cached_until_refresh_then_contains_external_ddl() {
    let server = Server::new("42", Duration::ZERO);
    let mut app = app("ai-cache", server.provider());
    app.on_event(Event::Paste("SELECT ".into()));
    request(&mut app);
    approve(&mut app);
    pump(&mut app, ghost);
    app.on_event(Event::Key(key(KeyCode::Esc)));
    let path = crate::common::temp_db_path!("ai-cache");
    rusqlite::Connection::open(path)
        .unwrap()
        .execute_batch("CREATE TABLE later_object(id INTEGER)")
        .unwrap();
    request(&mut app);
    pump(&mut app, ghost);
    app.on_event(Event::Key(key(KeyCode::Esc)));
    assert!(!server.requests.lock().unwrap()[1].contains("later_object"));
    app.on_event(Event::Key(ctrl('w')));
    app.on_event(Event::Key(key(KeyCode::Char('h'))));
    for _ in 0..20 {
        app.on_event(Event::Key(key(KeyCode::Up)));
    }
    app.on_event(Event::Key(key(KeyCode::Char('r'))));
    app.on_event(Event::Key(ctrl('w')));
    app.on_event(Event::Key(key(KeyCode::Char('l'))));
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        app.drain_events();
        if app.connections()[0].catalog_state == sqln::connection::CatalogState::Loaded
            && app.connections()[0].catalog.as_ref().is_some_and(|c| {
                c.schemas
                    .iter()
                    .any(|s| s.relations.iter().any(|r| r.name == "later_object"))
            })
        {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    request(&mut app);
    pump(&mut app, ghost);
    let requests = server.requests.lock().unwrap();
    assert!(
        requests.last().unwrap().contains("later_object"),
        "{} requests; fresh catalog: {:?}",
        requests.len(),
        app.connections()[0].catalog_state
    );
}
