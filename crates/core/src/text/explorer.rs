//! The explorer: folders, moves, and definitions.

pub const NO_CONNECTIONS_ROW: &str = "No connections";
pub const NO_TREE_MATCH: &str = "No match";
pub const LOADED_CATALOGS_ONLY: &str = "Loaded catalogs only";
pub const ADD_CONNECTION_ROW: &str = "Press a to add one";
pub const NOTE_LOADING: &str = "(loading)";
pub const NOTE_FAILED: &str = "(failed)";
pub const MARK_VIEW: &str = "(view)";
pub const NOT_FOR_MORE_ROW: &str = "This row only shows more items. Press Enter to show them.";

/// The last row of a cut list of the explorer.
pub fn tree_more(hidden: usize) -> String {
    format!("… {hidden} more")
}

/// The note of a row whose list is cut: the items that show and all its items.
pub fn tree_shown(shown: usize, total: usize) -> String {
    format!(" ({shown} of {total})")
}
pub const NOT_FOR_OBJECT: &str = "This command does not act on this object.";
pub const DEFINITION_MISSING: &str =
    "The object is not in the database. Read the catalog again with r.";
pub const DEFINITION_PRIVILEGE: &str =
    "The server did not give the text. Check the privileges of the user.";
pub const DEFINITION_STOPPED: &str = "The read of the DDL stopped.";
pub const DEFINITION_WRITTEN: &str =
    "-- SQLN wrote this text from the catalog. The text of the server can differ.";
pub const NO_SCHEMA_CHOICE: &str = "This database has no schema or database choice.";
pub const SCHEMA_BUSY: &str = "End the execution and the transaction before the change.";
pub const NO_DEFINITION: &str = "This connection has no definition to edit.";
pub const NO_SELECTED_CONNECTION: &str = "Select a connection.";
pub const MOVE_FOLDER_EDGE: &str =
    "This connection is at the edge of its folder. Press m or drag it to leave the folder.";
pub const MOVE_SCOPE_EDGE: &str =
    "This item is at the edge of its scope. The global and the project connections stay apart.";
pub const MOVE_OTHER_SCOPE: &str =
    "An item cannot move to the other scope. Each scope keeps its connections in its own file.";
pub const MOVE_NOT_SAVED: &str = "Only a saved connection can move.";
pub const MARK_DROP: &str = ">";
pub const DROP_OUTSIDE: &str = "Release on a row of the explorer to move the item.";

pub fn drop_into(item: &str, folder: &str) -> String {
    format!("Release to move {item} into the folder {folder}.")
}

/// The row below the tree that takes an item to the end of its scope.
pub fn drop_end_row(global: bool) -> &'static str {
    if global {
        "End of global"
    } else {
        "End of project"
    }
}

pub fn drop_end(item: &str, global: bool) -> String {
    let scope = if global { "global" } else { "project" };
    format!("Release to move {item} to the end of the {scope} connections.")
}

pub fn drop_out(item: &str, folder: &str) -> String {
    format!("Release to move {item} out of the folder {folder}.")
}

pub fn drop_at(item: &str, target: &str) -> String {
    format!("Release to move {item} to the place of {target}.")
}
pub const MOVE_FILTERED: &str =
    "The filtered tree cannot change the order. Clear the filter first.";

pub fn arrange_failed(error: &str) -> String {
    format!("The order was not saved: {error}. Fix the file and try again.")
}
pub const NOT_FOR_FOLDER: &str =
    "This command acts on a connection. Open the folder and select a connection.";
pub const TITLE_NEW_FOLDER: &str = "New folder";
pub const TITLE_RENAME_FOLDER: &str = "Rename folder";
pub const TITLE_REMOVE_FOLDER: &str = "Remove folder";
pub const OPTION_REMOVE_FOLDER: &str = "Remove folder";
pub const FOLDER_NEW: &str = "+ New folder";
pub const FOLDER_NONE: &str = "No folder";

pub fn title_move_to_folder(name: &str) -> String {
    format!("Move {name} to")
}

pub fn remove_folder(name: &str) -> String {
    format!(
        "Remove the folder {name}? Its connections stay at the same place, without a folder. No connection is removed."
    )
}

pub const MARK_PRODUCTION: &str = "PROD";

// Where used: the views, routines, keys, consoles, and snippets that name a table or
// a column.

pub const USAGES_STOPPED: &str = "The read of the usages stopped.";
pub const USAGES_NEED_RELATION: &str =
    "Where used acts on a table, a view, or a column. Put the cursor on its name.";
pub const USAGE_KIND_VIEW: &str = "view";
pub const USAGE_KIND_ROUTINE: &str = "routine";
pub const USAGE_KIND_TRIGGER: &str = "trigger";
pub const USAGE_KIND_KEY: &str = "fk";
pub const USAGE_KIND_CONSOLE: &str = "console";
pub const USAGE_KIND_SNIPPET: &str = "snippet";
pub const USAGE_TEXT_MATCH: &str = "(text match)";

pub fn usages_title(name: &str) -> String {
    format!("Where used: {name}")
}

/// The window has no row: nothing names the table or the column.
pub fn usages_none(name: &str) -> String {
    format!("No view, routine, key, console, or snippet uses {name}.")
}

/// A row of the window, such as `view public.v_orders` or `console reports:12`.
pub fn usage_row(kind: &str, name: &str, text_match: bool) -> String {
    if text_match {
        format!("{kind} {name} {USAGE_TEXT_MATCH}")
    } else {
        format!("{kind} {name}")
    }
}

/// The name of a key of another table: `public.items(order_id) → orders(id)`.
pub fn usage_key(source: &str, columns: &str, target: &str, target_columns: &str) -> String {
    format!("{source}({columns}) → {target}({target_columns})")
}

/// A saved console and the first line that names the table or the column.
pub fn usage_line(name: &str, line: usize) -> String {
    format!("{name}:{line}")
}

// The column window of a table: Ctrl+W K.

pub const PEEK_NEED_RELATION: &str =
    "The column window acts on a table, a view, or a column. Put the cursor on its name.";
pub const PEEK_MARK_KEY: &str = "PK";

pub fn peek_title(name: &str) -> String {
    format!(" columns of {name} ")
}

/// The columns of the relation did not arrive.
pub fn peek_no_columns(name: &str) -> String {
    format!("The columns of {name} are not available.")
}

/// The mark of a column of a foreign key: `FK → public.orders(id)`.
pub fn peek_key(target: &str) -> String {
    format!("FK → {target}")
}
