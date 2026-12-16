//! The file browser of a path field. The field is the focus of the open dialog.

use super::App;
use crate::browser::{BrowserRequest, FileBrowser};
use crate::form::Field;

impl App {
    /// Only the export path, the import log, and the SQLite file can name a file that
    /// does not exist. A `.sql` file that opens as a console must exist.
    /// Opens the window of the focused field of the connection form: the list of the
    /// schemas or the file browser.
    pub(super) fn open_form_window(&mut self) {
        if self
            .modals
            .form
            .as_ref()
            .is_some_and(|form| form.focus == Field::StartupSql)
        {
            self.open_startup_window();
            return;
        }
        if self
            .modals
            .form
            .as_ref()
            .is_some_and(|form| form.focus == Field::Schemas)
        {
            self.open_schema_list();
        } else {
            self.open_browser();
        }
    }

    pub(super) fn open_browser(&mut self) {
        let (path, new_file) = if let Some(form) = &self.modals.export_form {
            (form.path_text(), true)
        } else if let Some(form) = &self.modals.import_form {
            form.browser_start()
        } else if let Some(form) = &self.modals.form {
            (form.text(form.focus), form.focus == Field::File)
        } else if self.pending.sql_file_open.is_some() {
            // The open of a `.sql` file: the connection is known, and the file exists.
            ("", false)
        } else {
            return;
        };
        let home = std::env::home_dir();
        self.modals.browser = Some(FileBrowser::new(path, new_file, home));
    }

    pub(super) fn on_browser_key(&mut self, key: crossterm::event::KeyEvent) {
        if let Some(browser) = &mut self.modals.browser {
            let request = browser.on_key(key);
            self.on_browser_request(request);
        }
    }

    pub(super) fn on_browser_request(&mut self, request: BrowserRequest) {
        let (path, chose_file) = match request {
            BrowserRequest::None => return,
            BrowserRequest::Cancel => {
                self.modals.browser = None;
                self.pending.sql_file_open = None;
                self.pending.copy_file.cancel();
                return;
            }
            BrowserRequest::File(path) => (path, true),
            BrowserRequest::Folder(path) => (path, false),
        };
        self.modals.browser = None;
        if self.pending.copy_file.is_choosing() {
            if chose_file {
                self.copy_file_chosen(std::path::PathBuf::from(path));
            } else {
                self.pending.copy_file.cancel();
            }
            return;
        }
        if self.pending.sql_file_open.is_some() && chose_file {
            self.sql_file_chosen(std::path::PathBuf::from(path));
            return;
        }
        if let Some(form) = &mut self.modals.export_form {
            form.set_path(&path, chose_file);
        } else if let Some(form) = &mut self.modals.import_form {
            form.set_path(&path);
            self.request_probe();
        } else if let Some(form) = &mut self.modals.form {
            form.set_focused_path(&path);
        }
    }
}
