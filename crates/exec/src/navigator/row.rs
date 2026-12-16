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
}

impl Row {
    /// Returns the level of the row below its connection.
    pub fn depth(&self) -> usize {
        match self.kind {
            RowKind::Folder | RowKind::Connection => 0,
            RowKind::Consoles | RowKind::Schema => 1,
            RowKind::Console | RowKind::Table | RowKind::View | RowKind::Group(_) => 2,
            RowKind::Column | RowKind::Object(_) => 3,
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

    /// Returns the group of a group row or of an object row.
    pub(super) fn group(&self) -> Option<Group> {
        match self.kind {
            RowKind::Group(group) | RowKind::Object(group) => Some(group),
            _ => None,
        }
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

    pub fn relation_ref(&self, connections: &[Connection]) -> Option<RelationRef> {
        if self.group().is_some() {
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
        if let Some(group) = self.group() {
            return Key {
                connection: connections[self.connection].id,
                schema: schema_name,
                group: Some(group),
                relation: matches!(self.kind, RowKind::Object(_))
                    .then(|| self.name(connections).to_owned()),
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
            group: None,
            relation: (self.depth() >= 2)
                .then(|| relation.map(|relation| relation.name.clone()))
                .flatten(),
            column: if self.kind == RowKind::Column {
                name()
            } else {
                None
            },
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
    /// The group of a group row and of an object row. There, `relation` is the label of
    /// the object.
    pub(super) group: Option<Group>,
    pub(super) relation: Option<String>,
    pub(super) column: Option<String>,
}

impl Key {
    pub(super) fn depth(&self) -> usize {
        if self.consoles {
            return 1 + usize::from(self.relation.is_some());
        }
        match (&self.schema, self.group, &self.relation, &self.column) {
            (None, ..) => 0,
            (_, None, None, _) => 1,
            (_, Some(_), None, _) => 2,
            (_, Some(_), Some(_), _) => 3,
            (_, None, Some(_), None) => 2,
            _ => 3,
        }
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
        let schema_name = schema.map(|schema| schema.name.as_str());
        let level_matches = |level: usize| match (level, row.group()) {
            (0, _) => schema_name == self.schema.as_deref(),
            (1, Some(group)) => self.group == Some(group),
            (1, None) => {
                let relation = schema.and_then(|schema| schema.relations.get(row.relation));
                self.group.is_none()
                    && relation.map(|relation| relation.name.as_str()) == self.relation.as_deref()
            }
            (_, Some(_)) => Some(row.name(connections)) == self.relation.as_deref(),
            (_, None) => Some(row.name(connections)) == self.column.as_deref(),
        };
        let matching = (0..row.depth()).take_while(|level| level_matches(*level));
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
    /// The objects of a group.
    Count(usize),
}
