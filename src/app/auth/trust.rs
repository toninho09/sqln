//! The trust step of an authorization: the prompt for a new or changed configuration.

use super::*;

impl App {
    /// Asks the user to trust the destination, the project path, or the command that
    /// runs before the connection.
    pub(super) fn show_auth_trust(&mut self, token: u64, required: Required) {
        let Some(attempt) = self.auth.active.as_ref() else {
            return;
        };
        let target = &attempt.target;
        let path = target.project.as_ref().map_or(String::new(), |path| {
            format!(
                "\n{}: {}",
                text::AUTH_PROJECT_LABEL,
                printable(&path.display().to_string())
            )
        });
        let command = target
            .definition
            .trusted_command()
            .map_or(String::new(), |command| {
                format!(
                    "\n{}\n{}: {}",
                    text::AUTH_COMMAND_BODY,
                    text::AUTH_COMMAND_LABEL,
                    printable(&command)
                )
            });
        let body = format!(
            "{}\n{}\n{}{path}{command}",
            printable(&target.definition.name),
            printable(&target.definition.summary()),
            text::AUTH_TRUST_BODY,
        );
        let (title, confirm) = if required.command {
            (text::TITLE_COMMAND_TRUST, text::OPTION_CONFIRM_COMMAND)
        } else if required.project_path && !required.destination {
            (text::TITLE_PROJECT_TRUST, text::OPTION_CONFIRM_DESTINATION)
        } else {
            (text::TITLE_TRUST, text::OPTION_CONFIRM_DESTINATION)
        };
        self.show_dialog(
            title,
            body,
            vec![
                (text::OPTION_CANCEL, DialogAction::AuthCancel(token)),
                (confirm, DialogAction::AuthConfirm(token)),
            ],
        );
    }

    pub(super) fn after_auth_trust(&mut self) {
        let Some(attempt) = &self.auth.active else {
            return;
        };
        let password = attempt.target.password();
        if attempt.target.definition.password_command.is_some() {
            // The command gives a new password at each session. No store keeps one, and
            // a refusal is not a question for the user.
            self.finish_auth(None);
        } else if attempt.target.refused {
            // The stored password is the refused one, so no store can answer.
            self.show_auth_password(true);
        } else if matches!(attempt.action, Use::Save) {
            if attempt.target.credential == CredentialName::Vault && password.is_some() {
                self.auth_step(Step::Write);
            } else {
                self.finish_auth(password);
            }
        } else if password.is_some() {
            self.cache_auth_session();
        } else {
            match attempt.target.credential {
                CredentialName::None => self.finish_auth(None),
                CredentialName::Session
                | CredentialName::Vault
                | CredentialName::GlobalPlainText => {
                    self.auth_step(Step::Read);
                }
            }
        }
    }
}
