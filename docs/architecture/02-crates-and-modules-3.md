# 2. Crates and modules (part 3)

## Table tab

Each table tab has a console task of the execution manager, without a console editor or a manual transaction.
Grid Apply owns a short transaction on that task. It releases no session between validation and commit.
The tab requests a page with `Run`, and receives the same events as a console.
Thus, the deadline, the stop, the cancellation, the pool queue, and the budget apply without new code.
The task keeps the connection only during the query, because a table query never leaves a transaction open.

The count of the `c` key uses the same path, with `PageRequest::count`. `Load::count` prevents the number from changing the grid, `has_more`, `limit`, or `cut_short`.

1. `table::page_sql` builds the query: `SELECT *`, `WHERE`, `ORDER BY`, and `LIMIT n+1 OFFSET k`, each clause on one line.
2. The tokenizer refuses the text with a second command or an open token, before it sends the query.
3. `RunOptions::row_cap` limits the `ResultSink` to `n+1` rows, and the SQL `LIMIT` guarantees that cap. The sink never requests the cancellation.
4. The tab keeps the first `n` rows and drops the extra row, with its cost returned to the budget. The extra row proves that a next page exists.
5. The `OFFSET` of **Load more** is the number of rows already loaded.
6. The first page of a query clears the rows, and the `ExecutionId` drops old responses.

A table query and a console query share the same `ExecEvent`.
The identity of the tab comes from the console counter of the manager, so the numbers do not collide.

A Redis key tab uses the same path, without SQL:

1. `table::page_sql` builds `SQLN.VALUE <database> <key> <offset> <amount>` per `connector::redis::value_page`. That text is not a server command.
2. The session reads `TYPE` on each page, because the key may change between two pages.
3. The session uses the command of the type: `GET`, `LRANGE`, `HSCAN`, `SSCAN`, `ZRANGE`, or `XRANGE`.
4. A false `Capabilities::table_filters` removes `WHERE`, `ORDER BY`, **Clear filters**, and sorting from the tab. **Apply** becomes **Reload**.

A Kafka tab uses the same path, without SQL:

1. A topic tab reads `SQLN.TOPIC <topic> 500 [WHERE <filter>]` per `sqln_lang::kafka::page_text`. That text is not a console command. The session reads older windows of offsets until 500 matches, and it sends them newest first.
2. A group tab reads `GROUP <id>`, the lag command of the console.
3. `TableTab::filter_only` keeps the `WHERE` field of a topic tab and removes `ORDER BY` and sorting. The tab has one page.

A MongoDB collection tab uses the shell subset:

1. `table::page_sql` builds `db.getSiblingDB("<db>").getCollection("<name>").find(<filter>).sort(<order>).skip(<offset>).limit(<amount>)` per `sqln_lang::mongodb::collection_page`. **Filter** and **Order** must each be one document, and each one has its own lines, so a `//` comment cannot remove the rest.
2. The count reads `countDocuments(<filter>)` per `sqln_lang::mongodb::collection_count`.
3. The grid has one column, `document`, so a click on its header orders the loaded rows (`TableTab::sorts_in_database` is false).

An Elasticsearch index tab reads `GET /<index>/_search?from=<offset>&size=<amount>&q=<filter>&sort=<order>` per `sqln_lang::elasticsearch::index_page`, and the count reads `_count`. **Filter** is a Lucene query string. The grid has the columns `_index`, `_id`, and `_source`, so a click on a header orders the loaded rows. Its structure is one request without a page.

## Grid editing

`ResultTab::edits` keeps the original and current row snapshots for pending table changes.
The displayed result holds the proposed row, so search and value inspection use the same values.
Reference-counted `SavedRow` objects own budget reservations and release them on their last drop.
Discard transfers the original reservation back to the grid without requiring free memory.

`app/data_edit` coordinates editing, review, authorization, submission, and close.
`data_edit/form` holds modal state; `ui/data_edit` draws it.
The cell editor reuses `SqlEditor` without SQL suggestions and never dispatches global commands.
`Action` and `app/commands` control command discovery and effective shortcuts.

`Manager::edit` sends inspection, review, or apply jobs to the table task.
Review formatting uses a blocking task and acquires no database session.
Apply passes the normal credential and trust gate, then reserves one session for the whole operation.
`exec/runner/data_edit` owns begin, locking reads, original-row checks, metadata verification, updates, and commit.
Private `ResultSink` capture keeps validation rows away from the visible grid and inside the budget.
PostgreSQL and MySQL lock rows with `FOR UPDATE`; SQLite begins with `BEGIN IMMEDIATE`.
Any known failure rolls back. A failed cleanup drops the session.
A failed commit response reports uncertainty and never starts an automatic retry.

`EditFinished` carries the operation outcome. The application rejects stale execution identities.
A successful apply reloads applied filters and order; draft fields stay unchanged.
Cursor and selection restoration matches primary keys among the reloaded rows.

## Undo history

The conventional mode has its own history in `editor::undo`. A step keeps only the text that an edit replaced, so a step of typing costs some bytes.
`undoLimitBytes` limits the history of each console, with 64 MiB as the default. Settings shows this value in MiB, in the Editor section.
The oldest steps leave first, and the newest step of the undo and redo lists always stays. Thus, one step can go above the limit, and the last edit always has an undo.
The history has no limit of steps.

Undo and redo are one operation: a step replaces the text between two positions and returns the step that reverses it.
A step of many ranges, such as a replacement of all matches, covers the text from the first range to the last one.

The steps of the conventional mode and the Vim mode stay in one order after a change of keyboard:

1. A change to the Vim mode gives the 100 newest steps to EdTUI, and the steps that wait for a redo end.
2. After a change to the conventional mode, `Ctrl+Z` reads the history first and then EdTUI, because the steps of EdTUI are older. `Ctrl+Y` reads them in the opposite order.

## Known editor limit

**Technical debt:** the undo history of the Vim mode has no memory cap. This item does not block the release.

Each undo entry of EdTUI keeps a full copy of the text, and each console has its own stacks.
`undo` and `redo` keep up to 100 entries each, and EdTUI does not clear `redo` after a new edit.
By measure, a 50,000-line script takes 16.8 MiB per entry and 1.7 GiB in the 100 `undo` entries. By estimate, it takes 3.4 GiB with both stacks full.
In the Vim mode, one entry is one change, and `undoLimitBytes` does not apply.
The entries also stay after a change to the conventional mode.
Common scripts stay far below that, and closing the console frees that memory.

`Stack` and the `undo` and `redo` fields of EdTUI are private, and the public API does not measure or remove entries.
Therefore, SQLN cannot cap that history without an EdTUI change.

**Exit:** when EdTUI publishes an API for it, apply `undoLimitBytes` to the Vim mode.

## Editor frame

EdTUI reads each row of the screen to its end, and it tests each character against a flat list of highlights.
With that rule, the time of a frame grows with the square of the size of the screen.
Therefore, SQLN gives EdTUI no highlights, and `editor::frame` gives it rows that stop at the end of the window.
After the draw, `editor::frame` writes the styles on the cells.
A frame then costs time only for the cells of the screen: a full screen of 300 by 100 cells takes about 3 ms per key.

The text of the user is not complete during the draw, so `FrameState` returns the rows when it drops.
A panic also drops it, because the last save of a panic reads the text.

Two rules copy code of the libraries. Check them after an update of EdTUI or Ratatui:

1. `SqlEditor::next_left` copies `update_viewport_horizontal` of EdTUI.
2. `FrameState::paint_row` copies the cell rule of `Span::render` of Ratatui.

`each_column_of_a_long_row_keeps_its_colors` guards both rules.

## Result rows

A block of memory for each value costs more than the text of a usual value.
Therefore, `grid::Row` keeps all the values of a row in one block, and a read gets a `Value` that borrows from that block.
The connectors write each row through `RowWriter`, so a read also has fewer allocations.
A row of 3 usual values takes about 100 B, and the same row took about 200 B with a block for each value.

Each cell has a head and the bytes of its value, so a read walks the row from its first column.
To read many columns of a row, use `Row::cells` and not `Row::get`, because each `get` starts again.

`Row` holds the only `unsafe` code of `src/`: a read of text skips the check of UTF-8.
That check took a third of the time of a copy or of an export, and each text in a row comes from a `str`.

The budget counts the block of each row, so the same limit holds about twice the rows.
The limit in memory stays the same.

A row can keep its place in the budget after the end of its execution. A data compare keeps each source row until the compare ends, because the target rows meet them in a later execution. A target row that equals its source row leaves the budget at once. The index of the keys stays out of the budget.

## Loaded-result analysis

`analysis::Job` reads the active `ResultTable` in at most 128 steps per call, under the frame deadline.
It checks table generations before each step. Reports use the existing text window; no database task starts.
`app/analysis` opens the chart and key pickers, coordinates jobs, and releases reservations when the window closes or cancels.
Jobs reserve scratch indexes, point arrays, and report text in the shared `Budget`. Completed reports keep only their text reservation.
Profile distinct counts and execution differences reuse the canonical value and key rules of `compare::data`.
Profile distinct indexes refer to loaded rows instead of copying text or binary values.
Hashing and equality checks process at most 4096 bytes per step, including duplicate values.
Numeric min/max compare decimal strings without `f64`; histogram ranges and chart positions use approximate numbers.
Charts keep every finite numeric pair in row order and give repeated X occurrences separate positions.

`Console::retain_result` is session-only and optional. Execution preparation moves one eligible current table into `previous_result`.
The retained rows keep their existing budget charge; credential preparation must not retain or release them twice.
The next preparation releases the older retained table. Toggle-off, connection change, console close, or a failed/incomplete execution releases it too.
`comparison_ready` requires a successful execution with exactly one complete, non-plan data result.
A comparison requires unchanged columns and explicit unique key columns. A failure discards the whole pending report and shows its reason.
Difference reports convert cell values and column names in bounded chunks. Each chunk reserves memory before conversion.

