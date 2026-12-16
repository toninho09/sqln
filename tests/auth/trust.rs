//! Trust before a vault read: imported destinations, copied projects, and commands before a connection.

use super::*;

#[test]
fn an_imported_destination_requires_confirmation_before_any_vault_read() {
    let mut f = Fixture::new(CredentialName::Vault, false);
    f.run();
    f.sees("Confirm destination");
    assert!(f.screen().contains("127.0.0.1"));
    assert!(f.screen().contains("test_user"));
    assert!(f.screen().contains("no TLS"));
    assert_eq!(f.vault.state.lock().unwrap().reads, 0);
    f.code(KeyCode::Esc);
    f.idle();
    assert_eq!(f.vault.state.lock().unwrap().reads, 0);
    assert!(f.password().is_none());
    assert!(!f.store.global.dir.join("trust.json").exists());
}

#[test]
fn enter_on_the_initial_trust_option_cancels_instead_of_sending_a_password() {
    let mut f = Fixture::new(CredentialName::Session, false);
    f.run();
    f.sees("Confirm destination");
    f.code(KeyCode::Enter);
    f.idle();
    assert!(f.password().is_none());
}

#[test]
fn opening_the_catalog_also_requires_trust_before_a_vault_read() {
    let mut f = Fixture::new(CredentialName::Vault, false);
    f.code(KeyCode::Char('s'));
    f.sees("Confirm destination");
    assert_eq!(f.vault.state.lock().unwrap().reads, 0);
    f.code(KeyCode::Esc);
    assert_eq!(f.vault.state.lock().unwrap().reads, 0);
}

#[test]
fn no_tcp_connection_starts_before_trust_and_password_are_confirmed() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut definition = definition();
    let Source::Network(target) = &mut definition.source else {
        unreachable!()
    };
    target.address = Address::Tcp {
        host: "127.0.0.1".into(),
        port: listener.local_addr().unwrap().port(),
    };
    let mut f = Fixture::with_definition(definition, CredentialName::Session, false);
    f.run();
    f.sees("Confirm destination");
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    f.confirm();
    f.sees("Password · test-db");
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    f.enter_password(false);
    let mut accepted = None;
    f.wait(|_| match listener.accept() {
        Ok((stream, _)) => {
            accepted = Some(stream);
            true
        }
        Err(_) => false,
    });
    drop(accepted);
    f.idle();
}

#[test]
fn a_command_before_the_connection_runs_only_after_its_confirmation() {
    let report = std::env::temp_dir().join(format!("sqln-command-{}", uuid::Uuid::new_v4()));
    let mut definition = definition();
    definition.pre_connect = Some(format!(
        "echo run >> '{}' # $SQLN_LOCAL_PORT",
        report.display()
    ));
    // The destination is known. The command is not.
    let mut f = Fixture::with_definition(definition, CredentialName::None, true);
    f.run();
    f.sees("Confirm command");
    assert!(f.screen().contains("echo run"), "{}", f.screen());
    f.code(KeyCode::Esc);
    f.idle();
    assert!(!report.exists());
    f.code(KeyCode::F(5));
    f.sees("Confirm command");
    f.confirm();
    f.sees("ended before");
    assert_eq!(fs::read_to_string(&report).unwrap(), "run\n");
    f.idle();
    // The same text runs without a question.
    f.code(KeyCode::F(5));
    f.wait(|_| fs::read_to_string(&report).unwrap() == "run\nrun\n");
    f.idle();
    let _ = fs::remove_file(report);
}

#[test]
fn a_command_that_a_form_saves_still_needs_its_confirmation() {
    let mut f = Fixture::new(CredentialName::None, true);
    f.edit();
    f.focus(Field::PreConnect);
    f.paste("true # $SQLN_LOCAL_PORT");
    f.focus(Field::Save);
    f.code(KeyCode::Enter);
    f.sees("Confirm command");
    f.code(KeyCode::Esc);
    let trust = fs::read_to_string(f.store.global.dir.join("trust.json")).unwrap();
    assert!(!trust.contains("SQLN_LOCAL_PORT"), "{trust}");
}

#[test]
fn a_copied_project_requires_confirmation_before_reusing_a_vault_entry() {
    let mut f = Fixture::new(CredentialName::Vault, false);
    f.copied_project();
    f.run();
    f.sees("Confirm project path");
    assert_eq!(f.vault.state.lock().unwrap().reads, 0);
    f.code(KeyCode::Esc);
    f.idle();
    assert!(f.password().is_none());
}

#[test]
fn testing_an_existing_form_cannot_authorize_a_copied_project_implicitly() {
    let mut f = Fixture::new(CredentialName::Vault, false);
    f.copied_project();
    f.edit();
    f.focus(Field::Test);
    f.code(KeyCode::Enter);
    f.sees("Confirm project path");
    assert_eq!(f.vault.state.lock().unwrap().reads, 0);
    f.code(KeyCode::Esc);
    assert!(f.app.form().unwrap().test.is_none());
}

#[test]
fn saving_an_existing_form_cannot_authorize_a_copied_project_implicitly() {
    let mut f = Fixture::new(CredentialName::Vault, false);
    f.copied_project();
    f.edit();
    f.focus(Field::Save);
    f.code(KeyCode::Enter);
    f.sees("Confirm project path");
    assert_eq!(f.vault.state.lock().unwrap().reads, 0);
    assert_eq!(f.vault.state.lock().unwrap().writes, 0);
    f.code(KeyCode::Esc);
}

#[test]
fn a_password_command_needs_its_confirmation_and_then_never_asks_for_a_password() {
    let mut definition = definition();
    definition.password_command = Some("echo token-from-command".to_owned());
    // The destination is known. The command is not.
    let mut f = Fixture::with_definition(definition, CredentialName::None, true);
    f.run();
    f.sees("Confirm command");
    assert!(
        f.screen().contains("password: echo token-from-command"),
        "{}",
        f.screen()
    );
    f.confirm();
    f.idle();
    assert!(!f.screen().contains("Password ·"), "{}", f.screen());
    assert_eq!(f.vault.state.lock().unwrap().reads, 0);
    // The same text needs no second question.
    f.run();
    f.idle();
    assert!(!f.screen().contains("Confirm command"), "{}", f.screen());
    assert!(!f.screen().contains("Password ·"), "{}", f.screen());
}
