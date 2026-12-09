//! Settings and MCP.

use super::*;

#[test]
fn the_default_access_allows_a_new_session_without_a_question_up_to_the_maximum() {
    let mut h = with_settings(
        "default-access",
        AgentSettings {
            default_access: AgentDefault::Full,
            max_access: AgentAccess::Direct,
            ..Default::default()
        },
    );
    let reply = h.access();
    assert_eq!(reply["status"], "authorized");
    assert_eq!(reply["access"], "direct");
    let screen = h.draw(80, 24);
    assert!(!screen.contains("MCP access request"), "{screen}");
    assert!(screen.contains("MCP 1 all"), "{screen}");
    let log = agent_log(&h);
    assert!(log.contains("default access: Allow all"), "{log}");
}

#[test]
fn the_maximum_access_hides_the_higher_options() {
    let mut h = with_settings(
        "max-access",
        AgentSettings {
            max_access: AgentAccess::Propose,
            ..Default::default()
        },
    );
    assert_eq!(h.access()["status"], "pending");
    h.click_label("[Review]");
    let screen = h.draw(80, 24);
    assert!(screen.contains("[Allow]"), "{screen}");
    assert!(!screen.contains("[Allow all]"), "{screen}");
    assert!(!screen.contains("[Full access]"), "{screen}");
    h.key(KeyCode::Right);
    h.key(KeyCode::Enter);
    assert_eq!(h.access()["access"], "propose");
    // The session dialog offers no higher level.
    h.key(KeyCode::F(8));
    h.key(KeyCode::Enter);
    let screen = h.draw(80, 24);
    assert!(screen.contains("[Keep access]"), "{screen}");
    assert!(!screen.contains("[Allow all]"), "{screen}");
    assert!(!screen.contains("[Full access]"), "{screen}");
}

#[test]
fn without_remembered_clients_a_reconnected_client_asks_again() {
    let mut h = with_settings(
        "no-remember",
        AgentSettings {
            remember_clients: false,
            ..Default::default()
        },
    );
    h.grant(3);
    h.client = Some(
        h.runtime
            .block_on(Client::connect(&h.instance, "test agent\u{1b}[31m"))
            .unwrap(),
    );
    assert_eq!(h.access()["status"], "pending");
}

#[test]
fn saved_mcp_settings_lower_the_access_close_and_open_the_endpoint_at_once() {
    use sqln::store::{Root, Store};
    let base = crate::common::temp_dir!("agent-mcp-live");
    let project = Root::project(&base.join("project"));
    std::fs::create_dir_all(&project.dir).unwrap();
    let store = Store {
        global: Root::global(base.join("global")),
        project: Some(project),
    };
    let mut h = Harness::options(
        Options {
            database: Some(seeded_db("mcp-live")),
            store: Some(store),
            ..Default::default()
        },
        KeyboardMode::Conventional,
    );
    h.grant(3);
    h.own();
    // The MCP settings at 80x24. Scope, MCP, Default access, then Max access.
    // Four rows down from General is the MCP section of the sidebar.
    let open_mcp = |h: &mut Harness| {
        h.app.on_event(Event::Key(crate::common::ctrl('w')));
        h.key(KeyCode::Char(','));
        for _ in 0..4 {
            h.key(KeyCode::Down);
        }
        for _ in 0..2 {
            h.key(KeyCode::Tab);
        }
    };
    open_mcp(&mut h);
    let screen = h.draw(80, 24);
    assert!(screen.contains("Remember clients"), "{screen}");
    assert!(screen.contains("[Save]"), "{screen}");
    for _ in 0..2 {
        h.key(KeyCode::Tab);
    }
    h.key(KeyCode::Right);
    assert!(h.draw(80, 24).contains("< Allow >"));
    h.click_label("[Save]");
    let reply = h.access();
    assert_eq!(reply["status"], "authorized");
    assert_eq!(reply["access"], "propose");
    assert!(agent_log(&h).contains("access lowered to Allow"));
    // MCP off revokes the session and removes the endpoint.
    open_mcp(&mut h);
    h.key(KeyCode::Right);
    h.key(KeyCode::Right);
    assert!(h.draw(80, 24).contains("< Off >"));
    h.click_label("[Save]");
    let screen = h.draw(80, 24);
    assert!(screen.contains("MCP off ·"), "{screen}");
    assert!(!h.instance.socket.exists());
    let descriptors = |h: &Harness| {
        std::fs::read_dir(&h.directory)
            .unwrap()
            .filter(|entry| {
                entry
                    .as_ref()
                    .unwrap()
                    .path()
                    .extension()
                    .is_some_and(|ext| ext == "json")
            })
            .count()
    };
    assert_eq!(descriptors(&h), 0);
    // The default, MCP on, opens a new endpoint.
    open_mcp(&mut h);
    h.key(KeyCode::Right);
    assert!(h.draw(80, 24).contains("< Default: On >"));
    h.click_label("[Save]");
    assert_eq!(descriptors(&h), 1);
}
