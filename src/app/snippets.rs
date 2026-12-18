//! Snippets: saved SQL texts in `snippets/*.sql` of the project or the global folder.
//! The global search lists them; an insert puts the text at the cursor and runs nothing.

use super::App;
use crate::console::Focus;
use crate::prompt::{NamePrompt, NameTarget};
use crate::store::snippets;
use crate::text;

impl App {
    /// Opens the global search with only the snippets.
    pub(super) fn open_snippet_search(&mut self) {
        self.open_search();
        if let Some(palette) = &mut self.modals.palette {
            palette.paste("@snippet ");
        }
    }

    /// Puts the text of a snippet at the cursor of the console on screen.
    pub(super) fn insert_snippet(&mut self, name: &str, sql: &str) {
        if !self.console_on_screen() || self.home() {
            self.status = Some(text::SNIPPET_NO_CONSOLE.to_owned());
            return;
        }
        if self.agent_tab_without_sql(self.console().id) {
            self.status = Some(text::AGENT_NO_EDITOR.into());
            return;
        }
        let console = self.console_mut();
        console.focus = Focus::Editor;
        self.status = Some(if console.editor.insert_snippet(sql) {
            text::snippet_fields(name)
        } else {
            text::snippet_inserted(name)
        });
    }

    /// Asks the name of a new snippet with the selected text.
    pub(super) fn open_save_snippet(&mut self) {
        let selected = self
            .console_on_screen()
            .then(|| self.console().editor.selected_text())
            .flatten()
            .filter(|sql| !sql.trim().is_empty());
        match selected {
            Some(sql) => {
                self.modals.rename = Some(NamePrompt::new(NameTarget::Snippet(sql), ""));
            }
            None => self.status = Some(text::SNIPPET_NO_SELECTION.to_owned()),
        }
    }

    /// Saves the snippet of the name prompt in the project, or in the global folder
    /// without a project. It returns false when the prompt is not about a snippet.
    pub(super) fn accept_snippet_name(&mut self, name: &str) -> bool {
        let Some(NameTarget::Snippet(sql)) =
            self.modals.rename.as_ref().map(|prompt| &prompt.target)
        else {
            return false;
        };
        let root = self.config.persist.as_ref().map(|persist| {
            persist
                .store
                .project
                .clone()
                .unwrap_or_else(|| persist.store.global.clone())
        });
        let Some(root) = root else {
            self.name_note(text::SNIPPET_NO_FOLDER);
            return true;
        };
        match snippets::save(&root, name.trim(), sql) {
            Ok(path) => {
                self.modals.rename = None;
                self.status = Some(text::snippet_saved(&path.display().to_string()));
            }
            Err(note) => self.name_note(&note),
        }
        true
    }
}
