//! Opens the settings and saves their changes.

use super::*;

impl App {
    // ---- settings ----

    /// Opens the dialog with the values of the files. It needs a valid configuration.
    pub(in crate::app) fn open_settings(&mut self) {
        match self.load_settings() {
            Ok(loaded) => {
                self.modals.settings_hashes = loaded.hashes;
                if let Some(note) = loaded.note {
                    self.status = Some(note);
                }
                self.modals.settings_form = Some(loaded.form);
            }
            Err(message) => self.status = Some(message),
        }
    }

    /// Reads the values of the files into the dialog. It needs a valid configuration.
    pub(in crate::app) fn load_settings(&self) -> Result<LoadedSettings, String> {
        let Some(persist) = &self.config.persist else {
            return Err(text::NO_STORE.to_owned());
        };
        if persist.error.is_some() {
            return Err(text::CONFIG_BLOCKED.to_owned());
        }
        let (global, global_hash) =
            config::preferences_and_hash(&persist.store.global, Scope::Global)?;
        let project = persist
            .store
            .project
            .as_ref()
            .map(|root| config::preferences_and_hash(root, Scope::Project))
            .transpose()?;
        let mut hashes = vec![(Scope::Global, global_hash)];
        let project = project.map(|(project, hash)| {
            hashes.push((Scope::Project, hash));
            project
        });
        let (custom, notes) = load_themes(&persist.store);
        let used = self
            .workspace
            .connections
            .iter()
            .filter_map(|connection| {
                let theme = connection.definition()?.theme.clone()?;
                theme.custom_id().map(str::to_owned)
            })
            .collect();
        Ok(LoadedSettings {
            form: SettingsForm::with_themes(global, project, custom, used),
            hashes,
            note: notes.into_iter().next(),
        })
    }

    /// Keeps the choices of the export dialog. A write that fails leaves a note, and
    /// the export goes on.
    pub(in crate::app) fn save_export_choices(&mut self, choices: ExportChoices) {
        if self.choices.export == choices {
            return;
        }
        self.choices.export = choices.clone();
        self.change_global(|root| config::change_export(root, choices));
    }

    /// Keeps the choices of the import dialog, as `save_export_choices` does.
    pub(in crate::app) fn save_import_choices(&mut self, choices: ImportChoices) {
        if self.choices.import == choices {
            return;
        }
        self.choices.import = choices.clone();
        self.change_global(|root| config::change_import(root, choices));
    }

    /// Writes a change to the global file, and keeps its new hash.
    pub(in crate::app) fn change_global(
        &mut self,
        change: impl FnOnce(&Root) -> Result<u64, config::ChangeError>,
    ) {
        let Some(persist) = &mut self.config.persist else {
            return;
        };
        let Some(root) = persist.store.root(Scope::Global) else {
            return;
        };
        match change(root) {
            Ok(hash) => {
                let global = persist.hashes.iter_mut();
                if let Some((_, known)) =
                    global.into_iter().find(|(item, _)| *item == Scope::Global)
                {
                    *known = Some(hash);
                }
            }
            Err(error) => self.status = Some(text::export_choices_failed(&error.to_string())),
        }
    }
}
