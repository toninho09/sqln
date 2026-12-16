//! The queue of authorizations: one attempt at a time, its steps, and the replies of the vault.

use super::*;

impl App {
    pub(super) fn enqueue_auth(&mut self, target: Target, action: Use) {
        if let Use::Run { console, plan, .. } = &action {
            let budget = self.runtime.budget.clone();
            if let Some(console) = self.console_by_id(*console) {
                console.await_credentials(plan, &budget);
            }
        }
        if let Some(id) = action.console() {
            if let Some(console) = self.console_by_id(id) {
                console.phase = Phase::Waiting;
            }
            if let Some(tab) = self.tabs.tables.iter_mut().find(|tab| tab.id == id) {
                tab.phase = Phase::Waiting;
                tab.run.wait();
            }
            if let Some(tab) = self.tabs.compares.iter_mut().find(|tab| tab.owns(id)) {
                tab.phase = Phase::Waiting;
            }
            if let Some(tab) = self.tabs.transfers.iter_mut().find(|tab| tab.owns(id)) {
                tab.phase = Phase::Waiting;
            }
        }
        let token = self.auth.next;
        self.auth.next += 1;
        self.auth.queue.push_back(Attempt {
            token,
            target,
            action,
            step: Step::Trust,
            save_reference: false,
            no_vault: false,
            verify: None,
        });
        self.next_auth();
    }

    pub(super) fn auth_current(&self, attempt: &Attempt) -> bool {
        if self.quit
            || self
                .config
                .persist
                .as_ref()
                .is_some_and(|persist| persist.error.is_some())
        {
            return false;
        }
        if let Some(id) = attempt.target.connection {
            return self.connection(id).is_some_and(|connection| {
                connection.generation() == attempt.target.generation
                    && connection.key() == Some(&attempt.target.key)
            });
        }
        match (
            &attempt.action,
            &attempt.target.form_snapshot,
            &self.modals.form,
        ) {
            (Use::Test { test, .. }, Some(snapshot), Some(form)) => {
                form.test == Some(*test)
                    && form.connection_id == attempt.target.key.id
                    && self.form_scope() == Some(attempt.target.key.scope)
                    && form.credential == attempt.target.credential
                    && self
                        .form_definition()
                        .is_some_and(|definition| definition.as_ref() == Ok(snapshot))
            }
            _ => false,
        }
    }

    pub(super) fn next_auth(&mut self) {
        if self.auth.active.is_some() {
            return;
        }
        while let Some(attempt) = self.auth.queue.pop_front() {
            if !self.auth_current(&attempt) {
                self.cancel_auth_use(&attempt.action);
                continue;
            }
            self.auth.active = Some(attempt);
            self.auth_step(Step::Trust);
            break;
        }
    }

    /// Returns the message of a credential step in the background. It has no time limit,
    /// because the end of the step ends the message.
    pub(in crate::app) fn auth_wait(&self) -> Option<&'static str> {
        let asks = self.auth.prompt.is_some() || !self.modals.dialogs.is_empty();
        (self.auth.active.is_some() && !asks).then_some(text::AUTH_WAIT)
    }

    pub(super) fn auth_step(&mut self, step: Step) {
        let Some(attempt) = &mut self.auth.active else {
            return;
        };
        attempt.step = step;
        let token = attempt.token;
        let target = attempt.target.clone();
        let credentials = self.auth.credentials.clone();
        let sender = self.auth.sender.clone();
        let job = self.auth.job.clone();
        job.store(token, Ordering::Release);
        let Some(manager) = &self.runtime.manager else {
            self.cancel_active_auth();
            return;
        };
        manager.spawn_blocking(move || {
            if job.load(Ordering::Acquire) != token {
                return;
            }
            let reply = match step {
                Step::Trust | Step::Confirm => {
                    let trusted = target.definition.trusted_command();
                    let command = trusted.as_deref();
                    let result = match target.store.as_ref() {
                        None => Ok(Required::NONE),
                        Some(store) => {
                            let trust = Trust::new(store);
                            let identity = target.identity();
                            let project = target.project.as_deref();
                            if matches!(step, Step::Confirm) {
                                trust
                                    .confirm(&identity, project, command)
                                    .map(|()| Required::NONE)
                            } else {
                                trust.required(&identity, project, command).and_then(
                                    |mut required| {
                                        if target.local {
                                            required.destination = false;
                                            if !required.project_path || target.new_identity {
                                                // A command always needs a confirmation.
                                                trust.confirm(&identity, project, None)?;
                                                required.project_path = false;
                                            }
                                        }
                                        Ok(required)
                                    },
                                )
                            }
                        }
                    };
                    Reply::Trust(result)
                }
                Step::Read => {
                    let reference = target.credential == CredentialName::Vault;
                    Reply::Lookup(credentials.lock().map_err(|_| VaultError::Failed).and_then(
                        |mut credentials| credentials.lookup(&target.identity(), reference),
                    ))
                }
                Step::Write => {
                    Reply::Saved(credentials.lock().map_err(|_| VaultError::Failed).and_then(
                        |mut credentials| {
                            credentials.save_to_vault(
                                &target.identity(),
                                target.password().ok_or(VaultError::Failed)?,
                            )
                        },
                    ))
                }
                Step::WritePlain => {
                    Reply::Saved(credentials.lock().map_err(|_| VaultError::Failed).and_then(
                        |mut credentials| {
                            credentials.save_plain(
                                &target.identity(),
                                target.password().ok_or(VaultError::Failed)?,
                            )
                        },
                    ))
                }
                Step::Migrate => {
                    Reply::Migrated(credentials.lock().map_err(|_| VaultError::Failed).and_then(
                        |mut credentials| {
                            credentials.save_verified(
                                &target.identity(),
                                target.password().ok_or(VaultError::Failed)?,
                            )
                        },
                    ))
                }
                Step::RemovePlain => Reply::PlainRemoved(
                    credentials
                        .lock()
                        .map_err(|_| VaultError::Failed)
                        .and_then(|mut credentials| credentials.remove_plain(&target.identity())),
                ),
                Step::Session => {
                    Reply::Password(credentials.lock().map_err(|_| VaultError::Failed).map(
                        |mut credentials| {
                            let password = target.password();
                            if let Some(password) = &password {
                                credentials.use_for_session(&target.identity(), password.clone());
                            }
                            password
                        },
                    ))
                }
                Step::Reference | Step::Verify => return,
            };
            let _ = sender.send((token, reply));
        });
    }

    pub(in crate::app) fn poll_auth(&mut self) -> bool {
        let mut changed = false;
        if self
            .auth
            .active
            .as_ref()
            .is_some_and(|attempt| !self.auth_current(attempt))
        {
            self.cancel_active_auth();
            self.status = Some(text::AUTH_CHANGED.to_owned());
            changed = true;
        }
        for _ in 0..64 {
            let Ok((token, reply)) = self.auth.receiver.try_recv() else {
                break;
            };
            if let Reply::Deleted(result) = reply {
                self.status = Some(match result {
                    Ok(true) => text::PASSWORD_DELETED.to_owned(),
                    Ok(false) => text::PASSWORD_NOT_FOUND.to_owned(),
                    Err(error) => error.to_string(),
                });
                changed = true;
                continue;
            }
            if self
                .auth
                .active
                .as_ref()
                .is_none_or(|attempt| attempt.token != token)
            {
                continue;
            }
            changed = true;
            self.on_auth_reply(token, reply);
        }
        changed
    }

    /// Applies the answer of a step of the active attempt.
    pub(super) fn on_auth_reply(&mut self, token: u64, reply: Reply) {
        match reply {
            Reply::Trust(Ok(required)) if required.any() => self.show_auth_trust(token, required),
            Reply::Trust(Ok(_)) => self.after_auth_trust(),
            Reply::Trust(Err(error)) => self.show_dialog(
                text::TITLE_TRUST,
                error.to_string(),
                vec![
                    (text::OPTION_CANCEL, DialogAction::AuthCancel(token)),
                    (text::OPTION_RETRY, DialogAction::AuthRetry(token)),
                ],
            ),
            Reply::Lookup(Ok(Lookup::Found(password))) => self.finish_auth(Some(password)),
            Reply::Lookup(Ok(Lookup::Missing)) => self.show_auth_password(true),
            Reply::Lookup(Ok(Lookup::NoVault)) => {
                if let Some(attempt) = &mut self.auth.active {
                    attempt.no_vault = true;
                }
                self.show_auth_password(true);
            }
            Reply::Lookup(Ok(Lookup::Migrate(password))) => self.ask_migration(password),
            Reply::Password(Ok(Some(password))) => self.finish_auth(Some(password)),
            Reply::Password(Ok(None)) => self.show_auth_password(true),
            Reply::Lookup(Err(error)) | Reply::Password(Err(error)) => self.auth_vault_error(error),
            Reply::Saved(Ok(())) => self.persist_auth_reference(),
            Reply::Saved(Err(error)) => self.auth_vault_error(error),
            Reply::Migrated(Ok(())) => self.show_dialog(
                text::TITLE_MIGRATION,
                text::MIGRATION_VERIFIED.to_owned(),
                vec![
                    (text::OPTION_KEEP_PLAIN, DialogAction::AuthSession(token)),
                    (
                        text::OPTION_REMOVE_PLAIN,
                        DialogAction::AuthRemovePlain(token),
                    ),
                ],
            ),
            Reply::Migrated(Err(error)) => self.show_dialog(
                text::TITLE_MIGRATION,
                format!("{error}\n{}", text::MIGRATION_INCOMPLETE),
                vec![
                    (text::OPTION_SESSION, DialogAction::AuthSession(token)),
                    (text::OPTION_RETRY, DialogAction::AuthRetry(token)),
                ],
            ),
            Reply::PlainRemoved(Ok(_)) => self.persist_auth_reference(),
            Reply::PlainRemoved(Err(error)) => self.show_dialog(
                text::TITLE_MIGRATION,
                format!("{error}\n{}", text::MIGRATION_INCOMPLETE),
                vec![
                    (text::OPTION_SESSION, DialogAction::AuthSession(token)),
                    (text::OPTION_RETRY, DialogAction::AuthRetry(token)),
                ],
            ),
            Reply::Deleted(_) => {}
        }
    }
}
