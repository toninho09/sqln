//! Transfer of loaded rows from one connection to a table of another.

pub const TITLE_TRANSFER: &str = "Transfer rows";
pub const TRANSFER_RUN: &str = "Run transfer";
pub const TRANSFER_REFUSED: &str =
    "Transfer needs a table or result on screen with loaded rows and columns.";
pub const TRANSFER_NO_TARGET: &str =
    "There is no other writable connection that can run the transfer in one transaction.";
pub const TRANSFER_NO_ROWS: &str = "There are no loaded rows to transfer.";
pub const TRANSFER_PARTIAL: &str = "This result holds only part of its rows. Run it again without a row limit to transfer every row.";
pub const TRANSFER_NO_COLUMNS: &str = "There are no columns to transfer.";
pub const TRANSFER_TABLE_NEEDED: &str = "Enter the target table in the form.";
pub const TRANSFER_MASKED: &str =
    "This result has a hidden column, so its values cannot be transferred.";
pub const TRANSFER_TARGET: &str = "Target";
pub const TRANSFER_SCHEMA: &str = "Schema";
pub const TRANSFER_TABLE: &str = "Table";
pub const TRANSFER_MODE: &str = "Mode";
pub const TRANSFER_INSERT: &str = "Insert";
pub const TRANSFER_UPSERT: &str = "Upsert";
pub const TRANSFER_NO_KEY: &str = "Upsert needs a target table with a primary key.";
pub const TRANSFER_NO_UPSERT: &str = "This database does not support an upsert for this transfer.";
pub const TRANSFER_KEY_MISSING: &str = "Upsert needs every key column in the loaded rows.";
pub const TRANSFER_TARGET_READ: &str = "The target table definition did not load.";
pub const TRANSFER_BUDGET: &str =
    "The rows exceed the data budget. Free another result or narrow the filter.";
pub const TRANSFER_LIMITED: &str = "The transfer row read stopped at a limit.";
pub const TRANSFER_STOPPED: &str = "The transfer read stopped.";
pub const TRANSFER_TIMED_OUT: &str = "The transfer read reached its time limit.";
pub const TRANSFER_CANCELED: &str = "The transfer read was canceled.";
pub const TRANSFER_CLOSED: &str = "The connection closed before the transfer read ended.";
pub const TRANSFER_DONE: &str = "Transfer completed in one transaction.";
pub const TRANSFER_SCRIPT_NEEDED: &str = "The transfer preview is not ready.";

pub fn transfer_missing_column(name: &str) -> String {
    format!("The target table has no column named {name}.")
}

pub fn transfer_title(source: &str, target: &str) -> String {
    format!("Transfer {source} to {target}")
}

pub fn transfer_summary(rows: usize, batches: usize, mode: &str) -> String {
    let rows_unit = if rows == 1 { "row" } else { "rows" };
    let batches_unit = if batches == 1 {
        "statement"
    } else {
        "statements"
    };
    format!("{rows} {rows_unit} · {batches} {batches_unit} · {mode}")
}

pub fn transfer_label(table: &str) -> String {
    format!("transfer {table}")
}
