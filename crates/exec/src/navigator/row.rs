//! The rows of the tree and the names that keep the cursor on its item.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    /// A folder of saved connections. `Row::connection` is its first connection.
    Folder,
    Connection,
    /// The node above the consoles of a connection.
    Consoles,
    /// `Row::relation` is the position in the consoles of the connection.
    Console,
    Schema,
    Table,
    View,
    Column,
    /// The node above the objects of one group of a schema.
    Group(Group),
    /// `Row::relation` is the position in the objects of the schema.
    Object(Group),
    /// A folder of the relations whose names start with the same prefix. `Row::relation`
    /// is its first relation, and `Row::column` is the count of its relations.
    Prefix,
    /// The last row of a cut list: the relations of a schema or of a prefix folder
    /// (`None`), or the objects of a group. `Row::column` is the count of the items that
    /// do not show. In a prefix folder, `Row::relation` is the first relation of the folder.
    More(Option<Group>),
}

/// One visible row. The positions index the connection list and its catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub kind: RowKind,
    pub connection: usize,
    pub schema: usize,
    pub relation: usize,
    pub column: usize,
    /// True for the rows of a connection in a folder.
    pub in_folder: bool,
    /// True for the rows in a prefix folder.
    pub in_prefix: bool,
    /// The count of the items that show and of all the items, when the list under the
    /// row is cut.
    pub cut: Option<(usize, usize)>,
}

impl Row {
    /// Returns the level of the row below its connection.
    pub fn depth(&self) -> usize {
        match self.kind {
            RowKind::Folder | RowKind::Connection => 0,
            RowKind::Consoles | RowKind::Schema => 1,
            RowKind::Console | RowKind::Group(_) | RowKind::Prefix => 2,
            RowKind::Object(_) | RowKind::More(Some(_)) => 3,
            RowKind::Table | RowKind::View | RowKind::More(None) => 2 + usize::from(self.in_prefix),
            RowKind::Column => 3 + usize::from(self.in_prefix),
        }
    }

    /// Returns the level of the row on screen. A folder adds one level.
    pub fn indent(&self) -> usize {
        self.depth() + usize::from(self.in_folder)
    }

    /// Returns the folder of a folder row.
    pub fn folder(&self, connections: &[Connection]) -> Option<FolderRef> {
        if self.kind != RowKind::Folder {
            return None;
        }
        arrange::folder_of(&connections[self.connection])
    }

    /// Returns the group of a group row, an object row, or the last row of a group.
    pub(super) fn group(&self) -> Option<Group> {
        match self.kind {
            RowKind::Group(group) | RowKind::Object(group) | RowKind::More(Some(group)) => {
                Some(group)
            }
            _ => None,
        }
    }

    /// Returns the prefix of a prefix row or of a row in a prefix folder.
    pub(super) fn prefix<'a>(&self, connections: &'a [Connection]) -> Option<&'a str> {
        if self.kind != RowKind::Prefix && !self.in_prefix {
            return None;
        }
        let relation = self
            .catalog_schema(connections)?
            .relations
            .get(self.relation)?;
        name_prefix(&relation.name, self.separator(connections)?)
    }

    /// Returns the character that ends a prefix in the schema of the row, or `None` when
    /// the schema has no prefix folders.
    pub(super) fn separator(&self, connections: &[Connection]) -> Option<char> {
        let schema = self.catalog_schema(connections)?;
        prefix_separator(&connections[self.connection], &schema.name)
    }

    /// Returns the name of the schema of a row of the catalog.
    pub fn schema_name<'a>(&self, connections: &'a [Connection]) -> Option<&'a str> {
        if self.kind == RowKind::Connection {
            return None;
        }
        self.catalog_schema(connections)
            .map(|schema| schema.name.as_str())
    }

    /// Returns the object of an object row.
    pub fn object<'a>(&self, connections: &'a [Connection]) -> Option<&'a Object> {
        if !matches!(self.kind, RowKind::Object(_)) {
            return None;
        }
        self.catalog_schema(connections)?.objects.get(self.relation)
    }

    /// Returns true for a row without a place in the catalog.
    pub(super) fn in_consoles(&self) -> bool {
        matches!(self.kind, RowKind::Consoles | RowKind::Console)
    }

    pub(super) fn catalog_schema<'a>(&self, connections: &'a [Connection]) -> Option<&'a Schema> {
        if self.in_consoles() || self.kind == RowKind::Folder {
            return None;
        }
        connections[self.connection]
            .catalog()?
            .schemas
            .get(self.schema)
    }

    /// Returns the name of the row.
    pub fn name<'a>(&self, connections: &'a [Connection]) -> &'a str {
        let schema = self.catalog_schema(connections);
        let relation = schema.and_then(|schema| schema.relations.get(self.relation));
        match self.kind {
            RowKind::Folder => connections[self.connection].folder().unwrap_or(""),
            RowKind::Connection => &connections[self.connection].name,
            RowKind::Consoles => text::NODE_CONSOLES,
            RowKind::Console => connections[self.connection]
                .consoles
                .get(self.relation)
                .map_or("", |console| &console.name),
            RowKind::Schema => schema.map_or("", |schema| &schema.name),
            RowKind::Table | RowKind::View => relation.map_or("", |relation| &relation.name),
            RowKind::Prefix => relation
                .zip(self.separator(connections))
                .and_then(|(relation, separator)| name_prefix(&relation.name, separator))
                .unwrap_or(""),
            RowKind::More(_) => "",
            RowKind::Group(group) => text::group_name(group),
            RowKind::Object(_) => self
                .object(connections)
                .map_or("", |object| object.label.as_str()),
            RowKind::Column => match relation.map(|relation| &relation.columns) {
                Some(Columns::Loaded(columns)) => {
                    columns.get(self.column).map_or("", String::as_str)
                }
                _ => "",
            },
        }
    }

    /// Returns the first line of the comment of a table, a view, or a column row.
    pub fn comment<'a>(&self, connections: &'a [Connection]) -> Option<&'a str> {
        let schema = self.catalog_schema(connections)?;
        let relation = schema.relations.get(self.relation)?;
        let comment = match self.kind {
            RowKind::Table | RowKind::View => relation.comment.as_deref()?,
            RowKind::Column => relation.notes.get(self.column)?.comment.as_str(),
            _ => return None,
        };
        comment.lines().next().filter(|line| !line.is_empty())
    }

    pub fn relation_ref(&self, connections: &[Connection]) -> Option<RelationRef> {
        if self.group().is_some() || matches!(self.kind, RowKind::Prefix | RowKind::More(_)) {
            return None;
        }
        let schema = self.catalog_schema(connections)?;
        let relation = schema.relations.get(self.relation)?;
        Some(RelationRef {
            schema: schema.name.clone(),
            relation: relation.name.clone(),
        })
    }

    pub(super) fn key(&self, connections: &[Connection]) -> Key {
        if self.kind == RowKind::Folder {
            return Key {
                connection: connections[self.connection].id,
                folder: self.folder(connections),
                ..Key::default()
            };
        }
        if self.in_consoles() {
            return Key {
                connection: connections[self.connection].id,
                consoles: true,
                relation: (self.kind == RowKind::Console)
                    .then(|| self.name(connections).to_owned()),
                ..Key::default()
            };
        }
        let schema = self.catalog_schema(connections);
        let schema_name = (self.kind != RowKind::Connection)
            .then(|| schema.map(|schema| schema.name.clone()))
            .flatten();
        let more = matches!(self.kind, RowKind::More(_));
        if let Some(group) = self.group() {
            return Key {
                connection: connections[self.connection].id,
                schema: schema_name,
                group: Some(group),
                relation: matches!(self.kind, RowKind::Object(_))
                    .then(|| self.name(connections).to_owned()),
                more,
                ..Key::default()
            };
        }
        let relation = schema.and_then(|schema| schema.relations.get(self.relation));
        let name = || Some(self.name(connections).to_owned());
        Key {
            connection: connections[self.connection].id,
            folder: None,
            consoles: false,
            schema: schema_name,
            prefix: self.prefix(connections).map(str::to_owned),
            group: None,
            relation: matches!(self.kind, RowKind::Table | RowKind::View | RowKind::Column)
                .then(|| relation.map(|relation| relation.name.clone()))
                .flatten(),
            column: if self.kind == RowKind::Column {
                name()
            } else {
                None
            },
            more,
        }
    }
}

/// Returns the prefix of a name: its text up to the first `separator`, with the
/// `separator`. A name without a `separator` after its first character has no prefix.
pub fn name_prefix(name: &str, separator: char) -> Option<&str> {
    name.find(separator)
        .filter(|end| *end > 0)
        .map(|end| &name[..end + separator.len_utf8()])
}

/// Returns the character that ends a prefix in a schema of a connection, or `None` when
/// the schema has no prefix folders.
pub(super) fn prefix_separator(connection: &Connection, schema: &str) -> Option<char> {
    features(connection.dialect)
        .prefix_folders()
        .filter(|(name, _)| *name == schema)
        .map(|(_, separator)| separator)
}

/// One level of the place of a row, from its schema down.
#[derive(Clone, Copy)]
enum Level {
    Schema,
    Prefix,
    Group,
    Relation,
    Object,
    Column,
    More,
}

impl Level {
    /// Returns the levels of a row of the catalog, from its schema down.
    fn of(row: &Row) -> [Option<Level>; 4] {
        let prefix = (row.in_prefix || row.kind == RowKind::Prefix).then_some(Level::Prefix);
        let group = row.group().map(|_| Level::Group);
        match row.kind {
            RowKind::Folder | RowKind::Connection | RowKind::Consoles | RowKind::Console => {
                [None; 4]
            }
            RowKind::Schema => [Some(Level::Schema), None, None, None],
            RowKind::Prefix => [Some(Level::Schema), prefix, None, None],
            RowKind::Group(_) => [Some(Level::Schema), group, None, None],
            RowKind::Object(_) => [Some(Level::Schema), group, Some(Level::Object), None],
            RowKind::More(_) => [
                Some(Level::Schema),
                prefix.or(group),
                Some(Level::More),
                None,
            ],
            RowKind::Table | RowKind::View => {
                [Some(Level::Schema), prefix, Some(Level::Relation), None]
            }
            RowKind::Column => [
                Some(Level::Schema),
                prefix,
                Some(Level::Relation),
                Some(Level::Column),
            ],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Key {
    pub(super) connection: ConnectionId,
    /// The folder of a folder row. There, `connection` is its first connection.
    pub(super) folder: Option<FolderRef>,
    /// True on the `Consoles` node and below it. There, `relation` is the console name.
    pub(super) consoles: bool,
    pub(super) schema: Option<String>,
    /// The prefix of a prefix row and of the rows in its folder.
    pub(super) prefix: Option<String>,
    /// The group of a group row and of an object row. There, `relation` is the label of
    /// the object.
    pub(super) group: Option<Group>,
    pub(super) relation: Option<String>,
    pub(super) column: Option<String>,
    /// True on the last row of a cut list.
    pub(super) more: bool,
}

impl Key {
    pub(super) fn depth(&self) -> usize {
        if self.consoles {
            return 1 + usize::from(self.relation.is_some());
        }
        if self.schema.is_none() {
            return 0;
        }
        1 + usize::from(self.prefix.is_some())
            + usize::from(self.group.is_some())
            + usize::from(self.relation.is_some())
            + usize::from(self.column.is_some())
            + usize::from(self.more)
    }

    /// Returns how many levels of the row match this key. It copies no name.
    pub(super) fn matching_levels(&self, row: &Row, connections: &[Connection]) -> usize {
        if self.consoles != row.in_consoles() {
            return 1;
        }
        if self.consoles {
            let named = row.kind == RowKind::Console
                && self.relation.as_deref() == Some(row.name(connections));
            return 2 + usize::from(named);
        }
        let schema = row.catalog_schema(connections);
        let level_matches = |level: Level| match level {
            Level::Schema => schema.map(|schema| schema.name.as_str()) == self.schema.as_deref(),
            Level::Prefix => row.prefix(connections) == self.prefix.as_deref(),
            Level::Group => self.group.is_some() && self.group == row.group(),
            Level::Relation => {
                let relation = schema.and_then(|schema| schema.relations.get(row.relation));
                self.group.is_none()
                    && relation.map(|relation| relation.name.as_str()) == self.relation.as_deref()
            }
            Level::Object => Some(row.name(connections)) == self.relation.as_deref(),
            Level::Column => Some(row.name(connections)) == self.column.as_deref(),
            Level::More => self.more,
        };
        let matching = Level::of(row)
            .into_iter()
            .flatten()
            .take_while(|level| level_matches(*level));
        1 + matching.count()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowNote {
    Loading,
    Failed,
    /// The list of a schema holds only a part of its relations.
    Partial,
    /// A tab shows the console of the row.
    Open,
    /// The connection shows only the schemas of its list.
    Filtered,
    /// The objects of a group, or the relations of a prefix folder.
    Count(usize),
    /// The items of a cut list that do not show.
    More(usize),
    /// The list under the row is cut: the items that show and all its items.
    Shown {
        shown: usize,
        total: usize,
    },
}
