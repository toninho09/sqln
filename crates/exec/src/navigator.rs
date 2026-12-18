//! The tree of connections, consoles, schemas, relations, columns, and the groups of the
//! other objects of a schema.
//!
//! The rows hold positions in the catalog, so a read of the tree copies no name.
//! The cursor holds names, so it stays on its item when the catalog changes.
//! A connection keeps its console rows, so a read of the tree does not read the disk.

use std::collections::{HashMap, HashSet};

use crossterm::event::KeyEvent;

use crate::arrange::{self, Item};
use crate::catalog::{Columns, Group, Object, RelationKind, RelationRef, Schema};
use crate::connection::{CatalogState, Connection};
use crate::dialect::features;
use crate::exec::ConnectionId;
use crate::filter_list::{holds_words, words_of};
use crate::line_input::{Edit, LineInput};
use crate::sql::hidden_schema;
use crate::store::config::FolderRef;
use crate::text;

pub const DEFAULT_WIDTH: u16 = 24;
pub const MIN_WIDTH: u16 = 12;
/// The console keeps this width when the navigator grows.
pub const MIN_MAIN_WIDTH: u16 = 40;
const PAGE_ROWS: isize = 20;
/// A long list shows this many items, and its last row shows this many more.
pub const LIST_STEP: usize = 50;
/// A prefix folder needs this many relations.
pub const PREFIX_MIN: usize = 10;

mod filter;
mod row;

use filter::{TreeFilter, filtered_rows, is_match, push_groups, row_kind};
use row::Key;
use row::prefix_separator;
pub use row::{Row, RowKind, RowNote, name_prefix};

/// The open items of one connection. A key of `schemas` is an open schema, and its
/// value holds the open relations of that schema. `groups` holds the open groups of each
/// schema, and `prefixes` the open prefix folders. `shown` holds, for each schema, the
/// count of the items that its long lists show.
#[derive(Debug, Default)]
struct Expansion {
    open: bool,
    consoles: bool,
    schemas: HashMap<String, HashSet<String>>,
    groups: HashMap<String, HashSet<Group>>,
    prefixes: HashMap<String, HashSet<String>>,
    shown: HashMap<String, Shown>,
}

/// One long list of a schema.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum ListKey {
    Relations,
    Prefix(String),
    Group(Group),
}

/// The count of the items that each long list of a schema shows. A list without an entry
/// shows `LIST_STEP` items.
type Shown = HashMap<ListKey, usize>;

/// Returns the count of the items that a list shows. `None` shows all the items.
fn shown_count(shown: Option<&Shown>, list: &ListKey, all: bool) -> usize {
    if all {
        return usize::MAX;
    }
    shown
        .and_then(|shown| shown.get(list))
        .copied()
        .unwrap_or(LIST_STEP)
}

/// Returns the list of a row in a list.
fn list_key(row: &Row, connections: &[Connection]) -> ListKey {
    match (row.group(), row.prefix(connections)) {
        (Some(group), _) => ListKey::Group(group),
        (None, Some(prefix)) if row.kind != RowKind::Prefix => ListKey::Prefix(prefix.to_owned()),
        _ => ListKey::Relations,
    }
}

/// Adds the first `shown` items of a list of `count` items. When items stay, it adds the
/// row `more` with their count, and returns the counts for `Row::cut` of the parent.
fn push_cut<T>(
    rows: &mut Vec<Row>,
    count: usize,
    shown: usize,
    more: Row,
    items: impl Iterator<Item = T>,
    mut push: impl FnMut(&mut Vec<Row>, T),
) -> Option<(usize, usize)> {
    for item in items.take(shown) {
        push(rows, item);
    }
    (count > shown).then(|| {
        rows.push(Row {
            column: count - shown,
            ..more
        });
        (shown, count)
    })
}

/// Returns the note of a row whose list is cut.
fn shown_note(row: &Row) -> Option<RowNote> {
    row.cut
        .map(|(shown, total)| RowNote::Shown { shown, total })
}

/// Returns the prefix folders of a schema: each prefix with `PREFIX_MIN` relations or
/// more, with the positions of its relations, in the order of its first relation.
fn prefix_folders(schema: &Schema, separator: char) -> Vec<(&str, Vec<usize>)> {
    let mut folders: Vec<(&str, Vec<usize>)> = Vec::new();
    let mut places: HashMap<&str, usize> = HashMap::new();
    for (relation, item) in schema.relations.iter().enumerate() {
        let Some(prefix) = name_prefix(&item.name, separator) else {
            continue;
        };
        let place = *places.entry(prefix).or_insert_with(|| {
            folders.push((prefix, Vec::new()));
            folders.len() - 1
        });
        folders[place].1.push(relation);
    }
    folders.retain(|(_, members)| members.len() >= PREFIX_MIN);
    folders
}

#[derive(Debug)]
pub struct Navigator {
    pub width: u16,
    pub collapsed: bool,
    /// The first visible row.
    pub top: usize,
    /// The row under the pointer while the mouse moves an item.
    pub drop_target: Option<usize>,
    /// The text of the row below the tree while the pointer is there in a move.
    pub drop_end: Option<&'static str>,
    cursor: Key,
    expansion: HashMap<ConnectionId, Expansion>,
    /// The folders that the user closed. The other folders are open.
    closed_folders: HashSet<FolderRef>,
    filter: Option<TreeFilter>,
}

impl Default for Navigator {
    fn default() -> Self {
        Self {
            width: DEFAULT_WIDTH,
            collapsed: false,
            top: 0,
            drop_target: None,
            drop_end: None,
            cursor: Key::default(),
            expansion: HashMap::new(),
            closed_folders: HashSet::new(),
            filter: None,
        }
    }
}

pub fn is_relation(row: &Row) -> bool {
    matches!(row.kind, RowKind::Table | RowKind::View)
}

impl Navigator {
    pub fn select_connection(&mut self, connection: ConnectionId) {
        self.cursor = Key {
            connection,
            ..Key::default()
        };
    }

    /// Puts the cursor on a folder. `first` is a connection of the folder, for the case
    /// where the folder is gone.
    pub fn select_folder(&mut self, folder: FolderRef, first: ConnectionId) {
        self.cursor = Key {
            connection: first,
            folder: Some(folder),
            ..Key::default()
        };
    }

    /// Returns the closed folders that still exist, in a fixed order.
    pub fn closed_folders(&self, connections: &[Connection]) -> Vec<FolderRef> {
        arrange::top_items(connections)
            .into_iter()
            .filter_map(|item| match item {
                Item::Folder { folder, .. } if self.closed_folders.contains(&folder) => {
                    Some(folder)
                }
                _ => None,
            })
            .collect()
    }

    pub fn set_closed_folders(&mut self, folders: impl IntoIterator<Item = FolderRef>) {
        self.closed_folders = folders.into_iter().collect();
    }

    /// Keeps a closed folder closed after a new name.
    pub fn rename_folder(&mut self, old: &FolderRef, new: &FolderRef) {
        if self.closed_folders.remove(old) {
            self.closed_folders.insert(new.clone());
        }
        if self.cursor.folder.as_ref() == Some(old) {
            self.cursor.folder = Some(new.clone());
        }
    }

    /// Lists the visible rows.
    pub fn rows(&self, connections: &[Connection]) -> Vec<Row> {
        self.list_rows(connections, false)
    }

    /// Lists the rows. With `all`, the long lists show all their items.
    fn list_rows(&self, connections: &[Connection], all: bool) -> Vec<Row> {
        if let Some(words) = self.filter_words() {
            let shown = |connection: usize, schema: &str, list: &ListKey| {
                let shown = self.filter.as_ref().and_then(|filter| {
                    filter
                        .shown
                        .get(&(connections[connection].id, schema.to_owned()))
                });
                shown_count(shown, list, all)
            };
            return filtered_rows(connections, &words, shown);
        }
        let mut rows = Vec::with_capacity(connections.len());
        for item in arrange::top_items(connections) {
            match item {
                Item::Connection(connection) => {
                    self.push_connection(&mut rows, connections, connection, false, all);
                }
                Item::Folder { folder, members } => {
                    rows.push(Row {
                        kind: RowKind::Folder,
                        connection: members[0],
                        schema: 0,
                        relation: 0,
                        column: 0,
                        in_folder: false,
                        in_prefix: false,
                        cut: None,
                    });
                    if !self.closed_folders.contains(&folder) {
                        for connection in members {
                            self.push_connection(&mut rows, connections, connection, true, all);
                        }
                    }
                }
            }
        }
        rows
    }

    /// Adds the rows of one connection and of its open items.
    fn push_connection(
        &self,
        rows: &mut Vec<Row>,
        connections: &[Connection],
        connection: usize,
        in_folder: bool,
        all: bool,
    ) {
        let item = &connections[connection];
        let row = Row {
            kind: RowKind::Connection,
            connection,
            schema: 0,
            relation: 0,
            column: 0,
            in_folder,
            in_prefix: false,
            cut: None,
        };
        rows.push(row);
        let Some(open) = self.expansion.get(&item.id).filter(|open| open.open) else {
            return;
        };
        if !item.consoles.is_empty() {
            rows.push(Row {
                kind: RowKind::Consoles,
                ..row
            });
        }
        if open.consoles {
            rows.extend((0..item.consoles.len()).map(|relation| Row {
                kind: RowKind::Console,
                relation,
                ..row
            }));
        }
        let Some(catalog) = &item.catalog() else {
            return;
        };
        for (schema, schema_item) in catalog.schemas.iter().enumerate() {
            if hidden_schema(item.dialect.language(), &schema_item.name) {
                continue;
            }
            let schema_index = rows.len();
            rows.push(Row {
                kind: RowKind::Schema,
                schema,
                ..row
            });
            let Some(relations) = open.schemas.get(&schema_item.name) else {
                continue;
            };
            let shown = open.shown.get(&schema_item.name);
            let parent = Row { schema, ..row };
            let push_relation = |rows: &mut Vec<Row>, relation: usize, in_prefix: bool| {
                let relation_item = &schema_item.relations[relation];
                let relation_row = Row {
                    kind: row_kind(relation_item.kind),
                    relation,
                    in_prefix,
                    ..parent
                };
                rows.push(relation_row);
                if relations.contains(&relation_item.name)
                    && let Columns::Loaded(columns) = &relation_item.columns
                {
                    rows.extend((0..columns.len()).map(|column| Row {
                        kind: RowKind::Column,
                        column,
                        ..relation_row
                    }));
                }
            };
            let more = Row {
                kind: RowKind::More(None),
                ..parent
            };
            let count = schema_item.relations.len();
            let relations_shown = shown_count(shown, &ListKey::Relations, all);
            let separator = prefix_separator(item, &schema_item.name);
            let folders =
                separator.map_or_else(Vec::new, |separator| prefix_folders(schema_item, separator));
            if folders.is_empty() {
                rows[schema_index].cut = push_cut(
                    rows,
                    count,
                    relations_shown,
                    more,
                    0..count,
                    |rows, relation| {
                        push_relation(rows, relation, false);
                    },
                );
            } else {
                let open_prefixes = open.prefixes.get(&schema_item.name);
                for (prefix, members) in &folders {
                    let prefix_index = rows.len();
                    rows.push(Row {
                        kind: RowKind::Prefix,
                        relation: members[0],
                        column: members.len(),
                        ..parent
                    });
                    if !open_prefixes.is_some_and(|open| open.contains(*prefix)) {
                        continue;
                    }
                    let list = ListKey::Prefix((*prefix).to_owned());
                    let more = Row {
                        relation: members[0],
                        in_prefix: true,
                        ..more
                    };
                    let members_shown = shown_count(shown, &list, all);
                    let items = members.iter().copied();
                    rows[prefix_index].cut = push_cut(
                        rows,
                        members.len(),
                        members_shown,
                        more,
                        items,
                        |rows, relation| {
                            push_relation(rows, relation, true);
                        },
                    );
                }
                let in_folder = |relation: &usize| {
                    separator
                        .and_then(|separator| {
                            name_prefix(&schema_item.relations[*relation].name, separator)
                        })
                        .is_some_and(|prefix| folders.iter().any(|(name, _)| *name == prefix))
                };
                let rest: Vec<usize> = (0..count).filter(|relation| !in_folder(relation)).collect();
                rows[schema_index].cut = push_cut(
                    rows,
                    rest.len(),
                    relations_shown,
                    more,
                    rest.into_iter(),
                    |rows, relation| {
                        push_relation(rows, relation, false);
                    },
                );
            }
            let groups = open.groups.get(&schema_item.name);
            let open_group = |group| groups.is_some_and(|groups| groups.contains(&group));
            let group_shown = |group| shown_count(shown, &ListKey::Group(group), all);
            push_groups(rows, parent, schema_item, open_group, |_| true, group_shown);
        }
    }

    /// Returns the position of the cursor. A removed item gives its closest parent.
    pub fn cursor_index(&self, rows: &[Row], connections: &[Connection]) -> usize {
        if let Some(folder) = &self.cursor.folder
            && let Some(index) = rows
                .iter()
                .position(|row| row.folder(connections).as_ref() == Some(folder))
        {
            return index;
        }
        let mut best = (0, 0);
        // A connection in a closed folder gives its folder.
        let mut folder_row = None;
        for (index, row) in rows.iter().enumerate() {
            if connections[row.connection].id != self.cursor.connection {
                if row.kind == RowKind::Folder && folder_row.is_none() {
                    let holds = connections.iter().any(|item| {
                        item.id == self.cursor.connection
                            && arrange::folder_of(item) == row.folder(connections)
                    });
                    folder_row = holds.then_some(index);
                }
                continue;
            }
            if row.kind == RowKind::Folder {
                folder_row = Some(index);
                continue;
            }
            let levels = self.cursor.matching_levels(row, connections);
            if levels == row.depth() + 1 && row.depth() == self.cursor.depth() {
                return index;
            }
            if levels > best.0 {
                best = (levels, index);
            }
        }
        if best.0 == 0 {
            return folder_row.unwrap_or(0);
        }
        best.1
    }

    pub fn current(&self, connections: &[Connection]) -> Option<Row> {
        let rows = self.rows(connections);
        rows.get(self.cursor_index(&rows, connections)).copied()
    }

    pub fn move_by(&mut self, rows: isize, connections: &[Connection]) {
        let list = self.rows(connections);
        if list.is_empty() {
            return;
        }
        let index = self.cursor_index(&list, connections);
        let target = index.saturating_add_signed(rows).min(list.len() - 1);
        self.cursor = list[target].key(connections);
    }

    pub fn page(&mut self, forward: bool, connections: &[Connection]) {
        self.move_by(if forward { PAGE_ROWS } else { -PAGE_ROWS }, connections);
    }

    pub fn select_index(&mut self, index: usize, connections: &[Connection]) {
        if let Some(row) = self.rows(connections).get(index) {
            self.cursor = row.key(connections);
        }
    }

    /// Returns the words of the filter. An empty field filters nothing.
    fn filter_words(&self) -> Option<Vec<String>> {
        let words = words_of(self.filter.as_ref()?.input.text());
        (!words.is_empty()).then_some(words)
    }

    /// Returns true when the tree lists only the relations that match.
    pub fn is_filtered(&self) -> bool {
        self.filter
            .as_ref()
            .is_some_and(|filter| !filter.input.text().trim().is_empty())
    }

    /// Returns true while the keys write in the field of the filter.
    pub fn filter_is_editing(&self) -> bool {
        self.filter.as_ref().is_some_and(|filter| filter.editing)
    }

    pub fn filter_input(&self) -> Option<&LineInput> {
        self.filter.as_ref().map(|filter| &filter.input)
    }

    /// Puts the keys in the field of the filter.
    pub fn open_filter(&mut self) {
        match &mut self.filter {
            Some(filter) => filter.editing = true,
            None => {
                self.filter = Some(TreeFilter {
                    input: LineInput::default(),
                    editing: true,
                    before: self.cursor.clone(),
                    shown: HashMap::new(),
                });
            }
        }
    }

    /// Moves the cursor to the first match. An empty field returns to the first cursor.
    fn after_filter_change(&mut self, connections: &[Connection]) {
        self.top = 0;
        if let Some(filter) = &mut self.filter {
            filter.shown.clear();
        }
        if self.is_filtered() {
            let rows = self.rows(connections);
            if let Some(row) = rows.iter().find(|row| is_match(row)) {
                self.cursor = row.key(connections);
            }
        } else if let Some(filter) = &self.filter {
            self.cursor = filter.before.clone();
        }
    }

    /// Applies an editing key to the field of the filter.
    pub fn on_filter_key(&mut self, key: KeyEvent, connections: &[Connection]) {
        let Some(filter) = &mut self.filter else {
            return;
        };
        if !matches!(filter.input.on_key(key), Edit::None | Edit::Moved) {
            self.after_filter_change(connections);
        }
    }

    pub fn paste_in_filter(&mut self, text: &str, connections: &[Connection]) {
        if let Some(filter) = &mut self.filter {
            filter.input.insert(text.lines().next().unwrap_or(""));
            self.after_filter_change(connections);
        }
    }

    /// Moves the cursor between the relations and the objects of the filtered tree.
    pub fn step_relation(&mut self, forward: bool, connections: &[Connection]) {
        let rows = self.rows(connections);
        if rows.is_empty() {
            return;
        }
        let index = self.cursor_index(&rows, connections);
        let next = if forward {
            rows[index + 1..].iter().find(|row| is_match(row))
        } else {
            rows[..index].iter().rev().find(|row| is_match(row))
        };
        if let Some(row) = next {
            self.cursor = row.key(connections);
        }
    }

    /// Sends the keys to the tree. A field without text closes.
    pub fn leave_filter_field(&mut self) {
        if !self.is_filtered() {
            self.cancel_filter();
        } else if let Some(filter) = &mut self.filter {
            filter.editing = false;
        }
    }

    /// Closes the filter, and the cursor returns to its first row.
    pub fn cancel_filter(&mut self) {
        if let Some(filter) = self.filter.take() {
            self.cursor = filter.before;
            self.top = 0;
        }
    }

    /// Closes the filter. The cursor stays, so the parents of its row open.
    pub fn clear_filter(&mut self, connections: &[Connection]) {
        let row = self.current(connections);
        if self.filter.take().is_none() {
            return;
        }
        self.top = 0;
        if let Some(folder) = row.and_then(|row| arrange::folder_of(&connections[row.connection])) {
            self.closed_folders.remove(&folder);
        }
        if let Some(row) = row
            && let Some(schema) = row.catalog_schema(connections)
        {
            let open = self
                .expansion
                .entry(connections[row.connection].id)
                .or_default();
            open.open = true;
            open.schemas.entry(schema.name.clone()).or_default();
            if let RowKind::Object(group) = row.kind {
                open.groups
                    .entry(schema.name.clone())
                    .or_default()
                    .insert(group);
            }
            let item = &connections[row.connection];
            if let Some(separator) = prefix_separator(item, &schema.name)
                && let Some(relation) = row.relation_ref(connections)
                && let Some(prefix) = name_prefix(&relation.relation, separator)
            {
                open.prefixes
                    .entry(schema.name.clone())
                    .or_default()
                    .insert(prefix.to_owned());
            }
            self.reveal(&row, connections);
        }
    }

    /// Puts the cursor on the item of a row, and shows enough items of its long list.
    /// The row can come from the filtered tree.
    fn reveal(&mut self, target: &Row, connections: &[Connection]) {
        let rows = self.list_rows(connections, true);
        let Some(index) = rows.iter().position(|row| {
            row.connection == target.connection
                && row.schema == target.schema
                && row.relation == target.relation
                && row.kind == target.kind
        }) else {
            return;
        };
        let row = rows[index];
        let in_list = |other: &Row| {
            other.depth() == row.depth()
                && matches!(
                    other.kind,
                    RowKind::Table | RowKind::View | RowKind::Object(_)
                )
        };
        let place = rows[..index]
            .iter()
            .rev()
            .take_while(|other| other.depth() >= row.depth())
            .filter(|other| in_list(other))
            .count();
        self.cursor = row.key(connections);
        let Some(schema) = row.schema_name(connections) else {
            return;
        };
        let list = list_key(&row, connections);
        let shown = self
            .expansion
            .entry(connections[row.connection].id)
            .or_default()
            .shown
            .entry(schema.to_owned())
            .or_default()
            .entry(list)
            .or_insert(LIST_STEP);
        *shown = (*shown).max((place / LIST_STEP + 1) * LIST_STEP);
    }

    /// Shows `LIST_STEP` more items of the list of a `More` row. The cursor stays at its
    /// place, so it goes to the first new item.
    pub fn show_more(&mut self, row: &Row, connections: &[Connection]) {
        if !matches!(row.kind, RowKind::More(_)) {
            return;
        }
        let Some(schema) = row.schema_name(connections) else {
            return;
        };
        let rows = self.rows(connections);
        let index = rows.iter().position(|other| other == row);
        let id = connections[row.connection].id;
        let list = list_key(row, connections);
        let shown = match &mut self.filter {
            Some(filter) if !words_of(filter.input.text()).is_empty() => {
                filter.shown.entry((id, schema.to_owned())).or_default()
            }
            _ => self
                .expansion
                .entry(id)
                .or_default()
                .shown
                .entry(schema.to_owned())
                .or_default(),
        };
        let count = shown.entry(list).or_insert(LIST_STEP);
        *count = count.saturating_add(LIST_STEP);
        if let Some(index) = index {
            self.select_index(index, connections);
        }
    }

    /// Forgets the counts of the items that the long lists of a connection show. A new
    /// catalog shows the first `LIST_STEP` items of each list again.
    pub fn reset_counts(&mut self, connection: ConnectionId) {
        if let Some(expansion) = self.expansion.get_mut(&connection) {
            expansion.shown.clear();
        }
        if let Some(filter) = &mut self.filter {
            filter.shown.retain(|(id, _), _| *id != connection);
        }
    }

    pub fn is_open(&self, row: &Row, connections: &[Connection]) -> bool {
        if let Some(folder) = row.folder(connections) {
            return !self.closed_folders.contains(&folder);
        }
        if self.is_filtered() {
            return matches!(
                row.kind,
                RowKind::Connection | RowKind::Schema | RowKind::Group(_)
            );
        }
        let Some(open) = self.expansion.get(&connections[row.connection].id) else {
            return false;
        };
        match row.kind {
            RowKind::Connection => open.open,
            RowKind::Consoles => open.consoles,
            RowKind::Schema => open.schemas.contains_key(row.name(connections)),
            RowKind::Table | RowKind::View => {
                let Some(relation) = row.relation_ref(connections) else {
                    return false;
                };
                open.schemas
                    .get(&relation.schema)
                    .is_some_and(|relations| relations.contains(&relation.relation))
            }
            RowKind::Group(group) => row.catalog_schema(connections).is_some_and(|schema| {
                open.groups
                    .get(&schema.name)
                    .is_some_and(|groups| groups.contains(&group))
            }),
            RowKind::Prefix => row.catalog_schema(connections).is_some_and(|schema| {
                open.prefixes
                    .get(&schema.name)
                    .is_some_and(|prefixes| prefixes.contains(row.name(connections)))
            }),
            RowKind::Folder
            | RowKind::Console
            | RowKind::Column
            | RowKind::Object(_)
            | RowKind::More(_) => false,
        }
    }

    /// Opens a row. The caller reads what the row needs.
    pub fn expand(&mut self, row: &Row, connections: &[Connection]) {
        if let Some(folder) = row.folder(connections) {
            self.closed_folders.remove(&folder);
            return;
        }
        let open = self
            .expansion
            .entry(connections[row.connection].id)
            .or_default();
        match row.kind {
            RowKind::Connection => open.open = true,
            RowKind::Consoles => open.consoles = true,
            RowKind::Schema => {
                open.schemas
                    .entry(row.name(connections).to_owned())
                    .or_default();
            }
            RowKind::Table | RowKind::View => {
                if let Some(relation) = row.relation_ref(connections) {
                    open.schemas
                        .entry(relation.schema)
                        .or_default()
                        .insert(relation.relation);
                }
            }
            RowKind::Group(group) => {
                if let Some(schema) = row.catalog_schema(connections) {
                    open.groups
                        .entry(schema.name.clone())
                        .or_default()
                        .insert(group);
                }
            }
            RowKind::Prefix => {
                if let Some(schema) = row.catalog_schema(connections) {
                    open.prefixes
                        .entry(schema.name.clone())
                        .or_default()
                        .insert(row.name(connections).to_owned());
                }
            }
            RowKind::Folder
            | RowKind::Console
            | RowKind::Column
            | RowKind::Object(_)
            | RowKind::More(_) => {}
        }
    }

    pub fn collapse(&mut self, row: &Row, connections: &[Connection]) {
        if let Some(folder) = row.folder(connections) {
            self.closed_folders.insert(folder);
            self.cursor = row.key(connections);
            return;
        }
        let Some(open) = self.expansion.get_mut(&connections[row.connection].id) else {
            return;
        };
        match row.kind {
            RowKind::Connection => open.open = false,
            RowKind::Consoles => open.consoles = false,
            RowKind::Schema => {
                open.schemas.remove(row.name(connections));
                open.groups.remove(row.name(connections));
                open.prefixes.remove(row.name(connections));
                open.shown.remove(row.name(connections));
            }
            RowKind::Table | RowKind::View => {
                if let Some(relation) = row.relation_ref(connections)
                    && let Some(relations) = open.schemas.get_mut(&relation.schema)
                {
                    relations.remove(&relation.relation);
                }
            }
            RowKind::Group(group) => {
                if let Some(schema) = row.catalog_schema(connections)
                    && let Some(groups) = open.groups.get_mut(&schema.name)
                {
                    groups.remove(&group);
                    if let Some(shown) = open.shown.get_mut(&schema.name) {
                        shown.remove(&ListKey::Group(group));
                    }
                }
            }
            RowKind::Prefix => {
                let prefix = row.name(connections);
                if let Some(schema) = row.catalog_schema(connections)
                    && let Some(prefixes) = open.prefixes.get_mut(&schema.name)
                {
                    prefixes.remove(prefix);
                    if let Some(shown) = open.shown.get_mut(&schema.name) {
                        shown.remove(&ListKey::Prefix(prefix.to_owned()));
                    }
                }
            }
            RowKind::Folder
            | RowKind::Console
            | RowKind::Column
            | RowKind::Object(_)
            | RowKind::More(_) => {}
        }
    }

    /// Moves the cursor to the parent of a row.
    pub fn select_parent(&mut self, row: &Row, connections: &[Connection]) {
        let mut key = row.key(connections);
        match row.kind {
            RowKind::Folder => {}
            RowKind::Connection => {
                if row.in_folder {
                    key.folder = arrange::folder_of(&connections[row.connection]);
                }
            }
            RowKind::Consoles => key.consoles = false,
            RowKind::Schema => key.schema = None,
            RowKind::Group(_) => key.group = None,
            RowKind::Prefix => key.prefix = None,
            RowKind::More(_) => key.more = false,
            RowKind::Console | RowKind::Table | RowKind::View | RowKind::Object(_) => {
                key.relation = None;
            }
            RowKind::Column => key.column = None,
        }
        self.cursor = key;
    }

    /// Returns true when the tree shows the rows below a connection.
    pub fn is_connection_open(&self, connection: ConnectionId) -> bool {
        self.expansion
            .get(&connection)
            .is_some_and(|open| open.open)
    }

    /// Keeps the cursor on a console after a new name.
    pub fn rename_console(&mut self, old: &str, new: &str) {
        if self.cursor.consoles && self.cursor.relation.as_deref() == Some(old) {
            self.cursor.relation = Some(new.to_owned());
        }
    }

    /// Lists the open relations of a connection. A new catalog needs their columns.
    pub fn open_relations(&self, connection: ConnectionId) -> Vec<RelationRef> {
        let Some(open) = self.expansion.get(&connection) else {
            return Vec::new();
        };
        open.schemas
            .iter()
            .flat_map(|(schema, relations)| {
                relations.iter().map(|relation| RelationRef {
                    schema: schema.clone(),
                    relation: relation.clone(),
                })
            })
            .collect()
    }

    pub fn forget(&mut self, connection: ConnectionId) {
        self.expansion.remove(&connection);
    }

    /// Writes the state of a row after its name.
    pub fn suffix(&self, row: &Row, connections: &[Connection]) -> Option<RowNote> {
        match row.kind {
            RowKind::Folder => {
                let folder = row.folder(connections)?;
                let members = connections
                    .iter()
                    .filter(|item| arrange::folder_of(item).as_ref() == Some(&folder))
                    .count();
                Some(RowNote::Count(members))
            }
            RowKind::Connection => {
                let connection = &connections[row.connection];
                match connection.catalog_state() {
                    CatalogState::Loading => Some(RowNote::Loading),
                    CatalogState::Failed => Some(RowNote::Failed),
                    _ => connection
                        .definition()
                        .is_some_and(|definition| !definition.schemas.is_empty())
                        .then_some(RowNote::Filtered),
                }
            }
            RowKind::Schema => {
                if row.catalog_schema(connections)?.partial {
                    Some(RowNote::Partial)
                } else {
                    shown_note(row)
                }
            }
            RowKind::Table | RowKind::View => {
                let relation = row.relation_ref(connections)?;
                connections[row.connection]
                    .requested_columns
                    .contains(&relation)
                    .then_some(RowNote::Loading)
            }
            RowKind::Console => connections[row.connection]
                .consoles
                .get(row.relation)?
                .tab
                .map(|_| RowNote::Open),
            RowKind::Group(group) => {
                let schema = row.catalog_schema(connections)?;
                shown_note(row).or(Some(RowNote::Count(schema.objects_of(group).count())))
            }
            RowKind::Prefix => shown_note(row).or(Some(RowNote::Count(row.column))),
            RowKind::More(_) => Some(RowNote::More(row.column)),
            _ => None,
        }
    }

    /// Returns true when the row can hold children.
    pub fn is_branch(row: &Row) -> bool {
        !matches!(
            row.kind,
            RowKind::Console | RowKind::Column | RowKind::Object(_) | RowKind::More(_)
        )
    }
}
