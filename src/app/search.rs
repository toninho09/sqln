//! The global search: one list of the tables, columns, objects, saved consoles, and
//! history of every connection. Memory gives the first rows; a blocking task reads the
//! console files and the history and sends them in slices.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use super::App;
use super::effects::Effect;
use crate::catalog::{Columns, RelationRef};
use crate::definition::{Target as Definition, definition_sql};
use crate::exec::ConnectionId;
use crate::grid::{printable, printable_start};
use crate::palette::{Command, Palette, Target};
use crate::store::Root;
use crate::store::history;
use crate::store::scripts::{self, ScriptEntry};
use crate::store::snippets::{self, Snippet};
use crate::ui::kit::measure::fit;
use crate::ui::text;
use crate::wake::Wake;

/// The longest connection name in a row.
const PLACE: usize = 24;
/// The columns that the search lists from memory, so a huge catalog stays cheap.
const COLUMN_ROWS: usize = 50_000;
/// The largest console that the search reads, in bytes.
const CONSOLE_BYTES: usize = 256 * 1024;
/// The entries of the history that the search reads.
const HISTORY_ROWS: usize = 2000;
/// The characters of a statement that the filter reads, and that a row shows.
const HISTORY_WORDS: usize = 2048;
const HISTORY_LINE: usize = 200;
/// The rows in one slice, so a late slice never holds the frame.
const SLICE: usize = 100;

/// One slice of rows that a blocking task read.
struct Slice {
    generation: u64,
    commands: Vec<Command>,
    last: bool,
}

/// The slices of the search in progress, and the count of searches.
pub(super) struct SearchChannel {
    sender: Sender<Slice>,
    receiver: Receiver<Slice>,
    generation: u64,
    /// Set when the reads of the current search must stop: its window closed, or a new
    /// search opened.
    stopped: Arc<AtomicBool>,
}

impl Default for SearchChannel {
    fn default() -> Self {
        let (sender, receiver) = channel();
        Self {
            sender,
            receiver,
            generation: 0,
            stopped: Arc::default(),
        }
    }
}

impl SearchChannel {
    /// Starts a new search. The reads of the search before stop.
    fn begin(&mut self) -> u64 {
        self.stop();
        self.generation += 1;
        self.stopped = Arc::default();
        self.generation
    }

    /// Ends the reads of the current search.
    fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }
}

/// What the blocking task needs, copied from the application.
struct Job {
    generation: u64,
    sender: Sender<Slice>,
    stopped: Arc<AtomicBool>,
    /// Rings the main loop for each slice, so a late slice never waits for a key.
    wake: Wake,
    consoles: Vec<(ScriptEntry, Root, String)>,
    history: Option<Root>,
    /// The folders of the snippets: the project, then the global folder.
    snippets: (Option<Root>, Option<Root>),
    /// The stable ID of each connection, with its handle and its place.
    places: HashMap<String, (ConnectionId, String)>,
}

impl Job {
    fn send(&self, commands: Vec<Command>, last: bool) {
        let _ = self.sender.send(Slice {
            generation: self.generation,
            commands,
            last,
        });
        self.wake.wake();
    }

    /// Returns false when the window of the search closed.
    fn running(&self) -> bool {
        !self.stopped.load(Ordering::Relaxed)
    }

    fn run(self) {
        let mut batch: Vec<Command> =
            snippets::load(self.snippets.0.as_ref(), self.snippets.1.as_ref())
                .iter()
                .map(snippet_row)
                .collect();
        for (entry, root, place) in &self.consoles {
            if !self.running() {
                return;
            }
            batch.push(console_row(entry, root, place));
            if batch.len() >= SLICE {
                self.send(std::mem::take(&mut batch), false);
            }
        }
        if let Some(root) = &self.history {
            for entry in history::load_all(root, HISTORY_ROWS) {
                if !self.running() {
                    return;
                }
                let Some((connection, place)) = self.places.get(&entry.connection) else {
                    continue;
                };
                batch.push(history_row(*connection, place, &entry.sql));
                if batch.len() >= SLICE {
                    self.send(std::mem::take(&mut batch), false);
                }
            }
        }
        self.send(batch, true);
    }
}

fn tagged(mut command: Command, tag: &str) -> Command {
    command.words = if command.words.is_empty() {
        tag.to_owned()
    } else {
        format!("{tag} {}", command.words)
    };
    command
}

/// The row of a saved console, with the start of its text for the filter.
fn console_row(entry: &ScriptEntry, root: &Root, place: &str) -> Command {
    let body = scripts::read_text(root, &entry.meta.id)
        .ok()
        .filter(|(raw, _)| raw.len() <= CONSOLE_BYTES)
        .map(|(raw, _)| scripts::decode(&raw).0)
        .unwrap_or_default();
    Command {
        label: text::go_to_command(text::ROW_CONSOLE, &printable(&entry.meta.name), place),
        target: Target::Console(Box::new(entry.clone())),
        key: None,
        words: format!("@console {body}"),
    }
}

/// The row of a snippet, with its text for the filter.
fn snippet_row(snippet: &Snippet) -> Command {
    let one_line = snippet
        .text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    Command {
        label: text::snippet_row(
            &printable(&snippet.name),
            &printable_start(&snippet.description, HISTORY_LINE),
        ),
        target: Target::Snippet {
            name: snippet.name.clone(),
            text: snippet.text.clone(),
        },
        key: None,
        words: format!(
            "@snippet {}",
            one_line.chars().take(HISTORY_WORDS).collect::<String>()
        ),
    }
}

fn history_row(connection: ConnectionId, place: &str, sql: &str) -> Command {
    let one_line = sql.split_whitespace().collect::<Vec<_>>().join(" ");
    Command {
        label: text::go_to_command(
            text::ROW_HISTORY,
            &printable_start(&one_line, HISTORY_LINE),
            place,
        ),
        target: Target::History {
            connection,
            sql: sql.to_owned(),
        },
        key: None,
        words: format!(
            "@history {}",
            one_line.chars().take(HISTORY_WORDS).collect::<String>()
        ),
    }
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

impl App {
    /// Opens the global search. Memory gives the first rows now.
    pub(super) fn open_search(&mut self) {
        self.console_mut().editor.close_suggestions();
        let generation = self.background.search.begin();
        let mut commands: Vec<Command> = self
            .relation_commands()
            .into_iter()
            .map(|command| tagged(command, "@table"))
            .collect();
        commands.extend(self.column_commands());
        commands.extend(self.object_commands());
        self.modals.palette = Some(Palette::search(commands, generation));
        if !self.start_search_reads(generation)
            && let Some(palette) = &mut self.modals.palette
        {
            palette.add(Vec::new(), true);
        }
    }

    /// Returns a row for each loaded column of the catalogs in memory.
    fn column_commands(&self) -> Vec<Command> {
        let mut commands = Vec::new();
        for connection in &self.workspace.connections {
            let Some(catalog) = connection.catalog() else {
                continue;
            };
            let language = connection.dialect.language();
            let place = fit(&printable(&connection.name), PLACE).0;
            for schema in &catalog.schemas {
                if crate::sql::hidden_schema(language, &schema.name) {
                    continue;
                }
                for relation in &schema.relations {
                    let Columns::Loaded(columns) = &relation.columns else {
                        continue;
                    };
                    for (index, column) in columns.iter().enumerate() {
                        if commands.len() >= COLUMN_ROWS {
                            return commands;
                        }
                        let note = relation.notes.get(index);
                        let label = note.map(|note| printable(&note.label()));
                        let detail = label.as_deref().unwrap_or("");
                        let name = if detail.is_empty() {
                            format!("{}.{}.{column}", schema.name, relation.name)
                        } else {
                            format!("{}.{}.{column} ({detail})", schema.name, relation.name)
                        };
                        commands.push(Command {
                            target: Target::Relation {
                                connection: connection.id,
                                relation: RelationRef {
                                    schema: schema.name.clone(),
                                    relation: relation.name.clone(),
                                },
                                view: relation.kind == crate::catalog::RelationKind::View,
                            },
                            label: text::go_to_command(text::ROW_COLUMN, &printable(&name), &place),
                            key: None,
                            words: format!(
                                "@column {}",
                                note.map_or(String::new(), |note| note.values.join(" "))
                            ),
                        });
                    }
                }
            }
        }
        commands
    }

    /// Returns a row for each routine, sequence, trigger, and type of the catalogs in
    /// memory whose DDL the application can read.
    fn object_commands(&self) -> Vec<Command> {
        let mut commands = Vec::new();
        for connection in &self.workspace.connections {
            let Some(catalog) = connection.catalog() else {
                continue;
            };
            let language = connection.dialect.language();
            let place = fit(&printable(&connection.name), PLACE).0;
            for schema in &catalog.schemas {
                if crate::sql::hidden_schema(language, &schema.name) {
                    continue;
                }
                for object in &schema.objects {
                    let target = Definition::object(&schema.name, object);
                    if definition_sql(connection.dialect, &target).is_none() {
                        continue;
                    }
                    let name = format!("{}.{}", schema.name, object.label);
                    commands.push(Command {
                        target: Target::Definition {
                            connection: connection.id,
                            target: Box::new(target),
                        },
                        label: text::go_to_command(
                            &capitalized(object.kind.name()),
                            &printable(&name),
                            &place,
                        ),
                        key: None,
                        words: "@object".to_owned(),
                    });
                }
            }
        }
        commands
    }

    /// Starts the blocking task that reads the consoles and the history. It returns false
    /// when there is nothing to read, or no way to read it.
    fn start_search_reads(&mut self, generation: u64) -> bool {
        let Some(persist) = &self.config.persist else {
            return false;
        };
        let history = Some(persist.store.global.clone());
        let snippets = (
            persist.store.project.clone(),
            Some(persist.store.global.clone()),
        );
        let mut consoles = Vec::new();
        let mut places = HashMap::new();
        for connection in &self.workspace.connections {
            let Some(key) = connection.key() else {
                continue;
            };
            let place = fit(&printable(&connection.name), PLACE).0;
            for entry in self.consoles_of(connection.id) {
                if let Some(root) = self.persist_root(entry.scope) {
                    consoles.push((entry, root, place.clone()));
                }
            }
            places.insert(key.id.clone(), (connection.id, place));
        }
        let Some(manager) = &self.runtime.manager else {
            return false;
        };
        let job = Job {
            generation,
            sender: self.background.search.sender.clone(),
            stopped: self.background.search.stopped.clone(),
            wake: self.runtime.wake.clone(),
            consoles,
            history,
            snippets,
            places,
        };
        manager.spawn_blocking(move || job.run());
        true
    }

    /// Adds the slices that the task sent. It returns true for a change.
    ///
    /// The reads stop when the window of the search is gone, whoever closed it.
    pub(super) fn poll_search(&mut self) -> bool {
        let open = self.modals.palette.as_ref().and_then(Palette::generation)
            == Some(self.background.search.generation);
        if !open {
            self.background.search.stop();
        }
        let mut changed = false;
        while let Ok(slice) = self.background.search.receiver.try_recv() {
            let Some(palette) = &mut self.modals.palette else {
                continue;
            };
            if palette.generation() == Some(slice.generation) {
                palette.add(slice.commands, slice.last);
                changed = true;
            }
        }
        changed
    }

    /// Opens a statement of the history in a new console. Nothing runs.
    pub(super) fn open_history_text(&mut self, connection: ConnectionId, sql: String) {
        self.apply([Effect::OpenTextConsole {
            connection,
            schema: None,
            text: sql,
        }]);
    }
}
