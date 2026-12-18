//! Adds, changes, and removes connections in the configuration.

use super::*;

impl App {
    // ---- configuration ----

    /// Adds a connection of a file.
    pub(in crate::app) fn add_stored(&mut self, item: Stored) -> Option<ConnectionId> {
        let id = self.add_definition(item.definition)?;
        if let Some(connection) = self.connection_mut(id) {
            connection.set_key(Some(ConnectionKey {
                scope: item.scope,
                id: item.id,
            }));
            connection.set_credential(item.credential);
        }
        crate::arrange::sort_by_scope(&mut self.workspace.connections);
        refresh_labels(&mut self.workspace.connections);
        // The key tells whether `--read-only` applies, so the limits come after it.
        if self.is_session_read_only(id) {
            self.update_connection_settings();
        }
        Some(id)
    }

    /// Reads the files again. Open sessions do not change.
    pub(in crate::app) fn reload_config(&mut self) {
        let Some(persist) = &mut self.config.persist else {
            self.status = Some(text::NO_STORE.to_owned());
            return;
        };
        persist.config_prompt = false;
        let Loaded { hashes, config } = config::load(&persist.store);
        persist.hashes = hashes;
        let (custom_themes, notes) = load_themes(&persist.store);
        self.appearance.custom_themes = custom_themes;
        persist.theme_hashes = theme_manifests(&persist.store);
        match config {
            Err(error) => {
                persist.error = Some(error.clone());
                self.show_config_error(&error);
            }
            Ok(config) => {
                persist.error = None;
                self.apply_config(config);
                self.status = Some(text::CONFIG_RELOADED.to_owned());
                self.missing_theme_note();
                if let Some(note) = notes.first() {
                    self.status = Some(note.clone());
                }
            }
        }
    }

    pub(in crate::app) fn apply_config(&mut self, config: Config) {
        self.set_ai_preferences(config.ai_completion.clone());
        self.config.settings.page_size = config.page_size.unwrap_or(self.config.settings.page_size);
        self.config.settings.row_cap = config.row_cap.unwrap_or(self.config.settings.row_cap);
        self.config.settings.max_scan = config.max_scan.unwrap_or(DEFAULT_SCAN);
        self.config.settings.cap_in_sql = config.cap_in_sql;
        if let Some(bytes) = config.budget_bytes {
            self.config.settings.budget_bytes = bytes;
            self.runtime.budget.set_limit(bytes);
        }
        self.config.preferences.undo_limit = config.undo_limit_bytes;
        for console in &mut self.tabs.consoles {
            console.editor.set_undo_limit(config.undo_limit_bytes);
        }
        self.input.pending_key = None;
        self.input.command_page = None;
        self.config.keymap = config.keymap;
        self.config.preferences.suggestion_keys = config.suggestion_keys;
        self.config.preferences.explorer_side = config.explorer_side;
        self.config.preferences.show_system_commands = config.show_system_commands;
        self.config.preferences.pin_sessions = config.pin_sessions;
        self.config.preferences.header_sort = config.header_sort;
        self.config.preferences.chart_numbers = config.chart_numbers;
        if let Some(persist) = &mut self.config.persist {
            persist.query_history = config.query_history;
            persist.set_audit(config.audit_production, &mut self.config.settings);
            persist.format_json = config.format_json;
            persist.chart_auto_open = config.chart_auto_open;
            persist.bell_after_seconds = config.bell_after_seconds;
            persist.production_row_limit = config.production_row_limit;
        }
        self.choices.export = config.export;
        self.choices.import = config.import;
        self.appearance.choices = (config.theme, config.icons);
        if config.keyboard != self.config.preferences.keyboard {
            self.set_keyboard(config.keyboard);
        }
        self.apply_connections(config.connections);
        self.update_connection_settings();
        self.apply_agent_settings(config.agent);
    }

    pub(in crate::app) fn set_keyboard(&mut self, keyboard: KeyboardMode) {
        self.config.preferences.keyboard = keyboard;
        for console in &mut self.tabs.consoles {
            console.editor.set_keyboard(keyboard);
        }
    }

    /// Gives a console a new editor with a text. The cursor stays when it fits.
    pub(in crate::app) fn replace_editor(&mut self, index: usize, text: &str) {
        let dialect = self.tabs.consoles[index].editor.dialect();
        let editor = self.new_editor(text, dialect);
        let console = &mut self.tabs.consoles[index];
        let was_dirty = console
            .file
            .as_ref()
            .is_some_and(|file| file.is_dirty(console.editor.revision()))
            || console
                .external
                .as_ref()
                .is_some_and(|file| file.is_dirty(console.editor.revision()));
        let cursor = console.editor.cursor();
        console.editor = editor;
        let lines = text.split('\n').collect::<Vec<_>>();
        if let Some(line) = lines.get(cursor.row)
            && cursor.col <= line.chars().count()
        {
            console.editor.set_cursor(cursor);
        }
        let revision = console.editor.revision();
        if let Some(file) = &mut console.file {
            file.rebase(revision, was_dirty);
        }
        if let Some(external) = &mut console.external {
            external.rebase(revision, was_dirty);
        }
    }

    /// Applies the connections of the files. A connection with a session stays as it is
    /// until it disconnects, because a load never changes an active connection.
    pub(in crate::app) fn apply_connections(&mut self, items: Vec<Stored>) {
        let mut keys = HashSet::new();
        let order: HashMap<ConnectionKey, usize> = items
            .iter()
            .enumerate()
            .map(|(place, item)| {
                let key = ConnectionKey {
                    scope: item.scope,
                    id: item.id.clone(),
                };
                (key, place)
            })
            .collect();
        for item in items {
            let key = ConnectionKey {
                scope: item.scope,
                id: item.id.clone(),
            };
            keys.insert(key.clone());
            match self
                .workspace
                .connections
                .iter()
                .position(|c| c.key() == Some(&key))
            {
                None => {
                    self.add_stored(item);
                }
                Some(index) => self.update_stored(index, item),
            }
        }
        let stale: Vec<ConnectionId> = self
            .workspace
            .connections
            .iter()
            .filter(|c| c.key().is_some_and(|key| !keys.contains(key)))
            .map(|c| c.id)
            .collect();
        for id in stale {
            if !self.is_in_use(id) {
                self.drop_connection(id);
            }
        }
        // The list follows the files, also after a change by another program. A
        // connection without a file stays first, and one that left the files goes last.
        self.workspace
            .connections
            .sort_by_key(|connection| match &connection.key() {
                None => 0,
                Some(key) => order.get(key).map_or(usize::MAX, |place| place + 1),
            });
        refresh_labels(&mut self.workspace.connections);
        self.refresh_tree_consoles();
    }

    pub(in crate::app) fn is_in_use(&self, id: ConnectionId) -> bool {
        let connected = self
            .runtime
            .manager
            .as_ref()
            .is_some_and(|manager| manager.is_connected(id));
        connected || self.console_in_use(id).is_some()
    }

    pub(in crate::app) fn update_stored(&mut self, index: usize, item: Stored) {
        let id = self.workspace.connections[index].id;
        let mut definition = item.definition;
        let same_credential = self.workspace.connections[index].credential() == item.credential;
        if let Some(current) = self.workspace.connections[index].definition_mut() {
            // These values need no new session, so they apply to a connection in use too.
            current.theme = definition.theme.clone();
            current.icon = definition.icon;
            current.folder.clone_from(&definition.folder);
            if same_credential {
                definition.keep_password_of(current);
            }
            if *current == definition && same_credential {
                return;
            }
        }
        if !self.is_in_use(id) {
            self.replace_definition(id, definition);
            if let Some(connection) = self.connection_mut(id) {
                connection.set_credential(item.credential);
            }
        }
    }

    /// Writes the connection to the file of its scope. With `base`, the saved connection
    /// that the change started from, only the values that differ from `base` change, so a
    /// change of another program stays. It returns the definition that the file holds
    /// now, or the error text.
    pub(in crate::app) fn save_connection(
        &mut self,
        key: &ConnectionKey,
        definition: &Definition,
        credential: CredentialName,
        base: Option<&(Definition, CredentialName)>,
    ) -> Result<Definition, String> {
        let entry_of = |definition: &Definition, credential| {
            let mut entry = config::to_entry(&key.id, definition);
            if definition.has_credentials() {
                entry.credential = credential;
            }
            entry
        };
        let entry = entry_of(definition, credential);
        let Some((base, base_credential)) = base else {
            self.change_config(key.scope, Change::Upsert(Box::new(entry)))?;
            return Ok(definition.clone());
        };
        let base = entry_of(base, *base_credential);
        if self.config.persist.is_none() {
            return Ok(definition.clone());
        }
        let root = self
            .persist_root(key.scope)
            .ok_or_else(|| text::NO_PROJECT.to_owned())?;
        let (hash, written) = config::merge_connection(&root, key.scope, &base, &entry)?;
        self.know_hash(key.scope, hash);
        if written == entry {
            return Ok(definition.clone());
        }
        // The file kept values of another program. The password and the permission to
        // create the file stay in memory only.
        let mut merged = config::to_definition(&written, root.base);
        merged.keep_password_of(definition);
        keep_allow_create(&mut merged, definition);
        Ok(merged)
    }

    /// Records the hash of a file that this instance wrote, so the write does not show as a
    /// change of another program.
    pub(in crate::app) fn know_hash(&mut self, scope: Scope, hash: u64) {
        if let Some(persist) = &mut self.config.persist
            && let Some((_, known)) = persist.hashes.iter_mut().find(|(item, _)| *item == scope)
        {
            *known = Some(hash);
        }
    }

    /// Writes a new order of the connections of one scope, then shows it. A refusal or a
    /// failed write changes nothing and shows the reason. It returns true on success.
    pub(in crate::app) fn arrange(
        &mut self,
        arrangement: Result<Arrangement, &'static str>,
    ) -> bool {
        let arrangement = match arrangement {
            Ok(arrangement) => arrangement,
            Err(reason) => {
                self.status = Some(reason.to_owned());
                return false;
            }
        };
        let base = crate::arrange::current(&self.workspace.connections, arrangement.scope);
        if arrangement == base {
            return true;
        }
        if self.config_blocked() {
            return false;
        }
        let change = Change::Arrange {
            order: arrangement.order.clone(),
            base: base.order,
        };
        if let Err(message) = self.change_config(arrangement.scope, change) {
            self.status = Some(text::arrange_failed(&message));
            return false;
        }
        crate::arrange::apply(&mut self.workspace.connections, &arrangement);
        refresh_labels(&mut self.workspace.connections);
        true
    }

    pub(in crate::app) fn change_config(
        &mut self,
        scope: Scope,
        change: Change,
    ) -> Result<(), String> {
        let Some(persist) = &mut self.config.persist else {
            return Ok(());
        };
        let Some(root) = persist.store.root(scope) else {
            return Err(text::NO_PROJECT.to_owned());
        };
        let hash = config::change_connections(root, scope, change)?;
        self.know_hash(scope, hash);
        Ok(())
    }
}
