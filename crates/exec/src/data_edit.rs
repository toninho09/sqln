//! Pending table changes and SQL that identifies rows by their original primary key.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::catalog::RelationRef;
use crate::compare::schema::{self, Table};
use crate::dialect::{Family, family};
use crate::grid::{
    Budget, Reservation, ResultTable, Row, RowWriter, Value, parse_hex, printable, row_cost,
};
use crate::sql::from_clause;
use crate::sql::literal::{is_number, value_literal};
use crate::sql::{Dialect, quote_identifier};
use crate::text;

pub use crate::grid::SavedRow;

/// The reason that refuses a change of the grid, or the SQL of a change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditError {
    /// The memory budget of the grid cannot hold the changed row.
    Budget,
    RowDeleted,
    /// A load of the table holds the rows.
    TableBusy,
    /// The table has no primary key, or the row has no value for it.
    NoKey,
    /// The columns of the grid no longer match the table.
    SchemaChanged,
    /// A key, automatic, or generated column.
    Protected,
    /// A bit column, which has no binary editor.
    Bit,
    /// Hex text that is not a binary value.
    Hex,
    NotNull,
    NoChanges,
    NoCell,
    /// The cell has no pending change to revert.
    Unchanged,
    /// The pasted block does not fit in the loaded rows and columns.
    OutOfRange,
    /// A pending insert lacks a value for the named column.
    InsertNeeds(String),
}

impl std::fmt::Display for EditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match self {
            Self::Budget => text::EDIT_BUDGET,
            Self::RowDeleted => text::EDIT_ROW_DELETED,
            Self::TableBusy => text::TABLE_BUSY,
            Self::NoKey => text::EDIT_NO_KEY,
            Self::SchemaChanged => text::EDIT_SCHEMA_CHANGED,
            Self::Protected => text::EDIT_PROTECTED,
            Self::Bit => text::EDIT_BIT,
            Self::Hex => text::EDIT_HEX_INVALID,
            Self::NotNull => text::EDIT_NOT_NULL,
            Self::NoChanges => text::EDIT_NO_CHANGES,
            Self::NoCell => text::EDIT_NO_CELL,
            Self::Unchanged => text::EDIT_CELL_UNCHANGED,
            Self::OutOfRange => text::EDIT_PASTE_OUT_OF_RANGE,
            Self::InsertNeeds(name) => return f.write_str(&text::edit_insert_needs(name)),
        };
        f.write_str(message)
    }
}

impl std::error::Error for EditError {}

impl From<EditError> for String {
    fn from(error: EditError) -> Self {
        error.to_string()
    }
}

#[derive(Debug)]
pub struct PendingRow {
    pub original: Arc<SavedRow>,
    pub current: Arc<SavedRow>,
    pub columns: BTreeSet<usize>,
}

/// One pending insert row: the submitted values and the columns the user provided.
/// The grid holds the same values, and the snapshot freezes what a review shows.
#[derive(Debug)]
pub struct InsertRow {
    pub current: Arc<SavedRow>,
    pub columns: BTreeSet<usize>,
}

/// The pending state of one whole row of the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowMark {
    Insert,
    Delete,
}

/// The answer of a delete toggle: the new state of the row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeleteToggle {
    Marked,
    Unmarked,
    /// A pending insert row left the grid, so no statement will run for it.
    RemovedInsert,
}

#[derive(Debug, Default)]
pub struct Edits {
    pub rows: BTreeMap<usize, PendingRow>,
    /// The rows marked for delete, with the original row that the executor verifies.
    pub deletes: BTreeMap<usize, Arc<SavedRow>>,
    /// The rows appended for insert. A column without a provided value uses the
    /// default of the table.
    pub inserts: BTreeMap<usize, InsertRow>,
}

/// Returns the row with one replaced cell, and reserves it in the budget of the grid.
/// It returns the row, its snapshot, and the reserved bytes.
fn replaced_row(
    old: &Row,
    col: usize,
    value: Value<'_>,
    budget: &Arc<Budget>,
) -> Result<(Row, Arc<SavedRow>, usize), EditError> {
    let next: Row = old
        .cells()
        .enumerate()
        .map(|(i, old)| if i == col { value } else { old })
        .collect();
    let snapshot = SavedRow::reserve(next.clone(), budget).map_err(|_| EditError::Budget)?;
    let Reservation::Accepted(bytes) = budget.reserve(&next) else {
        return Err(EditError::Budget);
    };
    Ok((next, snapshot, bytes))
}

impl Edits {
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.deletes.is_empty() && self.inserts.is_empty()
    }

    pub fn cells(&self) -> usize {
        self.rows
            .values()
            .map(|row| row.columns.len())
            .sum::<usize>()
            + self
                .inserts
                .values()
                .map(|row| row.columns.len())
                .sum::<usize>()
    }

    pub fn changed(&self, row: usize, col: usize) -> bool {
        self.rows
            .get(&row)
            .is_some_and(|row| row.columns.contains(&col))
            || self
                .inserts
                .get(&row)
                .is_some_and(|row| row.columns.contains(&col))
    }

    /// Returns which columns hold a changed cell.
    pub fn changed_columns(&self, columns: usize) -> Vec<bool> {
        let mut changed = vec![false; columns];
        for column in self
            .rows
            .values()
            .flat_map(|row| row.columns.iter())
            .chain(self.inserts.values().flat_map(|row| row.columns.iter()))
        {
            if let Some(flag) = changed.get_mut(*column) {
                *flag = true;
            }
        }
        changed
    }

    pub fn is_insert(&self, row: usize) -> bool {
        self.inserts.contains_key(&row)
    }

    /// The mark of one whole row: a pending insert or a pending delete.
    pub fn row_mark(&self, row: usize) -> Option<RowMark> {
        if self.inserts.contains_key(&row) {
            Some(RowMark::Insert)
        } else if self.deletes.contains_key(&row) {
            Some(RowMark::Delete)
        } else {
            None
        }
    }

    /// Collects the pending changes in apply order: updates, deletes, then inserts.
    pub fn changes(&self) -> Vec<Change> {
        let mut changes: Vec<_> = self
            .rows
            .values()
            .map(|pending| {
                Change::Update(Patch {
                    original: pending.original.clone(),
                    current: pending.current.clone(),
                    columns: pending.columns.clone(),
                })
            })
            .collect();
        changes.extend(self.deletes.values().map(|original| Change::Delete {
            original: original.clone(),
        }));
        changes.extend(self.inserts.values().map(|pending| Change::Insert {
            current: pending.current.clone(),
            columns: pending.columns.clone(),
        }));
        changes
    }

    /// Replaces one visible value, but keeps the first database row unchanged.
    pub fn set(
        &mut self,
        table: &mut ResultTable,
        row: usize,
        col: usize,
        value: Value<'_>,
        budget: &Arc<Budget>,
    ) -> Result<(), EditError> {
        if self.deletes.contains_key(&row) {
            return Err(EditError::RowDeleted);
        }
        let old = table.rows.get(row).ok_or(EditError::NoCell)?;
        if old.get(col).ok_or(EditError::NoCell)? == value {
            return Ok(());
        }
        let (next, snapshot, bytes) = replaced_row(old, col, value, budget)?;
        let old_bytes = row_cost(old);
        let old = std::mem::replace(&mut table.rows[row], next);
        table.bytes = table.bytes - old_bytes + bytes;
        let pending = match self.rows.entry(row) {
            std::collections::btree_map::Entry::Vacant(entry) => entry.insert(PendingRow {
                original: SavedRow::adopt(old, old_bytes, budget),
                current: snapshot.clone(),
                columns: BTreeSet::new(),
            }),
            std::collections::btree_map::Entry::Occupied(entry) => {
                budget.release(old_bytes);
                entry.into_mut()
            }
        };
        pending.current = snapshot;
        let current = &table.rows[row];
        if pending.original.row.get(col) == current.get(col) {
            pending.columns.remove(&col);
        } else {
            pending.columns.insert(col);
        }
        if pending.columns.is_empty() {
            self.rows.remove(&row);
        }
        table.refresh_row_width(row);
        Ok(())
    }

    /// Applies a TSV block as pending changes, anchored at `(row, col)`. All cells
    /// validate and reserve memory before the grid changes, so a refusal leaves it
    /// unchanged. It returns the number of cells that changed.
    pub fn paste_block(
        &mut self,
        table: &mut ResultTable,
        metadata: &Metadata,
        row: usize,
        col: usize,
        block: &[Vec<String>],
        budget: &Arc<Budget>,
    ) -> Result<usize, EditError> {
        if !metadata.matches(&table.columns) {
            return Err(EditError::SchemaChanged);
        }
        struct Op {
            row: usize,
            col: usize,
            text: String,
            number: bool,
            binary: Option<Vec<u8>>,
        }
        let mut ops = Vec::new();
        for (offset, cells) in block.iter().enumerate() {
            let target_row = row.checked_add(offset).ok_or(EditError::OutOfRange)?;
            if target_row >= table.rows.len() {
                return Err(EditError::OutOfRange);
            }
            let insert = self.inserts.contains_key(&target_row);
            for (at, text) in cells.iter().enumerate() {
                let target_col = col.checked_add(at).ok_or(EditError::OutOfRange)?;
                let current = table.rows[target_row]
                    .get(target_col)
                    .ok_or(EditError::OutOfRange)?;
                let binary = metadata.binary(target_col) || matches!(current, Value::Binary(_));
                let bytes = binary
                    .then(|| parse_hex(text).map_err(|_| EditError::Hex))
                    .transpose()?;
                // A number follows the column in a NULL cell or a pending insert row,
                // and the shape of the cell otherwise.
                let numeric = if insert {
                    metadata.numeric(target_col)
                } else {
                    keeps_number(Some(metadata), Some(&current), target_col)
                };
                let number = !binary && numeric && is_number(text);
                let value = if let Some(bytes) = &bytes {
                    Value::binary(bytes)
                } else if number {
                    Value::Number(text)
                } else {
                    Value::Text(text)
                };
                if value == current {
                    continue;
                }
                if self.deletes.contains_key(&target_row) {
                    return Err(EditError::RowDeleted);
                }
                if insert {
                    metadata.editable_insert(&table.columns, target_col)?;
                } else {
                    metadata.editable(&table.columns, &table.rows[target_row], target_col)?;
                }
                ops.push(Op {
                    row: target_row,
                    col: target_col,
                    text: text.clone(),
                    number,
                    binary: bytes,
                });
            }
        }
        if ops.is_empty() {
            return Ok(0);
        }
        struct Plan {
            row: usize,
            old_bytes: usize,
            next: Row,
            new_bytes: usize,
            snapshot: Arc<SavedRow>,
            insert: bool,
            columns: BTreeSet<usize>,
            cells: usize,
        }
        let mut reserved_rows = Vec::new();
        let planned = (|| -> Result<Vec<Plan>, EditError> {
            let mut plans = Vec::new();
            let mut start = 0usize;
            while start < ops.len() {
                let target = ops[start].row;
                let end = ops[start..]
                    .iter()
                    .position(|op| op.row != target)
                    .map_or(ops.len(), |at| start + at);
                let group = &ops[start..end];
                let old = table.rows.get(target).ok_or(EditError::OutOfRange)?;
                let old_bytes = row_cost(old);
                let next: Row = {
                    let mut at = 0usize;
                    old.cells()
                        .enumerate()
                        .map(|(index, value)| {
                            if let Some(op) = group.get(at).filter(|op| op.col == index) {
                                at += 1;
                                match &op.binary {
                                    Some(bytes) => Value::binary(bytes),
                                    None if op.number => Value::Number(op.text.as_str()),
                                    None => Value::Text(op.text.as_str()),
                                }
                            } else {
                                value
                            }
                        })
                        .collect()
                };
                let insert = self.inserts.contains_key(&target);
                let columns: BTreeSet<usize> = if insert {
                    let mut columns = self
                        .inserts
                        .get(&target)
                        .map_or_else(BTreeSet::new, |pending| pending.columns.clone());
                    for op in group {
                        if op.number || !op.text.is_empty() {
                            columns.insert(op.col);
                        } else {
                            columns.remove(&op.col);
                        }
                    }
                    columns
                } else {
                    let original = self
                        .rows
                        .get(&target)
                        .map_or(old, |pending| &pending.original.row);
                    original
                        .cells()
                        .zip(next.cells())
                        .enumerate()
                        .filter(|(_, (before, after))| before != after)
                        .map(|(index, _)| index)
                        .collect()
                };
                let snapshot =
                    SavedRow::reserve(next.clone(), budget).map_err(|_| EditError::Budget)?;
                let Reservation::Accepted(new_bytes) = budget.reserve(&next) else {
                    return Err(EditError::Budget);
                };
                reserved_rows.push(new_bytes);
                plans.push(Plan {
                    row: target,
                    old_bytes,
                    next,
                    new_bytes,
                    snapshot,
                    insert,
                    columns,
                    cells: group.len(),
                });
                start = end;
            }
            Ok(plans)
        })();
        let plans = match planned {
            Ok(plans) => plans,
            Err(error) => {
                for bytes in reserved_rows {
                    budget.release(bytes);
                }
                return Err(error);
            }
        };
        reserved_rows.clear();
        let mut changed = 0usize;
        for plan in plans {
            let Plan {
                row: target,
                old_bytes,
                next,
                new_bytes,
                snapshot,
                insert,
                columns,
                cells,
            } = plan;
            let old = std::mem::replace(&mut table.rows[target], next);
            table.bytes = table.bytes - old_bytes + new_bytes;
            budget.release(old_bytes);
            if insert {
                drop(old);
                if let Some(pending) = self.inserts.get_mut(&target) {
                    pending.current = snapshot;
                    pending.columns = columns;
                }
            } else if let std::collections::btree_map::Entry::Vacant(entry) =
                self.rows.entry(target)
            {
                entry.insert(PendingRow {
                    original: SavedRow::adopt(old, old_bytes, budget),
                    current: snapshot,
                    columns,
                });
            } else {
                drop(old);
                let mut empty = false;
                if let Some(pending) = self.rows.get_mut(&target) {
                    pending.current = snapshot;
                    pending.columns = columns;
                    empty = pending.columns.is_empty();
                }
                if empty {
                    self.rows.remove(&target);
                }
            }
            table.refresh_row_width(target);
            changed += cells;
        }
        Ok(changed)
    }

    /// Restores one cell to its original value, or clears one column of a pending
    /// insert row. A cell without a pending change keeps the table unchanged.
    pub fn revert_cell(
        &mut self,
        table: &mut ResultTable,
        row: usize,
        col: usize,
        budget: &Arc<Budget>,
    ) -> Result<(), EditError> {
        if self.deletes.contains_key(&row) {
            return Err(EditError::RowDeleted);
        }
        table
            .rows
            .get(row)
            .ok_or(EditError::NoCell)?
            .get(col)
            .ok_or(EditError::NoCell)?;
        if self.inserts.contains_key(&row) {
            let provided = self
                .inserts
                .get(&row)
                .is_some_and(|pending| pending.columns.contains(&col));
            if !provided {
                return Err(EditError::Unchanged);
            }
            return self.set_insert(table, row, col, Value::Text(""), budget);
        }
        let next = {
            let pending = self.rows.get(&row).ok_or(EditError::Unchanged)?;
            if !pending.columns.contains(&col) {
                return Err(EditError::Unchanged);
            }
            let original = pending.original.row.get(col).ok_or(EditError::NoCell)?;
            let old = table.rows.get(row).ok_or(EditError::NoCell)?;
            old.cells()
                .enumerate()
                .map(|(i, value)| if i == col { original } else { value })
                .collect::<Row>()
        };
        let snapshot = SavedRow::reserve(next.clone(), budget).map_err(|_| EditError::Budget)?;
        let Reservation::Accepted(bytes) = budget.reserve(&next) else {
            return Err(EditError::Budget);
        };
        let old_bytes = row_cost(&table.rows[row]);
        table.rows[row] = next;
        table.bytes = table.bytes - old_bytes + bytes;
        budget.release(old_bytes);
        let empty = if let Some(pending) = self.rows.get_mut(&row) {
            pending.current = snapshot;
            pending.columns.remove(&col);
            pending.columns.is_empty()
        } else {
            false
        };
        if empty {
            self.rows.remove(&row);
        }
        table.refresh_row_width(row);
        Ok(())
    }

    /// Replaces one value of a pending insert row. An empty text leaves the provided
    /// set, so the column uses the default of the table.
    pub fn set_insert(
        &mut self,
        table: &mut ResultTable,
        row: usize,
        col: usize,
        value: Value<'_>,
        budget: &Arc<Budget>,
    ) -> Result<(), EditError> {
        let old = table.rows.get(row).ok_or(EditError::NoCell)?;
        if old.get(col).ok_or(EditError::NoCell)? == value {
            return Ok(());
        }
        let (next, snapshot, bytes) = replaced_row(old, col, value, budget)?;
        let old_bytes = row_cost(old);
        table.rows[row] = next;
        table.bytes = table.bytes - old_bytes + bytes;
        budget.release(old_bytes);
        let pending = self.inserts.entry(row).or_insert_with(|| InsertRow {
            current: snapshot.clone(),
            columns: BTreeSet::new(),
        });
        pending.current = snapshot;
        if matches!(value, Value::Text("")) {
            pending.columns.remove(&col);
        } else {
            pending.columns.insert(col);
        }
        table.refresh_row_width(row);
        Ok(())
    }

    /// Appends one pending insert row of empty cells. It returns the place of the row.
    pub fn new_row(
        &mut self,
        table: &mut ResultTable,
        budget: &Arc<Budget>,
    ) -> Result<usize, EditError> {
        let mut cells = RowWriter::default();
        for _ in 0..table.columns.len() {
            cells.push(Value::Text(""));
        }
        let row = cells.finish();
        let snapshot = SavedRow::reserve(row.clone(), budget).map_err(|_| EditError::Budget)?;
        // The row of the grid has its own cost, as a loaded row does. Its removal
        // releases that cost.
        let Reservation::Accepted(bytes) = budget.reserve(&row) else {
            return Err(EditError::Budget);
        };
        let index = table.rows.len();
        table.append(vec![row], bytes);
        self.inserts.insert(
            index,
            InsertRow {
                current: snapshot,
                columns: BTreeSet::new(),
            },
        );
        Ok(index)
    }

    /// Toggles the delete mark of one row. A row with cell changes returns to its
    /// original values, because the delete wins. A pending insert row leaves the grid.
    #[expect(clippy::expect_used, reason = "the owner count is checked first")]
    pub fn toggle_delete(
        &mut self,
        table: &mut ResultTable,
        row: usize,
        budget: &Arc<Budget>,
    ) -> Result<DeleteToggle, EditError> {
        if self.inserts.contains_key(&row) {
            self.remove_insert(table, row, budget);
            // The rows after the removed one take its place.
            let later: Vec<usize> = self.inserts.range(row + 1..).map(|(key, _)| *key).collect();
            for key in later {
                if let Some(value) = self.inserts.remove(&key) {
                    self.inserts.insert(key - 1, value);
                }
            }
            table.invalidate();
            return Ok(DeleteToggle::RemovedInsert);
        }
        if self.deletes.remove(&row).is_some() {
            return Ok(DeleteToggle::Unmarked);
        }
        if let Some(pending) = self.rows.remove(&row) {
            if Arc::strong_count(&pending.original) != 1 {
                self.rows.insert(row, pending);
                return Err(EditError::TableBusy);
            }
            // The delete snapshot comes first: a refusal keeps the cell changes.
            let snapshot = match SavedRow::reserve(pending.original.row.clone(), budget) {
                Ok(snapshot) => snapshot,
                Err(_) => {
                    self.rows.insert(row, pending);
                    return Err(EditError::Budget);
                }
            };
            let saved = Arc::try_unwrap(pending.original).expect("the owner count is checked");
            let (saved, bytes) = saved.take();
            let current = std::mem::replace(&mut table.rows[row], saved);
            let current_bytes = row_cost(&current);
            budget.release(current_bytes);
            table.bytes = table.bytes - current_bytes + bytes;
            table.refresh_row_width(row);
            self.deletes.insert(row, snapshot);
            table.invalidate();
            return Ok(DeleteToggle::Marked);
        }
        let original = table.rows.get(row).ok_or(EditError::NoCell)?.clone();
        let original = SavedRow::reserve(original, budget).map_err(|_| EditError::Budget)?;
        self.deletes.insert(row, original);
        table.invalidate();
        Ok(DeleteToggle::Marked)
    }

    /// Removes one pending insert row from the grid and frees its cost.
    fn remove_insert(&mut self, table: &mut ResultTable, row: usize, budget: &Arc<Budget>) {
        self.inserts.remove(&row);
        if let Some(current) = table.rows.get(row).cloned() {
            let bytes = row_cost(&current);
            table.rows.remove(row);
            table.bytes -= bytes;
            budget.release(bytes);
        }
    }

    #[expect(clippy::expect_used, reason = "the owner count is checked first")]
    pub fn discard(
        &mut self,
        table: &mut ResultTable,
        budget: &Arc<Budget>,
    ) -> Result<(), EditError> {
        if self
            .rows
            .values()
            .any(|pending| Arc::strong_count(&pending.original) != 1)
        {
            return Err(EditError::TableBusy);
        }
        for (index, pending) in std::mem::take(&mut self.rows) {
            let saved = Arc::try_unwrap(pending.original).expect("the owner count is checked");
            let (saved, bytes) = saved.take();
            let old = std::mem::replace(&mut table.rows[index], saved);
            let old_bytes = row_cost(&old);
            budget.release(old_bytes);
            table.bytes = table.bytes - old_bytes + bytes;
        }
        self.deletes.clear();
        // The insert rows leave from the end, so the places of the others stay.
        for index in self.inserts.keys().rev().copied().collect::<Vec<_>>() {
            self.remove_insert(table, index, budget);
        }
        self.inserts.clear();
        self.rows.clear();
        table.invalidate();
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Metadata {
    pub relation: RelationRef,
    pub dialect: Dialect,
    pub table: Table,
}

/// Returns true when a number written in a cell keeps the number shape: a cell
/// holding a number keeps it, a NULL cell follows the column, and any other cell
/// keeps its text shape.
pub fn keeps_number(metadata: Option<&Metadata>, current: Option<&Value>, col: usize) -> bool {
    match current {
        Some(Value::Number(_)) => true,
        Some(Value::Null) | None => metadata.is_some_and(|metadata| metadata.numeric(col)),
        _ => false,
    }
}

impl Metadata {
    /// Returns true when the columns of the grid still match the table definition.
    pub fn matches(&self, columns: &[String]) -> bool {
        columns.len() == self.table.columns.len()
            && columns
                .iter()
                .zip(&self.table.columns)
                .all(|(name, column)| name == &column.name)
    }

    pub fn from_rows(
        relation: RelationRef,
        dialect: Dialect,
        rows: Vec<Row>,
    ) -> Result<Self, EditError> {
        let mut model = schema::build(dialect, &relation.schema, &[rows]);
        let table = model
            .tables
            .remove(&relation.relation)
            .ok_or(EditError::NoKey)?;
        if table.primary.is_empty() {
            return Err(EditError::NoKey);
        }
        Ok(Self {
            relation,
            dialect,
            table,
        })
    }

    pub fn editable(&self, columns: &[String], row: &Row, col: usize) -> Result<(), EditError> {
        if columns.len() != self.table.columns.len()
            || columns
                .iter()
                .zip(&self.table.columns)
                .any(|(name, column)| *name != column.name)
        {
            return Err(EditError::SchemaChanged);
        }
        for key in &self.table.primary {
            let index = columns
                .iter()
                .position(|name| name == key)
                .ok_or(EditError::NoKey)?;
            if row.get(index).is_none_or(|value| value == Value::Null) {
                return Err(EditError::NoKey);
            }
        }
        let column = self
            .table
            .column(columns.get(col).ok_or(EditError::NoCell)?)
            .ok_or(EditError::NoCell)?;
        if self.table.primary.contains(&column.name)
            || column.auto.is_some()
            || column.generated.is_some()
        {
            return Err(EditError::Protected);
        }
        if self.bit(col) {
            return Err(EditError::Bit);
        }
        Ok(())
    }

    /// Returns true when the type of the column holds bytes. The hex editor serves
    /// these columns.
    pub fn binary(&self, col: usize) -> bool {
        self.table.columns.get(col).is_some_and(|column| {
            let ty = column.ty.to_ascii_lowercase();
            ["blob", "binary", "bytea"]
                .iter()
                .any(|name| ty.contains(name))
        })
    }

    /// Returns true when the type of the column is a bit string.
    pub fn bit(&self, col: usize) -> bool {
        self.table
            .columns
            .get(col)
            .is_some_and(|column| column.ty.to_ascii_lowercase().contains("bit"))
    }

    /// Checks one column of a pending insert row. A key column stays editable,
    /// because a table can have a natural key.
    pub fn editable_insert(&self, columns: &[String], col: usize) -> Result<(), EditError> {
        if !self.matches(columns) {
            return Err(EditError::SchemaChanged);
        }
        let column = self
            .table
            .column(columns.get(col).ok_or(EditError::NoCell)?)
            .ok_or(EditError::NoCell)?;
        if column.auto.is_some() || column.generated.is_some() {
            return Err(EditError::Protected);
        }
        if self.bit(col) {
            return Err(EditError::Bit);
        }
        Ok(())
    }

    /// Returns true when the type of the column holds a number. A pending insert
    /// uses this to keep the number shape of a value the user writes.
    pub fn numeric(&self, col: usize) -> bool {
        self.table.columns.get(col).is_some_and(|column| {
            let ty = column.ty.to_ascii_lowercase();
            ["int", "num", "real", "floa", "doub", "dec"]
                .iter()
                .any(|part| ty.contains(part))
        })
    }

    pub fn key_where(&self, row: &Row) -> Result<String, EditError> {
        self.table
            .primary
            .iter()
            .map(|key| {
                let index = self
                    .table
                    .columns
                    .iter()
                    .position(|col| col.name == *key)
                    .ok_or(EditError::NoKey)?;
                let value = row
                    .get(index)
                    .filter(|value| *value != Value::Null)
                    .ok_or(EditError::NoKey)?;
                Ok(format!(
                    "{} = {}",
                    quote_identifier(key, self.dialect),
                    value_literal(value, self.dialect)
                ))
            })
            .collect::<Result<Vec<_>, EditError>>()
            .map(|parts| parts.join(" AND "))
    }

    pub fn lock_sql(&self, original: &Row) -> Result<String, EditError> {
        // A source without a family has no column query, so it never builds a `Metadata`.
        let lock = family(self.dialect).map_or(" FOR UPDATE", Family::row_lock);
        Ok(format!(
            "SELECT * FROM {} WHERE {}{lock}",
            from_clause(&self.relation, self.dialect),
            self.key_where(original)?
        ))
    }

    pub fn update_sql(&self, patch: &Patch) -> Result<String, EditError> {
        let names: Vec<_> = self
            .table
            .columns
            .iter()
            .map(|col| col.name.clone())
            .collect();
        let assignments = patch
            .columns
            .iter()
            .map(|&index| {
                self.editable(&names, &patch.original.row, index)?;
                let value = patch.current.row.get(index).ok_or(EditError::NoCell)?;
                if value == Value::Null && !self.table.columns[index].nullable {
                    return Err(EditError::NotNull);
                }
                Ok(format!(
                    "{} = {}",
                    quote_identifier(&names[index], self.dialect),
                    value_literal(value, self.dialect)
                ))
            })
            .collect::<Result<Vec<_>, EditError>>()?;
        if assignments.is_empty() {
            return Err(EditError::NoChanges);
        }
        Ok(format!(
            "UPDATE {} SET {} WHERE {};",
            from_clause(&self.relation, self.dialect),
            assignments.join(", "),
            self.key_where(&patch.original.row)?
        ))
    }
    pub fn delete_sql(&self, original: &Row) -> Result<String, EditError> {
        Ok(format!(
            "DELETE FROM {} WHERE {};",
            from_clause(&self.relation, self.dialect),
            self.key_where(original)?
        ))
    }

    /// Writes the `INSERT` of one pending row. The columns outside `provided` use the
    /// default of the table, so they stay out of the statement.
    pub fn insert_sql(&self, row: &Row, provided: &BTreeSet<usize>) -> Result<String, EditError> {
        let names: Vec<_> = self
            .table
            .columns
            .iter()
            .map(|col| col.name.clone())
            .collect();
        if names.len() != row.columns() {
            return Err(EditError::SchemaChanged);
        }
        let mut places = Vec::new();
        let mut values = Vec::new();
        for (index, name) in names.iter().enumerate() {
            let column = self.table.column(name).ok_or(EditError::NoCell)?;
            if !provided.contains(&index) {
                if !column.nullable
                    && column.default.is_none()
                    && column.auto.is_none()
                    && column.generated.is_none()
                {
                    return Err(EditError::InsertNeeds(printable(name)));
                }
                continue;
            }
            self.editable_insert(&names, index)?;
            match row.get(index) {
                Some(Value::Null) if !column.nullable => {
                    return Err(EditError::NotNull);
                }
                Some(value) => {
                    places.push(quote_identifier(name, self.dialect));
                    values.push(value_literal(value, self.dialect));
                }
                None => return Err(EditError::NoCell),
            }
        }
        if places.is_empty() {
            // Every column uses its default.
            let table = from_clause(&self.relation, self.dialect);
            return Ok(family(self.dialect).map_or_else(
                || format!("INSERT INTO {table} DEFAULT VALUES;"),
                |family| family.insert_defaults(&table),
            ));
        }
        Ok(format!(
            "INSERT INTO {} ({}) VALUES ({});",
            from_clause(&self.relation, self.dialect),
            places.join(", "),
            values.join(", ")
        ))
    }
}

/// Cursor and selection identity across the reload after a confirmed commit.
pub struct Restore {
    pub view: crate::grid::GridView,
    pub cursor: Arc<SavedRow>,
    pub anchor: Option<Arc<SavedRow>>,
    pub columns: Vec<String>,
    pub primary: Vec<String>,
}

impl Restore {
    pub fn view_in(&self, table: &ResultTable) -> Option<crate::grid::GridView> {
        if table.columns != self.columns {
            return None;
        }
        let key: Vec<_> = self
            .primary
            .iter()
            .filter_map(|name| self.columns.iter().position(|column| column == name))
            .collect();
        if key.len() != self.primary.len() {
            return None;
        }
        let find = |value: &Row| {
            table
                .rows
                .iter()
                .position(|row| key.iter().all(|&col| row.get(col) == value.get(col)))
        };
        let mut view = self.view;
        view.row = find(&self.cursor.row)?;
        view.anchor = self.view.anchor.and_then(|(_, col)| {
            self.anchor
                .as_ref()
                .and_then(|row| find(&row.row))
                .map(|row| (row, col))
        });
        Some(view)
    }
}

#[derive(Clone, Debug)]
pub struct Patch {
    pub original: Arc<SavedRow>,
    pub current: Arc<SavedRow>,
    pub columns: BTreeSet<usize>,
}

/// One pending change of the grid, ready for a review or an apply.
#[derive(Clone, Debug)]
pub enum Change {
    /// New values for the columns of one existing row.
    Update(Patch),
    /// The delete of one existing row, identified by its original primary key.
    Delete { original: Arc<SavedRow> },
    /// One new row. `columns` are the places the user provided; the other columns use
    /// the default of the table.
    Insert {
        current: Arc<SavedRow>,
        columns: BTreeSet<usize>,
    },
}

impl Change {
    /// The original row that identifies an existing row. An insert has none.
    pub fn original(&self) -> Option<&Arc<SavedRow>> {
        match self {
            Change::Update(patch) => Some(&patch.original),
            Change::Delete { original } => Some(original),
            Change::Insert { .. } => None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Job {
    Inspect {
        relation: RelationRef,
        dialect: Dialect,
        /// True for the key read of an auto-refresh, which is allowed on a read-only
        /// connection.
        refresh: bool,
    },
    Review {
        metadata: Metadata,
        changes: Vec<Change>,
    },
    Apply {
        metadata: Metadata,
        changes: Vec<Change>,
    },
}

#[derive(Debug)]
pub enum Outcome {
    Metadata(Box<Metadata>),
    Review(String),
    Applied,
}

pub fn review(metadata: &Metadata, changes: &[Change]) -> Result<String, EditError> {
    let updates = changes
        .iter()
        .filter(|change| matches!(change, Change::Update(_)))
        .count();
    let deletes = changes
        .iter()
        .filter(|change| matches!(change, Change::Delete { .. }))
        .count();
    let inserts = changes
        .iter()
        .filter(|change| matches!(change, Change::Insert { .. }))
        .count();
    let mut shown = vec![text::edit_pending(updates, deletes, inserts)];
    for change in changes {
        match change {
            Change::Update(patch) => {
                shown.push(format!(
                    "\n{}\nWHERE {}",
                    text::EDIT_UPDATE_ROW,
                    metadata.key_where(&patch.original.row)?
                ));
                for &col in &patch.columns {
                    let name = metadata.table.columns.get(col).ok_or(EditError::NoCell)?;
                    shown.push(format!(
                        "{}\n{}: {}\n{}: {}",
                        printable(&name.name),
                        text::EDIT_BEFORE,
                        value_literal(
                            patch.original.row.get(col).ok_or(EditError::NoCell)?,
                            metadata.dialect
                        ),
                        text::EDIT_AFTER,
                        value_literal(
                            patch.current.row.get(col).ok_or(EditError::NoCell)?,
                            metadata.dialect
                        )
                    ));
                }
                shown.push(metadata.update_sql(patch)?);
            }
            Change::Delete { original } => {
                shown.push(format!(
                    "\n{}\nWHERE {}",
                    text::EDIT_DELETE_ROW,
                    metadata.key_where(&original.row)?
                ));
                shown.push(metadata.delete_sql(&original.row)?);
            }
            Change::Insert { current, columns } => {
                shown.push(format!("\n{}", text::EDIT_INSERT_ROW));
                shown.push(metadata.insert_sql(&current.row, columns)?);
            }
        }
    }
    Ok(shown.join("\n"))
}

#[derive(Debug)]
pub struct Failure {
    pub message: String,
    pub uncertain: bool,
}
