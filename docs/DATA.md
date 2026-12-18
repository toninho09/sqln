# Tables, results, export, and import

## Table tabs

Press `Enter` on a table or view in the explorer.

![Table tab with the rows of the orders table](images/table-browser.png)

| You want to | Key |
|---|---|
| Filter rows | `f`, write a `WHERE` expression without the word `WHERE`, press `Enter` |
| Order rows | `o` for `ORDER BY`, or `s` on a column, or click a header |
| Keep or remove the rows with the cell value | `+` or `-` |
| Previous or next page | `[` or `]` |
| Load more rows | `m` |
| Count the rows of the filter | `c` |
| Follow a foreign key | `F` |
| See the referenced row of a foreign key | `P` |
| Show the structure | `i` |
| Search the loaded rows | `Ctrl+F` (`/` in Vim mode) |

![Table tab with a WHERE filter applied](images/table-filter.png)

Use a unique `ORDER BY` for stable pages. Without it, pages can repeat or skip rows.

`+` on a cell adds a filter for its value to the `WHERE` field. `-` removes the rows with that value.

![Table tab with the filter of the value of a cell](images/column-filter.png)

`Ctrl+F` searches the loaded rows and highlights each match. `Enter` goes to the next one.

![Find bar of a grid with its matches highlighted](images/grid-find.png)

`F` lists the foreign keys of the current row. `Enter` opens the row of the referenced table.

![List of the foreign keys of the orders table](images/follow-key.png)

`P` shows the referenced row in the row window and keeps the tab. `Enter` in the window opens the table of the row, as `F`. When no row matches, the status line shows "No referenced row."

On PostgreSQL, MySQL, and MariaDB, the status line shows the comment of the column of the cursor.

### Generate SQL

Press `g` on a table or a view in the explorer. The list offers a `SELECT` with the columns, and `INSERT`, `UPDATE`, `DELETE`, or DDL by the capabilities of the connection.
The text goes to the cursor of the console of the connection. Nothing runs.

![Generate SQL list on the orders table](images/generate-sql.png)

### Structure

`i` opens the structure tab: columns, indexes, foreign keys, and, on PostgreSQL and MySQL, statistics.

![Structure tab with the columns of the orders table](images/table-structure.png)

### Change or create a table

`T` on a table in the explorer opens the table form: its columns, primary key, indexes, and foreign keys. `T` on a schema or a connection opens the form of a new table. Edit a cell with `Enter`, add a row with `a`, remove it with `d`, and change a flag with `Space`. `Ctrl+S` writes the DDL in a new console of the connection. Nothing runs: read the DDL, then run it.

The form works on PostgreSQL, MySQL, MariaDB, and SQLite. A renamed column gives `RENAME COLUMN`, so its data stays. A SQLite change that `ALTER TABLE` cannot do gives a script that copies the table, except when the rebuild would lose a CHECK, COLLATE clause, trigger, or generated column: the form refuses with the reason. SQLite keeps no name for a foreign key, so the form shows `(no name)`. An index with an expression, another method, a WHERE clause, a prefix, an order, or a collation stays read-only; remove it to drop it. Only a new table changes the order of its columns.

![Table form with the columns and the indexes of the orders table](images/table-form.png)

See [Table form](KEYMAP.md#table-form) for all the keys.

### Compare tables

`c` on a table in the explorer, or `Ctrl+W v` in a table tab, opens the compare dialog. Choose **Data** or a structure kind, the source and the target, and select **Compare**.
For data, the tab lists the differences. `S` opens the sync script in a new console, `Y` copies it, and `R` reads both sides again. Nothing runs.

![Compare dialog with a source and a target table](images/compare-dialog.png)

See [Compare](../README.md#compare) for the fields of the dialog and the keys of the tab.

### ER diagram

Press `d` on a schema or table in the explorer.

![ER diagram with three tables and two foreign keys](images/er-diagram.png)

See [ER diagrams](../README.md#er-diagrams) for the keys.

## Read results

| You want to | Key |
|---|---|
| Inspect one cell | `Enter` |
| Inspect one row | `r` |
| Switch JSON formatting in a value window | `f` |
| Copy as TSV | `Ctrl+C` (`y` in Vim mode) |
| Copy in another format | `C` |
| Close a result tab | `x` or `Delete` |
| Format a column for the session | `M` |
| Freeze the columns up to the cursor, or free them | `z` |
| Hide the column of the cursor | `H` |
| Move the column left or right | `{` or `}` |
| Show all the columns again | **Show all columns** in the palette |
| Show the keys of a JSON column as columns | `J` |

![Row window with one column per line](images/row-view.png)

`M` opens a list for the column of the cursor: **Color scale**, **Negative values**, **Values equal to this cell**, and **Clear the format**. The scale puts a step mark `▁▂▃▅▇` before each number, from the minimum to the maximum of the loaded rows. Negative values show in bold, and equal values show underlined. A new run of the same statement keeps the format of each column that stays. A scale or negative values on a column with text values is refused with the reason.

![A color scale on the total column](images/column-format.png)

`z`, `H`, `{`, and `}` change the view only, for the session. The status line shows `N columns not shown`. `Ctrl+C` and **Copy as** follow the order of the view and skip the hidden columns. **Export** writes all the columns. A new run keeps the layout when the column names are the same.

A selection of two or more cells shows `n`, `Σ`, `avg`, `min`, and `max` in the status line. On a time value, the status line shows the relative time, such as `3 min ago`. The row window `r` adds the local time. A value without a zone shows `no zone`.

`J` on a console result opens a new result tab with one `<column>.<key>` column for each first-level key of the JSON objects, at most 64. Nothing runs again. `J` on an object column of the new tab adds the keys of the next level, such as `doc.address.city`. A key that is already a column does not come again.

A JSON value opens formatted by default (**Format JSON** in Settings). `f` in its window switches between the formatted and the raw text.

![Value window with a formatted JSON value](images/value-json.png)

### Copy as

![Copy as menu with six formats](images/copy-as.png)

| Format | Rules |
|---|---|
| CSV | Has a header. |
| JSON | |
| Markdown table | Has a header. |
| Markdown with the query | Last in the list. The statement in a ```` ```sql ```` block, then the table. Only for a result with a statement. |
| SQL INSERT | A console result writes `table_name`. Replace it. |
| `IN (...)` list | One column. `NULL` stays out. |

Redis, Kafka, MongoDB, Elasticsearch, Cassandra/ScyllaDB, Prometheus, and Loki offer CSV, JSON, and Markdown only.

## Edit table values

Editing works in SQLite, PostgreSQL, and MySQL InnoDB tables with a primary key.
Views, console results, bit columns, key columns, identities, and generated columns stay protected.
Binary columns (`blob`, `binary`, `bytea`) open the cell editor as hex text, with an optional `0x` prefix and ASCII whitespace ignored. The status shows the byte count or the first invalid position. A **Use text** / **Use hex** button switches the form of the cell. In the value window or row window of a table cell, `F2` opens the same editor. In a binary value window, `f` switches between the hex and text forms.

| You want to | Key |
|---|---|
| Edit the cell | `F2` |
| Set `NULL` | `Ctrl+N` |
| Add a row | `n` |
| Mark a row for delete, or remove the mark | `d` |
| Review the pending changes | `Ctrl+S` or `Ctrl+R` |
| Discard the pending changes | `Ctrl+D` |

1. Press `F2` on a cell. Change the text, and press `F2` again.

   ![Value editor of one cell](images/value-editor.png)

2. SQLN marks each change. `*` marks a changed cell. `+` marks a new row, and `-` a deleted row.

   ![Table with pending changes](images/pending-edits.png)

3. Press `Ctrl+S` to review the SQL.

   ![Review window with the update and delete statements](images/review-changes.png)

   ![Table tab with a new empty row and Apply changes in the button row](images/new-row.png)

4. Press `F2` to apply. All changes run in one transaction.

Rules:

- Nothing reaches the database before you apply.
- A new row with a column that rejects `NULL` and has no default needs a value.
- Copy, export, import, filter, sort, and page changes need you to apply or discard first.
- A conflict or error rolls back and keeps your local values.
- A production connection asks again before apply.

See [Edit table values](../README.md#edit-table-values) for commit failures.

## Analyze loaded rows

These keys use only the loaded rows. They run no new query.

| Key | Command |
|---|---|
| `p` | Profile of the current column |
| `b` | Bar or line chart of two numeric columns |
| `D` | Compare with another result tab of the console. The differences open in a `Diff` result tab |
| `X` | Run the statement of the result on another connection of the same kind, then compare the two grids. The rows of the other connection open in a new tab named after it |
| `V` | Switch between the grid and the chart view of a console result |
| `B` | Open the panel of the chart: type, X, values, series, aggregate, interval, and bar order |
| `t` | Show the next chart type that fits the columns: Line, Bars, Volume |
| `a` | Show all the hidden series of the chart |

![Column profile with counts, minimum, maximum, and a histogram](images/column-profile.png)

![Text bar chart of order totals](images/bar-chart.png)

![Chart view of a console result with one line per order status](images/chart-view.png)

In the chart view:

- `Left` and `Right` move the cursor over the points or the bars. The footer shows the full values at the cursor, and `Ctrl+C` copies them.
- `Up` and `Down` select a series of lines or of grouped bars. `Enter`, or a click on its item in the legend, hides or shows it. The legend marks a hidden series with `·`, and the footer counts the hidden series, as `1 hidden`.
- `V` keeps the hidden series for the next chart of the tab, and a new run of the same statement hides the series with the same names again.
- **Chart numbers** in the settings chooses the separator of the full numbers. The axes keep the `k` and `M` suffixes.

`B` opens the panel at the right of the chart. Each change redraws the chart. `Enter` applies the change, and `Esc` restores the chart from before. Each column shows its type, and a choice that makes no chart shows its reason. Under **Interval**, the panel shows the label of the first interval, as `2026-12-07 (Mon)`.

![The panel of the chart columns at the right of a line chart](images/chart-panel.png)

Two value columns, or a series column, give grouped bars: one bar for each series under each label, with a legend of the series.

![Grouped bars of the paid and shipped totals of each product](images/chart-bars.png)

See [Analyze loaded results](../README.md#analyze-loaded-results) for the rules.

## Export

Press `e` in a grid, or run **Export the result to a file** from the palette.

![Export window](images/export-dialog.png)

| Field | Formats | Default | Rules |
|---|---|---|---|
| Format (left list) | All | CSV | CSV, TSV, JSON, JSON Lines, Markdown, Parquet, XLSX, SQL INSERT. |
| **Rows** | All | Selection, if one exists. Then all rows, if possible. Then loaded rows. | **Selection**, **Loaded rows**, or **All rows**. |
| **File** | All | Name from the tab and the time | Accepts `~` and relative paths. SQLN makes missing folders. `Ctrl+O` browses. |
| **Header** | CSV, TSV, Markdown, XLSX | On | |
| **Delimiter** | CSV | `,` | `,`, `;`, or `\|`. |
| **NULL text** | CSV, TSV, Markdown | Empty | Empty or `NULL`. |
| **UTF-8 BOM** | CSV, TSV | Off | |
| **Table** | SQL INSERT | | Required. |
| **INSERT** | SQL INSERT | One per row | **One per row** or **Grouped**. |
| **Rows per INSERT** | SQL INSERT, grouped | 100 | 1 or more. |

- **All rows** reads the data again. It can see newer data. It has no time limit, and **Stop** cancels.
- In a console, **All rows** needs a plain read, or an open transaction.
- SQLN asks **Replace** or **Cancel** for an existing file.
- After a stop or an error, SQLN asks **Keep** or **Delete** for the partial file. `Esc` keeps it.
- When SQLN cannot give the file its name, for example because another program uses it or created it during the export, the **Export not saved** window keeps the rows and asks **Try again**, **Replace** (only for a file that another program created), or **Delete**. `Esc` tries again.
- A quit waits for the answer of an export question. When a signal or a closed terminal ends SQLN first, the rows go to `<file>.partial` (or `<file>.partial-2`, and so on) beside the destination.
- A close of the tab, or a quit, during the export asks **Cancel** or **Stop and close**.
- Redis and Kafka export loaded rows only, without SQL INSERT.
- Parquet takes the type of each column from the type that the database declares: integers become `Int64` (an unsigned 64-bit integer becomes `Decimal(20,0)`), floats `Float64`, `numeric(p,s)` `Decimal`, booleans `Boolean`, dates `Date32`, and timestamps `Timestamp` in microseconds (UTC for a type with a time zone). Any other column keeps the text of the database, or the bytes of a binary column. A value that its declared type cannot hold, such as `NaN` in a `numeric(10,2)` column or `infinity` in a PostgreSQL timestamp, fails the export, and the message names the column and suggests a `CAST` to text.
- XLSX follows the limits of Excel. A result with more than 1,048,576 rows, header included, or more than 16,384 columns fails, and the message suggests CSV or Parquet. A cell longer than 32,767 characters is cut, and the end message counts the cut cells. A number with more than 15 significant digits, such as a large `bigint`, is written as text, so Excel keeps every digit.

## Transfer

Run the `transfer` command from the palette in a grid to copy its rows into a table of another connection, in one transaction.

- Each source column goes to the target column of the same name. Without an exact match, the one target column with the same name in another case takes it, so `ID` reaches `id`. Two such columns, or two source columns for one target column, refuse the transfer and name them.
- The values follow the target. A boolean such as PostgreSQL `t` or MySQL `1` becomes `TRUE` or `FALSE` for a `boolean`, `tinyint(1)`, or `bit(1)` column, and a timestamp offset such as `+00` becomes `+00:00` for a MySQL `datetime` or `timestamp` column.
- **Mode** is **Insert** or **Upsert**. An upsert updates the row that already holds the key. **Key** names the key columns, separated by commas; empty uses the primary key. Each key column must be among the transferred columns, and its values stay unchanged. `Ctrl+O` in **Key**, or a click on its `...` button, lists the columns of the target table to mark; a click marks a column and the wheel moves. A click selects a field, changes **Target** or **Mode**, or presses a button. Before the run, a key that is neither the primary key nor the columns of one unique index is refused with a message, because `ON CONFLICT` needs such an index and MySQL would match rows by another key. On MySQL any unique key of the row triggers the update, and **Key** decides only which columns stay unchanged.
- MySQL 8.0.19 or later gets the row alias form, `INSERT ... AS sqln_new ON DUPLICATE KEY UPDATE note = sqln_new.note`, because `VALUES()` there is deprecated. An older MySQL, MariaDB, and TiDB keep `VALUES(note)`. The transfer reads the version with the target table. The line under the preview names the form, such as `Upsert by (id): ON CONFLICT DO UPDATE`.

## Import

Press `I` on a table in the explorer or in a table grid.
Import adds rows to the table of the tab, or to a new table. It accepts CSV, TSV, JSON, and JSON Lines. To run a `.sql` file, open it with **Open a SQL file** and choose **Copy and run**.
On PostgreSQL, each batch goes as one `COPY ... FROM STDIN` when **Existing key** is **Fail**. A batch that the server refuses goes row by row as an `INSERT`, so the modes and the log do not change.

### File and Format

Write the path, or press `Ctrl+O`. Press `Tab` to read the file. SQLN detects the format and the delimiter.

| Field | Section | Formats | Rules |
|---|---|---|---|
| **File** | File | All | Required. |
| **Format** | File | All | CSV, TSV, JSON, or JSON Lines. |
| **Encoding** | Format | CSV, TSV | UTF-8 (default) or Windows-1252. |
| **Header** | Format | CSV, TSV | The first line holds the column names. |
| **Delimiter** | Format | CSV | `,`, `;`, or `\|`. |
| **NULL text** | Format | CSV, TSV | Empty or `NULL`. |

A JSON file holds an array of objects. JSON and JSON Lines have no format options.

### Columns

![Import column mapping](images/import-columns.png)

SQLN maps columns by name, or by position without a header.
Choose **ignore** to leave a table column at its default. Map one column or more.

**Destination** chooses **The table of the tab** or **A new table**. A new table needs a file and a name. SQLN reads the types from the first rows of the file (integer, decimal, date, timestamp, or text; a value that does not fit makes the column text) and `Left` and `Right` change the type of a column. The `CREATE TABLE` runs inside the import transaction, except on MySQL, which commits it at once: a failed import keeps the empty table.

### Options

![Import options](images/import-options.png)

| Field | Default | Rules |
|---|---|---|
| **On failure** | All or nothing | See the table below. |
| **Rows per batch** | 100 | 1 or more. |
| **Record (MiB)** | 16 | 1 or more. A larger record ends the import with its line number. |
| **Existing key** | Fail | **Fail**, **Skip the row**, or **Update the row**, for a row whose key is in the table. PostgreSQL, SQLite, DuckDB, and MySQL only. Mark the key columns with `Space` in **Columns**. |
| **Log file** | Name from the source file | **Log errors** only. It holds file rows in plain text. |
| **Error limit** | 1000 | **Log errors** only. 1 or more. |

| **On failure** | On a failed row |
|---|---|
| All or nothing | The first error undoes the whole import. |
| By batch | The first error stops the import. Saved batches stay. |
| Log errors | SQLN logs the row and continues, up to the error limit. |

A MyISAM table cannot undo an import. A production connection asks first.

### Preview

![Import preview with the first rows](images/import-preview.png)

The preview shows the first 50 rows. A row with a problem shows its reason.
Select **Import**. At the end, SQLN shows the inserted rows, the errors, and the log path.
