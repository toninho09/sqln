//! The data files on the network that need a DuckDB extension, and their copies.

use std::sync::mpsc::{Receiver, Sender, channel};

use super::{App, DialogAction};
use crate::connection::{Definition, Source};
use crate::connector::ExtensionMissing;
use crate::connector::duckdb::{DataScheme, DataUrl, DuckdbSource, Extension};
use crate::exec::ConnectionId;
use crate::form::{Field, Invalid};
use crate::ui::text;

/// A data file on the network that waits for a DuckDB extension, or for its copy.
pub(in crate::app) struct UrlFile {
    pub connection: ConnectionId,
    pool: Option<u64>,
    pub extension: Extension,
    /// The URL as DuckDB reads it, with the user information.
    pub url: String,
    /// The URL without the user information, for the interface.
    pub display: String,
    pub scheme: DataScheme,
    pub name: String,
    pub size: Option<u64>,
    /// The test of the form that waits for the extension.
    pub test: Option<u64>,
    install: Option<u64>,
    /// The attempt of the copy of the file that runs.
    pub copy: Option<u64>,
}

type InstallResult = (u64, Result<(), String>);

/// The answers of the downloads of a DuckDB extension.
pub(in crate::app) struct Installs {
    sender: Sender<InstallResult>,
    receiver: Receiver<InstallResult>,
    next: u64,
}

impl Default for Installs {
    fn default() -> Self {
        let (sender, receiver) = channel();
        Self {
            sender,
            receiver,
            next: 0,
        }
    }
}

fn data_url(definition: &Definition) -> Option<&DataUrl> {
    let Source::Duckdb(target) = &definition.source else {
        return None;
    };
    match &target.source {
        DuckdbSource::DataUrl(url) => Some(url),
        _ => None,
    }
}

impl App {
    /// Returns the data file of a connection when it is on the network. The definition
    /// gives the address with its user information. A connection without a definition,
    /// as a test connector, gives the address of the event.
    fn url_file(
        &self,
        connection: ConnectionId,
        definition: Option<&Definition>,
        url: &str,
        extension: Extension,
        size: Option<u64>,
        test: Option<u64>,
    ) -> Option<UrlFile> {
        let data = definition
            .and_then(data_url)
            .cloned()
            .or_else(|| DataUrl::parse(url).ok())?;
        let pool = if test.is_none() {
            Some(self.runtime.manager.as_ref()?.pool_serial(connection)?)
        } else {
            None
        };
        Some(UrlFile {
            connection,
            pool,
            extension,
            url: data.text(),
            display: data.url.clone(),
            scheme: data.scheme,
            name: data.file_name().to_owned(),
            size,
            test,
            install: None,
            copy: None,
        })
    }

    /// Asks for the DuckDB extension that a connection needs to read its data file.
    pub(in crate::app) fn on_extension_missing(
        &mut self,
        connection: ConnectionId,
        pool: u64,
        extension: Extension,
        url: String,
        size: Option<u64>,
    ) {
        if self.url_file.is_some() || !self.is_current_pool(connection, pool) {
            return;
        }
        let Some(item) = self.connection(connection) else {
            return;
        };
        let Some(pending) =
            self.url_file(connection, item.definition(), &url, extension, size, None)
        else {
            return;
        };
        if pending.display != url {
            return;
        }
        self.url_file = Some(pending);
        self.show_url_file(None, true);
    }

    pub(in crate::app) fn is_current_pool(&self, connection: ConnectionId, pool: u64) -> bool {
        self.runtime
            .manager
            .as_ref()
            .and_then(|manager| manager.pool_serial(connection))
            == Some(pool)
    }

    /// Drops the question or work of a connection before its source changes.
    pub(in crate::app) fn discard_url_file(&mut self, connection: ConnectionId) {
        if self
            .url_file
            .as_ref()
            .is_some_and(|pending| pending.connection == connection && pending.test.is_none())
        {
            self.url_file = None;
            self.modals.dialogs.retain(|dialog| {
                !dialog
                    .options
                    .iter()
                    .any(|(_, action)| matches!(action, DialogAction::CancelUrlFile))
            });
        }
        if let Some(manager) = &self.runtime.manager {
            manager.remove_copy(connection);
        }
    }

    /// Shows the question of the extension. `failed` holds the reason of a download that
    /// failed. `copy` offers the copy of the file.
    fn show_url_file(&mut self, failed: Option<&str>, copy: bool) {
        let Some(pending) = &self.url_file else {
            return;
        };
        let mut body = match failed {
            Some(reason) => text::network_file_download_failed(reason),
            None => text::network_file(&pending.display, pending.extension.name()),
        };
        let copy = copy && pending.scheme.is_http();
        if copy {
            body.push('\n');
            body.push_str(&text::network_file_size(pending.size));
        }
        let mut options = vec![
            (text::OPTION_CANCEL, DialogAction::CancelUrlFile),
            (text::OPTION_DOWNLOAD, DialogAction::DownloadExtension),
        ];
        if copy {
            options.push((text::OPTION_COPY_FILE, DialogAction::CopyUrl));
        }
        self.show_dialog(text::TITLE_NETWORK_FILE, body, options);
    }

    pub(in crate::app) fn cancel_url_file(&mut self) {
        if let Some(pending) = self.url_file.take() {
            self.clear_extension_test(pending.test);
            self.status = Some(text::extension_missing(
                pending.extension.name(),
                &pending.display,
            ));
        }
    }

    /// Downloads the DuckDB extension that the data file needs.
    pub(in crate::app) fn download_extension(&mut self) {
        let (Some(pending), Some(manager)) = (&mut self.url_file, &self.runtime.manager) else {
            return;
        };
        if pending.install.is_some() {
            return;
        }
        let installs = &mut self.background.installs;
        let id = installs.next;
        installs.next += 1;
        pending.install = Some(id);
        let sender = installs.sender.clone();
        let extension = pending.extension;
        self.status = Some(format!(
            "{} {}…",
            text::STATUS_DOWNLOADING_EXTENSION,
            extension.name()
        ));
        manager.spawn_blocking(move || {
            let result = crate::connector::duckdb::install_extension(extension)
                .map_err(|error| error.message);
            let _ = sender.send((id, result));
        });
    }

    /// Shows the answers of the downloads of a DuckDB extension. It returns true for a
    /// change.
    pub(in crate::app) fn poll_installs(&mut self) -> bool {
        let mut changed = false;
        while let Ok((id, result)) = self.background.installs.receiver.try_recv() {
            if !self
                .url_file
                .as_ref()
                .is_some_and(|pending| pending.install == Some(id))
            {
                continue;
            }
            let Some(mut pending) = self.url_file.take() else {
                continue;
            };
            pending.install = None;
            changed = true;
            self.status = None;
            if let Some(test) = pending.test {
                let definition = self
                    .form_definition()
                    .and_then(Result::ok)
                    .filter(|definition| {
                        self.is_form_test(test)
                            && data_url(definition).is_some_and(|url| url.text() == pending.url)
                    });
                self.clear_extension_test(Some(test));
                let Some(definition) = definition else {
                    continue;
                };
                match result {
                    Ok(()) => self.start_form_test_with(definition),
                    Err(reason) => self.show_invalid(Invalid {
                        field: Field::File,
                        message: text::extension_download_failed(&reason),
                    }),
                }
            } else {
                match result {
                    Ok(()) => self.reload_catalog(pending.connection),
                    Err(reason) if pending.scheme.is_http() => {
                        self.url_file = Some(pending);
                        self.show_url_file(Some(&reason), true);
                    }
                    Err(reason) => self.status = Some(text::extension_download_failed(&reason)),
                }
            }
        }
        changed
    }

    fn clear_extension_test(&mut self, test: Option<u64>) {
        if let Some(test) = test
            && let Some(form) = &mut self.modals.form
            && form.test == Some(test)
        {
            form.test = None;
            form.note = None;
        }
    }

    /// Asks for the copy of a data file, or starts it. An unknown size or a size above
    /// 1 GiB needs a second confirmation.
    pub(in crate::app) fn copy_url_file(&mut self, confirmed: bool) {
        let Some(pending) = &self.url_file else {
            return;
        };
        if !confirmed && pending.size.is_none_or(|size| size > text::URL_COPY_LIMIT) {
            let body = text::network_file_copy(pending.size);
            self.show_dialog(
                text::TITLE_COPY_FILE,
                body,
                vec![
                    (text::OPTION_CANCEL, DialogAction::CancelUrlFile),
                    (text::OPTION_COPY_FILE, DialogAction::CopyUrlConfirmed),
                ],
            );
            return;
        }
        let (Some(manager), Some(pending)) = (&self.runtime.manager, &mut self.url_file) else {
            return;
        };
        let limit = text::url_copy_limit(pending.size);
        let copy = self.counters.url_copies;
        self.counters.url_copies += 1;
        if manager
            .copy_url(
                pending.connection,
                copy,
                pending.url.clone(),
                &pending.name,
                limit,
            )
            .is_err()
        {
            self.url_file = None;
            self.status = Some(text::URL_COPY_START_FAILED.to_owned());
            return;
        }
        pending.copy = Some(copy);
        self.status = Some(text::url_copy_progress(0, None));
    }

    pub(in crate::app) fn url_copy_at_focus(&self) -> Option<ConnectionId> {
        let connection = if self.workspace.navigator_focused {
            let row = self
                .workspace
                .navigator
                .current(&self.workspace.connections)?;
            self.workspace.connections.get(row.connection)?.id
        } else {
            self.console().connection?
        };
        self.url_copy_running(connection).then_some(connection)
    }

    pub(in crate::app) fn url_copy_running(&self, connection: ConnectionId) -> bool {
        self.url_file
            .as_ref()
            .is_some_and(|pending| pending.connection == connection && pending.copy.is_some())
    }

    /// Stops the copy of a data file of the current connection.
    pub(in crate::app) fn stop_url_copy(&mut self, connection: ConnectionId) -> bool {
        let Some(manager) = &self.runtime.manager else {
            return false;
        };
        if !self.url_copy_running(connection) {
            return false;
        }
        manager.stop_copy(connection);
        self.status = Some(text::url_copy_stopping().to_owned());
        true
    }

    pub(in crate::app) fn on_url_copy_progress(
        &mut self,
        connection: ConnectionId,
        pool: u64,
        copy: u64,
        bytes: u64,
        total: Option<u64>,
    ) {
        if self.is_current_url_copy(connection, pool, copy) {
            self.status = Some(text::url_copy_progress(bytes, total));
        }
    }

    fn is_current_url_copy(&self, connection: ConnectionId, pool: u64, copy: u64) -> bool {
        self.is_current_pool(connection, pool)
            && self.url_file.as_ref().is_some_and(|pending| {
                pending.connection == connection
                    && pending.pool == Some(pool)
                    && pending.copy == Some(copy)
            })
    }

    /// Reads the copy of a data file in place of its URL, then loads the catalog again.
    pub(in crate::app) fn on_url_copied(
        &mut self,
        connection: ConnectionId,
        pool: u64,
        copy: u64,
        result: Result<std::path::PathBuf, String>,
    ) {
        if !self.is_current_url_copy(connection, pool, copy) {
            return;
        }
        self.url_file = None;
        let Ok(path) = &result else {
            self.status = result.err();
            return;
        };
        if let Some(manager) = &self.runtime.manager
            && manager.is_connected(connection)
        {
            manager.remove_copy(connection);
            self.status = Some(text::SESSION_IN_USE.to_owned());
            return;
        }
        self.status = None;
        let Some(mut definition) = self
            .connection(connection)
            .and_then(|connection| connection.definition().cloned())
        else {
            return;
        };
        let Source::Duckdb(target) = &mut definition.source else {
            return;
        };
        target.source = DuckdbSource::Data(path.clone());
        let settings = self.connection_settings(Some(connection), Some(&definition));
        let connector = crate::connector::open(&definition);
        if let Some(manager) = &mut self.runtime.manager {
            manager.replace_connection(connection, connector, settings);
        }
        self.reload_catalog(connection);
    }

    /// Opens the question of the extension when the test of the form needs it.
    pub(in crate::app) fn on_test_extension(
        &mut self,
        definition: &Definition,
        missing: &ExtensionMissing,
        test: u64,
    ) -> bool {
        if self.url_file.is_some() {
            return false;
        }
        // The test runs without a connection until the save.
        match self.url_file(0, Some(definition), "", missing.extension, None, Some(test)) {
            Some(pending) if pending.display == missing.url => {
                self.url_file = Some(pending);
                self.show_url_file(None, false);
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use crate::app::Options;
    use crate::clipboard::MemoryClipboard;
    use crate::connector::ConnectError;
    use crate::connector::target::SourceKind;
    use crate::form::ConnectionForm;
    use crate::ui::theme::Theme;

    fn form_app(url: &str, test: u64) -> App {
        let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
        let mut app = App::new(Options::default(), clipboard, Theme::plain());
        let mut form = ConnectionForm::new();
        form.kind = SourceKind::Duckdb;
        form.focus_on(Field::Name);
        form.on_paste("files");
        form.focus_on(Field::File);
        form.set_focused_path(url);
        form.test = Some(test);
        app.modals.form = Some(form);
        app
    }

    #[test]
    fn only_the_current_form_test_can_ask_for_an_extension() {
        let url = "https://example.test/file.csv";
        let mut app = form_app(url, 2);
        let missing = || ConnectError::missing_extension(Extension::Httpfs, url);
        app.on_connection_tested(1, Err(missing()));
        assert!(app.url_file.is_none());
        app.on_connection_tested(2, Err(missing()));
        assert_eq!(
            app.url_file.as_ref().and_then(|pending| pending.test),
            Some(2)
        );
        assert!(app.is_form_test(2));
        app.cancel_url_file();
        assert!(!app.is_form_test(2));
    }

    #[test]
    fn a_download_result_does_not_change_a_new_form_test() -> Result<(), Box<dyn std::error::Error>>
    {
        let url = "https://example.test/file.csv";
        let mut app = form_app(url, 1);
        app.on_connection_tested(
            1,
            Err(ConnectError::missing_extension(Extension::Httpfs, url)),
        );
        let Some(pending) = &mut app.url_file else {
            panic!("The form must wait for the extension");
        };
        pending.install = Some(10);
        if let Some(form) = &mut app.modals.form {
            form.test = Some(2);
        }
        let sender = app.background.installs.sender.clone();
        sender.send((9, Err("Old download".to_owned())))?;
        assert!(!app.poll_installs());
        assert!(app.url_file.is_some());
        sender.send((10, Err("Download failed".to_owned())))?;
        assert!(app.poll_installs());
        assert!(app.url_file.is_none());
        assert!(app.is_form_test(2));
        assert!(app.status.is_none());
        Ok(())
    }

    fn add_url(app: &mut App, address: &str) -> ConnectionId {
        let form = app.modals.form.as_mut().unwrap();
        form.focus_on(Field::File);
        form.set_focused_path(address);
        let definition = app.form_definition().unwrap().unwrap();
        app.add_definition(definition).unwrap()
    }

    fn pool(app: &App, connection: ConnectionId) -> u64 {
        app.runtime
            .manager
            .as_ref()
            .unwrap()
            .pool_serial(connection)
            .unwrap()
    }

    #[test]
    fn events_from_the_previous_url_do_not_change_the_new_pool() {
        let old = "https://example.test/old.csv";
        let new = "https://example.test/new.csv";
        let mut app = form_app(old, 1);
        let connection = add_url(&mut app, old);
        let previous = pool(&app, connection);
        app.on_extension_missing(connection, previous, Extension::Httpfs, old.into(), Some(1));
        app.url_file.as_mut().unwrap().copy = Some(0);

        let form = app.modals.form.as_mut().unwrap();
        form.set_focused_path(new);
        let definition = app.form_definition().unwrap().unwrap();
        app.replace_definition(connection, definition);
        let current = pool(&app, connection);
        assert_ne!(previous, current);
        assert!(app.url_file.is_none());
        assert!(app.modals.dialogs.is_empty());

        app.on_extension_missing(connection, previous, Extension::Httpfs, old.into(), Some(1));
        app.on_extension_missing(connection, current, Extension::Httpfs, old.into(), Some(1));
        assert!(app.url_file.is_none());
        app.on_extension_missing(connection, current, Extension::Httpfs, new.into(), Some(1));
        app.url_file.as_mut().unwrap().copy = Some(0);
        let status = app.status.clone();

        app.on_url_copy_progress(connection, previous, 0, 1, Some(1));
        app.on_url_copied(connection, previous, 0, Ok("old.csv".into()));
        assert_eq!(app.status, status);
        assert!(app.url_copy_running(connection));
        assert_eq!(pool(&app, connection), current);
    }

    #[test]
    fn events_of_a_stopped_copy_do_not_end_the_next_copy_of_the_same_pool() {
        let address = "https://example.test/file.csv";
        let mut app = form_app(address, 1);
        let connection = add_url(&mut app, address);
        app.modals.form = None;
        let current = pool(&app, connection);
        app.on_extension_missing(
            connection,
            current,
            Extension::Httpfs,
            address.into(),
            Some(1),
        );
        app.modals.dialogs.clear();
        app.url_file.as_mut().unwrap().copy = Some(1);
        let status = app.status.clone();

        app.on_url_copy_progress(connection, current, 0, 1, Some(9));
        app.on_url_copied(connection, current, 0, Err("stopped".into()));
        assert_eq!(app.status, status);
        assert!(app.url_copy_running(connection));

        app.on_url_copy_progress(connection, current, 1, 1, Some(9));
        assert_ne!(app.status, status);
        app.on_url_copied(connection, current, 1, Err("refused".into()));
        assert_eq!(app.status.as_deref(), Some("refused"));
        assert!(!app.url_copy_running(connection));
    }

    #[test]
    fn stop_is_available_only_for_the_focused_idle_connections_copy() {
        use crate::input::Action;

        let first = "https://example.test/first.csv";
        let second = "https://example.test/second.csv";
        let mut app = form_app(first, 1);
        let copying = add_url(&mut app, first);
        let other = add_url(&mut app, second);
        app.modals.form = None;
        app.on_extension_missing(
            copying,
            pool(&app, copying),
            Extension::Httpfs,
            first.into(),
            Some(1),
        );
        app.modals.dialogs.clear();
        app.url_file.as_mut().unwrap().copy = Some(0);
        app.workspace.navigator_focused = false;

        app.tabs.consoles[0].connection = Some(other);
        assert!(!app.command_available(Action::Stop));
        app.perform(Action::Stop, false);
        assert_ne!(app.status.as_deref(), Some(text::url_copy_stopping()));

        use crate::console::Phase;
        app.tabs.consoles[0].phase = Phase::Running;
        assert!(app.command_available(Action::Stop));
        app.perform(Action::Stop, false);
        assert_eq!(app.tabs.consoles[0].phase, Phase::Stopping);
        assert_ne!(app.status.as_deref(), Some(text::url_copy_stopping()));

        app.tabs.consoles[0].phase = Phase::Idle;
        app.tabs.consoles[0].connection = Some(copying);
        assert!(app.command_available(Action::Stop));
        app.perform(Action::Stop, false);
        assert_eq!(app.status.as_deref(), Some(text::url_copy_stopping()));
    }

    #[test]
    fn disconnect_removes_the_completed_copy_and_restores_the_url() {
        use crate::exec::ExecEvent;
        use std::time::{Duration, Instant};

        let server =
            sqln_testkit::http::HttpServer::start(|_| (200, b"id\n1\n".to_vec()), Duration::ZERO);
        let address = format!("{}/file.csv", server.url);
        let mut app = form_app(&address, 1);
        let connection = add_url(&mut app, &address);
        app.modals.form = None;
        let original = pool(&app, connection);
        app.on_extension_missing(
            connection,
            original,
            Extension::Httpfs,
            address.clone(),
            Some(5),
        );
        app.modals.dialogs.clear();
        app.copy_url_file(false);

        let deadline = Instant::now() + Duration::from_secs(10);
        let path = loop {
            let event = app.runtime.events.as_mut().unwrap().try_recv();
            if let Ok(event) = event
                && let ExecEvent::UrlCopied { result, .. } = &event
            {
                let path = result.as_ref().unwrap().clone();
                app.on_exec_event(event);
                break path;
            }
            assert!(Instant::now() < deadline, "The copy did not finish");
            std::thread::sleep(Duration::from_millis(5));
        };
        let local = pool(&app, connection);
        assert_ne!(local, original);
        assert!(path.is_file());
        let deadline = Instant::now() + Duration::from_secs(10);
        while app.connection(connection).unwrap().catalog_state()
            == crate::connection::CatalogState::Loading
        {
            app.drain_events();
            assert!(Instant::now() < deadline, "The catalog did not load");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(app.can_disconnect(connection));
        app.disconnect(connection);
        let deadline = Instant::now() + Duration::from_secs(10);
        while pool(&app, connection) == local {
            app.drain_events();
            assert!(
                Instant::now() < deadline,
                "The connection did not disconnect"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!path.exists());
        assert!(!app.can_disconnect(connection));
        assert_eq!(
            data_url(app.connection(connection).unwrap().definition().unwrap())
                .unwrap()
                .url,
            address
        );
    }

    #[test]
    fn the_bucket_prompt_does_not_contain_terminal_controls() {
        assert_eq!(
            text::storage_secret_prompt("line\n\x1b[0m", "a\rb", None),
            "Secret key for line↵�[0m at a␍b: "
        );
        assert_eq!(
            text::storage_secret_prompt("key", "bucket", Some("https://e\x1b.test")),
            "Secret key for key at bucket via https://e�.test: "
        );
    }

    #[test]
    fn confirmation_removes_the_limit_only_when_the_size_is_unknown() {
        let large = text::URL_COPY_LIMIT + 1;
        assert_eq!(text::url_copy_limit(Some(0)), text::URL_COPY_LIMIT);
        assert_eq!(text::url_copy_limit(None), u64::MAX);
        assert_eq!(text::url_copy_limit(Some(large)), large);
    }
}
