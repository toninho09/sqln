//! `sqln --demo`: a SQLite shop database and a guide console.

use std::path::Path;

use super::App;
use crate::text;

/// The tables and the rows of the demo database.
const SHOP_SQL: &str = include_str!("demo/shop.sql");

/// Creates the demo database when the file does not exist. An existing file stays, so
/// the changes of the user stay too.
pub fn create(path: &Path) -> Result<(), String> {
    if path.exists() {
        return Ok(());
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    crate::connector::create_sqlite_file(path, SHOP_SQL)
}

impl App {
    /// Opens the guide console of the demo connection. Nothing runs.
    pub(super) fn open_demo_guide(&mut self) {
        let Some(id) = self.workspace.connections.first().map(|item| item.id) else {
            return;
        };
        let guide = text::demo_guide(|action| {
            self.shown_key(action)
                .unwrap_or_else(|| text::DEMO_NO_KEY.to_owned())
        });
        // The empty console of the start takes the guide, so no second console opens.
        let console = self.console_mut();
        if console.connection == Some(id) && console.editor.is_blank() {
            console.focus = crate::console::Focus::Editor;
            console.editor.on_paste(&guide);
        } else {
            self.open_text_console(id, None, &guide);
        }
        self.status = Some(text::DEMO_CREATED.to_owned());
    }
}
