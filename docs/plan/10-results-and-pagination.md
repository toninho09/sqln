# 10. Results and pagination

## Defined

The grid allows consulting and copying data.
The user reopens direct cell editing on 2026-11-04; see the Grid editing decision in `docs/DECISIONS.md`.
Only eligible table tabs allow updates. Other grids stay read-only.
The user can still run change commands in the editor.

Use separate tabs per result.
Each result stays attached to the console and to the statement that produces it.

**Defined:** offer a **Messages** tab for notices, errors, and commands without rows.

## Grid presentation

**Defined:**

- Compute the column widths automatically, with a cap, and allow manual adjustment.
- Show long values in a detail window.
- Show a result without rows with the columns and the zero-row indication.
- Select data by range.
- Search only in the loaded rows, without querying the database.

The search reads the rows in 8 ms slices between keys.
It compares the full text of each value, case-insensitive.
`NULL` counts as the text shown in the grid.
The list keeps up to 1,000,000 results, and the count shows `+` at that limit.

## New execution in the same console

**Defined:** clear the previous result tabs when accepting the request of a new execution in the same console.
Do not keep a history of those tabs between executions.
Free the discarded data and their memory budget.
Keep the editor text and the transaction state.
Do not run commit or rollback as a consequence of that clearing.
Do not clear results of other consoles or of the table views.

The clearing happens when the request is accepted, even if the new execution needs to wait for a connection.
An attempt blocked by a pending or active execution does not clear the current results.

## Value representation

**Defined:** use the text provided by the database as the grid value.
Use the column type only in presentation, such as aligning numbers or formatting JSON.
Do not convert time zones or change the precision of the values.

## Data copy

**Defined:** copy data as **TSV without headers** by default.
Separate columns by tab and rows by line breaks.
Do not include column names automatically.

**Defined reference:** follow the pattern of the built-in TSV extractor of DataGrip/JetBrains, keeping the decision of not including headers.
Use that extractor as reference for escape, quotes, and representation of null and binary values.
That does not include implementing all the extractors, an extractor editor, or automatic export to files.

**Confirmed format:** a sample of DataGrip 2026.2, with the default TSV, was compared byte by byte.

| Case | Output |
|---|---|
| Separators | Tab between columns and LF after each line, including the last |
| Header | Absent |
| `NULL` | Empty field |
| Empty string | `""` |
| Value with tab, LF, or quotes | In quotes, with the inner quotes doubled |
| Backslash and the text `NULL` | Unchanged |
| Binary with valid text | The text itself |
| Other binaries | `0x` followed by uppercase hexadecimal |

**Defined:** diverge from DataGrip only in the cases where it loses data.

| Case | DataGrip | SQLN |
|---|---|---|
| Trailing `NULL` columns on the line | Removed | Keep the tabs |
| Trailing spaces of the last value | Removed | Keep the spaces |
| Carriage return (CR) | Becomes LF, without quotes | Keep the CR, in quotes |

Dates follow the value representation of this section, with the database text.
DataGrip formats dates in the client, such as `2026-10-30 12:34:56.000000`.
The sample does not cover a result without rows.

The copy is an explicit action; it does not turn the result storage into automatic persistence.

## Clipboard

**Defined:** use the system clipboard when available.
When unavailable, try OSC 52 on capable terminals, including for use over SSH.
Do not use temporary files to copy data.

Report copy failures or terminal incompatibility, without presenting an unsuccessful transfer as complete.
The OSC 52 support depends on the terminal and its permissions.
Without a delivery confirmation, report that the request was sent to the terminal, without guaranteeing the clipboard content.
Do not read the clipboard just to try to confirm a copy.
The copy is explicit; do not copy results automatically when loading them.

## Result storage

**Defined for the first version:** keep the result rows only in memory.

- Keep the loaded rows while the corresponding tab stays open.
- Discard the rows when the tab closes.
- Do not use temporary files or automatic persistence of the application to store the grid rows.
- Do not include those rows in the automatic saving of the consoles.
- On reopening a console, recover the script, without restoring its previous results.
- Do not run queries automatically to rebuild results on reopen.

That rule also applies to the data of the table views.
It does not control the internal storage used by the database itself while running the queries.

## Grid data budget

**Defined:** use a configurable global cap of **256 MiB**, equal to **268,435,456 bytes**.
That budget covers the data kept for all the grids of the instance, from consoles and table views.
Do not apply that value separately to each result or connection.

When the budget is reached:

- Suspend new row loads.
- Keep the already loaded rows, without erasing them.
- Report that the data budget was reached.
- Allow freeing space by closing tabs or raising the configured limit.
- In the consoles, treat the budget as the row cap and end the statement read.
- In the table view, refuse **Load more** until space exists.

Do not use temporary files as an alternative to the limit.
Do not run commit or rollback automatically because of the budget.
Freeing space does not authorize loading rows the user has not requested yet.

The cap controls the grid data, not the total memory of the process.
Internal driver buffers and other components can consume extra memory.
**Defined for large values:** indicate when a value exceeds the available limit or the configured cap.
Show that the limit prevents the load, keeping the already loaded rows.
Do not represent that value as `NULL`, empty string, or truncated content without a warning.
Keep the load suspension described above; that indication does not authorize passing the grid cap.

The accounting and the detection of large values are implemented and tested with SQLite.

## Table view

Offer an own view when opening a table in the object navigator.
Use as reference the double click on a table in the JetBrains IDEs.

That view differs from the console view with editor and results together.
Show only the table data in this phase.
The structure stays in an own tab. The user reopened that rule on 2026-10-31; see `docs/DECISIONS.md`.
Allow opening views in that view, with a label that identifies them.
The catalog read for autocomplete stays needed.
The table grid follows its own pagination and the approved Grid editing rules in `docs/DECISIONS.md`.
It also respects the pool and its connection limit, without a hidden extra connection.

Tables and consoles share the same main tab strip.
That organization is confirmed.

Opening again an already open table only selects its existing tab.
Do not create a second tab for the same table.
The identification considers the connection and the qualified table name, not only its simple name.
That rule does not mix table tabs with query results of the consoles.

**Defined layout:**

- A console tab shows editor and results.
- A table tab uses the central area for the data, without needing a visible SQL editor.
- The navigator of connections and objects stays available in both views.

### Table view pagination

**Defined:** fetch each page with a new query.
Do not keep a read open between pages.
Use a pool connection only during each query and return it after.
**Load more** can wait for a free connection.

- Load **100 rows by default** on each page.
- Allow configuring the page size.
- Offer **Load more** when more rows exist.
- Append the new rows to the previous ones, without replacing the already loaded rows.
- With pages of 100 rows, go from 100 to 200 loaded rows, and so on.

The application must report how many rows it already carries.
The details of navigation between pages and rows follow the subsection "Approved table view design".

Without a unique sort, the database does not guarantee the same order between queries.
Changes of other sessions between the pages can also affect the result.
In those cases, rows can repeat or go missing.
That decision does not change the rule of not applying an initial automatic sort.

**Defined:** offer the action to stop a table view query, with the interruption sequence of section 7.

**Defined:** report that risk in the table view when no sorting is applied.

**Defined:** ask for one extra row on each query to know whether a next page exists, without counting the total.
**Defined on 2026-11-01:** the `c` key counts the rows on demand. The pagination continues without counting. See `docs/DECISIONS.md`.

### Filter and sorting bar

**Defined:** include a bar above the grid with a `WHERE` filter and sorting, following the JetBrains reference.
That feature enters the first version of the table view.

- Apply the field edit with `Enter`, when the focus is on that bar.
- Do not run queries automatically while typing.
- Offer autocomplete in `WHERE` and `ORDER BY`, besides the main editor.
- Allow sorting by click on a column header.
- Apply at once the sorting chosen by click, without requiring `Enter` for that gesture.
- Keep the `WHERE` already applied when sorting by click.
- Do not silently apply a `WHERE` draft that was not confirmed yet.
- Update the sorting representation in the `ORDER BY` field.

**Defined keys in the filters:** `Tab` accepts the autocomplete suggestion.
Accepting a suggestion with `Tab` does not run the query.
`Enter` applies the current content of the fields even when the autocomplete list is open.
Do not use `Enter` to implicitly accept the highlighted suggestion in that bar, unless `suggestionKeys` is `enter` or `both`. In that case, `Enter` accepts without running, and the next `Enter` applies.

In the main editor, `Enter` breaks the line, according to section 5.

**Defined initial sorting:** do not apply an automatic sort when opening a table.
Do not sort by primary key by default.
The user chooses the sorting through the field or the header.

**Defined:** use this format and this query generation, according to the consulted reference:

- `WHERE` field with the SQL condition, without repeating the word `WHERE`.
- `ORDER BY` field with columns and directions, without repeating the words `ORDER BY`.
- Allow sorting by several columns, such as `created_at DESC, id ASC`.
- Run filter and sorting at the database, not only over the already loaded rows.
- On apply, start a new table query and return to the first page.
- Keep the on-demand pagination and the configured page size.
- Do not change the console text to apply the table view filters.

Field content examples:

```text
WHERE    active = true
ORDER BY created_at DESC, id ASC
```

**Defined:** refuse a filter or a sorting that do not form a single statement with the table query.
Validate with the tokenizer before sending the query, because the drivers accept several statements.
Put `LIMIT` on a new line, so a `--` comment in the filter does not remove it.

**Defined error handling:** if the filter or the sorting are invalid, clear the grid and show the error.
Do not keep the data of the previous query as an alternative to the failed query.
Keep the fields available to correct the text.
An old response cannot refill the grid after that failure.

### Lifetime of the table state

**Defined:** keep filters and sorting only while the table tab stays open.
When the tab closes, discard that state.
Reopening the table starts without filters or sorting, even if the previous tab had applied values.
Reopen the table tabs of the last session with `reopenTabs`. The tab loads the rows on the first selection; a tab that starts on screen waits for `Enter` or **Apply**.
That rule does not change the saving of text, cursor, and scroll of the consoles.

**Defined:** offer the `[Apply]` and `[Clear]` buttons in the bar.
`[Apply]` has the same effect as `Enter`.
`[Clear]` clears the fields and applies the query without a filter or sorting.

The layout and the identification of the table tabs follow the subsection "Approved table view design" below.

### Approved table view design

**Defined:** the user approves this design on 2026-10-31.
The code implements the points below.

- `Enter` on a table or view of the navigator opens the table view. The double click within 400 ms on the same cell does the same.
- `Right` and `Left`, and the click on the row mark, open and close the columns in the navigator.
- The tab label is `name (table)` or `name (view)`, and a tab with a query in progress shows `●`.
- The tab strip shows consoles and tables together in opening order, without separation by type. Diagrams and compares share that order.
- The view has, from top to bottom: the title, the `WHERE` and `ORDER BY` fields, the buttons, the grid, the summary, and one warning line.
- The title shows the connection, the schema, the relation, and the type. The pool and data use stays at the right.
- The buttons are `[Apply]`, `[Clear]`, `[Load more]`, and `[Stop]`. A button without effect at the moment appears dimmed.
- With more than one page, the line under the grid shows `[Previous]`, `Page 2 of 3+`, and `[Next]`. Each page is a slice of the accumulated rows, and `[` and `]` do the same in the grid. The user asked for these buttons on 2026-10-31.
- The summary shows the loaded rows and the state: loading, more rows, no more rows, or budget reached.
- The warning line shows the unstable order risk while no sorting is applied. An error or stop message takes the place of the warning.
- The error of a first page appears in the grid area. The error of a later page keeps the rows and appears in the warning line.
- The header click, or the `s` key, sorts by one column in ascending order. Another click on the same column inverts the order, and a third removes the order.
- Another sorting, such as two columns, restarts from ascending when a header is clicked.
- Apply, clear, sort, and load more refuse the request while the tab has a query in progress.
- `Ctrl+W k` goes to the `WHERE` field, and `Ctrl+W j` returns to the grid.
- `Ctrl+Space` opens the suggestions in a field. The field keeps one line, and pasted text loses its line breaks.
- Closing a table tab with a query in progress stops the query and frees the data that arrive later.
- Removing a connection closes its table tabs. A table query in progress blocks **Disconnect** and the removal.
- Closing the last console with another tab open selects a remaining tab and does not create an empty console.
- Closing the table tab on screen selects the tab at the right or, at the end of the strip, the tab at the left.
- The page size comes from `preferences.pageSize` in `config.json`, with 100 as default.

## Row cap in the consoles

**Defined:** read each console result up to a row cap and end the read.
Do not keep a read open waiting for the user.
Keep the read rows in the grid and allow walking them without a new query.
Do not offer **Load more** in the consoles.
Do not repeat the command to obtain more rows.
With **Limit in SQL** on, the runner adds `LIMIT` with the cap plus one to eligible plain reads.
The editor text stays unchanged. **Messages** records the added limit. See the 2026-11-03 decision.

Allow configuring the cap.
**Defined:** use 1,000 rows as default.

At the cap, report that the result may have more rows.
To see more rows, the user raises the cap and runs the command again.
That new execution is always an explicit action.

The driver or the server can use own buffers.
Do not promise that the database execution or the physical transfer stays exactly within the cap.

### End of the read at the cap

**Defined:** choose the action according to the statement and the transaction state.

| Situation | Action at the cap |
|---|---|
| Read query, without an open transaction | Cancel the statement and wait for its response |
| Open transaction | Consume the remaining rows without keeping them |
| Change command with rows in return | Consume the remaining rows without keeping them |
| Unidentified command type | Consume the remaining rows without keeping them |

**Defined:** a query only counts as a read when the text has no write words or calls of unknown functions.
A fixed list gathers the common functions that do not write, such as `count`, `lower`, and `coalesce`.
An unknown function counts as an unidentified type, because it may write data.
That classification error costs only time, and the statement deadline stays valid.

The cap cannot change the effect of a command.
Cancelling a change command can undo it.
On PostgreSQL, cancelling inside a transaction leaves the transaction with an error.
The text does not prove that a query is read-only, because it can call a function that writes data.
Consuming the remaining rows counts in the SQL timeout and can take time on large results.

**Defined for SQLite:** end the read at the client when `sqlite3_stmt_readonly` confirms the read, with or without a transaction.
In the other cases, consume the remaining rows.
SQLite applies `INSERT`, `UPDATE`, and `DELETE` with `RETURNING` in the first step, before delivering rows.

## Effect on scripts

1. Run the current statement.
2. Read the rows until the result ends or the cap is reached.
3. End the read.
4. Move to the next statement, without waiting for a user action.
5. Stop at the first error, including during the read.

## Wait states

| State | Reason |
|---|---|
| Waiting for connection | The pool does not provide a free connection yet |

A console execution does not wait for a user action to continue the read.

## Stop script without closing the console

**Defined:** offer a **Stop script** action independent of the console close.
If the execution still waits for a connection, cancel the wait without sending SQL.
If it is already active, request its interruption and do not send the next statements.
Keep the console open, its text, and the already loaded rows.
Do not request commit or rollback automatically because of that action.
Do not promise immediate cancellation of the command at the server.

Apply the interruption rule of section 7 to an active statement.

The connection can only be reused after the safe finalization planned for the driver.

The cancellation sequence and the state of each database are in sections 7 and 14.

## Close of a result tab

**Defined:** do not allow closing a tab while its statement still reads rows.
Report that **Stop script** interrupts the execution.
With the read finished, close the tab without confirmation.
The other tabs keep their numbers, and **Messages** does not close.

- Closing a result tab does not interrupt the script.
- Do not close the console just because a result tab gets closed.
- Do not request commit or rollback automatically in that flow.

## Other pending points

Do not rerun commands automatically to get more rows.

