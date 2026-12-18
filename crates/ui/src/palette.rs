//! The command palette: the actions of the application, the settings, the relations, the
//! saved consoles, and the help pages, with a filter.

use crossterm::event::KeyEvent;

use crate::catalog::RelationRef;
use crate::definition;
use crate::exec::ConnectionId;
use crate::filter_list::{FilterList, ListRequest};
use crate::form;
use crate::input::Action;
use crate::line_input::LineInput;
use crate::settings;
use crate::store::scripts::ScriptEntry;
use crate::ui::text;

/// What a row of the palette opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Action(Action),
    /// A page of the help, as an index of its sidebar.
    Help(usize),
    /// A field of the connection form.
    ConnectionField(ConnectionId, form::Field),
    /// A field of the settings dialog.
    Setting(settings::Field),
    /// The tab of a relation of a catalog.
    Relation {
        connection: ConnectionId,
        relation: RelationRef,
        view: bool,
    },
    /// A saved console.
    Console(Box<ScriptEntry>),
    /// A statement of the history. The search opens it in a new console.
    History {
        connection: ConnectionId,
        sql: String,
    },
    /// An object of a schema that is not a relation. The search reads its DDL.
    Definition {
        connection: ConnectionId,
        target: Box<definition::Target>,
    },
    /// A saved SQL text. The search inserts it at the cursor of a console.
    Snippet {
        name: String,
        text: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub target: Target,
    pub label: String,
    /// The key of the action. An action without a key stays in the list.
    pub key: Option<String>,
    /// More words for the filter, which the list does not show.
    pub words: String,
}

/// What a key asks from the application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaletteRequest {
    None,
    Cancel,
    Run(Action),
    /// Opens the help on a page.
    Help(usize),
    /// Opens the connection form with the focus on the field.
    ConnectionField(ConnectionId, form::Field),
    /// Opens the settings dialog with the focus on the field.
    Setting(settings::Field),
    /// Opens the tab of a relation, or it selects the tab that shows it.
    Relation {
        connection: ConnectionId,
        relation: RelationRef,
        view: bool,
    },
    /// Opens a saved console, or it selects the tab that shows it.
    Console(Box<ScriptEntry>),
    /// Opens a new console with a statement of the history. Nothing runs.
    History {
        connection: ConnectionId,
        sql: String,
    },
    /// Reads the DDL of an object and opens it in a new console.
    Definition {
        connection: ConnectionId,
        target: Box<definition::Target>,
    },
    /// Inserts a saved SQL text at the cursor of a console. Nothing runs.
    Snippet {
        name: String,
        text: String,
    },
}

#[derive(Clone, Debug)]
pub struct Palette {
    list: FilterList<Command>,
    /// The state of the global search. The command palette has none.
    search: Option<Search>,
}

/// The state of the global search, which reads files after it opens.
#[derive(Clone, Copy, Debug)]
struct Search {
    /// True until the last slice of the files arrives.
    indexing: bool,
    /// Tells a late slice of an older search from the slice of this one.
    generation: u64,
}

/// A word of the filter can be in the label, in the key, or in the other words.
fn filter_text(command: &Command) -> String {
    format!(
        "{} {} {}",
        command.label,
        command.key.as_deref().unwrap_or(""),
        command.words
    )
}

impl Command {
    /// Returns the row of an action. The filter also finds its name and aliases.
    pub fn action(action: Action, label: String, key: Option<String>) -> Self {
        Self {
            target: Target::Action(action),
            label,
            key,
            words: format!("{} {}", action.name(), text::command_aliases(action)),
        }
    }
}

impl Palette {
    pub fn new(commands: Vec<Command>) -> Self {
        Self {
            list: FilterList::ranked(commands, filter_text),
            search: None,
        }
    }

    /// Opens the global search with the rows that memory holds. The files arrive later.
    pub fn search(commands: Vec<Command>, generation: u64) -> Self {
        Self {
            search: Some(Search {
                indexing: true,
                generation,
            }),
            ..Self::new(commands)
        }
    }

    /// Returns true for the global search.
    pub fn is_search(&self) -> bool {
        self.search.is_some()
    }

    /// Returns true while the search waits for the files.
    pub fn indexing(&self) -> bool {
        self.search.is_some_and(|search| search.indexing)
    }

    /// Returns the search of this window, so a late slice can be compared.
    pub fn generation(&self) -> Option<u64> {
        self.search.map(|search| search.generation)
    }

    /// Adds the rows of a slice of the files. `last` ends the wait.
    pub fn add(&mut self, commands: Vec<Command>, last: bool) {
        self.list.extend(commands, filter_text);
        if let Some(search) = &mut self.search {
            search.indexing &= !last;
        }
    }

    pub fn list(&self) -> &FilterList<Command> {
        &self.list
    }

    pub fn input(&self) -> &LineInput {
        self.list.input()
    }

    pub fn set_input_cursor(&mut self, chars: usize) {
        self.list.set_input_cursor(chars);
    }

    pub fn cursor(&self) -> usize {
        self.list.cursor()
    }

    /// Lists the commands that the filter keeps.
    pub fn shown(&self) -> impl ExactSizeIterator<Item = &Command> {
        self.list.shown()
    }

    pub fn paste(&mut self, text: &str) {
        self.list.paste(text);
    }

    pub fn move_by(&mut self, rows: isize) {
        self.list.move_by(rows);
    }

    /// Returns the request for a row of the list.
    pub fn choose(&mut self, index: usize) -> PaletteRequest {
        match self.list.row(index).map(|command| command.target.clone()) {
            Some(Target::Action(action)) => PaletteRequest::Run(action),
            Some(Target::Help(page)) => PaletteRequest::Help(page),
            Some(Target::ConnectionField(id, field)) => PaletteRequest::ConnectionField(id, field),
            Some(Target::Setting(field)) => PaletteRequest::Setting(field),
            Some(Target::Relation {
                connection,
                relation,
                view,
            }) => PaletteRequest::Relation {
                connection,
                relation,
                view,
            },
            Some(Target::Console(script)) => PaletteRequest::Console(script),
            Some(Target::History { connection, sql }) => {
                PaletteRequest::History { connection, sql }
            }
            Some(Target::Definition { connection, target }) => {
                PaletteRequest::Definition { connection, target }
            }
            Some(Target::Snippet { name, text }) => PaletteRequest::Snippet { name, text },
            None => PaletteRequest::None,
        }
    }

    pub fn on_key(&mut self, key: KeyEvent) -> PaletteRequest {
        match self.list.on_key(key) {
            ListRequest::None => PaletteRequest::None,
            ListRequest::Cancel => PaletteRequest::Cancel,
            ListRequest::Choose(index) => self.choose(index),
        }
    }
}
