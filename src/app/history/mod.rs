//! The query history: the notes of each statement and the window that lists them.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crossterm::event::KeyEvent;

mod rules;

use super::App;
use super::effects::Effect;
use super::scripts::age;
use crate::connection::Connection;
use crate::exec::{StatementKey, StatementStatus};
use crate::filter_list::ListRequest;
use crate::history::{HistoryRow, history_list};
use crate::sql::Dialect;
use crate::store::history::{self, Entry, LOAD_LIMIT};
use crate::ui::text;

/// The lines that wait for their write.
#[derive(Default)]
pub(super) struct HistoryLog {
    pending: Vec<u8>,
    /// The connection and the text of the last entry. A repetition stays out.
    last: Option<(String, String)>,
    /// True after a failed write, so the warning shows once.
    failed: bool,
}

impl HistoryLog {
    /// Keeps an entry for the next write, unless `rules::worth_noting` leaves it out.
    fn note(&mut self, entry: Entry, dialect: Dialect) {
        if !rules::worth_noting(&entry.sql, dialect, &entry.connection, self.last.as_ref()) {
            return;
        }
        history::push_line(&mut self.pending, &entry);
        self.last = Some((entry.connection, entry.sql));
    }

    /// Gives the waiting lines to `append`. The first failure gives a warning; the next
    /// ones stay silent, and a failed write never stops a run.
    fn write<E: std::fmt::Display>(
        &mut self,
        append: impl FnOnce(&[u8]) -> Result<(), E>,
    ) -> Option<Effect> {
        if self.pending.is_empty() {
            return None;
        }
        let lines = std::mem::take(&mut self.pending);
        let error = append(&lines).err()?;
        (!std::mem::replace(&mut self.failed, true))
            .then(|| Effect::Status(text::history_failed(&error.to_string())))
    }
}

impl App {
    /// Returns true when the history works for this connection. A connection without
    /// a saved definition lasts for one session, so it leaves no notes.
    pub(super) fn history_is_open_to(&self, connection: Option<&Connection>) -> bool {
        self.history_refusal(connection).is_none()
    }

    /// The reason for which SQLN saves no statement for this connection, or none.
    pub(super) fn history_refusal(&self, connection: Option<&Connection>) -> Option<&'static str> {
        let Some(connection) = connection else {
            return Some(text::NO_CONNECTION);
        };
        if connection.key().is_none() {
            return Some(text::HISTORY_NOT_SAVED);
        }
        let Some(persist) = self.config.persist.as_ref() else {
            return Some(text::HISTORY_NO_STORE);
        };
        (!persist.query_history).then_some(text::HISTORY_OFF)
    }

    /// Notes a statement that reached the database.
    pub(super) fn note_statement(&mut self, key: &StatementKey, status: &StatementStatus) {
        let Some(ok) = rules::outcome(status) else {
            return;
        };
        let Some(console) = self
            .tabs
            .consoles
            .iter()
            .find(|item| item.id == key.console)
            .filter(|console| console.explain.is_none())
        else {
            return;
        };
        let connection = console.connection.and_then(|id| self.connection(id));
        let Some(sql) = console.statement_at(key) else {
            return;
        };
        if !self.history_is_open_to(connection) {
            return;
        }
        let Some(connection) = connection else { return };
        let Some(id) = connection.key().map(|key| key.id.clone()) else {
            return;
        };
        let dialect = connection.dialect;
        let sql = sql.to_owned();
        let Some(persist) = &mut self.config.persist else {
            return;
        };
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_secs());
        persist.history.note(
            Entry {
                at,
                connection: id,
                ok,
                sql,
            },
            dialect,
        );
    }

    /// Writes the notes of this frame. A failed write never stops a run.
    pub(super) fn flush_history(&mut self) {
        let Some(persist) = &mut self.config.persist else {
            return;
        };
        let effect = persist
            .history
            .write(|lines| history::append(&persist.store.global, lines));
        let warning = persist.audit_warning();
        self.apply(effect);
        self.flush_profile();
        if let Some(message) = warning {
            self.apply(Some(Effect::Status(message)));
        }
    }

    pub(super) fn open_history(&mut self) {
        let connection = self.active_connection();
        if !self.console_on_screen() {
            return;
        }
        if let Some(reason) = self.history_refusal(connection) {
            self.status = Some(reason.to_owned());
            return;
        }
        let Some(id) = connection.and_then(|item| item.key()) else {
            return;
        };
        let Some(persist) = &self.config.persist else {
            return;
        };
        let entries = history::load(&persist.store.global, &id.id, LOAD_LIMIT);
        if entries.is_empty() {
            self.status = Some(text::NO_HISTORY.to_owned());
            return;
        }
        let rows = entries.into_iter().map(|entry| {
            let time = UNIX_EPOCH + Duration::from_secs(entry.at);
            HistoryRow::new(entry.ok, age(Some(time)), entry.sql)
        });
        self.console_mut().editor.close_suggestions();
        self.modals.history = Some(history_list(rows.collect()));
    }

    pub(super) fn on_history_key(&mut self, key: KeyEvent) {
        let Some(list) = &mut self.modals.history else {
            return;
        };
        let request = list.on_key(key);
        self.on_history_request(request);
    }

    /// Inserts the chosen statement at the cursor. It does not run the statement.
    pub(super) fn on_history_request(&mut self, request: ListRequest) {
        match request {
            ListRequest::None => {}
            ListRequest::Cancel => self.modals.history = None,
            ListRequest::Choose(index) => {
                let list = self.modals.history.take();
                let row = list.as_ref().and_then(|list| list.row(index));
                if let Some(row) = row {
                    self.leave_navigator();
                    self.on_paste(&row.sql);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(sql: &str) -> Entry {
        Entry {
            at: 1,
            connection: "db".to_owned(),
            ok: true,
            sql: sql.to_owned(),
        }
    }

    #[test]
    fn a_repetition_is_noted_once_and_a_failed_write_warns_once() {
        let mut log = HistoryLog::default();
        log.note(entry("SELECT 1"), Dialect::Postgres);
        log.note(entry("SELECT 1"), Dialect::Postgres);
        let mut written = Vec::new();
        assert_eq!(
            log.write(|lines| {
                written = lines.to_vec();
                Ok::<_, String>(())
            }),
            None
        );
        assert_eq!(written.iter().filter(|byte| **byte == b'\n').count(), 1);
        assert_eq!(log.write(|_| Err("never called")), None);
        log.note(entry("SELECT 2"), Dialect::Postgres);
        assert!(matches!(
            log.write(|_| Err("disk full")),
            Some(Effect::Status(_))
        ));
        log.note(entry("SELECT 3"), Dialect::Postgres);
        assert_eq!(log.write(|_| Err("disk full")), None);
    }
}
