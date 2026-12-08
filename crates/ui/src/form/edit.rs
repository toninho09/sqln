//! Editing the form: the focus, the choices, the text of a field, paste, and the keys.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use zeroize::Zeroizing;

use super::*;
use crate::connector::target::{HttpAuth, Sasl};
use crate::store::Scope;
use crate::store::config::{ConnectionIcon, CredentialName, ThemeName};
use sqln_core::cycle::{next_choice, next_optional};

impl ConnectionForm {
    /// Puts the focus on a field and opens its section.
    pub fn focus_on(&mut self, field: Field) {
        self.focus = field;
        if field != Field::Sections && field.style() != FieldStyle::Button {
            self.section = field.group();
        }
        self.cursor = self.focused_len();
    }

    /// Opens one section and puts the focus on the sidebar. The mouse uses this.
    pub fn select_section(&mut self, section: Group) {
        self.section = section;
        self.focus = Field::Sections;
    }

    fn move_focus(&mut self, forward: bool) {
        let next = next_choice(&self.stops(), self.focus, forward);
        self.focus_on(next);
    }

    /// `Up` and `Down` open another section from the sidebar, and move the focus elsewhere.
    fn step(&mut self, forward: bool) {
        if self.focus == Field::Sections {
            self.section = next_choice(&self.sections(), self.shown_section(), forward);
        } else {
            self.move_focus(forward);
        }
    }

    /// Changes the value of a choice or a flag.
    pub(super) fn change(&mut self, forward: bool) {
        match self.focus {
            Field::Kind => {
                let order = [
                    Kind::Postgres,
                    Kind::MySql,
                    Kind::Databricks,
                    Kind::ClickHouse,
                    Kind::Sqlite,
                    Kind::Libsql,
                    Kind::Redis,
                    Kind::Mongodb,
                    Kind::Elasticsearch,
                    Kind::Cassandra,
                    Kind::Prometheus,
                    Kind::Loki,
                    Kind::Duckdb,
                    Kind::Kafka,
                ];
                let index = order
                    .iter()
                    .position(|kind| *kind == self.kind)
                    .unwrap_or(0);
                let step = if forward { 1 } else { order.len() - 1 };
                self.kind = order[(index + step) % order.len()];
            }
            Field::Scope => {
                self.scope = if self.scope == Scope::Project {
                    Scope::Global
                } else {
                    Scope::Project
                };
            }
            Field::Entry => self.use_uri = !self.use_uri,
            Field::Credential => {
                self.credential = if self.credential == CredentialName::Vault {
                    CredentialName::Session
                } else {
                    CredentialName::Vault
                };
            }
            Field::Sasl => self.sasl = next_choice(&Sasl::ALL, self.sasl, forward),
            Field::Tls => self.tls = next_choice(&TlsChoice::ALL, self.tls, forward),
            Field::ForeignKeys => {
                let order = [None, Some(true), Some(false)];
                let index = order
                    .iter()
                    .position(|value| *value == self.foreign_keys)
                    .unwrap_or(0);
                let step = if forward { 1 } else { order.len() - 1 };
                self.foreign_keys = order[(index + step) % order.len()];
            }
            Field::ReadOnly => self.read_only = !self.read_only,
            Field::Production => self.production = !self.production,
            Field::Srv => self.srv = !self.srv,
            Field::ElasticAuth => self.api_key = !self.api_key,
            Field::HttpAuth => {
                self.http_auth = next_optional(
                    &[HttpAuth::Basic, HttpAuth::Bearer, HttpAuth::Header],
                    Some(self.http_auth),
                    forward,
                )
                .unwrap_or_default();
            }
            Field::Theme => {
                let mut choices: Vec<ThemeName> = ThemeName::ALL.to_vec();
                choices.extend(self.themes.ids().map(|id| ThemeName::Custom(id.to_owned())));
                self.theme = next_optional(&choices, self.theme.clone(), forward);
            }
            Field::Icon => self.icon = next_optional(&ConnectionIcon::ALL, self.icon, forward),
            _ => {}
        }
    }

    pub(super) fn insert(&mut self, text: &str) {
        let was_bucket = self.focus == Field::File && self.storage_bucket();
        let value = self.texts.entry(self.focus).or_default();
        let byte = value
            .char_indices()
            .nth(self.cursor)
            .map_or(value.len(), |(byte, _)| byte);
        value.insert_str(byte, text);
        self.cursor += text.chars().count();
        self.default_storage_credential(was_bucket);
    }

    fn default_storage_credential(&mut self, was_bucket: bool) {
        if self.focus == Field::File
            && self.editing.is_none()
            && !was_bucket
            && self.storage_bucket()
        {
            self.credential = CredentialName::Vault;
        }
    }

    fn delete_before_cursor(&mut self) {
        if self.cursor == 0 {
            return;
        }
        self.cursor -= 1;
        let cursor = self.cursor;
        if let Some(value) = self.texts.get_mut(&self.focus)
            && let Some((byte, _)) = value.char_indices().nth(cursor)
        {
            value.remove(byte);
        }
    }

    /// Writes the choice of the file browser in the focused field.
    pub fn set_focused_path(&mut self, path: &str) {
        let was_bucket = self.focus == Field::File && self.storage_bucket();
        self.set(self.focus, path.to_owned());
        self.cursor = self.focused_len();
        self.default_storage_credential(was_bucket);
    }

    /// Writes pasted text in a text field. A form field holds one line.
    pub fn on_paste(&mut self, text: &str) {
        if let Some(open) = &mut self.schema_list {
            if !open.loading {
                open.list.paste(text);
            }
            return;
        }
        if self.focus == Field::File && self.kind == Kind::Duckdb {
            // A pasted target, such as `duckdb:https://host/a.csv`, keeps its address only.
            if let Some(rest) = text.strip_prefix("duckdb:") {
                self.insert(rest);
                return;
            }
        }
        if matches!(self.focus.style(), FieldStyle::Text | FieldStyle::Secret) {
            let line = Zeroizing::new(
                text.lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .filter(|c| !c.is_control())
                    .collect::<String>(),
            );
            self.insert(&line);
        }
    }

    pub fn on_key(&mut self, key: KeyEvent, vim: bool) -> FormRequest {
        if self.schema_list.is_some() {
            self.on_schema_list_key(key);
            return FormRequest::None;
        }
        let style = self.focus.style();
        let in_text = matches!(style, FieldStyle::Text | FieldStyle::Secret);
        match key.code {
            KeyCode::Esc => return FormRequest::Cancel,
            KeyCode::Tab => self.move_focus(true),
            KeyCode::BackTab => self.move_focus(false),
            KeyCode::Down => self.step(true),
            KeyCode::Up => self.step(false),
            KeyCode::Enter => return self.on_enter(),
            KeyCode::Char('o')
                if key.modifiers == KeyModifiers::CONTROL && self.focus.opens_window() =>
            {
                return FormRequest::Browse;
            }
            KeyCode::Left if in_text => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right if in_text => self.cursor = (self.cursor + 1).min(self.focused_len()),
            KeyCode::Left if style == FieldStyle::Button => self.move_focus(false),
            KeyCode::Right if style == FieldStyle::Button => self.move_focus(true),
            KeyCode::Left => self.change(false),
            KeyCode::Right => self.change(true),
            KeyCode::Home if in_text => self.cursor = 0,
            KeyCode::End if in_text => self.cursor = self.focused_len(),
            KeyCode::Backspace if in_text => self.delete_before_cursor(),
            KeyCode::Char(c) if in_text && (key.modifiers - KeyModifiers::SHIFT).is_empty() => {
                self.insert(c.encode_utf8(&mut [0; 4]));
            }
            KeyCode::Char(' ') if style == FieldStyle::Flag => self.change(true),
            KeyCode::Char('j') if vim => self.step(true),
            KeyCode::Char('k') if vim => self.step(false),
            KeyCode::Char('h') if vim && style == FieldStyle::Button => self.move_focus(false),
            KeyCode::Char('l') if vim && style == FieldStyle::Button => self.move_focus(true),
            KeyCode::Char('h') if vim => self.change(false),
            KeyCode::Char('l') if vim => self.change(true),
            _ => {}
        }
        FormRequest::None
    }

    /// Activates a button, and it changes a choice or a flag. The mouse uses this.
    pub fn press(&mut self) -> FormRequest {
        match self.focus.style() {
            FieldStyle::Button => self.on_enter(),
            FieldStyle::Choice | FieldStyle::Flag => {
                self.change(true);
                FormRequest::None
            }
            _ => FormRequest::None,
        }
    }

    fn on_enter(&mut self) -> FormRequest {
        match self.focus {
            Field::Test => FormRequest::Test,
            Field::Save => FormRequest::Save,
            Field::Disconnect => FormRequest::Disconnect,
            Field::Cancel => FormRequest::Cancel,
            _ => {
                self.move_focus(true);
                FormRequest::None
            }
        }
    }
}
