//! The system vault: prompts, saves, failures, retries, and slow replies.

use super::*;

#[test]
fn confirmed_trust_persists_and_a_missing_vault_entry_opens_a_masked_password_field() {
    let mut f = Fixture::new(CredentialName::Vault, false);
    f.run();
    f.sees("Confirm destination");
    f.confirm();
    f.sees("Password · test-db");
    assert!(f.store.global.dir.join("trust.json").exists());
    assert_eq!(f.vault.state.lock().unwrap().reads, 1);
    f.paste(PASSWORD);
    assert!(!f.screen().contains(PASSWORD));
    assert!(f.screen().contains('•'));
    f.code(KeyCode::Esc);
    f.idle();
    assert!(f.password().is_none());
    assert_eq!(f.vault.state.lock().unwrap().writes, 0);
}

#[test]
fn a_session_password_is_not_saved_and_does_not_open_the_system_vault() {
    let mut f = Fixture::new(CredentialName::Session, true);
    f.run();
    f.sees("Password · test-db");
    f.enter_password(false);
    f.idle();
    assert_eq!(f.password(), Some(PASSWORD));
    let state = f.vault.state.lock().unwrap();
    assert_eq!(state.reads, 0);
    assert_eq!(state.writes, 0);
    let text = fs::read_to_string(f.store.global.config_file()).unwrap();
    assert!(!text.contains(PASSWORD));
    assert!(text.contains("session"));
}

#[test]
fn saving_a_prompt_password_updates_only_the_credential_reference() {
    let mut f = Fixture::new(CredentialName::Session, true);
    f.run();
    f.sees("Password · test-db");
    f.enter_password(true);
    f.idle();
    assert_eq!(f.vault.state.lock().unwrap().writes, 1);
    assert_eq!(f.app.connections()[0].credential(), CredentialName::Vault);
    assert_eq!(
        f.vault
            .state
            .lock()
            .unwrap()
            .values
            .get(&f.identity())
            .unwrap()
            .expose(),
        PASSWORD
    );
    let text = fs::read_to_string(f.store.global.config_file()).unwrap();
    assert!(text.contains("vault"));
    assert!(!text.contains(PASSWORD));
}

#[test]
fn a_blocked_vault_offers_retry_and_session_without_any_plaintext_write() {
    let mut f = Fixture::new(CredentialName::Vault, true);
    f.vault.state.lock().unwrap().read_error = Some(VaultError::NoAccess);
    let before = fs::read(f.store.global.config_file()).unwrap();
    f.run();
    f.sees("locked or access is denied");
    f.code(KeyCode::Tab);
    f.code(KeyCode::Tab);
    f.code(KeyCode::Enter);
    f.sees("Password · test-db");
    assert!(!f.screen().contains("Save in the system vault"));
    f.enter_password(false);
    f.idle();
    assert_eq!(f.password(), Some(PASSWORD));
    assert_eq!(fs::read(f.store.global.config_file()).unwrap(), before);
    assert_eq!(f.vault.state.lock().unwrap().writes, 0);
}

#[test]
fn an_explicit_retry_reads_the_vault_again() {
    let mut f = Fixture::new(CredentialName::Vault, true);
    f.vault.state.lock().unwrap().read_error = Some(VaultError::Failed);
    f.run();
    f.sees("system vault operation fails");
    f.vault.state.lock().unwrap().read_error = None;
    f.confirm();
    f.sees("Password · test-db");
    assert_eq!(f.vault.state.lock().unwrap().reads, 2);
    f.code(KeyCode::Esc);
}

#[test]
fn a_failed_vault_save_keeps_the_password_for_a_session_without_an_automatic_retry() {
    let mut f = Fixture::new(CredentialName::Session, true);
    f.vault.state.lock().unwrap().write_error = Some(VaultError::Failed);
    f.run();
    f.sees("Password · test-db");
    f.enter_password(true);
    f.sees("password is not saved");
    assert_eq!(f.vault.state.lock().unwrap().writes, 1);
    assert_eq!(f.app.console().phase, Phase::Waiting);
    f.code(KeyCode::Tab);
    f.code(KeyCode::Tab);
    f.code(KeyCode::Enter);
    f.idle();
    assert_eq!(f.password(), Some(PASSWORD));
    assert_eq!(f.vault.state.lock().unwrap().writes, 1);
    assert_eq!(f.app.connections()[0].credential(), CredentialName::Session);
}

#[test]
fn a_failed_reference_write_does_not_erase_the_vault_password() {
    let mut f = Fixture::new(CredentialName::Session, true);
    f.run();
    f.sees("Password · test-db");
    fs::write(f.store.global.config_file(), "invalid configuration").unwrap();
    f.enter_password(true);
    f.sees("cannot save its reference");
    assert_eq!(f.vault.state.lock().unwrap().writes, 1);
    assert_eq!(
        f.vault
            .state
            .lock()
            .unwrap()
            .values
            .get(&f.identity())
            .unwrap()
            .expose(),
        PASSWORD
    );
    f.code(KeyCode::Esc);
    f.idle();
    assert!(f.password().is_none());
}

#[test]
fn a_damaged_trust_file_cannot_fall_back_to_a_session_password() {
    let mut f = Fixture::new(CredentialName::Session, false);
    fs::write(f.store.global.dir.join("trust.json"), "damaged").unwrap();
    f.run();
    f.sees("trust.json file is invalid");
    assert!(!f.screen().contains("Use for this session"));
    f.code(KeyCode::Esc);
    f.idle();
    assert_eq!(f.vault.state.lock().unwrap().reads, 0);
    assert_eq!(
        fs::read_to_string(f.store.global.dir.join("trust.json")).unwrap(),
        "damaged"
    );
}

#[test]
fn a_slow_vault_does_not_stop_editor_input_and_stopping_discards_its_late_reply() {
    let mut f = Fixture::new(CredentialName::Vault, true);
    f.vault
        .state
        .lock()
        .unwrap()
        .values
        .insert(f.identity(), Secret::new(PASSWORD));
    *f.vault.blocked.lock().unwrap() = true;
    f.run();
    f.wait(|f| f.vault.state.lock().unwrap().reads == 1);
    let start = Instant::now();
    f.paste(" -- editor stays available");
    assert!(start.elapsed() < Duration::from_millis(200));
    assert!(
        f.app
            .console()
            .editor
            .text()
            .contains("editor stays available")
    );
    f.prefix('x');
    assert_eq!(f.app.console().phase, Phase::Idle);
    f.vault.release();
    for _ in 0..20 {
        f.step();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(f.password().is_none());
}

#[test]
fn edits_during_a_credential_wait_do_not_mark_the_new_sql_as_executed() {
    let mut f = Fixture::new(CredentialName::Vault, true);
    f.vault
        .state
        .lock()
        .unwrap()
        .values
        .insert(f.identity(), Secret::new(PASSWORD));
    *f.vault.blocked.lock().unwrap() = true;
    f.run();
    f.wait(|f| f.vault.state.lock().unwrap().reads == 1);
    f.app.on_event(Event::Key(ctrl('a')));
    f.paste("SELECT 22 AS changed;");
    f.vault.release();
    f.idle();
    assert!(f.app.console().editor.text().contains("SELECT 22"));
    assert!(f.app.console_mut().editor.marks().is_empty());
}

#[test]
fn canceled_queued_jobs_do_not_read_the_vault_after_a_slow_call_returns() {
    let mut f = Fixture::new(CredentialName::Vault, true);
    f.vault
        .state
        .lock()
        .unwrap()
        .values
        .insert(f.identity(), Secret::new(PASSWORD));
    *f.vault.blocked.lock().unwrap() = true;
    f.run();
    f.wait(|f| f.vault.state.lock().unwrap().reads == 1);
    for _ in 0..8 {
        f.prefix('x');
        f.code(KeyCode::F(5));
        f.step();
    }
    f.prefix('x');
    f.vault.release();
    for _ in 0..30 {
        f.step();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(f.vault.state.lock().unwrap().reads, 1);
    assert!(f.password().is_none());
}

#[test]
fn repeated_run_during_authorization_does_not_add_a_second_execution() {
    let mut f = Fixture::new(CredentialName::Session, true);
    f.run();
    f.code(KeyCode::F(5));
    f.sees("Password · test-db");
    f.code(KeyCode::Esc);
    f.idle();
    for _ in 0..10 {
        f.step();
    }
    assert!(!f.screen().contains("Password · test-db"));
}

#[test]
fn a_typed_test_password_does_not_replace_a_saved_vault_password() {
    let mut f = Fixture::new(CredentialName::Vault, true);
    f.vault
        .state
        .lock()
        .unwrap()
        .values
        .insert(f.identity(), Secret::new("original-vault-password"));
    f.edit();
    f.focus(Field::Password);
    f.paste(PASSWORD);
    f.focus(Field::Test);
    f.code(KeyCode::Enter);
    f.wait(|f| f.app.form().unwrap().test.is_none());
    f.code(KeyCode::Esc);
    f.prefix('l');
    f.run();
    f.idle();
    assert_eq!(f.password(), Some("original-vault-password"));
    assert_eq!(f.vault.state.lock().unwrap().reads, 1);
    assert_eq!(f.vault.state.lock().unwrap().writes, 0);
}

#[test]
fn a_mouse_click_submits_only_the_masked_password_prompt() {
    use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    let mut f = Fixture::new(CredentialName::Session, true);
    f.run();
    f.sees("Password · test-db");
    f.paste(PASSWORD);
    let screen = f.screen();
    assert!(!screen.contains(PASSWORD));
    let (row, line) = screen
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains("[Connect]"))
        .unwrap();
    let column = line.find("[Connect]").unwrap();
    f.app.on_event(Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: column as u16,
        row: row as u16,
        modifiers: KeyModifiers::NONE,
    }));
    f.idle();
    assert_eq!(f.password(), Some(PASSWORD));
}

#[test]
fn secret_line_input_never_exposes_its_value_in_debug_text() {
    let mut input = sqln::line_input::LineInput::default();
    input.insert(PASSWORD);
    assert!(!format!("{input:?}").contains(PASSWORD));
}

#[test]
fn a_vault_password_is_used_with_real_postgres_and_the_sql_snapshot_stays_fixed() {
    let Ok(uri) = std::env::var("SQLN_TEST_POSTGRES") else {
        println!("skipped: SQLN_TEST_POSTGRES is not set");
        return;
    };
    let mut target = parse_uri(&uri).unwrap();
    let password = target.password.take().unwrap();
    let definition = Definition::new("real-postgres", Source::Network(target));
    let mut f = Fixture::with_definition(definition, CredentialName::Vault, true);
    f.vault
        .state
        .lock()
        .unwrap()
        .values
        .insert(f.identity(), password);
    *f.vault.blocked.lock().unwrap() = true;
    f.paste("SELECT 11 AS original;");
    f.code(KeyCode::F(5));
    f.wait(|f| f.vault.state.lock().unwrap().reads == 1);
    f.app.on_event(Event::Key(ctrl('a')));
    f.paste("SELECT 22 AS changed;");
    f.vault.release();
    f.idle();
    assert_eq!(
        f.app.console().results[0].table.rows[0].get(0).unwrap(),
        sqln::grid::Value::Number("11")
    );
    assert!(f.app.console().editor.text().contains("SELECT 22"));
    assert!(f.app.console_mut().editor.marks().is_empty());
    assert_eq!(f.vault.state.lock().unwrap().reads, 1);
}
