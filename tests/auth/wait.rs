//! The wait for credentials: the message, the time of a run, and the tables of the last session.

use super::*;

#[test]
fn the_credential_message_lasts_as_long_as_the_wait_and_ends_with_it() {
    let mut f = Fixture::new(CredentialName::Vault, true);
    let identity = f.identity();
    f.vault
        .state
        .lock()
        .unwrap()
        .values
        .insert(identity, Secret::new(PASSWORD));
    *f.vault.blocked.lock().unwrap() = true;
    f.run();
    f.wait(|f| f.vault.state.lock().unwrap().reads == 1);
    f.sees(WAIT_MESSAGE);
    // A key and a long time do not end the wait, so the message stays.
    f.code(KeyCode::Char(' '));
    f.app.tick_at(Instant::now());
    f.app.tick_at(Instant::now() + Duration::from_secs(60));
    assert!(f.screen().contains(WAIT_MESSAGE), "{}", f.screen());
    f.vault.release();
    f.wait(|f| !f.screen().contains(WAIT_MESSAGE));
}

#[test]
fn the_credential_message_gives_way_to_the_hint_of_the_password_prompt() {
    let mut f = Fixture::new(CredentialName::Vault, true);
    f.run();
    f.sees("Enter connects");
    assert!(!f.screen().contains(WAIT_MESSAGE), "{}", f.screen());
}

#[test]
fn a_table_of_the_last_session_reads_no_password_until_the_user_asks() {
    let mut f = Fixture::new(CredentialName::Vault, true);
    let identity = f.identity();
    f.vault
        .state
        .lock()
        .unwrap()
        .values
        .insert(identity, Secret::new(PASSWORD));
    let table = OpenTab::Table {
        scope: Scope::Global,
        connection: ID.to_owned(),
        schema: "public".to_owned(),
        relation: "users".to_owned(),
        view: false,
    };
    let tabs = OpenTabs {
        tabs: vec![table],
        active: Some(0),
    };
    workspace::update(&f.store.global, |file| file.open_tabs = Some(tabs)).unwrap();

    f.app = App::new(
        Options {
            store: Some(f.store.clone()),
            vault: Some(f.vault.clone()),
            ..Options::default()
        },
        Rc::new(RefCell::new(MemoryClipboard::default())),
        Theme::plain(),
    );
    for _ in 0..20 {
        f.step();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(
        f.screen().contains("Enter loads the rows."),
        "{}",
        f.screen()
    );
    assert_eq!(
        f.vault.state.lock().unwrap().reads,
        0,
        "the start reads no password"
    );

    f.code(KeyCode::Enter);
    f.wait(|f| f.vault.state.lock().unwrap().reads == 1);
}

#[test]
fn the_time_of_a_run_does_not_count_the_wait_for_credentials() {
    let mut f = Fixture::new(CredentialName::Vault, true);
    let identity = f.identity();
    f.vault
        .state
        .lock()
        .unwrap()
        .values
        .insert(identity, Secret::new(PASSWORD));
    *f.vault.blocked.lock().unwrap() = true;
    f.run();
    f.wait(|f| f.vault.state.lock().unwrap().reads == 1);
    f.app.tick_at(Instant::now() + Duration::from_secs(65));
    let screen = f.screen();
    assert!(screen.contains("Waiting"), "{screen}");
    assert!(!screen.contains("1m 0"), "{screen}");
    f.prefix('x');
    f.vault.release();
}

#[test]
fn an_edited_connection_turns_the_auto_refresh_off_without_a_password_question() {
    let mut f = Fixture::new(CredentialName::Session, true);
    f.run();
    f.sees("Password · test-db");
    f.enter_password(false);
    f.idle();
    f.app.on_event(Event::Key(ctrl('p')));
    f.paste("autorefresh");
    f.code(KeyCode::Enter);
    // Cancel and Off come first.
    f.code(KeyCode::Right);
    f.code(KeyCode::Right);
    f.code(KeyCode::Enter);
    assert!(f.app.console().auto_refresh.is_some(), "{}", f.screen());

    f.edit();
    f.focus(Field::Host);
    f.paste(".changed");
    f.focus(Field::Save);
    f.code(KeyCode::Enter);
    f.wait(|f| f.app.form().is_none());
    assert!(f.app.console().auto_refresh.is_some());

    f.app.tick_at(Instant::now() + Duration::from_secs(2));
    f.step();
    let screen = f.screen();
    assert!(f.app.console().auto_refresh.is_none(), "{screen}");
    assert!(
        screen.contains("not ready. Run this tab first."),
        "{screen}"
    );
    assert!(!screen.contains("Password · "), "{screen}");
}
