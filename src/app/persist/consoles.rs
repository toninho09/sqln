//! Watches the console files and the configuration for changes on disk.

use super::*;

impl App {
    // ---- consoles ----

    /// The step of the main loop. It ends old messages, it writes the texts after a pause
    /// in the edits, and it looks for changes made by other programs. It returns true
    /// when the screen changes.
    pub fn tick_at(&mut self, now: Instant) -> bool {
        let mut changed = self.advance_clock(now);
        changed |= self.expire_status(now);
        changed |= self.auto_refresh_tick(now);
        if self.console_on_screen() {
            let console = &mut self.tabs.consoles[self.tabs.active];
            if let Some(manager) = &self.runtime.manager {
                changed |= console
                    .editor
                    .poll_syntax(now, |operation| manager.spawn_blocking(operation));
            }
            let revision = console.editor.revision();
            let dialect = self.parameter_dialect();
            let console = &mut self.tabs.consoles[self.tabs.active];
            changed |= console.parameters.poll(
                revision,
                dialect,
                now,
                || console.editor.text(),
                |operation| {
                    if let Some(manager) = &self.runtime.manager {
                        manager.spawn_blocking(operation);
                    }
                },
            );
            if console.parameters.fields.is_empty()
                && console.focus == crate::console::Focus::Parameters
            {
                console.focus = crate::console::Focus::Editor;
            }
        }
        if self.config.persist.is_none() {
            return changed;
        }
        changed |= self.poll_saves(now);
        for index in 0..self.tabs.consoles.len() {
            self.ensure_file(index);
            let console = &mut self.tabs.consoles[index];
            let revision = console.editor.revision();
            let Some(file) = &mut console.file else {
                continue;
            };
            let due = file.due(revision, now);
            self.start_console_save(index, due);
        }
        if self
            .config
            .persist
            .as_ref()
            .is_some_and(|persist| now >= persist.next_poll)
        {
            changed |= self.poll_files(now);
        }
        changed
    }

    /// The rules of the parameters of the console on screen. A connection without
    /// parameters uses the rules of a command line, which find none.
    pub(in crate::app) fn parameter_dialect(&self) -> crate::sql::Dialect {
        let console = self.console();
        let supported = console
            .connection
            .and_then(|id| self.workspace.connections.iter().find(|item| item.id == id))
            .is_none_or(|item| item.capabilities.parameters);
        if supported {
            console.editor.dialect()
        } else {
            crate::sql::Dialect::Redis
        }
    }

    /// The moments of the file steps of `tick_at`: autosaves, retries, and the check for
    /// changes by other programs. A save in progress does not wake the loop, so it asks
    /// for a short poll.
    pub(in crate::app) fn file_moments(&self, now: Instant) -> Vec<Instant> {
        let Some(persist) = &self.config.persist else {
            return Vec::new();
        };
        let mut moments = vec![persist.next_poll];
        for file in self
            .tabs
            .consoles
            .iter()
            .filter_map(|console| console.file.as_ref())
        {
            if file.is_saving() {
                moments.push(now);
            }
            moments.extend(file.due_at());
        }
        moments
    }

    pub fn tick(&mut self) -> bool {
        self.tick_at(Instant::now())
    }

    pub(in crate::app) fn poll_files(&mut self, now: Instant) -> bool {
        if let Some(persist) = &mut self.config.persist {
            persist.next_poll = now + POLL_EVERY;
        }
        let mut changed = false;
        for index in 0..self.tabs.consoles.len() {
            let Some(file) = &mut self.tabs.consoles[index].file else {
                continue;
            };
            let Some(root) = self
                .config
                .persist
                .as_ref()
                .and_then(|persist| persist.store.root(file.scope))
            else {
                continue;
            };
            let before = file.trouble.clone();
            file.poll(root);
            changed |= before != file.trouble;
        }
        changed |= self.poll_config();
        changed |= self.open_conflicts();
        changed
    }

    pub(in crate::app) fn poll_config(&mut self) -> bool {
        let Some(persist) = &mut self.config.persist else {
            return false;
        };
        if persist.config_prompt {
            return false;
        }
        let mut changed = false;
        for (scope, root) in persist.store.scopes() {
            let config_file = root.config_file();
            if moved(&mut persist.config_stamps, scope, file::stamp(&config_file)) {
                let hash = std::fs::read(&config_file)
                    .ok()
                    .map(|bytes| file::hash(&bytes));
                if let Some((_, known)) = persist.hashes.iter_mut().find(|(item, _)| *item == scope)
                    && *known != hash
                {
                    *known = hash;
                    changed = true;
                }
            }
            let themes = crate::store::themes::folder_stamp(root);
            if moved(&mut persist.theme_stamps, scope, themes) {
                let manifest = crate::store::themes::manifest(root);
                if let Some((_, known)) = persist
                    .theme_hashes
                    .iter_mut()
                    .find(|(item, _)| *item == scope)
                    && *known != manifest
                {
                    *known = manifest;
                    changed = true;
                }
            }
        }
        if changed {
            persist.config_prompt = true;
            self.show_dialog(
                text::TITLE_CONFIG_CHANGED,
                text::BODY_CONFIG_CHANGED.to_owned(),
                vec![
                    (text::OPTION_IGNORE, DialogAction::IgnoreConfigChange),
                    (text::OPTION_RELOAD, DialogAction::ReloadConfig),
                ],
            );
        }
        changed
    }

    pub(in crate::app) fn ignore_config_change(&mut self) {
        if let Some(persist) = &mut self.config.persist {
            persist.config_prompt = false;
        }
    }
}
