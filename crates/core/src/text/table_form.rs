//! The text of the table form: the window that writes the DDL of a new or a changed table.

use super::HintPart;

pub const TITLE_NEW_TABLE: &str = "New table";
pub const MENU_TABLE_FORM: &str = "Table form";

pub const TABLE_FORM_NAME: &str = "Name";
pub const TABLE_FORM_COLUMNS: &str = "Columns";
pub const TABLE_FORM_INDEXES: &str = "Indexes";
pub const TABLE_FORM_FOREIGN: &str = "Foreign keys";
pub const TABLE_FORM_NO_ROW: &str = "(none: press a to add)";
/// The name cell of a SQLite foreign key. SQLite keeps no name for a foreign key.
pub const TABLE_FORM_NO_KEY_NAME: &str = "(no name)";
pub const TABLE_FORM_KEY_NAME_REFUSED: &str =
    "SQLite keeps no name for a foreign key. Change its columns or its target table.";
/// The headings of the columns of each list.
pub const TABLE_FORM_COLUMN_HEADINGS: [&str; 5] = ["Name", "Type", "NULL", "Key", "Default"];
pub const TABLE_FORM_INDEX_HEADINGS: [&str; 3] = ["Name", "Unique", "Columns"];
pub const TABLE_FORM_FOREIGN_HEADINGS: [&str; 5] = [
    "Name",
    "Columns",
    "Target table",
    "Target columns",
    "On delete",
];
pub const TABLE_FORM_BUTTONS: [&str; 2] = ["Write DDL", "Close"];

pub const TABLE_FORM_REFUSED: &str =
    "This source has no table form. Use PostgreSQL, MySQL, or SQLite.";
pub const TABLE_FORM_VIEW: &str = "A view has no table form. Choose a table.";
pub const TABLE_FORM_NO_SCHEMA: &str =
    "The schema of the new table is not known. Choose a schema in the explorer.";
pub const TABLE_FORM_NO_NAME: &str = "The table has no name. Write a name.";
pub const TABLE_FORM_NO_COLUMN: &str = "The table has no column. Press a to add a column.";
pub const TABLE_FORM_NO_REORDER: &str =
    "Only a new table changes the order of its columns. The database adds a new column at the end.";
pub const TABLE_FORM_NO_CHANGE: &str =
    "The table has no change. Change a column, an index, or a foreign key.";
pub const TABLE_FORM_DISCARD: &str = "Press Esc again to close the form and discard the changes.";
pub const TABLE_FORM_STOPPED: &str = "The read of the table stopped.";
pub const TABLE_FORM_COMPLEX_INDEX: &str = "This index uses an expression, a method, a WHERE clause, a prefix, or an order. Change it in SQL, or remove the row to drop it.";

/// The refusal of a SQLite table change that cannot keep an object or clause.
pub fn table_form_sqlite_unsupported(table: &str, items: &[&str]) -> String {
    format!(
        "SQLite cannot change {table} without losing {}. Change it in SQL.",
        items.join(", ")
    )
}

pub fn table_form_removed_name(name: &str) -> String {
    format!("{name} is the name of a removed column. Use another name.")
}

pub fn table_form_check_removed(name: &str, column: &str) -> String {
    format!(
        "The check {name} uses the column {column}. Keep the column, or change the check in SQL."
    )
}

pub const HINT_TABLE_FORM: &[HintPart] = &[
    ("Enter", "edit"),
    ("a", "add"),
    ("d", "remove"),
    ("Alt+Up/Down", "move"),
    ("Ctrl+S", "write DDL"),
    ("Esc", "close"),
];
pub const HINT_TABLE_FORM_EDIT: &[HintPart] = &[("Enter", "keep"), ("Esc", "cancel")];

pub fn title_alter_table(name: &str) -> String {
    format!("Alter table {name}")
}

pub fn table_form_missing(table: &str) -> String {
    format!("The read gives no table {table}. Refresh the explorer and try again.")
}

pub fn table_form_column_name(place: usize) -> String {
    format!("Column {place} has no name. Write a name.")
}

pub fn table_form_column_type(name: &str) -> String {
    format!("The column {name} has no type. Write a type.")
}

pub fn table_form_same_column(name: &str) -> String {
    format!("Two columns have the name {name}. Give each column its own name.")
}

pub fn table_form_old_name(name: &str) -> String {
    format!("{name} is the old name of another column. Rename the columns in two runs.")
}

pub fn table_form_no_object_name(place: usize) -> String {
    format!("Index or foreign key {place} has no name. Write a name.")
}

pub fn table_form_same_object(name: &str) -> String {
    format!("Two indexes or foreign keys have the name {name}. Give each one its own name.")
}

pub fn table_form_no_columns(name: &str) -> String {
    format!("{name} has no column. Write its columns.")
}

pub fn table_form_unknown_column(name: &str, column: &str) -> String {
    format!(
        "{name} names the column {column}, but the table has no such column. Write a column of the table."
    )
}

pub fn table_form_no_target(name: &str) -> String {
    format!("{name} has no target table. Write the target table.")
}

pub fn table_form_target_count(name: &str, columns: usize, targets: usize) -> String {
    format!(
        "{name} has {columns} columns and {targets} target columns. Write the same number of each."
    )
}

/// The name of a SQLite foreign key in a refusal: its place in the list.
pub fn table_form_key_place(place: usize) -> String {
    format!("Foreign key {place}")
}
