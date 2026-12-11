//! Saves the state of the consoles and closes the application.

use super::*;

impl App {
    // ---- close and exit ----

    /// Writes the cursor and the scroll of the consoles that have a script.
    pub(in crate::app) fn save_editor_states(&mut self, only: Option<usize>) {
        for scope in [Scope::Global, Scope::Project] {
            let Some(root) = self.persist_root(scope) else {
                continue;
            };
            let states: Vec<(String, EditorState)> = self
                .tabs
                .consoles
                .iter()
                .enumerate()
                .filter(|(index, _)| only.is_none_or(|wanted| wanted == *index))
                .filter_map(|(_, console)| {
                    let file = console.file.as_ref().filter(|file| file.scope == scope)?;
                    Some((file.meta.id.clone(), editor_state(&console.editor)))
                })
                .collect();
            if !states.is_empty() {
                let _ = workspace::update(&root, |workspace| workspace.consoles.extend(states));
            }
        }
    }

    pub(in crate::app) fn layout_root(&self) -> Option<Root> {
        self.persist_root(Scope::Project)
            .or_else(|| self.persist_root(Scope::Global))
    }

    pub(in crate::app) fn restore_layout(&mut self) {
        let roots = [
            self.persist_root(Scope::Project),
            self.persist_root(Scope::Global),
        ];
        if roots.iter().flatten().any(workspace::is_unreadable) {
            self.status = Some(text::WORKSPACE_UNREADABLE.to_owned());
        }
        let [project, global] = roots.map(|root| root.map(|root| workspace::load(&root)));
        // The same file as the layout holds the closed folders.
        let saved = project
            .filter(|item| item.layout.is_some())
            .or(global.filter(|item| item.layout.is_some()));
        if let Some(saved) = &saved {
            self.workspace
                .navigator
                .set_closed_folders(saved.closed_folders.iter().cloned());
        }
        let layout = saved.and_then(|item| item.layout);
        let Some(layout) = layout else { return };
        self.workspace.navigator.collapsed = layout.navigator_collapsed;
        self.workspace.navigator.width = layout.navigator_width.max(crate::navigator::MIN_WIDTH);
        let percent = (layout.editor_ratio * 100.0).round().clamp(0.0, 100.0);
        // The value is between 0 and 100, so the conversion keeps it.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let percent = percent as u16;
        self.view.editor_ratio =
            percent.clamp(crate::app::MIN_EDITOR_RATIO, crate::app::MAX_EDITOR_RATIO);
    }

    /// Writes the state of the session. The application calls it once, at the end.
    pub(in crate::app) fn save_session(&mut self) {
        if self.config.persist.is_none() {
            return;
        }
        self.save_editor_states(None);
        self.save_open_tabs();
        let Some(root) = self.layout_root() else {
            return;
        };
        let layout = workspace::Layout {
            navigator_collapsed: self.workspace.navigator.collapsed,
            navigator_width: self.workspace.navigator.width,
            editor_ratio: f64::from(self.view.editor_ratio) / 100.0,
        };
        let closed = self
            .workspace
            .navigator
            .closed_folders(&self.workspace.connections);
        let _ = workspace::update(&root, |workspace| {
            workspace.layout = Some(layout);
            workspace.closed_folders = closed;
        });
    }

    /// Writes the identity file again after a change of the schema of a console.
    pub(in crate::app) fn save_console_meta(&mut self, index: usize) {
        let console = &mut self.tabs.consoles[index];
        let Some(file) = &mut console.file else {
            return;
        };
        file.meta.schema.clone_from(&console.schema);
        let Some(root) = self
            .config
            .persist
            .as_ref()
            .and_then(|persist| persist.store.root(file.scope))
        else {
            return;
        };
        if !file.meta_written() && !file.is_saving() {
            return;
        }
        let _ = root;
        self.queue_metadata(index, None);
    }

    /// Replaces the text of a console with the text of its file. The user chose it.
    pub(in crate::app) fn reload_script(&mut self, index: usize) {
        let Some(file) = &mut self.tabs.consoles[index].file else {
            return;
        };
        let Some(root) = self
            .config
            .persist
            .as_ref()
            .and_then(|persist| persist.store.root(file.scope))
        else {
            return;
        };
        match file.reload(root) {
            Ok(text) => self.replace_editor(index, &text),
            Err(error) => {
                let name = self.tabs.consoles[index].name.clone();
                self.status = Some(text::save_failed(&name, &error.to_string()));
            }
        }
    }

    /// Writes the text of a console over its file. The user chose it.
    pub(in crate::app) fn overwrite_script(&mut self, index: usize) {
        let console = &mut self.tabs.consoles[index];
        let Some(file) = &mut console.file else {
            return;
        };
        let Some(root) = self
            .config
            .persist
            .as_ref()
            .and_then(|persist| persist.store.root(file.scope))
        else {
            return;
        };
        let _ = root;
        if let Some(persist) = self.config.persist.as_mut() {
            persist
                .saves
                .entry(self.tabs.consoles[index].id)
                .or_default()
                .overwrite = true;
        }
        self.start_console_save(index, false);
    }

    pub(in crate::app) fn connection_by_key(&self, scope: Scope, id: &str) -> Option<&Connection> {
        self.workspace.connections.iter().find(|c| {
            c.key()
                .is_some_and(|key| key.scope == scope && key.id == id)
        })
    }
}
