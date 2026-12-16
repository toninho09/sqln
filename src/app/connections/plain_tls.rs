//! The question before a connection without TLS to a remote server that has no TLS.

use super::{App, DialogAction};
use crate::exec::ConnectionId;
use crate::ui::text;

impl App {
    /// Asks before a connection without TLS. Several sessions can fail at once, so a
    /// question that waits for the same pool is enough.
    pub(in crate::app) fn on_plain_tls_offered(&mut self, connection: ConnectionId, pool: u64) {
        if !self.is_current_pool(connection, pool) {
            return;
        }
        let waits = self.modals.dialogs.iter().any(|dialog| {
            dialog
                .options
                .iter()
                .any(|(_, action)| *action == DialogAction::AllowPlainTls(connection, pool))
        });
        let Some(item) = self.connection(connection) else {
            return;
        };
        if waits {
            return;
        }
        let body = text::plain_tls_question(&item.name);
        self.show_dialog(
            text::TITLE_PLAIN_TLS,
            body,
            vec![
                (text::OPTION_CANCEL, DialogAction::CancelPlainTls),
                (
                    text::OPTION_CONNECT_WITHOUT_TLS,
                    DialogAction::AllowPlainTls(connection, pool),
                ),
            ],
        );
    }

    /// Accepts the connection without TLS until the disconnect, and reads the catalog
    /// again, which opens a session.
    pub(in crate::app) fn allow_plain_tls(&mut self, connection: ConnectionId, pool: u64) {
        if !self.is_current_pool(connection, pool) {
            return;
        }
        if let Some(manager) = &self.runtime.manager {
            manager.allow_plain_tls(connection);
        }
        self.reload_catalog(connection);
        self.status = Some(text::PLAIN_TLS_ALLOWED.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use crate::app::Options;
    use crate::clipboard::MemoryClipboard;
    use crate::connector::target::SourceKind;
    use crate::form::{ConnectionForm, Field};
    use crate::ui::theme::Theme;

    fn app_with_connection() -> (App, ConnectionId, u64) {
        let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
        let mut app = App::new(Options::default(), clipboard, Theme::plain());
        let mut form = ConnectionForm::new();
        form.kind = SourceKind::Duckdb;
        form.focus_on(Field::Name);
        form.on_paste("files");
        form.focus_on(Field::File);
        form.set_focused_path("https://example.test/file.csv");
        app.modals.form = Some(form);
        let definition = app.form_definition().unwrap().unwrap();
        let connection = app.add_definition(definition).unwrap();
        let pool = app
            .runtime
            .manager
            .as_ref()
            .unwrap()
            .pool_serial(connection)
            .unwrap();
        (app, connection, pool)
    }

    #[test]
    fn a_server_without_tls_asks_once_for_its_pool() {
        let (mut app, connection, pool) = app_with_connection();
        app.on_plain_tls_offered(connection, pool + 1);
        assert!(app.modals.dialogs.is_empty(), "an older pool does not ask");
        app.on_plain_tls_offered(connection, pool);
        app.on_plain_tls_offered(connection, pool);
        assert_eq!(app.modals.dialogs.len(), 1);
        let dialog = &app.modals.dialogs[0];
        assert_eq!(dialog.title, text::TITLE_PLAIN_TLS);
        assert_eq!(dialog.options[0].1, DialogAction::CancelPlainTls);
        assert_eq!(
            dialog.options[1].1,
            DialogAction::AllowPlainTls(connection, pool)
        );
    }

    #[test]
    fn the_acceptance_of_an_older_pool_does_nothing() {
        let (mut app, connection, pool) = app_with_connection();
        app.allow_plain_tls(connection, pool + 1);
        assert_ne!(app.status.as_deref(), Some(text::PLAIN_TLS_ALLOWED));
        app.allow_plain_tls(connection, pool);
        assert_eq!(app.status.as_deref(), Some(text::PLAIN_TLS_ALLOWED));
    }
}
