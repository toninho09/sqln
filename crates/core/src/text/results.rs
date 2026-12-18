//! Results, table tabs, plans, diagrams, structures, sessions, and statements.

use super::{NO_MATCHES, count, plural};

pub const TITLE_GENERATE: &str = "Generate SQL";
pub const NO_COLUMNS_TO_LIST: &str = "This relation has no known columns.";
pub const TEMPLATE_DDL: &str = "DDL";
pub const TITLE_FOLLOW: &str = "Follow a key";
/// The marks of a key in the list of `F`: a key that leaves the table, and a key of
/// another table that reaches it.
pub const FOLLOW_LEAVING: &str = "→";
pub const FOLLOW_REACHING: &str = "←";
pub const FOLLOW_NONE: &str = "The row has no key with a value to follow.";
pub const FOLLOW_REFUSED: &str = "Key navigation acts on the rows of a table.";
pub const VALUE_FILTER_REFUSED: &str =
    "A value filter acts on the rows of a table tab that has a WHERE field.";
pub const VALUE_FILTER_NOT_SQL: &str =
    "A value filter writes SQL. This source has its own filter language.";
pub const VALUE_FILTER_NO_CELL: &str = "The grid has no cell at the cursor.";
pub const VALUE_FILTER_LINES: &str =
    "The WHERE field holds one line. This value has a line break or a control character.";
pub const VALUE_FILTER_CURRENT: &str =
    "Fix the WHERE field first. It has a line comment, an open quote, or a semicolon.";
pub const PLAN_REFUSED: &str = "This source has no query plan.";
pub const PLAN_ANALYZE_REFUSED: &str = "SQLite cannot run a statement inside a plan.";
pub const PLAN_ONE_STATEMENT: &str = "A plan needs one statement. Select only one.";
pub const PLAN_HAS_EXPLAIN: &str = "The statement has EXPLAIN already. Use Run, or remove it.";
pub const PLAN_UNREADABLE: &str =
    "SQLN cannot show this plan as a tree. The grid shows the text of the database.";
pub const PLAN_ANALYZE_RUNS: &str =
    "The database runs this statement to measure it. Its changes can stay.";
pub const PLAN_TAB: &str = "Plan";
pub const DIFF_TAB: &str = "Diff";
/// The first column of the grid of a comparison.
pub const DIFF_CHANGE: &str = "Change";
pub const PLAN_NODE: &str = "Node";
pub const PLAN_OBJECT: &str = "Object";
pub const PLAN_SHARE: &str = "Share";
pub const PLAN_COST: &str = "Cost";
pub const PLAN_ROWS: &str = "Rows";
pub const PLAN_TIME: &str = "Time (ms)";
pub const PLAN_ACTUAL_ROWS: &str = "Actual rows";
pub const PLAN_LOOPS: &str = "Loops";
pub const PLAN_DETAIL: &str = "Detail";
pub const PLAN_REMOVED: &str = "Removed";
pub const PLAN_BUFFERS: &str = "Buffers hit/read";
pub const PLAN_HINT: &str = "Hint";
pub const PLAN_HINT_HOT: &str = "hot";
pub const PLAN_HINT_SEQ_SCAN: &str = "seq scan";
pub const PLAN_HINT_ESTIMATE_OFF: &str = "estimate off";
/// Returns the hint for an index on the columns that a full scan filters.
pub fn plan_hint_index(columns: &[String]) -> String {
    format!("index? ({})", columns.join(", "))
}
pub const RESULT_READING: &str = "This result receives rows. Ctrl+W x stops the script.";
pub const NO_MESSAGES: &str = "No messages.";
pub const MESSAGES_TAB: &str = "Messages";
/// Returns the label of the tab. The number says that a warning waits on that tab.
pub fn messages_tab(warnings: usize) -> String {
    match warnings {
        0 => MESSAGES_TAB.to_owned(),
        warnings => format!("{MESSAGES_TAB} ({warnings})"),
    }
}
pub fn more_notices(count: usize) -> String {
    format!("{count} more notices.")
}
pub fn limit_added(rows: usize) -> String {
    format!("SQLN added LIMIT {rows} to this statement.")
}
pub fn scan_added(scan: u64) -> String {
    format!(
        "SQLN added SCAN {scan} to this read, because it had no SCAN. Write your own SCAN to read more messages."
    )
}
pub const SECTION_COLUMNS: &str = "Columns";
pub const SECTION_INDEXES: &str = "Indexes";
pub const SECTION_FOREIGN_KEYS: &str = "Foreign keys";
pub const SECTION_STATISTICS: &str = "Statistics";
pub const ALL_SCHEMAS: &str = "all schemas";
pub const STRUCTURE_REFUSED: &str = "This source has no structure. Keys have no columns.";
pub const SESSIONS_REFUSED: &str = "SQLN lists sessions only on PostgreSQL and MySQL.";
pub const QUERIES_REFUSED: &str = "SQLN lists the running queries only on PostgreSQL and MySQL.";
pub const TABLE_SIZES_REFUSED: &str = "SQLN lists the table sizes only on PostgreSQL and MySQL.";
pub const UNUSED_INDEXES_REFUSED: &str =
    "SQLN lists the unused indexes only on PostgreSQL and MySQL.";
pub const STATEMENTS_REFUSED: &str =
    "SQLN lists the slowest statements only on PostgreSQL and MySQL.";
pub const LOCKS_REFUSED: &str = "SQLN lists lock waits only on PostgreSQL and MySQL.";
pub const DIAGRAM_REFUSED: &str = "This source has no diagram. Keys have no columns.";
pub const DIAGRAM_NO_SCHEMA: &str =
    "The connection has no current schema. Use the row of a schema.";
pub const DIAGRAM_VIEW: &str = "A view has no keys. Use the row of its schema.";
pub const DIAGRAM_CONSOLE: &str = "A console has no tables. Use the row of a schema or a table.";
pub const DIAGRAM_EMPTY: &str = "This schema has no tables.";
pub const DIAGRAM_STOPPED: &str = "The read stopped. The diagram did not change.";
pub const DIAGRAM_PARTIAL: &str = "partial: a limit stopped the read";
pub const DIAGRAM_KEYS_ONLY: &str = "keys only";
pub const DIAGRAM_NAMES_ONLY: &str = "names only";
pub const DIAGRAM_NO_MATCH: &str = "no match";
pub const DIAGRAM_NO_SEARCH: &str = "no search: / opens one";
pub const DIAGRAM_ZOOM_MAX: &str = "The boxes already show all the columns.";
pub const DIAGRAM_ZOOM_MIN: &str = "The boxes already show only the names.";
pub const DIAGRAM_EMPTY_EXPORT: &str = "The diagram has no tables to export.";
pub const DIAGRAM_SAVE_TITLE: &str = "Save the diagram as SVG";
pub const CHART_SAVE_TITLE: &str = "Save the chart as SVG";
pub const DIAGRAM_SAVE_LABEL: &str = "File";
pub const DIAGRAM_SAVE_NOTE: &str = "A new file. The path can start with ~/.";
pub fn chart_saved(path: &str) -> String {
    format!("Chart saved as SVG: {path}")
}
pub const DIAGRAM_SAVE_EXISTS: &str = "The file exists. Choose another name.";
pub const DIAGRAM_SAVE_EMPTY: &str = "Type a file name.";

/// Returns the text of the search of a diagram, with the number of the match.
pub fn diagram_search_summary(query: &str, current: Option<usize>, count: usize) -> String {
    match current {
        Some(current) => format!("/{query} ({}/{count})", current + 1),
        None if query.trim().is_empty() => format!("/{query}"),
        None => format!("/{query} ({DIAGRAM_NO_MATCH})"),
    }
}

/// Returns the text of the message after a diagram is saved.
pub fn diagram_saved(path: &str) -> String {
    format!("Saved the diagram in {path}.")
}
pub const SESSIONS_READ_ONLY: &str = "A read-only connection cannot change a session.";
pub const SESSION_SIGNAL_SENT: &str = "The database accepted the request.";
pub const SESSION_GONE: &str = "The session ended before the request.";
pub const TITLE_CANCEL_QUERY: &str = "Cancel the query";
pub const TITLE_END_SESSION: &str = "End the session";
pub const OPTION_CANCEL_QUERY: &str = "Cancel the query";
pub const OPTION_END_SESSION: &str = "End the session";

pub const LABEL_WHERE: &str = "WHERE";
pub const LABEL_ORDER_BY: &str = "ORDER BY";
pub const BUTTON_APPLY: &str = "Apply";
pub const BUTTON_APPLY_FILTERS: &str = "Apply filters";
pub const BUTTON_CLEAR_FILTERS: &str = "Clear filters";
pub const BUTTON_REVIEW: &str = "Review";
pub const BUTTON_DISCARD: &str = "Discard";
pub const BUTTON_LOAD_MORE: &str = "Load more";
pub const BUTTON_PREVIOUS: &str = "Previous";
pub const BUTTON_NEXT: &str = "Next";
/// Writes the place of a page. The total stays open while the table can have more rows.
pub fn table_page(page: usize, pages: usize, more: bool) -> String {
    let open = if more { "+" } else { "" };
    format!("Page {page} of {pages}{open}")
}

/// Writes the place of a page for a narrow row.
pub fn table_page_short(page: usize, pages: usize, more: bool) -> String {
    let open = if more { "+" } else { "" };
    format!("{page}/{pages}{open}")
}
pub const TABLE_TEXT_REFUSED: &str = "The WHERE and ORDER BY text must stay in one statement. Remove a semicolon, an open quote, or an open comment.";
pub const TABLE_BUSY: &str = "The table has a load in progress. Ctrl+W x stops it.";
pub const TABLE_NO_MORE: &str = "The table has no more rows to load.";
pub const TABLE_BLOCKED: &str = "The data budget is full. Close a tab to free space.";
pub const TABLE_STOPPED: &str = "The load stopped. The rows already loaded stay.";
pub const TABLE_TIMEOUT: &str = "The time limit ended. The database did not confirm the result.";
pub const TABLE_CLOSED: &str = "The connection closed. The result is unknown.";
pub const TABLE_CANCELED: &str = "The load stopped before it started. No SQL was sent.";
pub const TABLE_MORE: &str = "more rows available";
pub const TABLE_NO_MORE_ROWS: &str = "no more rows";
pub const TABLE_WAITING: &str = "waiting for a connection";
pub const TABLE_LOADING: &str = "loading";
pub const TABLE_COUNTING: &str = "counting";
pub const TABLE_STOPPING: &str = "stopping";
pub const TABLE_BUDGET: &str = "data budget reached; close a tab to free space";
pub const TABLE_VALUE_TOO_LARGE: &str = "a value is larger than the data budget";
pub const TABLE_NO_ORDER: &str = "No ORDER BY: pages can repeat or skip rows.";
pub const BUTTON_RELOAD: &str = "Reload";
pub const NOTE_PARTIAL_KEYS: &str = "(partial list)";
/// The connection shows only the schemas of its list.
pub const NOTE_FILTERED: &str = "(filtered)";

/// Explains why the editor refuses a key during a review.
pub fn review_read_only(accept: &str, reject: &str, close: &str, close_label: &str) -> String {
    format!(
        "The editor is read only during the review. {accept} accepts, {reject} rejects, {close}: {close_label}."
    )
}
pub const STOPPED_BEFORE_SEND: &str = "The statement stopped before it reached the database.";

pub fn search_count(position: usize, total: usize, partial: bool) -> String {
    match (total, partial) {
        (0, false) => NO_MATCHES.to_owned(),
        (_, false) => format!("{} of {}", count(position), count(total)),
        (_, true) => format!("{} of {}+", count(position), count(total)),
    }
}

/// Names a result tab by the number of its statement: `#3`, `#3.2` for the next grid
/// of the same statement, `Plan #3` for a plan, and `Diff #3` for a comparison.
pub fn result_tab(number: usize, part: usize, prefix: Option<&str>) -> String {
    let base = if part > 1 {
        format!("#{number}.{part}")
    } else {
        format!("#{number}")
    };
    match prefix {
        Some(prefix) => format!("{prefix} {base}"),
        None => base,
    }
}

/// Writes the row under the grid of a plan. `top` is the node with the largest share.
pub fn plan_summary(
    nodes: usize,
    cost: Option<&str>,
    time: Option<&str>,
    top: Option<(&str, f64)>,
) -> String {
    let mut parts = vec![plural(nodes, "node")];
    parts.extend(cost.map(|cost| format!("cost {cost}")));
    parts.extend(time.map(|time| format!("{time} ms")));
    parts.extend(top.map(|(name, share)| format!("most: {name} {:.0}%", share * 100.0)));
    parts.join(" · ")
}

pub fn rows_loaded(rows: usize) -> String {
    format!("{} loaded", plural(rows, "row"))
}

pub fn rows_of_total(rows: usize, total: usize) -> String {
    format!("{} of {} loaded", count(rows), plural(total, "row"))
}

pub fn table_label(name: &str, kind: &str) -> String {
    format!("{name} ({kind})")
}

pub fn table_title(connection: &str, schema: &str, relation: &str, kind: &str) -> String {
    format!("{connection} · {schema}.{relation} · {kind}")
}

/// Adds the comment of the relation to the title of its tab.
pub fn titled_comment(title: &str, comment: &str) -> String {
    format!("{title} · {comment}")
}

/// The comment of the column under the cursor, in the status bar.
pub fn column_comment(comment: &str) -> String {
    format!("comment: {comment}")
}

pub fn structure_title(connection: &str, name: &str) -> String {
    format!("{connection} · {name} · structure")
}

pub fn diagram_label(name: &str) -> String {
    format!("{name} (diagram)")
}

pub fn diagram_title(connection: &str, name: &str) -> String {
    format!("{connection} · {name} · diagram")
}

/// Writes the row under a diagram.
pub fn diagram_summary(tables: usize, keys: usize) -> String {
    format!("{} · {}", plural(tables, "table"), plural(keys, "key"))
}

pub fn sessions_title(connection: &str) -> String {
    format!("{connection} · sessions")
}

pub fn locks_title(connection: &str) -> String {
    format!("{connection} · lock waits")
}

pub fn queries_title(connection: &str) -> String {
    format!("{connection} · running queries")
}

pub fn table_sizes_title(connection: &str) -> String {
    format!("{connection} · table sizes")
}

pub fn unused_indexes_title(connection: &str) -> String {
    format!("{connection} · unused indexes")
}

pub fn statements_unavailable(setup: &str, error: &str) -> String {
    format!("{setup} The server said: {error}")
}

pub fn statements_title(connection: &str) -> String {
    format!("{connection} · slowest statements")
}

pub const REMOTE_NO_OTHER: &str =
    "No other connection of the same database kind can run the statement.";
pub const REMOTE_NEEDS_STATEMENT: &str =
    "Only a result of one plain read that ran alone can run on another connection.";
pub const REMOTE_BUSY: &str = "Another run on a connection is still waiting. Wait for it.";
pub const REMOTE_TITLE: &str = "Run the statement on";
pub const REMOTE_STOPPED: &str = "The run on the other connection stopped. Nothing was compared.";
pub const REMOTE_COLUMNS: &str = "The other connection returned other columns, so the rows are in a new tab without a comparison.";
pub const REMOTE_MASKED: &str = "The result has hidden columns, and both sides would show the mask, so the rows are in a new tab without a comparison.";
pub const REMOTE_NO_CONSOLE: &str = "The other connection could not open a console. Check that the connection is still available, then try again.";
pub const REMOTE_CUT: &str = "The run on the other connection did not reach its last row, so the rows are in a new tab without a comparison.";

pub fn remote_summary(connection: &str, rows: usize, seconds: f64) -> String {
    format!("{} on {connection} in {seconds:.1}s", plural(rows, "row"))
}

pub fn rows_read(rows: usize) -> String {
    plural(rows, "row")
}

/// The note of a result that has hidden columns: the connection shows no value of them.
pub fn hidden_columns(count: usize) -> String {
    format!("{} hidden", plural(count, "column"))
}

/// The rows of a read as a sentence, before more sentences.
pub fn rows_read_sentence(rows: usize) -> String {
    format!("{} read.", plural(rows, "row"))
}

/// The summary of a live result: the rows in the grid and the oldest rows that left it.
pub fn live_rows(rows: usize, dropped: usize) -> String {
    if dropped == 0 {
        format!("{} received. Live.", plural(rows, "row"))
    } else {
        format!(
            "{} shown, {} dropped. Live: the grid keeps the newest rows.",
            plural(rows, "row"),
            count(dropped)
        )
    }
}

/// The summary of a live result after its end.
pub fn live_rows_done(rows: usize, dropped: usize) -> String {
    if dropped == 0 {
        format!("{} received.", plural(rows, "row"))
    } else {
        format!(
            "{} shown, {} dropped. The grid kept the newest rows.",
            plural(rows, "row"),
            count(dropped)
        )
    }
}

pub fn row_cap_reached(rows: usize) -> String {
    format!(
        "{} read. Row cap reached. The result can have more rows.",
        plural(rows, "row")
    )
}

pub const RUN_BUDGET_FULL: &str = "Run refused: the data budget is full. Close result tabs with x or Delete, or increase the limit in Settings.";

pub fn budget_reached(rows: usize) -> String {
    format!(
        "{} read. Data budget reached. Close result tabs, increase the limit, or run less data.",
        plural(rows, "row")
    )
}

pub fn statement_changed(index: usize, rows: u64) -> String {
    let rows = usize::try_from(rows).unwrap_or(usize::MAX);
    format!("Statement {}: {} changed.", index + 1, plural(rows, "row"))
}

pub fn statement_done(index: usize) -> String {
    format!("Statement {}: done.", index + 1)
}

pub fn statement_error(index: usize, message: &str) -> String {
    format!("Statement {}: {message}", index + 1)
}

pub fn statement_stopped(index: usize) -> String {
    format!("Statement {}: stopped.", index + 1)
}

pub fn stopped_before(index: usize) -> String {
    format!(
        "Stopped before statement {}. The database did not receive it.",
        index + 1
    )
}

pub fn statement_timeout(index: usize) -> String {
    format!(
        "Statement {}: the time limit ended. The database did not confirm the result.",
        index + 1
    )
}

pub fn statement_unknown(index: usize) -> String {
    format!(
        "Statement {}: the connection closed. The result is unknown.",
        index + 1
    )
}

pub fn row_title(row: usize, loaded: usize) -> String {
    format!(" row {} of {} loaded ", count(row + 1), count(loaded))
}

pub fn row_footer(columns: usize) -> String {
    format!(" {} ", plural(columns, "column"))
}

pub fn title_column_format(column: &str) -> String {
    format!("Format {}", crate::grid::printable(column))
}

/// The choices of the format of a column, in the order of the list.
pub const COLUMN_FORMATS: [&str; 4] = [
    "Color scale",
    "Negative values",
    "Values equal to this cell",
    "Clear the format",
];
pub const FORMAT_NOT_NUMBERS: &str =
    "The column has values that are not numbers. Use \"Values equal to this cell\".";
pub const FORMAT_NO_CELL: &str = "No cell to format. Run a query that returns rows.";

pub const ANALYSIS_UNAVAILABLE: &str = "Analysis unavailable. Wait for the result. A comparison needs another complete result tab with the same columns.";

/// The numbers of a selection on the status bar, such as `n 12 · Σ 1234.5 · avg 102.9 ·
/// min 1 · max 900`. A selection without numbers shows only the count. `parts` keeps
/// the first parts, so a narrow bar removes the last ones.
/// The parts of the numbers of a selection on the status bar. The status bar removes the
/// last parts first when the row is short.
pub fn selection_stats(stats: &crate::grid::stats::SelectionStats) -> Vec<String> {
    use crate::grid::stats::short_number;
    let mut parts = vec![format!("n {}", count(stats.cells))];
    if let Some(average) = stats.average() {
        parts.push(format!("Σ {}", short_number(stats.sum)));
        parts.push(format!("avg {}", short_number(average)));
        parts.push(format!("min {}", short_number(stats.min)));
        parts.push(format!("max {}", short_number(stats.max)));
    }
    parts
}

pub const TIME_NOW: &str = "just now";

pub fn time_ago(count: u64, unit: &str) -> String {
    format!("{count} {unit} ago")
}

pub fn time_in(count: u64, unit: &str) -> String {
    format!("in {count} {unit}")
}

/// The parts of the time of a cell on the status bar: the distance to now, then the
/// local time or the mark of a value without a zone.
pub fn cell_time(relative: &str, local: Option<&str>) -> Vec<String> {
    let second = match local {
        Some(local) => format!("local {local}"),
        None => "no zone".to_owned(),
    };
    vec![relative.to_owned(), second]
}

/// The line of the row window under a time value.
pub fn row_local_time(local: Option<&str>, relative: &str) -> String {
    match local {
        Some(local) => format!("(local {local} · {relative})"),
        None => format!("({relative} · no zone)"),
    }
}

/// The columns that the layout of the grid does not show. The word differs from the
/// hidden columns of a connection rule, whose values never show.
pub fn columns_not_shown(columns: usize) -> String {
    format!("{} not shown", plural(columns, "column"))
}

pub const HIDE_LAST_COLUMN: &str = "The last visible column stays. Use \"Show all columns\" first.";
pub const FREEZE_LAST_COLUMN: &str =
    "The last visible column does not freeze. Move to a column on its left.";
pub const MOVE_COLUMN_EDGE: &str = "The column is at the edge of the grid.";
pub const NO_HIDDEN_COLUMNS: &str = "No hidden columns.";

pub fn column_hidden(column: &str) -> String {
    format!(
        "Hid {}. Use \"Show all columns\" to show it again.",
        crate::grid::printable(column)
    )
}

pub fn columns_frozen(columns: usize) -> String {
    format!(
        "Froze {}. Freeze the last one again to stop.",
        plural(columns, "column")
    )
}

pub const COLUMNS_UNFROZEN: &str = "The columns scroll again.";
pub const COLUMNS_SHOWN: &str = "All the columns show again.";

pub const JSON_NO_CELL: &str = "No column to expand. Run a query that returns rows.";
pub const JSON_TABLE_TAB: &str =
    "A table tab does not expand JSON. Run the query in a console to expand it.";
pub const JSON_MASKED: &str =
    "The column is hidden by a rule of the connection, so it does not expand.";
pub const JSON_NO_OBJECT: &str =
    "No loaded value of the column is a JSON object with a key that is not a column yet.";
pub const JSON_BUDGET: &str = "The new columns exceed the memory limit. Close a result, or raise the memory limit in Settings.";
/// The name of a result tab with the keys of a JSON column.
pub const JSON_TAB: &str = "json";

pub fn json_expanded(keys: usize, rows: usize, cut: bool) -> String {
    let base = format!(
        "Added {} from {} loaded rows. The tab does not run again.",
        plural(keys, "column"),
        count(rows)
    );
    if cut {
        format!(
            "{base} Only the first {} keys show.",
            crate::grid::json_columns::MAX_KEYS
        )
    } else {
        base
    }
}

// The referenced row of a foreign key: key P.

pub const FK_PEEK_STOPPED: &str = "The read of the referenced row stopped.";
pub const FK_PEEK_NONE: &str = "No referenced row.";

/// The title of the window of a referenced row.
pub fn fk_peek_title(label: &str) -> String {
    format!(" {label} ")
}

/// The footer of the window of a referenced row with more than one row.
pub fn fk_peek_more(columns: usize) -> String {
    format!(" {} · first of more rows ", plural(columns, "column"))
}
