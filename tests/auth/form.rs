//! Passwords in the connection form and in plain-text connections.

use super::*;

#[test]
fn a_changed_form_discards_a_password_reply_from_an_old_test() {
    let mut f = Fixture::new(CredentialName::Vault, true);
    f.vault
        .state
        .lock()
        .unwrap()
        .values
        .insert(f.identity(), Secret::new(PASSWORD));
    *f.vault.blocked.lock().unwrap() = true;
    f.edit();
    f.focus(Field::Test);
    f.code(KeyCode::Enter);
    f.wait(|f| f.vault.state.lock().unwrap().reads == 1);
    f.focus(Field::Host);
    f.paste(".changed");
    f.step();
    assert!(f.app.form().unwrap().test.is_none());
    f.vault.release();
    for _ in 0..20 {
        f.step();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(f.password().is_none());
}

#[test]
fn testing_a_form_does_not_save_a_typed_password_in_the_vault() {
    let mut f = Fixture::new(CredentialName::Vault, true);
    f.edit();
    f.focus(Field::Password);
    f.paste(PASSWORD);
    f.focus(Field::Test);
    f.code(KeyCode::Enter);
    f.wait(|f| f.app.form().unwrap().test.is_none());
    assert_eq!(f.vault.state.lock().unwrap().writes, 0);
    assert_eq!(f.vault.state.lock().unwrap().reads, 0);
    assert!(f.password().is_none());
}

#[test]
fn a_local_form_save_registers_trust_without_a_destination_question() {
    let mut f = Fixture::new(CredentialName::Session, false);
    f.edit();
    f.focus(Field::Password);
    f.paste(PASSWORD);
    f.focus(Field::Save);
    f.code(KeyCode::Enter);
    f.wait(|f| f.store.global.dir.join("trust.json").exists());
    assert!(!f.screen().contains("Confirm destination"));
    assert!(f.app.form().is_none());
    assert_eq!(f.vault.state.lock().unwrap().writes, 0);
}

#[test]
fn choosing_the_vault_in_a_local_form_requires_an_explicit_save() {
    let mut f = Fixture::new(CredentialName::Session, false);
    f.edit();
    f.focus(Field::Password);
    f.paste(PASSWORD);
    f.focus(Field::Credential);
    f.code(KeyCode::Right);
    assert_eq!(f.vault.state.lock().unwrap().writes, 0);
    f.focus(Field::Save);
    f.code(KeyCode::Enter);
    f.wait(|f| f.vault.state.lock().unwrap().writes == 1);
    assert!(!f.screen().contains("Confirm destination"));
    assert!(
        !fs::read_to_string(f.store.global.config_file())
            .unwrap()
            .contains(PASSWORD)
    );
}

#[test]
fn global_plaintext_is_not_silently_treated_as_a_passwordless_connection() {
    let mut f = Fixture::new(CredentialName::GlobalPlainText, true);
    f.run();
    f.sees("Password · test-db");
    assert_eq!(f.app.console().phase, Phase::Waiting);
    f.code(KeyCode::Esc);
    f.idle();
}

#[test]
fn an_edited_plaintext_connection_keeps_its_credential_reference() {
    let mut f = Fixture::new(CredentialName::GlobalPlainText, true);
    f.edit();
    f.focus(Field::Host);
    f.paste(".changed");
    f.focus(Field::Save);
    f.code(KeyCode::Enter);
    f.wait(|f| f.app.form().is_none());
    let config = fs::read_to_string(f.store.global.config_file()).unwrap();
    assert!(config.contains(".changed"), "{config}");
    assert!(config.contains("globalPlainText"), "{config}");
    assert_eq!(
        f.app.connections()[0].credential(),
        CredentialName::GlobalPlainText
    );
}

#[test]
fn a_new_password_on_a_plaintext_connection_does_not_keep_the_old_reference() {
    let mut f = Fixture::new(CredentialName::GlobalPlainText, true);
    f.edit();
    f.focus(Field::Password);
    f.paste(PASSWORD);
    f.focus(Field::Save);
    f.code(KeyCode::Enter);
    f.wait(|f| f.app.form().is_none());
    // The file of plain text keeps the old password, so the reference leaves it.
    let config = fs::read_to_string(f.store.global.config_file()).unwrap();
    assert!(!config.contains("globalPlainText"), "{config}");
    assert_eq!(f.app.connections()[0].credential(), CredentialName::Session);
}

#[test]
fn a_renamed_plaintext_connection_keeps_its_credential_reference() {
    let mut f = Fixture::new(CredentialName::GlobalPlainText, true);
    f.edit();
    f.focus(Field::Name);
    f.paste(".renamed");
    f.focus(Field::Save);
    f.code(KeyCode::Enter);
    f.wait(|f| f.app.form().is_none());
    // The name is not a part of the identity of the credential.
    assert_eq!(
        f.app.connections()[0].credential(),
        CredentialName::GlobalPlainText
    );
}

#[test]
fn a_password_command_leaves_no_credential_reference() {
    // Regression: the form hides the Credential choice, so the saved reference stayed in
    // the file and came back when the user removed the command.
    for credential in [CredentialName::GlobalPlainText, CredentialName::Vault] {
        let mut f = Fixture::new(credential, true);
        f.edit();
        f.focus(Field::PasswordCommand);
        f.paste("printf %s token-from-command");
        f.focus(Field::Save);
        f.code(KeyCode::Enter);
        f.wait(|f| f.app.form().is_none());
        let config = fs::read_to_string(f.store.global.config_file()).unwrap();
        assert!(config.contains("passwordCommand"), "{config}");
        assert!(!config.contains("globalPlainText"), "{config}");
        assert!(!config.contains("\"vault\""), "{config}");
        assert_eq!(f.app.connections()[0].credential(), CredentialName::None);
    }
}
