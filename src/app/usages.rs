//! Where a table or a column is used: the views, routines, and triggers of the database,
//! the keys of other tables, the saved consoles of the connection, and the snippets.
//! One window collects the rows of three sources as they arrive.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use super::definition::Purpose;
use super::objects::Inspected;
use super::{App, Picker, PickerKind};
use crate::catalog::{Columns, ForeignKey, Object, ObjectKind, RelationKind, RelationRef};
use crate::definition::Target;
use crate::exec::ConnectionId;
use crate::grid::{Row, printable};
use crate::store::scripts::{self, ScriptEntry};
use crate::store::snippets;
use crate::ui::text;
use crate::usage::{Usage, UsageKind, naming_line, read_usages, usage_sql};

/// The largest console that the search reads, in bytes.
const CONSOLE_BYTES: usize = 256 * 1024;

/// What `Enter` on a row of the window opens.
pub(super) enum UsageTarget {
    /// The DDL of a view, a routine, or a trigger.
    Definition(ConnectionId, Target),
    /// The table tab of the table that holds a key.
    Relation(ConnectionId, RelationRef),
    /// A saved console, at a line from 1.
    Console(ScriptEntry, usize),
    /// The text of a snippet, in a new console.
    Snippet(ConnectionId, String),
}

/// The search in progress. A new search replaces it, and a late row of an old search
/// finds another number and goes away.
pub(super) struct UsageSearch {
    number: u64,
    connection: ConnectionId,
    relation: RelationRef,
    column: Option<String>,
    /// The sources that did not end: the database, the files, and the keys.
    database: bool,
    files: Option<Receiver<Vec<(String, UsageTarget)>>>,
    keys: bool,
    /// True when a row arrived, so the end does not report "nothing".
    found: bool,
}

impl App {
    /// Opens the window "Where used" and starts its three sources.
    pub(super) fn start_usages(&mut self, target: Inspected) {
        let Inspected {
            connection,
            relation,
            column,
            ..
        } = target;
        let Some(dialect) = self.dialect_of(connection) else {
            return;
        };
        let number = self
            .background
            .usages
            .as_ref()
            .map_or(1, |old| old.number + 1);
        let name = match &column {
            Some(column) => format!("{}.{}.{column}", relation.schema, relation.relation),
            None => format!("{}.{}", relation.schema, relation.relation),
        };
        self.modals.picker = Some(Picker {
            kind: PickerKind::Usages {
                search: number,
                targets: Vec::new(),
            },
            title: text::usages_title(&printable(&name)),
            items: Vec::new(),
            cursor: 0,
            loading: true,
        });
        let files = self.start_usage_files(connection, &relation, column.as_deref());
        let sql = usage_sql(
            dialect,
            &relation.schema,
            &relation.relation,
            column.as_deref(),
        );
        self.background.usages = Some(UsageSearch {
            number,
            connection,
            relation: relation.clone(),
            column: column.clone(),
            database: sql.is_some(),
            files,
            keys: true,
            found: false,
        });
        if let Some(sql) = sql {
            let read = Target::relation(&relation, RelationKind::Table);
            let before = self.background.definitions.len();
            self.start_catalog_read(connection, read, vec![sql], Purpose::Usages(number));
            // No task could start: the window goes on without the database.
            if self.background.definitions.len() == before {
                self.end_usage_read(number, None);
            }
        }
        self.continue_usages(connection, &relation);
    }

    /// Adds the keys of other tables when the columns of the relation are in the catalog.
    /// Without them, it asks for them, and the arrival calls it again.
    pub(super) fn continue_usages(&mut self, connection: ConnectionId, relation: &RelationRef) {
        let Some(search) = &self.background.usages else {
            return;
        };
        if !search.keys || search.connection != connection || search.relation != *relation {
            return;
        }
        let column = search.column.clone();
        let found = self
            .connection(connection)
            .and_then(|item| item.catalog())
            .and_then(|catalog| catalog.relation(Some(&relation.schema), &relation.relation))
            .map(|(_, found)| (found.columns.clone(), found.referencing.clone()));
        match found {
            Some((Columns::NotLoaded, _)) => {
                let waiting = self
                    .connection(connection)
                    .is_some_and(|item| item.requested_columns.contains(relation));
                if waiting {
                    return;
                }
                self.request_columns(connection, relation.clone());
                let asked = self
                    .connection(connection)
                    .is_some_and(|item| item.requested_columns.contains(relation));
                if asked {
                    return;
                }
                // No read could start: the window ends without the keys.
                self.add_usages(None, Vec::new());
            }
            Some((Columns::Loaded(_), referencing)) => {
                let rows = key_rows(connection, relation, &referencing, column.as_deref());
                self.add_usages(None, rows);
            }
            None => self.add_usages(None, Vec::new()),
        }
        if let Some(search) = &mut self.background.usages {
            search.keys = false;
        }
        self.end_usages_if_done();
    }

    /// Ends the keys source after a failed columns read of the relation, so that the
    /// arrival does not ask for the same columns again.
    pub(super) fn stop_usage_keys(&mut self, connection: ConnectionId, relation: &RelationRef) {
        let Some(search) = &mut self.background.usages else {
            return;
        };
        if search.connection != connection || search.relation != *relation {
            return;
        }
        search.keys = false;
        self.end_usages_if_done();
    }

    /// Adds the rows of the database read of search `number`. `None` is a failed read.
    pub(super) fn end_usage_read(&mut self, number: u64, rows: Option<&[Row]>) {
        let Some(search) = &mut self.background.usages else {
            return;
        };
        if search.number != number {
            return;
        }
        search.database = false;
        let (connection, relation) = (search.connection, search.relation.clone());
        let usages = rows.map_or_else(Vec::new, |rows| {
            read_usages(rows, &relation.schema, &relation.relation)
        });
        let rows = usages
            .into_iter()
            .map(|usage| self.usage_row(connection, usage))
            .collect();
        self.add_usages(Some(number), rows);
        self.end_usages_if_done();
    }

    /// Adds the rows of the files when they arrive. It returns true for a change.
    pub(super) fn poll_usages(&mut self) -> bool {
        let Some(search) = &mut self.background.usages else {
            return false;
        };
        let Some(receiver) = &search.files else {
            return false;
        };
        // A task that stops before it sends ends the source without rows.
        let rows = match receiver.try_recv() {
            Ok(rows) => rows,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Vec::new(),
        };
        search.files = None;
        let number = search.number;
        self.add_usages(Some(number), rows);
        self.end_usages_if_done();
        true
    }

    /// Opens the row of the window that `Enter` chose.
    pub(super) fn open_usage(&mut self, target: UsageTarget) {
        match target {
            UsageTarget::Definition(connection, target) => {
                self.start_definition(connection, target);
            }
            UsageTarget::Relation(connection, relation) => {
                self.open_relation(connection, relation, false, None);
            }
            UsageTarget::Console(entry, line) => {
                self.open_script(&entry);
                let editor = &mut self.console_mut().editor;
                editor.set_cursor(edtui::Index2::new(line.saturating_sub(1), 0));
            }
            UsageTarget::Snippet(connection, text) => {
                self.open_text_console(connection, None, &text);
            }
        }
    }

    /// Reads the saved consoles of the connection and the snippets in a blocking task.
    fn start_usage_files(
        &self,
        connection: ConnectionId,
        relation: &RelationRef,
        column: Option<&str>,
    ) -> Option<Receiver<Vec<(String, UsageTarget)>>> {
        let persist = self.config.persist.as_ref()?;
        let manager = self.runtime.manager.as_ref()?;
        let consoles: Vec<_> = self
            .consoles_of(connection)
            .into_iter()
            .filter_map(|entry| Some((self.persist_root(entry.scope)?, entry)))
            .collect();
        let roots = (
            persist.store.project.clone(),
            Some(persist.store.global.clone()),
        );
        let (relation, column) = (relation.relation.clone(), column.map(str::to_owned));
        let (sender, receiver) = channel();
        let wake = self.runtime.wake.clone();
        manager.spawn_blocking(move || {
            let mut rows = Vec::new();
            for (root, entry) in consoles {
                let Ok((raw, _)) = scripts::read_text(&root, &entry.meta.id) else {
                    continue;
                };
                if raw.len() > CONSOLE_BYTES {
                    continue;
                }
                let body = scripts::decode(&raw).0;
                if let Some(line) = naming_line(&body, &relation, column.as_deref()) {
                    let name = text::usage_line(&printable(&entry.meta.name), line);
                    let label = text::usage_row(text::USAGE_KIND_CONSOLE, &name, false);
                    rows.push((label, UsageTarget::Console(entry, line)));
                }
            }
            for snippet in snippets::load(roots.0.as_ref(), roots.1.as_ref()) {
                if naming_line(&snippet.text, &relation, column.as_deref()).is_some() {
                    let label =
                        text::usage_row(text::USAGE_KIND_SNIPPET, &printable(&snippet.name), false);
                    rows.push((label, UsageTarget::Snippet(connection, snippet.text)));
                }
            }
            let _ = sender.send(rows);
            wake.wake();
        });
        Some(receiver)
    }

    /// The row and the target of a view, a routine, or a trigger. A routine or a trigger
    /// takes its object from the catalog, so its DDL reads the right overload.
    fn usage_row(&self, connection: ConnectionId, usage: Usage) -> (String, UsageTarget) {
        let name = format!("{}.{}", usage.schema, usage.name);
        let (kind, label) = match usage.kind {
            UsageKind::View => (None, text::USAGE_KIND_VIEW),
            UsageKind::Routine => (Some(ObjectKind::Function), text::USAGE_KIND_ROUTINE),
            UsageKind::Trigger => (Some(ObjectKind::Trigger), text::USAGE_KIND_TRIGGER),
        };
        let row = text::usage_row(label, &printable(&name), usage.text_match);
        let relation = RelationRef {
            schema: usage.schema.clone(),
            relation: usage.name.clone(),
        };
        let Some(kind) = kind else {
            let target = Target::relation(&relation, RelationKind::View);
            return (row, UsageTarget::Definition(connection, target));
        };
        let object = self
            .connection(connection)
            .and_then(|item| item.catalog())
            .and_then(|catalog| catalog.schema(&usage.schema))
            .and_then(|schema| {
                schema.objects.iter().find(|object| {
                    object.name == usage.name
                        && (object.kind == kind
                            || kind == ObjectKind::Function && object.kind == ObjectKind::Procedure)
                })
            })
            .cloned()
            .unwrap_or_else(|| Object::new(usage.name.clone(), kind, String::new()));
        let target = Target::object(&usage.schema, &object);
        (row, UsageTarget::Definition(connection, target))
    }

    /// Adds rows to the open window of the search. `number` is `None` for the current
    /// search. A closed window or another search drops the rows.
    fn add_usages(&mut self, number: Option<u64>, rows: Vec<(String, UsageTarget)>) {
        let Some(search) = &mut self.background.usages else {
            return;
        };
        if number.is_some_and(|number| number != search.number) {
            return;
        }
        search.found |= !rows.is_empty();
        let current = search.number;
        if let Some(Picker {
            kind: PickerKind::Usages { search, targets },
            items,
            ..
        }) = &mut self.modals.picker
            && *search == current
        {
            for (label, target) in rows {
                items.push(label);
                targets.push(target);
            }
        }
    }

    /// Ends the search when its three sources ended. Without a row, the window closes and
    /// the status line tells it.
    fn end_usages_if_done(&mut self) {
        let Some(search) = &self.background.usages else {
            return;
        };
        if search.database || search.files.is_some() || search.keys {
            return;
        }
        let Some(search) = self.background.usages.take() else {
            return;
        };
        let open = matches!(
            &self.modals.picker,
            Some(Picker { kind: PickerKind::Usages { search: number, .. }, .. })
                if *number == search.number
        );
        if !open {
            return;
        }
        if search.found {
            if let Some(picker) = &mut self.modals.picker {
                picker.loading = false;
            }
            return;
        }
        self.modals.picker = None;
        let name = match &search.column {
            Some(column) => format!("{}.{column}", search.relation.relation),
            None => search.relation.relation.clone(),
        };
        self.status = Some(text::usages_none(&printable(&name)));
    }
}

/// The rows of the keys of other tables that reach the relation, or the column.
fn key_rows(
    connection: ConnectionId,
    relation: &RelationRef,
    referencing: &[ForeignKey],
    column: Option<&str>,
) -> Vec<(String, UsageTarget)> {
    referencing
        .iter()
        .filter(|key| column.is_none_or(|column| key.columns.iter().any(|name| name == column)))
        .map(|key| {
            let source = format!("{}.{}", key.target.schema, key.target.relation);
            let name = text::usage_key(
                &printable(&source),
                &printable(&key.target_columns.join(", ")),
                &printable(&relation.relation),
                &printable(&key.columns.join(", ")),
            );
            let label = text::usage_row(text::USAGE_KIND_KEY, &name, false);
            (label, UsageTarget::Relation(connection, key.target.clone()))
        })
        .collect()
}
