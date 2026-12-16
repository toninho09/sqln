//! The import dialog. It holds the choices of one file and writes nothing.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::catalog::RelationRef;
use crate::export::{Delimiter, NullText, resolve_path};
use crate::import::infer::{Kind, column_names, create_table_sql, infer};
use crate::import::statement::{Conflict, Target, TargetColumn, is_binary_type};
use crate::import::{
    DEFAULT_ERROR_LIMIT, DEFAULT_RECORD_MIB, Encoding, ImportChoices, ImportFormat, ImportJob,
    ImportMode, ImportProgress, Item, Probe, ReadOptions, log_path,
};
use crate::line_input::LineInput;
use crate::sql::Dialect;
use crate::text;
use sqln_core::cycle::{clamp_step, dialog_stops, next_choice, next_optional};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    File,
    Format,
    Columns,
    Options,
    Preview,
}

impl Section {
    pub const ALL: [Self; 5] = [
        Self::File,
        Self::Format,
        Self::Columns,
        Self::Options,
        Self::Preview,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// The sidebar. It is one place of the focus.
    Sections,
    File,
    Format,
    Encoding,
    Header,
    Delimiter,
    NullText,
    /// The list of the columns of the table.
    Columns,
    /// The choice between the table of the tab and a new table.
    Destination,
    /// The name of the new table.
    NewName,
    Mode,
    /// What a row with an existing key does.
    Conflict,
    Batch,
    /// The largest record of the file, in MiB.
    Record,
    Log,
    ErrorLimit,
    /// The rows of the preview.
    Preview,
    Import,
    Cancel,
}

impl Field {
    /// Returns true for a field that holds a path, with the file browser.
    pub fn is_path(self) -> bool {
        matches!(self, Self::File | Self::Log)
    }
}

/// What a row whose key exists in the table does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OnKey {
    #[default]
    Fail,
    Skip,
    Update,
}

impl OnKey {
    pub const ALL: [Self; 3] = [Self::Fail, Self::Skip, Self::Update];
}

pub enum ImportAction {
    None,
    Cancel,
    Import,
    /// Opens the file browser for the path.
    Browse,
}

/// One column of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableColumn {
    pub name: String,
    pub data_type: String,
}

/// The table of the dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportTable {
    /// The name that the title shows.
    pub name: String,
    /// The name of the table, as a statement writes it.
    pub table: String,
    pub dialect: Dialect,
    pub columns: Vec<TableColumn>,
    /// The schema of the table, for the table that the import creates beside it.
    pub schema: String,
}

/// Where the rows go: the table of the tab, or a table that the file creates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Destination {
    #[default]
    Existing,
    New,
}

/// A read of the start of a file. `serial` tells the answer of the last request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProbeRequest {
    pub serial: u64,
    pub path: PathBuf,
    pub options: ReadOptions,
    /// True lets the file choose its format.
    pub detect: bool,
}

/// Returns the full path of the text of a field.
fn full_path(text: &str) -> Option<PathBuf> {
    if text.trim().is_empty() {
        return None;
    }
    resolve_path(text, std::env::home_dir()).ok()
}

pub struct ImportForm {
    pub focus: Field,
    pub section: Section,
    pub format: ImportFormat,
    pub encoding: Encoding,
    pub header: bool,
    pub delimiter: Delimiter,
    pub null_text: NullText,
    pub mode: ImportMode,
    pub on_key: OnKey,
    /// The columns of the table that give the key of an update.
    pub keys: Vec<bool>,
    pub note: Option<String>,
    /// The column of the file for each column of the table.
    pub mapping: Vec<Option<usize>>,
    /// The selected row of the column list.
    pub column: usize,
    /// The first row and the first column that the preview shows.
    pub preview: (usize, usize),
    file: LineInput,
    batch: LineInput,
    record: LineInput,
    log: LineInput,
    limit: LineInput,
    table: ImportTable,
    /// The table that the file creates, while the destination is a new table.
    created: Option<ImportTable>,
    /// The kind of each column of `created`.
    kinds: Vec<Kind>,
    new_name: LineInput,
    probe: Option<Probe>,
    /// The path and the options of the last request.
    requested: (Option<PathBuf>, ReadOptions),
    /// The number of the request in progress. It stays `None` between requests.
    reading: Option<u64>,
    serial: u64,
    /// True asks for a read while the focus stays on the path.
    read_now: bool,
    /// False while the log follows the name of the file.
    log_edited: bool,
    /// The time in the name of the log.
    stamp: String,
}

/// The modes of a `_bulk` import, which has no transaction to undo the whole file.
const DOCUMENT_MODES: [ImportMode; 2] = [ImportMode::ByBatch, ImportMode::LogErrors];

/// Returns true when the import sends documents with `_bulk`.
fn is_documents(dialect: Dialect) -> bool {
    crate::dialect::features(dialect).import() == Some(crate::dialect::ImportStyle::Documents)
}

/// Returns true when the dialect can skip or update a row that exists.
fn has_upsert(dialect: Dialect) -> bool {
    crate::dialect::features(dialect).upsert().is_some()
}

/// Returns true when the dialog can create the table of the file.
fn can_create(dialect: Dialect) -> bool {
    crate::dialect::features(dialect).creates_table()
}

impl ImportForm {
    /// The focus starts on the path, because the dialog needs a file first.
    pub fn new(table: ImportTable, choices: &ImportChoices, stamp: &str) -> Self {
        let mut file = LineInput::default();
        if let Some(folder) = &choices.folder {
            file.set(&format!("{}/", folder.display()));
        }
        let mut batch = LineInput::default();
        batch.set(&choices.batch.to_string());
        let mut record = LineInput::default();
        record.set(&choices.record_mib.to_string());
        let mut limit = LineInput::default();
        limit.set(&DEFAULT_ERROR_LIMIT.to_string());
        let options = ReadOptions {
            encoding: choices.encoding,
            header: choices.header,
            delimiter: choices.delimiter,
            null_text: choices.null_text,
            dialect: table.dialect,
            record_mib: choices.record_mib,
            ..ReadOptions::default()
        };
        let mapping = vec![None; table.columns.len()];
        let documents = is_documents(table.dialect);
        Self {
            focus: Field::File,
            section: Section::File,
            format: options.format,
            encoding: options.encoding,
            header: options.header,
            delimiter: options.delimiter,
            null_text: options.null_text,
            // A `_bulk` import has no transaction, so it starts by batch.
            mode: if documents {
                ImportMode::ByBatch
            } else {
                ImportMode::default()
            },
            on_key: OnKey::Fail,
            keys: vec![false; table.columns.len()],
            note: documents.then(|| text::ELASTIC_ALL_OR_NOTHING.to_owned()),
            mapping,
            column: 0,
            preview: (0, 0),
            requested: (full_path(file.text()), options),
            file,
            batch,
            record,
            log: LineInput::default(),
            limit,
            table,
            created: None,
            kinds: Vec::new(),
            new_name: LineInput::default(),
            probe: None,
            reading: None,
            serial: 0,
            read_now: false,
            log_edited: false,
            stamp: stamp.to_owned(),
        }
    }

    /// Returns the table that receives the rows.
    pub fn table(&self) -> &ImportTable {
        self.created.as_ref().unwrap_or(&self.table)
    }

    /// Returns the name of the table shown in titles and confirmations.
    pub fn target_name(&self) -> &str {
        if self.created.is_some() {
            let name = self.new_name.text().trim();
            if !name.is_empty() {
                return name;
            }
            return text::VALUE_IMPORT_NEW;
        }
        &self.table.name
    }

    /// Returns true when the column list marks the key columns of an update.
    pub(crate) fn shows_keys(&self) -> bool {
        self.created.is_none() && self.on_key == OnKey::Update
    }

    pub fn destination(&self) -> Destination {
        if self.created.is_some() {
            Destination::New
        } else {
            Destination::Existing
        }
    }

    /// Returns the kind of a column of the new table.
    pub fn kind(&self, index: usize) -> Option<Kind> {
        self.kinds.get(index).copied()
    }

    pub fn probe(&self) -> Option<&Probe> {
        self.probe.as_ref()
    }

    pub fn is_reading(&self) -> bool {
        self.reading.is_some()
    }

    /// Returns the columns of the file.
    pub fn source_columns(&self) -> &[String] {
        self.probe.as_ref().map_or(&[], |probe| &probe.columns)
    }

    /// Returns the rows of the preview.
    pub fn rows(&self) -> &[Item] {
        self.probe.as_ref().map_or(&[], |probe| &probe.rows)
    }

    /// Returns the fields of the open section, in the order of the window.
    pub fn fields(&self) -> Vec<Field> {
        match self.section {
            Section::File => vec![Field::File, Field::Format],
            Section::Format => match self.format {
                ImportFormat::Csv => vec![
                    Field::Encoding,
                    Field::Header,
                    Field::Delimiter,
                    Field::NullText,
                ],
                ImportFormat::Tsv => vec![Field::Encoding, Field::Header, Field::NullText],
                ImportFormat::Json | ImportFormat::JsonLines => Vec::new(),
            },
            Section::Columns => {
                // The list comes first, so the first `Tab` keeps reaching the mapping. The
                // destination is drawn above it and comes after it in the order of the keys.
                let mut fields = vec![Field::Columns];
                if can_create(self.table.dialect) {
                    fields.push(Field::Destination);
                    if self.created.is_some() {
                        fields.push(Field::NewName);
                    }
                }
                fields
            }
            Section::Options => {
                let mut fields = vec![Field::Mode];
                fields.push(Field::Batch);
                if self.mode == ImportMode::LogErrors {
                    fields.extend([Field::Log, Field::ErrorLimit]);
                }
                fields.push(Field::Record);
                if has_upsert(self.table.dialect) && self.created.is_none() {
                    fields.push(Field::Conflict);
                }
                fields
            }
            Section::Preview => vec![Field::Preview],
        }
    }

    /// Returns a field of text, with the cursor position.
    pub fn input(&self, field: Field) -> Option<&LineInput> {
        match field {
            Field::File => Some(&self.file),
            Field::Batch => Some(&self.batch),
            Field::Record => Some(&self.record),
            Field::Log => Some(&self.log),
            Field::ErrorLimit => Some(&self.limit),
            Field::NewName => Some(&self.new_name),
            _ => None,
        }
    }

    fn input_mut(&mut self) -> Option<&mut LineInput> {
        match self.focus {
            Field::File => Some(&mut self.file),
            Field::Batch => Some(&mut self.batch),
            Field::Record => Some(&mut self.record),
            Field::Log => Some(&mut self.log),
            Field::ErrorLimit => Some(&mut self.limit),
            Field::NewName => Some(&mut self.new_name),
            _ => None,
        }
    }

    fn stops(&self) -> Vec<Field> {
        dialog_stops(
            [Field::Sections],
            self.fields(),
            [Field::Import, Field::Cancel],
        )
    }

    fn move_focus(&mut self, forward: bool) {
        self.focus = next_choice(&self.stops(), self.focus, forward);
    }

    /// Returns the columns of the table that receive values, in the order of the table.
    pub fn mapped(&self) -> Vec<(&TableColumn, usize)> {
        let pairs = self.table().columns.iter().zip(&self.mapping);
        pairs
            .filter_map(|(column, source)| source.map(|source| (column, source)))
            .collect()
    }

    fn step_list(&mut self, forward: bool) {
        self.column = clamp_step(self.column, self.table().columns.len(), forward);
    }

    fn scroll_rows(&mut self, forward: bool) {
        self.preview.0 = clamp_step(self.preview.0, self.rows().len(), forward);
    }

    fn scroll_columns(&mut self, forward: bool) {
        self.preview.1 = clamp_step(self.preview.1, self.mapped().len(), forward);
    }

    /// `Up` and `Down` open another section from the sidebar, and move the focus elsewhere.
    fn step(&mut self, forward: bool) {
        match self.focus {
            Field::Sections => self.section = next_choice(&Section::ALL, self.section, forward),
            Field::Columns => self.step_list(forward),
            Field::Preview => self.scroll_rows(forward),
            _ => self.move_focus(forward),
        }
    }

    fn change_source(&mut self, forward: bool) {
        let sources: Vec<usize> = (0..self.source_columns().len()).collect();
        if let Some(source) = self.mapping.get_mut(self.column) {
            *source = next_optional(&sources, *source, forward);
        }
    }

    /// The choices change with the side keys.
    fn change(&mut self, forward: bool) {
        match self.focus {
            Field::Format => {
                self.format = next_choice(&ImportFormat::ALL, self.format, forward);
            }
            Field::Encoding => self.encoding = next_choice(&Encoding::ALL, self.encoding, forward),
            Field::Header => self.header = !self.header,
            Field::Delimiter => {
                self.delimiter = next_choice(&Delimiter::ALL, self.delimiter, forward);
            }
            Field::NullText => {
                self.null_text = match self.null_text {
                    NullText::Empty => NullText::Word,
                    NullText::Word => NullText::Empty,
                };
            }
            Field::Mode => {
                let documents = is_documents(self.table.dialect);
                let modes: &[ImportMode] = if documents {
                    &DOCUMENT_MODES
                } else {
                    &ImportMode::ALL
                };
                self.mode = next_choice(modes, self.mode, forward);
                if documents {
                    self.note = Some(text::ELASTIC_ALL_OR_NOTHING.to_owned());
                }
            }
            Field::Conflict => {
                self.on_key = next_choice(&OnKey::ALL, self.on_key, forward);
                if self.on_key == OnKey::Update {
                    self.note = Some(text::IMPORT_KEY_HINT.to_owned());
                }
            }
            Field::Columns if self.created.is_some() => self.change_kind(forward),
            Field::Columns => self.change_source(forward),
            Field::Destination => self.change_destination(),
            Field::Preview => self.scroll_columns(forward),
            _ => {}
        }
    }

    /// Switches between the table of the tab and a table that the file creates.
    fn change_destination(&mut self) {
        if self.created.is_some() {
            self.created = None;
            self.kinds.clear();
            self.mapping = self.map_columns(self.source_columns());
            self.keys = vec![false; self.table.columns.len()];
            self.column = 0;
            self.note = None;
            return;
        }
        if self.source_columns().is_empty() {
            self.note = Some(text::IMPORT_NEW_NEEDS_FILE.to_owned());
            return;
        }
        if self.new_name.text().is_empty() {
            let stem = self.source_path().ok().and_then(|path| {
                path.file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
            });
            self.new_name.set(&stem.unwrap_or_default());
        }
        self.on_key = OnKey::Fail;
        self.created = Some(ImportTable {
            columns: Vec::new(),
            ..self.table.clone()
        });
        self.build_created(true);
        self.note = (crate::dialect::features(self.table.dialect).ddl_commits())
            .then(|| text::IMPORT_NEW_COMMITS.to_owned());
    }

    /// Fills the columns of the new table from the file. A new sample reads the kinds
    /// again, and a read of the same columns keeps the kinds that the user chose.
    fn build_created(&mut self, reinfer: bool) {
        let source = self.source_columns().to_vec();
        if reinfer || self.kinds.len() != source.len() {
            let rows: Vec<&[Option<String>]> = self
                .rows()
                .iter()
                .filter_map(|item| match item {
                    Item::Row(row) => Some(row.cells.as_slice()),
                    Item::Bad(_) => None,
                })
                .collect();
            self.kinds = infer(source.len(), rows);
        }
        let dialect = self.table.dialect;
        let columns = column_names(&source)
            .into_iter()
            .zip(&self.kinds)
            .map(|(name, kind)| TableColumn {
                name,
                data_type: kind.sql_type(dialect).to_owned(),
            })
            .collect();
        if let Some(created) = self.created.as_mut() {
            created.columns = columns;
        }
        self.mapping = (0..source.len()).map(Some).collect();
        if reinfer || self.keys.len() != source.len() {
            self.keys = vec![false; source.len()];
        }
        self.column = self.column.min(source.len().saturating_sub(1));
    }

    /// Gives the selected column of the new table the next or the last kind.
    fn change_kind(&mut self, forward: bool) {
        let Some(kind) = self.kinds.get(self.column).copied() else {
            return;
        };
        let next = next_choice(&Kind::ALL, kind, forward);
        self.kinds[self.column] = next;
        if let Some(column) = self
            .created
            .as_mut()
            .and_then(|created| created.columns.get_mut(self.column))
        {
            column.data_type = next.sql_type(self.table.dialect).to_owned();
        }
    }

    /// Returns true when the column of the table is a key of the update.
    pub fn is_key(&self, index: usize) -> bool {
        self.keys.get(index).copied().unwrap_or(false)
    }

    fn toggle_key(&mut self) {
        if let Some(key) = self.keys.get_mut(self.column) {
            *key = !*key;
        }
    }

    fn is_number_field(&self) -> bool {
        matches!(self.focus, Field::Batch | Field::Record | Field::ErrorLimit)
    }

    pub fn paste(&mut self, value: &str) {
        let line = value.lines().next().unwrap_or("");
        let digits: String = line.chars().filter(char::is_ascii_digit).collect();
        let text = if self.is_number_field() {
            digits.as_str()
        } else {
            line
        };
        self.log_edited |= self.focus == Field::Log;
        if let Some(input) = self.input_mut() {
            input.insert(text);
        }
    }

    /// Moves the cursor of the focused text to a character. The mouse uses this.
    pub fn set_cursor(&mut self, chars: usize) {
        if let Some(input) = self.input_mut() {
            input.set_cursor(chars);
        }
    }

    /// Puts the focus on one field. The mouse uses this.
    pub fn focus_on(&mut self, field: Field) {
        self.focus = field;
    }

    /// Opens one section and puts the focus on the sidebar. The mouse uses this.
    pub fn open_section(&mut self, index: usize) {
        if let Some(section) = Section::ALL.get(index) {
            self.section = *section;
        }
        self.focus = Field::Sections;
    }

    /// Selects one row of the column list. The mouse uses this.
    pub fn select_column(&mut self, index: usize) {
        self.focus = Field::Columns;
        self.column = index.min(self.table().columns.len().saturating_sub(1));
    }

    /// Acts on a click: a choice changes, a button runs.
    pub fn press(&mut self) -> ImportAction {
        match self.focus {
            Field::Import => ImportAction::Import,
            Field::Cancel => ImportAction::Cancel,
            field if self.input(field).is_none() => {
                self.change(true);
                ImportAction::None
            }
            _ => ImportAction::None,
        }
    }

    fn edit(&mut self, key: KeyEvent) {
        if self.is_number_field() && matches!(key.code, KeyCode::Char(c) if !c.is_ascii_digit()) {
            return;
        }
        let before = self.log.text().to_owned();
        let edits_log = self.focus == Field::Log;
        if let Some(input) = self.input_mut() {
            input.on_key(key);
        }
        self.log_edited |= edits_log && before != self.log.text();
    }

    pub fn on_key(&mut self, key: KeyEvent, vim: bool) -> ImportAction {
        self.note = None;
        let text = self.input(self.focus).is_some();
        match key.code {
            KeyCode::Esc => return ImportAction::Cancel,
            KeyCode::Enter if self.focus == Field::Import => return ImportAction::Import,
            KeyCode::Enter if self.focus == Field::Cancel => return ImportAction::Cancel,
            KeyCode::Char('o')
                if key.modifiers == KeyModifiers::CONTROL && self.focus.is_path() =>
            {
                return ImportAction::Browse;
            }
            KeyCode::Enter | KeyCode::Tab => self.move_focus(true),
            KeyCode::BackTab => self.move_focus(false),
            KeyCode::Down => self.step(true),
            KeyCode::Up => self.step(false),
            KeyCode::Char('j') if vim && !text => self.step(true),
            KeyCode::Char('k') if vim && !text => self.step(false),
            KeyCode::Char(' ') if self.focus == Field::Columns && self.shows_keys() => {
                self.toggle_key();
            }
            KeyCode::Left if !text => self.change(false),
            KeyCode::Right if !text => self.change(true),
            KeyCode::Char('h') if vim && !text => self.change(false),
            KeyCode::Char('l') if vim && !text => self.change(true),
            _ => self.edit(key),
        }
        ImportAction::None
    }

    /// Returns the start of the file browser: the text of the focused path, and true
    /// when the path can name a new file. Only the log can do that.
    pub fn browser_start(&self) -> (&str, bool) {
        if self.focus == Field::Log {
            (self.log.text(), true)
        } else {
            (self.file.text(), false)
        }
    }

    /// Writes the choice of the file browser in the focused path.
    pub fn set_path(&mut self, path: &str) {
        if self.focus == Field::Log {
            self.log.set(path);
            self.log_edited = true;
        } else {
            self.file.set(path);
            self.read_now = true;
        }
    }

    /// Returns the text of the path, as the user sees it.
    pub fn path_text(&self) -> &str {
        self.file.text()
    }

    /// The record limit, or the default while the field has no valid number.
    fn record_mib(&self) -> usize {
        Self::number(&self.record, text::FIELD_IMPORT_RECORD).unwrap_or(DEFAULT_RECORD_MIB)
    }

    fn read_options(&self) -> ReadOptions {
        ReadOptions {
            format: self.format,
            encoding: self.encoding,
            header: self.header,
            delimiter: self.delimiter,
            null_text: self.null_text,
            dialect: self.table.dialect,
            keep_source: false,
            record_mib: self.record_mib(),
        }
    }

    /// Returns the read that the fields ask for. The path waits for the end of its edit,
    /// so a read does not start at each key.
    pub fn probe_request(&mut self) -> Option<ProbeRequest> {
        if self.focus == Field::File && !std::mem::take(&mut self.read_now) {
            return None;
        }
        if self.focus == Field::Record {
            return None;
        }
        let path = full_path(self.file.text());
        let options = self.read_options();
        if (path.as_ref(), options) == (self.requested.0.as_ref(), self.requested.1) {
            return None;
        }
        let detect = path != self.requested.0;
        self.requested = (path.clone(), options);
        if detect && !self.log_edited {
            let shown = path.as_deref().map(|path| log_path(path, &self.stamp));
            self.log
                .set(&shown.unwrap_or_default().display().to_string());
        }
        let Some(path) = path else {
            self.probe = None;
            self.reading = None;
            return None;
        };
        self.serial += 1;
        self.reading = Some(self.serial);
        Some(ProbeRequest {
            serial: self.serial,
            path,
            options,
            detect,
        })
    }

    /// Finds the mapping of new columns: by name, or by position without names.
    fn map_columns(&self, columns: &[String]) -> Vec<Option<usize>> {
        let named = !self.format.is_delimited() || self.header;
        let by_name = |name: &str| {
            let lower = name.to_lowercase();
            columns
                .iter()
                .position(|column| column == name)
                .or_else(|| columns.iter().position(|c| c.to_lowercase() == lower))
        };
        let table = self.table().columns.iter().enumerate();
        table
            .map(|(index, column)| {
                if named {
                    by_name(&column.name)
                } else {
                    (index < columns.len()).then_some(index)
                }
            })
            .collect()
    }

    /// Takes the answer of a read. New columns restart the mapping, and an old answer
    /// leaves the form as it is.
    pub fn on_probe(&mut self, serial: u64, probe: Probe) {
        if self.reading != Some(serial) {
            return;
        }
        self.reading = None;
        self.format = probe.options.format;
        self.delimiter = probe.options.delimiter;
        // Only the file gives these two. Another field can have a new value since the
        // request, and it needs its own read.
        self.requested.1.format = probe.options.format;
        self.requested.1.delimiter = probe.options.delimiter;
        let changed = self.source_columns() != probe.columns;
        if changed {
            self.mapping = self.map_columns(&probe.columns);
        }
        self.preview = (0, 0);
        self.probe = Some(probe);
        if self.created.is_some() {
            self.build_created(changed);
        }
    }

    fn number(input: &LineInput, name: &str) -> Result<usize, String> {
        match input.text().trim().parse::<usize>() {
            Ok(value) if value > 0 => Ok(value),
            _ => Err(text::settings_number(name)),
        }
    }

    /// Returns the path of the source, or the text of the problem.
    pub fn source_path(&self) -> Result<PathBuf, String> {
        full_path(self.file.text()).ok_or_else(|| text::IMPORT_NO_FILE.to_owned())
    }

    /// Returns the name of the table as a statement writes it, and the statement that
    /// creates the table when the destination is a new table.
    fn destination_sql(&self) -> Result<(String, Option<String>), String> {
        let Some(created) = &self.created else {
            return Ok((self.table.table.clone(), None));
        };
        let name = self.new_name.text().trim();
        if name.is_empty() {
            return Err(text::IMPORT_NO_NAME.to_owned());
        }
        let relation = RelationRef {
            schema: created.schema.clone(),
            relation: name.to_owned(),
        };
        let dialect = created.dialect;
        let columns: Vec<(String, Kind)> = created
            .columns
            .iter()
            .zip(&self.kinds)
            .map(|(column, kind)| (column.name.clone(), *kind))
            .collect();
        let sql = create_table_sql(dialect, &created.schema, name, &columns);
        Ok((crate::sql::from_clause(&relation, dialect), Some(sql)))
    }

    /// Returns what a row with an existing key does, or the text of the problem.
    fn conflict(&self, columns: &[TargetColumn]) -> Result<Conflict, String> {
        if self.created.is_some() || !has_upsert(self.table.dialect) {
            return Ok(Conflict::Fail);
        }
        match self.on_key {
            OnKey::Fail => Ok(Conflict::Fail),
            OnKey::Skip => Ok(Conflict::Skip),
            OnKey::Update => {
                let keys: Vec<String> = self
                    .table()
                    .columns
                    .iter()
                    .enumerate()
                    .filter(|(index, column)| {
                        self.is_key(*index)
                            && columns.iter().any(|mapped| mapped.name == column.name)
                    })
                    .map(|(_, column)| column.name.clone())
                    .collect();
                if keys.is_empty() {
                    return Err(text::IMPORT_NO_KEY.to_owned());
                }
                Ok(Conflict::Update(keys))
            }
        }
    }

    /// Returns the work of the dialog, or the text of the first problem.
    pub fn job(&self) -> Result<ImportJob, String> {
        let path = self.source_path()?;
        // The columns and the mapping belong to the file and the options of the last read.
        let current = (Some(&path), self.read_options());
        if self.is_reading() || current != (self.requested.0.as_ref(), self.requested.1) {
            return Err(text::IMPORT_READING.to_owned());
        }
        if self.source_columns().is_empty() {
            let failure = self.probe.as_ref().and_then(|probe| probe.failure.clone());
            return Err(failure.unwrap_or_else(|| text::IMPORT_NO_COLUMNS.to_owned()));
        }
        let columns: Vec<TargetColumn> = self
            .mapped()
            .into_iter()
            .map(|(column, source)| TargetColumn {
                name: column.name.clone(),
                binary: is_binary_type(&column.data_type),
                source,
            })
            .collect();
        if columns.is_empty() {
            return Err(text::IMPORT_NO_MAPPING.to_owned());
        }
        let conflict = self.conflict(&columns)?;
        let (table, create) = self.destination_sql()?;
        let batch = Self::number(&self.batch, text::FIELD_IMPORT_BATCH)?;
        Self::number(&self.record, text::FIELD_IMPORT_RECORD)?;
        let error_limit = Self::number(&self.limit, text::FIELD_IMPORT_LIMIT)?;
        let log = full_path(self.log.text())
            .filter(|_| self.mode == ImportMode::LogErrors)
            .unwrap_or_else(|| log_path(&path, &self.stamp));
        Ok(ImportJob {
            read: self.read_options(),
            columns: self.source_columns().to_vec(),
            target: Target {
                table,
                columns,
                dialect: self.table.dialect,
                base64: !self.format.is_delimited(),
                conflict,
            },
            create,
            mode: self.mode,
            batch,
            error_limit,
            log,
            path,
            progress: Arc::new(ImportProgress::default()),
        })
    }

    /// Returns what the next dialog of this kind starts with.
    pub fn choices(&self, source: &Path) -> ImportChoices {
        let batch = Self::number(&self.batch, text::FIELD_IMPORT_BATCH);
        ImportChoices {
            encoding: self.encoding,
            header: self.header,
            delimiter: self.delimiter,
            null_text: self.null_text,
            batch: batch.unwrap_or(ImportChoices::default().batch),
            record_mib: self.record_mib(),
            folder: source.parent().map(Path::to_path_buf),
        }
    }
}
