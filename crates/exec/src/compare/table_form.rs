//! The table form: the columns, the primary key, the indexes, and the foreign keys of a
//! new or a changed table. It reads nothing and runs nothing. The application gives it
//! the model of the table, and it gives back the script of the changes.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::ddl::alter_script;
use super::edit::{
    ON_DELETE, complex_index, foreign_definition, index_definition, on_delete, references_column,
    with_on_delete,
};
use super::schema::{
    Column, Constraint, ConstraintKind, Index, SchemaModel, Table, Target, unquoted,
};
use crate::dialect::{Family, family};
use crate::line_input::LineInput;
use crate::sql::{self, Dialect, TokenKind};
use crate::text;

/// A part of the form, from the top to the bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    /// The name of a new table.
    Name,
    Columns,
    Indexes,
    Foreign,
    Buttons,
}

impl Section {
    /// The number of cells of a row.
    pub fn cells(self) -> usize {
        match self {
            Section::Name => 1,
            Section::Columns | Section::Foreign => 5,
            Section::Indexes => 3,
            Section::Buttons => text::TABLE_FORM_BUTTONS.len(),
        }
    }
}

/// How a cell changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellKind {
    Text,
    /// A mark that Space or Enter turns on or off.
    Flag,
    /// A choice that Space or Enter moves to the next value.
    Choice,
    Button,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnRow {
    /// The name of the column in the database. A new column has none.
    pub original: Option<String>,
    pub name: String,
    /// The name that the lists of the indexes and of the foreign keys hold. An empty
    /// name changes nothing in the lists.
    listed: String,
    pub ty: String,
    pub nullable: bool,
    /// The column is part of the primary key.
    pub key: bool,
    /// The default expression; empty for none.
    pub default: String,
    /// The column as the database gives it, with the parts that the form does not show.
    base: Column,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexRow {
    pub name: String,
    pub unique: bool,
    /// The columns, separated by commas.
    pub columns: String,
    /// The index as the database gives it.
    base: Option<Index>,
    /// True when the form keeps the index read-only because it has an expression or
    /// another attribute that the columns field cannot represent.
    complex: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForeignRow {
    pub name: String,
    pub columns: String,
    /// The table, with its schema when it is in another schema.
    pub target: String,
    pub target_columns: String,
    /// The place of the rule in `ON_DELETE`.
    pub on_delete: usize,
}

/// What the application does after a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Stay,
    /// Open a console with the script.
    Write(String),
    Close,
}

#[derive(Clone, Debug)]
pub struct TableForm {
    pub dialect: Dialect,
    pub schema: String,
    /// The name of the table in the database. A new table has none.
    pub table: Option<String>,
    pub name: String,
    pub columns: Vec<ColumnRow>,
    pub indexes: Vec<IndexRow>,
    pub foreign: Vec<ForeignRow>,
    pub section: Section,
    pub row: usize,
    pub cell: usize,
    /// The text of the cell in edit.
    pub edit: Option<LineInput>,
    /// The reason of the last refusal, or a question.
    pub message: Option<String>,
    /// The model of the schema as the database gives it.
    current: SchemaModel,
    changed: bool,
    /// A first `Esc` with changes asks for a second one.
    closing: bool,
}

impl TableForm {
    /// A form for a new table of the schema.
    pub fn new_table(dialect: Dialect, schema: &str) -> Self {
        let current = SchemaModel {
            dialect,
            schema: schema.to_owned(),
            tables: Default::default(),
        };
        let mut form = Self::empty(current, None);
        form.section = Section::Name;
        form
    }

    /// A form for a table of the model. It returns `None` when the model has no such table.
    pub fn alter(mut current: SchemaModel, table: &str) -> Option<Self> {
        // A key column has no NULL, also when the database reads it with NULL, such as an
        // `INTEGER PRIMARY KEY` of SQLite. The form and the model agree, so it gives no
        // change.
        let found = current.tables.get_mut(table)?;
        for column in &mut found.columns {
            if found.primary.contains(&column.name) {
                column.nullable = false;
            }
        }
        let found = found.clone();
        let dialect = current.dialect;
        let names: Vec<String> = found
            .columns
            .iter()
            .map(|column| column.name.clone())
            .collect();
        let mut form = Self::empty(current, Some(table.to_owned()));
        form.name = table.to_owned();
        form.columns = found
            .columns
            .iter()
            .map(|column| ColumnRow {
                original: Some(column.name.clone()),
                name: column.name.clone(),
                listed: column.name.clone(),
                ty: column.ty.clone(),
                nullable: column.nullable,
                key: found.primary.contains(&column.name),
                default: column.default.clone().unwrap_or_default(),
                base: column.clone(),
            })
            .collect();
        form.indexes = found
            .indexes
            .iter()
            .map(|index| IndexRow {
                name: index.name.clone(),
                unique: index.unique,
                columns: index.parts.join(", "),
                base: Some(index.clone()),
                complex: complex_index(dialect, index, &names),
            })
            .collect();
        form.foreign = found
            .constraints
            .iter()
            .filter(|constraint| constraint.kind == ConstraintKind::Foreign)
            .map(|constraint| ForeignRow {
                name: constraint.name.clone(),
                columns: constraint.columns.join(", "),
                target: constraint
                    .target
                    .as_ref()
                    .map(target_name)
                    .unwrap_or_default(),
                target_columns: constraint.target_columns.join(", "),
                on_delete: ON_DELETE
                    .iter()
                    .position(|rule| *rule == on_delete(&constraint.definition))
                    .unwrap_or(0),
            })
            .collect();
        Some(form)
    }

    fn empty(current: SchemaModel, table: Option<String>) -> Self {
        Self {
            dialect: current.dialect,
            schema: current.schema.clone(),
            table,
            name: String::new(),
            columns: Vec::new(),
            indexes: Vec::new(),
            foreign: Vec::new(),
            section: Section::Columns,
            row: 0,
            cell: 0,
            edit: None,
            message: None,
            current,
            changed: false,
            closing: false,
        }
    }

    /// Returns false for SQLite, which keeps no name for a foreign key. The form then
    /// keeps the number that SQLite reads, or a free name, only to match the keys.
    fn names_keys(&self) -> bool {
        family(self.dialect) != Some(Family::Sqlite)
    }

    /// The name of a foreign key in a refusal.
    fn key_label(&self, place: usize) -> String {
        if self.names_keys() {
            self.foreign[place].name.clone()
        } else {
            text::table_form_key_place(place + 1)
        }
    }

    /// The sections that the focus visits. A changed table keeps its name.
    pub fn sections(&self) -> Vec<Section> {
        let mut sections = Vec::with_capacity(5);
        if self.table.is_none() {
            sections.push(Section::Name);
        }
        sections.extend([
            Section::Columns,
            Section::Indexes,
            Section::Foreign,
            Section::Buttons,
        ]);
        sections
    }

    /// The number of rows of a section. An empty list has one row for its note.
    pub fn rows(&self, section: Section) -> usize {
        match section {
            Section::Name | Section::Buttons => 1,
            Section::Columns => self.columns.len(),
            Section::Indexes => self.indexes.len(),
            Section::Foreign => self.foreign.len(),
        }
    }

    pub fn cell_kind(section: Section, cell: usize) -> CellKind {
        match (section, cell) {
            (Section::Buttons, _) => CellKind::Button,
            (Section::Columns, 2 | 3) | (Section::Indexes, 1) => CellKind::Flag,
            (Section::Foreign, 4) => CellKind::Choice,
            _ => CellKind::Text,
        }
    }

    /// The text of a cell, as the form shows it.
    pub fn cell_text(&self, section: Section, row: usize, cell: usize) -> String {
        let flag = |on: bool| if on { "[x]" } else { "[ ]" }.to_owned();
        match section {
            Section::Name => self.name.clone(),
            Section::Columns => {
                self.columns
                    .get(row)
                    .map_or_else(String::new, |column| match cell {
                        0 => column.name.clone(),
                        1 => column.ty.clone(),
                        2 => flag(column.nullable),
                        3 => flag(column.key),
                        _ => column.default.clone(),
                    })
            }
            Section::Indexes => {
                self.indexes
                    .get(row)
                    .map_or_else(String::new, |index| match cell {
                        0 => index.name.clone(),
                        1 => flag(index.unique),
                        _ => index.columns.clone(),
                    })
            }
            Section::Foreign => self
                .foreign
                .get(row)
                .map_or_else(String::new, |key| match cell {
                    0 if !self.names_keys() => text::TABLE_FORM_NO_KEY_NAME.to_owned(),
                    0 => key.name.clone(),
                    1 => key.columns.clone(),
                    2 => key.target.clone(),
                    3 => key.target_columns.clone(),
                    _ => ON_DELETE[key.on_delete].to_owned(),
                }),
            Section::Buttons => text::TABLE_FORM_BUTTONS[cell.min(1)].to_owned(),
        }
    }

    /// Puts the focus on a cell, for a click.
    pub fn focus(&mut self, section: Section, row: usize, cell: usize) {
        self.commit();
        self.section = section;
        self.row = row;
        self.cell = cell.min(section.cells() - 1);
        self.closing = false;
    }

    pub fn paste(&mut self, text: &str) {
        if let Some(edit) = &mut self.edit {
            edit.insert(&text.replace(['\r', '\n'], " "));
        }
    }

    /// Reads a key. The keys `h`, `j`, `k`, and `l` move only in Vim mode. The arrows move
    /// in each mode.
    pub fn on_key(&mut self, key: KeyEvent, vim: bool) -> Request {
        if self.edit.is_some() {
            self.on_edit_key(key);
            return Request::Stay;
        }
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        if key.code != KeyCode::Esc {
            self.closing = false;
        }
        match key.code {
            KeyCode::Esc if self.changed && !self.closing => {
                self.closing = true;
                self.message = Some(text::TABLE_FORM_DISCARD.to_owned());
            }
            KeyCode::Esc => return Request::Close,
            KeyCode::Char('s') if control => return self.write(),
            KeyCode::Up if alt => self.move_column(-1),
            KeyCode::Down if alt => self.move_column(1),
            KeyCode::Char('k') if vim => self.move_row(-1),
            KeyCode::Char('j') if vim => self.move_row(1),
            KeyCode::Char('h') if vim => self.move_cell(-1),
            KeyCode::Char('l') if vim => self.move_cell(1),
            KeyCode::Up => self.move_row(-1),
            KeyCode::Down => self.move_row(1),
            KeyCode::Left => self.move_cell(-1),
            KeyCode::Right => self.move_cell(1),
            KeyCode::Tab => self.move_section(1),
            KeyCode::BackTab => self.move_section(-1),
            KeyCode::Char('a') | KeyCode::Insert => self.add_row(),
            KeyCode::Char('d') | KeyCode::Delete => self.remove_row(),
            KeyCode::Enter | KeyCode::F(2) | KeyCode::Char(' ') => return self.press(key.code),
            _ => {}
        }
        Request::Stay
    }

    fn on_edit_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.edit = None,
            KeyCode::Enter => self.commit(),
            _ => {
                if let Some(edit) = &mut self.edit {
                    edit.on_key(key);
                }
            }
        }
    }

    /// Enter, F2, or Space on the cell of the focus.
    fn press(&mut self, code: KeyCode) -> Request {
        if self.rows(self.section) == 0 {
            return Request::Stay;
        }
        match Self::cell_kind(self.section, self.cell) {
            CellKind::Text if code != KeyCode::Char(' ') => self.start_edit(),
            CellKind::Text => {}
            CellKind::Flag => self.flip(),
            CellKind::Choice => {
                if let Some(key) = self.foreign.get_mut(self.row) {
                    key.on_delete = (key.on_delete + 1) % ON_DELETE.len();
                    self.changed = true;
                }
            }
            CellKind::Button if self.cell == 0 => return self.write(),
            CellKind::Button => return Request::Close,
        }
        Request::Stay
    }

    /// Opens the text of the cell of the focus for an edit.
    pub fn start_edit(&mut self) {
        if Self::cell_kind(self.section, self.cell) != CellKind::Text
            || self.rows(self.section) == 0
        {
            return;
        }
        if self.section == Section::Foreign && self.cell == 0 && !self.names_keys() {
            self.message = Some(text::TABLE_FORM_KEY_NAME_REFUSED.to_owned());
            return;
        }
        if self.section == Section::Indexes
            && self
                .indexes
                .get(self.row)
                .is_some_and(|index| index.complex)
        {
            self.message = Some(text::TABLE_FORM_COMPLEX_INDEX.to_owned());
            return;
        }
        let mut input = LineInput::default();
        input.set(&self.cell_text(self.section, self.row, self.cell));
        self.edit = Some(input);
        self.message = None;
    }

    /// Keeps the text in edit.
    fn commit(&mut self) {
        let Some(edit) = self.edit.take() else {
            return;
        };
        let value = edit.text().trim().to_owned();
        let (row, cell) = (self.row, self.cell);
        let before = self.cell_text(self.section, row, cell);
        match self.section {
            Section::Name => self.name = value,
            Section::Columns => {
                let Some(column) = self.columns.get_mut(row) else {
                    return;
                };
                match cell {
                    0 => {
                        column.name = value.clone();
                        // An empty name is a refusal of `check()`. The lists keep the last
                        // name of the column, and they follow its next name.
                        if !value.is_empty() && column.listed != value {
                            let listed = std::mem::replace(&mut column.listed, value.clone());
                            self.rename_in_lists(&listed, &value);
                        }
                    }
                    1 => column.ty = value,
                    _ => column.default = value,
                }
            }
            Section::Indexes => {
                let Some(index) = self.indexes.get_mut(row) else {
                    return;
                };
                match cell {
                    0 => index.name = value,
                    _ => index.columns = value,
                }
            }
            Section::Foreign => {
                let Some(key) = self.foreign.get_mut(row) else {
                    return;
                };
                match cell {
                    0 => key.name = value,
                    1 => key.columns = value,
                    2 => key.target = value,
                    _ => key.target_columns = value,
                }
            }
            Section::Buttons => return,
        }
        // An edit that keeps the same text is not a change: `Esc` closes the form at once.
        self.changed |= before != self.cell_text(self.section, row, cell);
    }

    /// Writes the new name of a column in the lists of the indexes and the foreign keys.
    fn rename_in_lists(&mut self, old: &str, new: &str) {
        let swap = |list: &mut String| {
            let names = names_of(list);
            if names.iter().any(|name| name == old) {
                *list = names
                    .iter()
                    .map(|name| if name == old { new } else { name.as_str() })
                    .collect::<Vec<_>>()
                    .join(", ");
            }
        };
        for index in &mut self.indexes {
            if !index.complex {
                swap(&mut index.columns);
            }
        }
        let own = self.name.clone();
        for key in &mut self.foreign {
            swap(&mut key.columns);
            if key.target == own {
                swap(&mut key.target_columns);
            }
        }
    }

    fn flip(&mut self) {
        if self.section == Section::Indexes
            && self
                .indexes
                .get(self.row)
                .is_some_and(|index| index.complex)
        {
            self.message = Some(text::TABLE_FORM_COMPLEX_INDEX.to_owned());
            return;
        }
        match (self.section, self.cell) {
            (Section::Columns, 2) => {
                if let Some(column) = self.columns.get_mut(self.row) {
                    column.nullable = !column.nullable && !column.key;
                }
            }
            (Section::Columns, _) => {
                if let Some(column) = self.columns.get_mut(self.row) {
                    column.key = !column.key;
                    // A column of the primary key has no NULL.
                    if column.key {
                        column.nullable = false;
                    }
                }
            }
            (_, _) => {
                if let Some(index) = self.indexes.get_mut(self.row) {
                    index.unique = !index.unique;
                }
            }
        }
        self.changed = true;
    }

    fn move_row(&mut self, by: isize) {
        let rows = self.rows(self.section).max(1);
        let next = self.row as isize + by;
        if (0..rows as isize).contains(&next) {
            self.row = next as usize;
            return;
        }
        let sections = self.sections();
        let place = sections
            .iter()
            .position(|s| *s == self.section)
            .unwrap_or(0) as isize;
        let Some(section) = sections.get((place + by.signum()) as usize).copied() else {
            return;
        };
        if place + by.signum() < 0 {
            return;
        }
        self.enter_section(section, by < 0);
    }

    fn move_cell(&mut self, by: isize) {
        let cells = self.section.cells() as isize;
        self.cell = (self.cell as isize + by).clamp(0, cells - 1) as usize;
    }

    fn move_section(&mut self, by: isize) {
        let sections = self.sections();
        let count = sections.len() as isize;
        let place = sections
            .iter()
            .position(|s| *s == self.section)
            .unwrap_or(0) as isize;
        let next = sections[(place + by).rem_euclid(count) as usize];
        self.enter_section(next, false);
    }

    fn enter_section(&mut self, section: Section, at_end: bool) {
        self.section = section;
        self.row = if at_end {
            self.rows(section).saturating_sub(1)
        } else {
            0
        };
        self.cell = self.cell.min(section.cells() - 1);
    }

    fn add_row(&mut self) {
        let table = if self.name.is_empty() {
            "table".to_owned()
        } else {
            self.name.clone()
        };
        let at = match self.section {
            Section::Columns => {
                // The database adds a new column of a table at the end.
                let at = if self.table.is_some() || self.columns.is_empty() {
                    self.columns.len()
                } else {
                    self.row + 1
                };
                self.columns.insert(
                    at,
                    ColumnRow {
                        original: None,
                        name: String::new(),
                        listed: String::new(),
                        ty: String::new(),
                        nullable: true,
                        key: false,
                        default: String::new(),
                        base: Column::default(),
                    },
                );
                self.cell = 0;
                at
            }
            Section::Indexes => {
                let name = self.free_name("ix", &table);
                self.indexes.push(IndexRow {
                    name,
                    unique: false,
                    columns: String::new(),
                    base: None,
                    complex: false,
                });
                self.cell = 2;
                self.indexes.len() - 1
            }
            Section::Foreign => {
                let name = self.free_name("fk", &table);
                self.foreign.push(ForeignRow {
                    name,
                    columns: String::new(),
                    target: String::new(),
                    target_columns: String::new(),
                    on_delete: 0,
                });
                self.cell = 1;
                self.foreign.len() - 1
            }
            Section::Name | Section::Buttons => return,
        };
        self.row = at;
        self.changed = true;
        self.start_edit();
    }

    /// Returns `<prefix>_<table>_<n>` with the first number that no index or key has.
    fn free_name(&self, prefix: &str, table: &str) -> String {
        (1..)
            .map(|number| format!("{prefix}_{table}_{number}"))
            .find(|name| {
                !self.indexes.iter().any(|index| &index.name == name)
                    && !self.foreign.iter().any(|key| &key.name == name)
            })
            .unwrap_or_default()
    }

    fn remove_row(&mut self) {
        let removed = match self.section {
            Section::Columns if self.row < self.columns.len() => {
                self.columns.remove(self.row);
                true
            }
            Section::Indexes if self.row < self.indexes.len() => {
                self.indexes.remove(self.row);
                true
            }
            Section::Foreign if self.row < self.foreign.len() => {
                self.foreign.remove(self.row);
                true
            }
            _ => false,
        };
        if removed {
            self.row = self.row.min(self.rows(self.section).saturating_sub(1));
            self.changed = true;
        }
    }

    fn move_column(&mut self, by: isize) {
        if self.section != Section::Columns {
            return;
        }
        if self.table.is_some() {
            self.message = Some(text::TABLE_FORM_NO_REORDER.to_owned());
            return;
        }
        let next = self.row as isize + by;
        if next < 0 || next as usize >= self.columns.len() {
            return;
        }
        self.columns.swap(self.row, next as usize);
        self.row = next as usize;
        self.changed = true;
    }

    fn write(&mut self) -> Request {
        self.commit();
        match self.script() {
            Ok(script) => Request::Write(script),
            Err(reason) => {
                self.message = Some(reason);
                Request::Stay
            }
        }
    }

    /// Returns the script of the changes, or the reason that the form cannot write it.
    pub fn script(&self) -> Result<String, String> {
        self.check()?;
        let renames = self.renames();
        let table = self.table.clone().unwrap_or_else(|| self.name.clone());
        let edited = SchemaModel {
            dialect: self.dialect,
            schema: self.schema.clone(),
            tables: [(table.clone(), self.edited_table(&renames))].into(),
        };
        let script = alter_script(&self.current, &edited, &renames, &table)?;
        if script.is_empty() {
            return Err(text::TABLE_FORM_NO_CHANGE.to_owned());
        }
        Ok(script)
    }

    /// The renames of columns, as pairs of the old and the new name.
    fn renames(&self) -> Vec<(String, String)> {
        self.columns
            .iter()
            .filter_map(|column| {
                let original = column.original.as_ref()?;
                (original != &column.name).then(|| (original.clone(), column.name.clone()))
            })
            .collect()
    }

    fn check(&self) -> Result<(), String> {
        if self.name.is_empty() {
            return Err(text::TABLE_FORM_NO_NAME.to_owned());
        }
        if self.columns.is_empty() {
            return Err(text::TABLE_FORM_NO_COLUMN.to_owned());
        }
        let base = self
            .table
            .as_ref()
            .and_then(|table| self.current.tables.get(table));
        let removed: Vec<String> = base.map_or_else(Vec::new, |table| {
            table
                .columns
                .iter()
                .filter(|column| {
                    !self
                        .columns
                        .iter()
                        .any(|row| row.original.as_deref() == Some(column.name.as_str()))
                })
                .map(|column| column.name.clone())
                .collect()
        });
        for (place, column) in self.columns.iter().enumerate() {
            if column.name.is_empty() {
                return Err(text::table_form_column_name(place + 1));
            }
            if column.ty.is_empty() {
                return Err(text::table_form_column_type(&column.name));
            }
            if self.columns[..place]
                .iter()
                .any(|other| other.name == column.name)
            {
                return Err(text::table_form_same_column(&column.name));
            }
            let taken = self.columns.iter().any(|other| {
                other.original.as_deref() == Some(column.name.as_str()) && other.name != column.name
            });
            if taken {
                return Err(text::table_form_old_name(&column.name));
            }
            if removed.contains(&column.name) {
                return Err(text::table_form_removed_name(&column.name));
            }
        }
        if let Some(table) = base {
            for constraint in &table.constraints {
                if constraint.kind != ConstraintKind::Check {
                    continue;
                }
                if let Some(column) = removed
                    .iter()
                    .find(|name| references_column(&constraint.definition, self.dialect, name))
                {
                    return Err(text::table_form_check_removed(&constraint.name, column));
                }
            }
        }
        for index in &self.indexes {
            if index.complex {
                let unchanged = index.base.as_ref().is_some_and(|base| {
                    index.name == base.name
                        && index.unique == base.unique
                        && index.columns == base.parts.join(", ")
                });
                if !unchanged {
                    return Err(text::TABLE_FORM_COMPLEX_INDEX.to_owned());
                }
            }
        }
        // A hidden name of a SQLite foreign key takes no part in the checks of the names.
        let names = self.names_keys();
        let objects = self
            .indexes
            .iter()
            .map(|index| {
                (
                    index.name.clone(),
                    Some(&index.name),
                    &index.columns,
                    !index.complex,
                )
            })
            .chain(self.foreign.iter().enumerate().map(|(place, key)| {
                (
                    self.key_label(place),
                    names.then_some(&key.name),
                    &key.columns,
                    true,
                )
            }));
        let mut seen: Vec<&String> = Vec::new();
        for (place, (label, name, columns, validate)) in objects.enumerate() {
            if let Some(name) = name {
                if name.is_empty() {
                    return Err(text::table_form_no_object_name(place + 1));
                }
                if seen.contains(&name) {
                    return Err(text::table_form_same_object(name));
                }
                seen.push(name);
            }
            if !validate {
                continue;
            }
            let parts = names_of(columns);
            if parts.is_empty() {
                return Err(text::table_form_no_columns(&label));
            }
            if let Some(unknown) = parts
                .iter()
                .find(|part| !self.columns.iter().any(|column| &column.name == *part))
            {
                return Err(text::table_form_unknown_column(&label, unknown));
            }
        }
        for (place, key) in self.foreign.iter().enumerate() {
            if key.target.is_empty() {
                return Err(text::table_form_no_target(&self.key_label(place)));
            }
            let (columns, targets) = (names_of(&key.columns), names_of(&key.target_columns));
            if columns.len() != targets.len() {
                return Err(text::table_form_target_count(
                    &self.key_label(place),
                    columns.len(),
                    targets.len(),
                ));
            }
        }
        Ok(())
    }

    /// The table that the form shows, with the parts of the database that it does not show.
    fn edited_table(&self, renames: &[(String, String)]) -> Table {
        let dialect = self.dialect;
        let mut base = self
            .table
            .as_ref()
            .and_then(|table| self.current.tables.get(table))
            .cloned()
            .unwrap_or_default();
        for (old, new) in renames {
            super::edit::rename_column(&mut base, dialect, old, new);
        }
        let present = |name: &String| self.columns.iter().any(|column| &column.name == name);
        let columns: Vec<Column> = self
            .columns
            .iter()
            .map(|row| Column {
                name: row.name.clone(),
                ty: row.ty.clone(),
                // A key flag sets the NULL flag off.
                nullable: row.nullable,
                default: (!row.default.is_empty()).then(|| row.default.clone()),
                ..row.base.clone()
            })
            .collect();
        let keyed = |name: &String| self.columns.iter().any(|row| &row.name == name && row.key);
        let mut primary: Vec<String> = base
            .primary
            .iter()
            .filter(|name| keyed(name))
            .cloned()
            .collect();
        for row in &self.columns {
            if row.key && !primary.contains(&row.name) {
                primary.push(row.name.clone());
            }
        }
        let mut constraints: Vec<Constraint> = base
            .constraints
            .iter()
            .filter(|constraint| {
                constraint.kind != ConstraintKind::Foreign && constraint.columns.iter().all(present)
            })
            .cloned()
            .collect();
        constraints.extend(self.foreign.iter().map(|row| {
            let columns = names_of(&row.columns);
            let target = self.target_of(&row.target);
            let target_columns = names_of(&row.target_columns);
            let rule = ON_DELETE[row.on_delete];
            let same = base.constraints.iter().find(|constraint| {
                constraint.kind == ConstraintKind::Foreign
                    && constraint.name == row.name
                    && constraint.columns == columns
                    && constraint.target.as_ref() == Some(&target)
                    && constraint.target_columns == target_columns
            });
            match same {
                Some(found) => {
                    let mut kept = found.clone();
                    if on_delete(&kept.definition) != rule {
                        kept.definition = with_on_delete(&kept.definition, dialect, rule);
                    }
                    kept
                }
                None => Constraint {
                    name: row.name.clone(),
                    kind: ConstraintKind::Foreign,
                    definition: foreign_definition(
                        dialect,
                        &columns,
                        &target,
                        &target_columns,
                        rule,
                    ),
                    columns,
                    target: Some(target),
                    target_columns,
                },
            }
        }));
        let indexes = self
            .indexes
            .iter()
            .map(|row| {
                if row.complex
                    && let Some(base) = &row.base
                {
                    return base.clone();
                }
                let parts = names_of(&row.columns);
                let same = base.indexes.iter().find(|index| {
                    index.name == row.name && index.unique == row.unique && index.parts == parts
                });
                same.cloned().unwrap_or_else(|| Index {
                    name: row.name.clone(),
                    unique: row.unique,
                    definition: index_definition(dialect, &parts),
                    parts,
                })
            })
            .collect();
        Table {
            name: self.table.clone().unwrap_or_else(|| self.name.clone()),
            columns,
            primary,
            primary_name: base.primary_name.clone(),
            constraints,
            indexes,
            sql: base.sql.clone(),
            has_triggers: base.has_triggers,
        }
    }

    /// The target of a foreign key from its text: `table` or `schema.table`, with or
    /// without quotes. The form writes the target with quotes, and a name in quotes can
    /// contain a dot.
    fn target_of(&self, text: &str) -> Target {
        let quote = self.dialect.syntax().identifier_quote;
        let names: Vec<String> = sql::tokenize(text, self.dialect)
            .into_iter()
            .filter(|token| matches!(token.kind, TokenKind::Word | TokenKind::QuotedIdentifier))
            .map(|token| unquoted(&text[token.start()..token.end()], quote))
            .collect();
        match names.as_slice() {
            [schema, table] if *schema != self.schema => Target {
                schema: Some(schema.clone()),
                table: table.clone(),
            },
            [_, table] | [table] => Target {
                schema: None,
                table: table.clone(),
            },
            _ => Target {
                schema: None,
                table: text.to_owned(),
            },
        }
    }
}

fn target_name(target: &Target) -> String {
    match &target.schema {
        Some(schema) => format!("{schema}.{}", target.table),
        None => target.table.clone(),
    }
}

/// The names of a list separated by commas.
fn names_of(list: &str) -> Vec<String> {
    list.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}
