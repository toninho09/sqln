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
| Show the structure | `i` |
| Search the loaded rows | `Ctrl+F` (`/` in Vim mode) |

![Table tab with a WHERE filter applied](images/table-filter.png)

Use a unique `ORDER BY` for stable pages. Without it, pages can repeat or skip rows.

### Structure

`i` opens the structure tab: columns, indexes, foreign keys, and, on PostgreSQL and MySQL, statistics.

![Structure tab with the columns of the orders table](images/table-structure.png)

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

![Row window with one column per line](images/row-view.png)

### Copy as

![Copy as menu with five formats](images/copy-as.png)

| Format | Rules |
|---|---|
| CSV | Has a header. |
| JSON | |
| Markdown table | Has a header. |
| SQL INSERT | A console result writes `table_name`. Replace it. |
| `IN (...)` list | One column. `NULL` stays out. |

Redis, Kafka, MongoDB, and Elasticsearch offer CSV, JSON, and Markdown only.

## Edit table values

Editing works in SQLite, PostgreSQL, and MySQL InnoDB tables with a primary key.
Views, console results, binary values, key columns, identities, and generated columns stay protected.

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
| `D` | Compare with another result tab of the console |
| `V` | Switch between the grid and the chart view of a console result |
| `B` | Choose the type and the columns of the chart view |

![Column profile with counts, minimum, maximum, and a histogram](images/column-profile.png)

![Text bar chart of order totals](images/bar-chart.png)

See [Analyze loaded results](../README.md#analyze-loaded-results) for the rules.

## Export

Press `e` in a grid, or run **Export the result to a file** from the palette.

![Export window](images/export-dialog.png)

| Field | Formats | Default | Rules |
|---|---|---|---|
| Format (left list) | All | CSV | CSV, TSV, JSON, JSON Lines, SQL INSERT. |
| **Rows** | All | Selection, if one exists. Then all rows, if possible. Then loaded rows. | **Selection**, **Loaded rows**, or **All rows**. |
| **File** | All | Name from the tab and the time | Accepts `~` and relative paths. SQLN makes missing folders. `Ctrl+O` browses. |
| **Header** | CSV, TSV | On | |
| **Delimiter** | CSV | `,` | `,`, `;`, or `\|`. |
| **NULL text** | CSV, TSV | Empty | Empty or `NULL`. |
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

## Import

Press `I` on a table in the explorer or in a table grid.
Import only adds rows to an existing table. It accepts CSV, TSV, JSON, and JSON Lines.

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

### Options

![Import options](images/import-options.png)

| Field | Default | Rules |
|---|---|---|
| **On failure** | All or nothing | See the table below. |
| **Rows per batch** | 100 | 1 or more. |
| **Record (MiB)** | 16 | 1 or more. A larger record ends the import with its line number. |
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
