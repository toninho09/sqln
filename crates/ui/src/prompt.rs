//! The state of the short prompts: a line of text, a new name, and a password. The
//! drawing is in `ui::prompt`.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use sqln_core::cycle::next_choice;

use crate::connector::target::Secret;
use crate::exec::{ConnectionId, ConsoleId};
use crate::grid::printable;
use crate::line_input::LineInput;
use crate::store::config::FolderRef;
use crate::store::scripts::ScriptEntry;
use crate::ui::text;

/// The most characters the request of an AI completion holds.
pub const REQUEST_LIMIT: usize = 1024;

/// A one-line text prompt. Esc cancels, Enter accepts the trimmed text.
pub struct TextPrompt {
    input: LineInput,
    /// The most characters the text holds.
    limit: usize,
}

/// The answer of a text prompt.
pub enum TextAction {
    None,
    Cancel,
    Accept(String),
}

impl Default for TextPrompt {
    fn default() -> Self {
        Self::new(usize::MAX)
    }
}

impl TextPrompt {
    pub fn new(limit: usize) -> Self {
        Self {
            input: LineInput::default(),
            limit,
        }
    }

    /// Replaces the text, with the cursor at its end.
    pub fn set(&mut self, text: &str) {
        self.input.set(text);
    }

    pub fn text(&self) -> &str {
        self.input.text()
    }

    pub(crate) fn cursor(&self) -> usize {
        self.input.cursor()
    }

    /// Puts the cursor before the character `chars`, or at the end.
    pub fn set_cursor(&mut self, chars: usize) {
        let text = self.input.text();
        let byte = text
            .char_indices()
            .nth(chars)
            .map_or(text.len(), |(byte, _)| byte);
        self.input.set_byte_cursor(byte);
    }

    pub fn paste(&mut self, value: &str) {
        self.input.insert(value.lines().next().unwrap_or(""));
        self.truncate();
    }

    pub fn on_key(&mut self, key: KeyEvent) -> TextAction {
        match key.code {
            KeyCode::Esc => TextAction::Cancel,
            KeyCode::Enter => TextAction::Accept(self.input.text().trim().to_owned()),
            _ => {
                self.input.on_key(key);
                self.truncate();
                TextAction::None
            }
        }
    }

    /// Keeps the text within the limit, with the cursor at its end.
    fn truncate(&mut self) {
        let text = self.input.text();
        if text.chars().count() <= self.limit {
            return;
        }
        let kept: String = text.chars().take(self.limit).collect();
        self.input.set(&kept);
    }
}

/// What the new name applies to.
pub enum NameTarget {
    Console(ConsoleId),
    /// A saved console that no tab shows.
    Script(ScriptEntry),
    /// The name of a new folder for a connection.
    NewFolder(ConnectionId),
    /// A folder of the explorer.
    Folder(FolderRef),
    /// A new snippet with this SQL text.
    Snippet(String),
}

pub struct NamePrompt {
    pub target: NameTarget,
    pub note: Option<String>,
    pub(crate) input: TextPrompt,
}

impl NamePrompt {
    pub fn new(target: NameTarget, name: &str) -> Self {
        let mut input = TextPrompt::default();
        input.set(name);
        Self {
            target,
            note: None,
            input,
        }
    }

    pub fn text_input(&mut self) -> &mut TextPrompt {
        &mut self.input
    }

    pub fn paste(&mut self, value: &str) {
        self.input.paste(value);
    }

    pub fn on_key(&mut self, key: KeyEvent) -> TextAction {
        self.input.on_key(key)
    }
}

pub enum PasswordAction {
    None,
    Cancel,
    Submit { password: Secret, save: bool },
}

pub struct PasswordPrompt {
    pub title: String,
    pub destination: String,
    pub save_allowed: bool,
    pub save: bool,
    pub focus: usize,
    /// This computer has no vault, so the save option writes plain text.
    pub plain: bool,
    /// The database refused the last password.
    pub refused: bool,
    pub(crate) input: LineInput,
}

impl PasswordPrompt {
    pub fn new(name: &str, destination: String, save_allowed: bool) -> Self {
        Self {
            title: format!("{} · {}", text::TITLE_PASSWORD, printable(name)),
            destination,
            save_allowed,
            save: false,
            focus: 0,
            plain: false,
            refused: false,
            input: LineInput::default(),
        }
    }

    pub fn paste(&mut self, value: &str) {
        if self.focus == 0 {
            self.input.insert(value.lines().next().unwrap_or(""));
        }
    }

    pub fn on_key(&mut self, mut key: KeyEvent, vim: bool) -> PasswordAction {
        if self.focus != 0 {
            key.code = match key.code {
                KeyCode::Left => KeyCode::BackTab,
                KeyCode::Right => KeyCode::Tab,
                KeyCode::Char('h' | 'k') if vim => KeyCode::BackTab,
                KeyCode::Char('j' | 'l') if vim => KeyCode::Tab,
                code => code,
            };
        }
        match key.code {
            KeyCode::Esc => return PasswordAction::Cancel,
            KeyCode::Tab | KeyCode::Down | KeyCode::BackTab | KeyCode::Up => {
                let fields = if self.save_allowed {
                    &[0, 1, 2, 3][..]
                } else {
                    &[0, 2, 3][..]
                };
                let back = matches!(key.code, KeyCode::BackTab | KeyCode::Up);
                self.focus = next_choice(fields, self.focus, !back);
            }
            KeyCode::Enter if self.focus == 3 => return PasswordAction::Cancel,
            KeyCode::Enter | KeyCode::Char(' ') if self.focus == 1 && self.save_allowed => {
                self.save = !self.save
            }
            KeyCode::Enter => {
                return PasswordAction::Submit {
                    password: Secret::new(self.input.text()),
                    save: self.save && self.save_allowed,
                };
            }
            _ if self.focus == 0 => {
                self.input.on_key(key);
            }
            _ => {}
        }
        PasswordAction::None
    }

    /// Moves the cursor of the password to a character. The mouse uses this.
    pub fn set_cursor(&mut self, chars: usize) {
        self.input.set_cursor(chars);
    }

    pub fn click(&mut self, field: usize) -> PasswordAction {
        self.focus = field;
        if field == 1 || field >= 2 {
            self.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), false)
        } else {
            PasswordAction::None
        }
    }
}
