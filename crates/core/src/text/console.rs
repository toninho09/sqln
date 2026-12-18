//! Consoles: runs, transactions, phases, syntax, parameters, and schemas.

pub const TITLE_RENAME: &str = "Rename console";
pub const NAME_EMPTY: &str = "The console needs a name.";
pub const NAME_TAKEN: &str = "Another console of this connection has this name.";
pub const CONSOLE_RENAMED: &str = "The console has a new name.";
pub const TITLE_SCHEMA: &str = "Schema";
pub const TITLE_DATABASE: &str = "Database";
pub const SCHEMA_DEFAULT: &str = "(default of the connection)";
pub const SCHEMA_LOADING: &str = "Reading the catalog.";
pub const LABEL_SCHEMA: &str = "Schema";
pub const LABEL_DATABASE: &str = "Database";
pub const DATABASE_LABEL: &str = "Database";
pub const NO_DATABASE_LABEL: &str = "No database";
pub const CURSOR_OUTSIDE: &str = "The cursor is outside a statement.";
pub const NO_STATEMENT: &str = "The text has no statement to run.";
/// A script stops when the state of its session becomes unknown after a statement.
pub const SESSION_STATE_LOST: &str = "SQLN cannot read the state of the session, so it closed the session. An open transaction ended without a commit. The next statements did not run.";
pub const NO_SUBQUERY: &str =
    "No complete SELECT or WITH subquery at the cursor. Move the cursor inside a subquery.";
pub const SUBQUERY_UNAVAILABLE: &str = "Focus an idle SQL console to run a subquery.";
pub const OBJECT_UNAVAILABLE: &str =
    "Open an object from the editor of a SQL console with a connection.";
pub const OBJECT_NOT_NAME: &str = "The cursor is not on a table, view, or object name.";
pub const OBJECT_NOT_FOUND: &str =
    "No table, view, column, or object of the loaded catalog has this name.";
pub const OBJECT_AMBIGUOUS: &str =
    "More than one object matches this name. Qualify it with its schema.";
pub const OBJECT_TOO_QUALIFIED: &str = "This name has too many parts to open.";
pub const STATUS_PINNED: &str = "pinned";
pub const PIN_LIMIT: &str =
    "This connection has one session in the pool. A pinned session would block the other tabs.";
pub const PIN_NO_CONSOLE: &str = "The pin needs the console of a connection on screen.";
pub const PIN_BUSY: &str = "The pin changes only when the console is idle, outside a transaction.";
pub const PINNED: &str = "The session of this console stays open between runs.";
pub const UNPINNED: &str = "The session of this console is released.";
pub const SESSION_STATE_HINT: &str = "This session does not stay between runs. Pin it with Toggle session pin, turn on Pin sessions, or add Startup SQL to the connection.";
pub const PIN_DEFAULT_FULL: &str = "Session not pinned: the pool keeps one place free. Raise the pool size or unpin another console.";

pub fn subquery_question(line: usize, sql: &str, warning: Option<&str>) -> String {
    let warning = warning
        .map(|message| format!("{message}\n\n"))
        .unwrap_or_default();
    format!(
        "{warning}Run only the subquery at line {line}?\n\n{sql}\n\nOuter aliases and CTE dependencies are not included."
    )
}
pub const EXECUTION_ACTIVE: &str = "The console has an execution in progress.";
pub const SORT_PLAN: &str = "A plan keeps the order of its steps.";
pub const SORT_DIFF: &str = "The differences of two results keep the order of the compare.";
pub const SORT_PAIRED_ROWS: &str =
    "The rows of a data compare come in pairs, so the grid keeps the order of the compare.";
pub const SORT_LIVE: &str = "A live result keeps the order of its rows.";
pub const SORT_LOADED_ROWS: &str =
    "The order applies to the loaded rows. Load more puts the next rows in their place.";
pub const SORT_CUT_ROWS: &str =
    "The order applies to the loaded rows. The read stopped before the last row.";
pub const SORT_DATABASE_REFUSED: &str = "Only one SQL query that reads can run again with an order. Set Header sort to Memory in Settings to order the loaded rows.";
pub const SORT_SAME_NAME: &str = "Two columns have the same name, so the database cannot order by one of them. Set Header sort to Memory in Settings to order the loaded rows.";
/// The first run of a connection waits for the server mode, which changes how the text
/// splits and which checks apply.
pub const DIALECT_READING: &str = "Opening a session to read the server mode before the run.";
pub const DIALECT_READ_MOVED: &str = "The run did not start, because the text or the cursor changed while SQLN read the server mode. Run again.";
pub const DIALECT_READ_OTHER_CONNECTION: &str =
    "The run did not start, because the console changed its connection. Run again.";
pub const DIALECT_NOT_READ: &str =
    "The run did not start: the session did not read the server mode. Disconnect, then run again.";
pub fn dialect_read_failed(reason: &str) -> String {
    format!(
        "The run did not start, because the connection did not open: {}. Check the connection, then run again.",
        reason.trim_end_matches('.')
    )
}
pub const NO_TRANSACTION: &str = "No transaction is open.";
pub const TRANSACTION_NONE: &str = "No transaction";
pub const TRANSACTION_OPEN: &str = "Transaction open";
pub const TRANSACTION_FAILED: &str = "Transaction failed";
pub const TRANSACTION_UNKNOWN: &str = "Transaction unknown";
/// Writes the age of a transaction in whole minutes: `3m` or `1h 05m`. A transaction
/// of less than one minute has no text.
pub fn transaction_age(age: std::time::Duration) -> Option<String> {
    let minutes = age.as_secs() / 60;
    match (minutes / 60, minutes % 60) {
        (0, 0) => None,
        (0, minutes) => Some(format!("{minutes}m")),
        (hours, minutes) => Some(format!("{hours}h {minutes:02}m")),
    }
}

/// Writes the time of a run with three decimals: `12.345s`, `1m 05.123s`, or
/// `1h 02m 05.123s`.
pub fn elapsed(time: std::time::Duration) -> String {
    let seconds = time.as_secs();
    let millis = time.subsec_millis();
    match seconds {
        0..=59 => format!("{seconds}.{millis:03}s"),
        60..=3599 => format!("{}m {:02}.{millis:03}s", seconds / 60, seconds % 60),
        _ => format!(
            "{}h {:02}m {:02}.{millis:03}s",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        ),
    }
}

pub fn last_run(time: std::time::Duration) -> String {
    format!("(last {})", elapsed(time))
}

pub const PHASE_IDLE: &str = "Idle";
pub const PHASE_WAITING: &str = "Waiting";
pub const PHASE_RUNNING: &str = "Running";
pub const PHASE_LIVE: &str = "Live";
pub const PHASE_STOPPING: &str = "Stopping";

pub const COPY_REFUSED: &str = "SQLN does not show COPY TO STDOUT in the binary format, because the grid shows only text. Use the text or CSV format, or COPY to a file on the server.";
pub const COPY_MASKED: &str = "This connection has hidden columns, and SQLN cannot apply them to COPY TO STDOUT. Use a SELECT, or turn off Hide columns in the connection.";
/// The name of the only column of the result of `COPY ... TO STDOUT`.
pub const COPY_COLUMN: &str = "data";
pub const COPY_NEEDS_FILE: &str = "COPY FROM STDIN needs a file. Run the COPY alone in the console, and choose the file when SQLN asks.";
pub const COPY_STOPPED: &str =
    "The COPY stopped at the user request. The server undoes the rows that it received.";
pub const COPY_WITH_OTHERS: &str = "A COPY FROM STDIN sends a file, so it runs alone. Run it apart from the other statements of the script.";
pub const COPY_FILE_TITLE: &str = "Choose the file of the COPY";
pub const COPY_FILE_READ_ONLY: &str = "This connection is read only, so it cannot receive the rows of a COPY FROM STDIN. Turn off Read only in the connection to write.";

/// The reason that the file of a `COPY ... FROM STDIN` cannot be read, with the next action.
pub fn copy_file_unreadable(path: &std::path::Path, error: &std::io::Error) -> String {
    format!(
        "SQLN cannot read the file {} for the COPY: {error}. Check the path and the permissions, then run the COPY again.",
        crate::grid::printable(&path.display().to_string())
    )
}
pub const LIVE_STOPPED: &str =
    "The stream stopped at the user request. The grid keeps the rows that it received.";
pub const STOPPED_AFTER_LAST: &str =
    "The execution stopped. The last statement ended before the stop request.";
pub const COMMIT_OF_FAILED_TRANSACTION: &str =
    "The transaction has an error, and a commit cannot save it. Use rollback.";
pub const NOT_COMMITTED: &str = "The transaction is not committed.";
pub const DATABASE_ENDED_TRANSACTION: &str = "The database ended the transaction.";
pub const CANCELED_BEFORE_START: &str = "The execution stopped before it started. No SQL was sent.";

pub const TITLE_CREATE: &str = "Create database";
pub const TITLE_RUNNING: &str = "Execution in progress";
pub const TITLE_TRANSACTION: &str = "Open transaction";
pub const TITLE_NO_ANSWER: &str = "No answer from the database";
pub const TITLE_UNKNOWN: &str = "Transaction state unknown";
pub const TITLE_TRANSACTION_ENDED: &str = "Transaction ended";
pub const BODY_RUNNING: &str =
    "Stop the execution and close? The statement in progress must end first.";
pub const BODY_TRANSACTION_CLOSE: &str =
    "This console has an open transaction. Choose an action before the close.";
pub const BODY_TRANSACTION_MODE: &str =
    "This console has an open transaction. Choose an action before the change to autocommit.";
pub const BODY_NO_ANSWER: &str = "The statement did not answer. If you close the connection, you lose the changes that are not committed.";
pub const BODY_UNKNOWN: &str = "The connection closed with an open transaction. The next statement can run outside that transaction.";
pub const OPTION_CREATE: &str = "Create file";
pub const OPTION_STOP_CLOSE: &str = "Stop and close";
pub const OPTION_COMMIT_CLOSE: &str = "Commit and close";
pub const OPTION_COMMIT: &str = "Commit";
pub const OPTION_ROLLBACK: &str = "Rollback";
pub const TITLE_ROW_LIMIT: &str = "Production row limit";

/// The question after a production write that changed more rows than the limit.
pub fn row_limit_passed(connection: &str, rows: u64, limit: u64) -> String {
    format!(
        "The run changed {rows} rows on {connection}. The limit is {limit} rows.\n\
         The transaction is open. Commit the changes or roll them back."
    )
}

/// The error of an unattended run that passed the production row limit.
pub fn row_limit_rolled_back(rows: u64, limit: u64) -> String {
    format!(
        "The run changed {rows} rows, above the limit of {limit} rows. SQLN rolled back the transaction."
    )
}

pub const AGENT_ROW_LIMIT_ROLLED_BACK: &str =
    "The run was rolled back after it passed the production row limit.";
pub const OPTION_ROLLBACK_CLOSE: &str = "Rollback and close";
pub const OPTION_COMMIT_AUTO: &str = "Commit and use autocommit";
pub const OPTION_ROLLBACK_AUTO: &str = "Rollback and use autocommit";
pub const OPTION_KEEP_WAITING: &str = "Keep waiting";
pub const OPTION_CLOSE_CONNECTION: &str = "Close the connection";

pub const SYNTAX_TITLE: &str = "SQL syntax warnings";
pub const SYNTAX_CLEAN: &str = "No local syntax warnings. The database can still reject this SQL.";
pub const SYNTAX_WAITING: &str = "Syntax check pending. Wait after the last edit.";
pub const SYNTAX_UNAVAILABLE: &str =
    "Syntax warnings need a SQL console. Open a PostgreSQL, MySQL, SQLite, or DuckDB console.";
pub const SYNTAX_LIMITATION: &str = "Local parser warnings can include unsupported database syntax. Review the SQL. Run remains available.";

pub const PARAMETERS_TITLE: &str = "Parameters";
pub const PARAMETERS_TOGGLE: &str = "Collapse or expand parameters";
pub const PARAMETER_SET: &str = "Set";
pub const PARAMETER_UNSET: &str = "Unset";
pub const PARAMETER_TYPES: [&str; 4] = ["Text", "Number", "Boolean", "NULL"];
pub const PARAMETER_FIELD_UNSET: &str = "Set the value. Press Enter to use empty text.";
pub const PARAMETER_FIELD_NUMBER: &str = "Enter a valid number.";
pub const PARAMETER_FIELD_BOOLEAN: &str = "Enter true or false.";
pub const PARAMETER_MIXED_MARKERS: &str =
    "Do not mix :name parameters with native parameter markers. Use :name for each value.";
pub const PARAMETER_MYSQL_RANGE: &str = "The number exceeds the MySQL decimal range.";
pub const PARAMETER_MYSQL_DIGITS: &str =
    "The number exceeds the MySQL decimal range (65 digits, 30 decimal places).";

pub fn parameter_missing(name: &str) -> String {
    format!("Set parameter :{name} in the Parameters panel.")
}

pub fn parameter_needs_number(name: &str) -> String {
    format!("Parameter :{name} needs a valid number.")
}

pub fn parameter_needs_boolean(name: &str) -> String {
    format!("Parameter :{name} needs true or false.")
}

pub fn parameter_field_reason(name: &str, reason: &str) -> String {
    format!(":{name}: {reason}")
}

pub fn console_name(number: usize) -> String {
    format!("console-{number}")
}

pub fn console_question(console: &str, question: &str) -> String {
    format!("{console}: {question}")
}

pub fn create_database(path: &str) -> String {
    format!("The file does not exist: {path}\nCreate it?")
}

pub fn transaction_failed(message: &str) -> String {
    format!("The transaction command failed: {message}")
}

pub const ROW_SNIPPET: &str = "Snippet";
pub const SNIPPET_BAD_NAME: &str =
    "The name can hold only letters, digits, '-', and '_'. Type another name.";
pub const SNIPPET_NO_SELECTION: &str =
    "No text is selected. Select the SQL in the editor, then save it as a snippet.";
pub const SNIPPET_NO_CONSOLE: &str = "No console is open. Open a console, then insert the snippet.";
pub const SNIPPET_NO_FOLDER: &str =
    "The settings folder is not available, so the snippet cannot be saved.";
pub const TITLE_SAVE_SNIPPET: &str = "Save as snippet";

/// The palette row of a snippet: `Snippet: top-customers — The best customers`.
pub fn snippet_row(name: &str, description: &str) -> String {
    if description.is_empty() {
        format!("{ROW_SNIPPET}: {name}")
    } else {
        format!("{ROW_SNIPPET}: {name} — {description}")
    }
}

pub fn snippet_exists(name: &str) -> String {
    format!("A snippet named {name} exists. Type another name.")
}

pub fn snippet_not_saved(reason: &str) -> String {
    format!("The snippet was not saved: {reason}")
}

pub fn snippet_too_large() -> String {
    format!(
        "The snippet was not saved: the text is larger than {} KiB.",
        256
    )
}

pub fn snippet_saved(path: &str) -> String {
    format!("Snippet saved: {path}")
}

pub fn snippet_inserted(name: &str) -> String {
    format!("Snippet inserted: {name}")
}

/// The status of a snippet with fields: `Tab` moves to the next field.
pub fn snippet_fields(name: &str) -> String {
    format!("Snippet inserted: {name}. Tab: next field · Shift+Tab: previous · Esc: stop")
}

pub const DEMO_NO_KEY: &str = "(no key: use the palette)";
pub const DEMO_CREATED: &str = "Demo database ready. Follow the steps in the console.";

/// The guide console of `sqln --demo`. `key` returns the key of an action in the key
/// map of the user, so a custom key map and the Vim mode show the right keys.
pub fn demo_guide(key: impl Fn(crate::input::Action) -> String) -> String {
    use crate::input::Action;
    format!(
        "\
-- Welcome to the SQLN demo: a small shop with one year of orders.
-- The `demo` connection exists for this session only.
--
-- 1. Put the cursor on the query below and press {run} to run it.
-- 2. Press {down} to go to the results. Arrows move the cursor.
-- 3. Press {view} for a chart of the result, and {panel} to change it.
-- 4. Press {export} in the results to save them as CSV, JSON, or XLSX.
-- 5. Press {navigator} for the explorer and open the table orders.
--    Put the cursor on customer_id and press {follow} to open the customer.
--    Press {back} to go back to the orders.
-- 6. Press {palette} for every command, and {search} to search every connection.

SELECT strftime('%Y-%m', o.ordered_at) AS month,
       p.category,
       round(sum(i.quantity * p.price), 2) AS revenue
FROM orders o
JOIN order_items i ON i.order_id = o.id
JOIN products p ON p.id = i.product_id
WHERE o.status <> 'cancelled'
GROUP BY month, p.category
ORDER BY month, p.category;
",
        run = key(Action::Run),
        down = key(Action::FocusDown),
        view = key(Action::GridView),
        panel = key(Action::ChartColumns),
        export = key(Action::GridExport),
        navigator = key(Action::ToggleNavigator),
        follow = key(Action::GridFollowKey),
        back = key(Action::NavigateBack),
        palette = key(Action::OpenPalette),
        search = key(Action::GlobalSearch),
    )
}
