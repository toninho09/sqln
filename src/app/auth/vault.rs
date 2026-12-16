//! The vault step of an authorization: the password prompt, the migration, and the saved reference.

use super::*;

impl App {
    pub(super) fn cache_auth_session(&mut self) {
        if let Some(attempt) = &self.auth.active
            && matches!(attempt.action, Use::Test { .. })
        {
            let password = attempt.target.password();
            self.finish_auth(password);
        } else {
            self.auth_step(Step::Session);
        }
    }

    pub(super) fn show_auth_password(&mut self, save_allowed: bool) {
        let Some(attempt) = &self.auth.active else {
            return;
        };
        let mut prompt = PasswordPrompt::new(
            &attempt.target.definition.name,
            attempt.target.definition.summary(),
            save_allowed && attempt.target.connection.is_some(),
        );
        prompt.plain = attempt.no_vault;
        prompt.refused = attempt.target.refused;
        self.auth.prompt = Some(prompt);
    }

    /// Asks before a password leaves the plain text file. "Not now" uses it once more.
    pub(super) fn ask_migration(&mut self, password: Secret) {
        let Some(attempt) = &mut self.auth.active else {
            return;
        };
        attempt.target.set_password(Some(password));
        let token = attempt.token;
        self.show_dialog(
            text::TITLE_MIGRATION,
            text::MIGRATION_QUESTION.to_owned(),
            vec![
                (text::OPTION_SESSION, DialogAction::AuthSession(token)),
                (text::OPTION_MIGRATE, DialogAction::AuthMigrate(token)),
            ],
        );
    }

    pub(super) fn auth_vault_error(&mut self, error: VaultError) {
        let Some(attempt) = &self.auth.active else {
            return;
        };
        let token = attempt.token;
        let writing = matches!(attempt.step, Step::Write | Step::WritePlain);
        let offer_plain = matches!(attempt.step, Step::Write) && error.no_vault();
        let note = match (offer_plain, writing) {
            (true, _) => format!("\n{}", text::AUTH_PLAIN_WARNING),
            (false, true) => format!("\n{}", text::AUTH_SAVE_FAILED),
            (false, false) => String::new(),
        };
        let mut options = vec![
            (text::OPTION_CANCEL, DialogAction::AuthCancel(token)),
            (text::OPTION_RETRY, DialogAction::AuthRetry(token)),
            (text::OPTION_SESSION, DialogAction::AuthSession(token)),
        ];
        // The vault failed, so plain text needs its own choice after the warning.
        if offer_plain {
            options.push((text::OPTION_SAVE_PLAIN, DialogAction::AuthPlain(token)));
        }
        self.show_dialog(text::TITLE_VAULT, format!("{error}{note}"), options);
    }

    pub(super) fn persist_auth_reference(&mut self) {
        let Some(attempt) = &self.auth.active else {
            return;
        };
        let token = attempt.token;
        let plain = matches!(attempt.step, Step::WritePlain);
        let wanted = if plain {
            CredentialName::GlobalPlainText
        } else {
            CredentialName::Vault
        };
        // A project cannot name the plain text file, so its reference stays as it is.
        let keeps_reference = plain && attempt.target.key.scope == Scope::Project;
        if attempt.save_reference && attempt.target.credential != wanted && !keeps_reference {
            let (key, definition) = (
                attempt.target.key.clone(),
                attempt.target.definition.clone(),
            );
            let base = (definition.clone(), attempt.target.credential);
            if self
                .save_connection(&key, &definition, wanted, Some(&base))
                .is_err()
            {
                if let Some(attempt) = self.auth.active.as_mut() {
                    attempt.step = Step::Reference;
                }
                self.show_dialog(
                    text::TITLE_VAULT,
                    text::AUTH_REFERENCE_FAILED.to_owned(),
                    vec![
                        (text::OPTION_CANCEL, DialogAction::AuthCancel(token)),
                        (text::OPTION_RETRY, DialogAction::AuthRetry(token)),
                        (text::OPTION_SESSION, DialogAction::AuthSession(token)),
                    ],
                );
                return;
            }
            let id = self
                .auth
                .active
                .as_ref()
                .and_then(|attempt| attempt.target.connection);
            if let Some(connection) = id.and_then(|id| self.connection_mut(id)) {
                connection.set_credential(wanted);
            }
            if let Some(attempt) = self.auth.active.as_mut() {
                attempt.target.credential = wanted;
            }
        }
        let password = self
            .auth
            .active
            .as_ref()
            .and_then(|attempt| attempt.target.password());
        self.finish_auth(password);
    }
}
