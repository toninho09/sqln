# Consoles and execution

A console is a text editor attached to one connection.
SQLN saves its text automatically.

![Console with a join query and the result grid](images/query-console.png)

## Open, name, and close consoles

| You want to | Do this |
|---|---|
| Open a console | Move to a connection in the explorer and press `n`. |
| Rename the console | Press `Ctrl+W N`. |
| Use another connection | Press `Ctrl+W a`. |
| Choose the database or schema | Press `Ctrl+W d`. |
| Close the tab | Press `Ctrl+W c`. |
| Save now | Press `Ctrl+S`. |

A connection change keeps the text, cursor, and Messages history. It clears the results and the schema choice.
SQLN refuses the change during an execution or an open transaction.

![Question for the new name of the console](images/rename-console.png)

A script without a connection cannot run. Attach it to a connection first.

## Write SQL

The editor has two modes. Conventional mode is the default. Select Vim mode in [Settings](SETTINGS.md#general).
See [Editor keys](../README.md#editor) for both modes.

![Editor in Vim mode, with NORMAL in the status line](images/vim-mode.png)

| Task | Key |
|---|---|
| Open suggestions | `Ctrl+Space` |
| Format the selection or the statement | `Ctrl+W f` |
| Comment or uncomment lines | `Ctrl+W /` |
| Find and replace | `Ctrl+F`, then `Tab` |
| Show the columns of the table under the cursor | `Ctrl+W K` |
| List where the table or column under the cursor is used | `Ctrl+W u` |

![Find and replace bar of the editor](images/editor-find.png)

Formatting changes only line breaks and spaces. One undo reverts it.

![Autocomplete list with the columns of the customers table](images/autocomplete.png)

Suggestions use the catalog of the connection: schemas, tables, views, columns, aliases, keywords, types, and functions (the built-in ones and, on PostgreSQL and MySQL, yours). After `JOIN`, a table that a foreign key relates to the ones in the query comes with its alias and the condition. On PostgreSQL, MySQL, and MariaDB, a column shows its type and the first line of its comment. On SQLite and libSQL, it shows its declared type.

### Syntax warnings

SQLN checks SQL syntax 400 ms after you stop typing. The check runs locally and runs no SQL.
A row below the editor shows the warning. Warnings never block a run.
The parser can be wrong. See [the limits](ui/02-console-view-2.md#local-sql-syntax-warnings).
Use **Show SQL syntax warnings** in the palette to read the full report.

## Run

| Scope | Key | Rule |
|---|---|---|
| Selection or statement at the cursor | `F5`, `Ctrl+W e`, or `Ctrl+Enter` | A selection wins. |
| Whole script | `Shift+F5` or `Ctrl+W s` | Ignores the selection. |
| Smallest subquery at the cursor | Palette: **Run subquery** | Asks first. |
| Stop | `Ctrl+W x` | The database must answer. Stop is not a rollback. |

A row above the editor shows the line range that runs.
Each result tab has the number of its statement, such as `#1`. A new run of that statement replaces only its tab.
A statement error, timeout, or stop ends the rest of the script.

The **Messages** tab shows the commands, the results, the notices, and each added `LIMIT`.
SQLN keeps that history in memory while the console is open.

![Console after a script whose second statement failed](images/run-error.png)

### Order a result

Click a column header to order a result: ascending, descending, then the order of the read. The header shows `↑` or `↓`. A double click counts as one click.
**Header sort** in Settings chooses the order. **Memory** (default) orders the loaded rows and runs no SQL. **Database** runs the query again as `SELECT * FROM (<query>) sqln_sort ORDER BY <column>`, with the same parameters. Only one SQL statement that reads accepts the wrap, and two columns with the same name refuse it.
A grid with columns out of view shows a horizontal bar on its last row. Click its track or drag its thumb to move the columns.

### COPY with the client

On PostgreSQL, `COPY ... TO STDOUT` shows its text in a result with one column, `data`, and one row for each line. The row cap of the connection applies. The `FORMAT binary` option is refused, because the grid shows only text. A connection with **Hide columns** refuses `COPY ... TO STDOUT`, because SQLN cannot apply the hidden columns to the values of the one `data` column. A line that is not valid UTF-8 shows as binary.

`COPY ... FROM STDIN` sends a file of your computer to the table. Run it alone in the console: SQLN asks for the file when you run it, after the checks and the confirmation of the run, and a script that mixes it with other statements is refused. **Stop** ends the transfer, and the server undoes the rows that it received. A read-only connection refuses it before it asks for the file, as it refuses any write. The result gives the number of rows that the server copied.

### Tab badges

| Badge | Without color | State |
|---|---|---|
| `◐ 12.345s` | `\| 12.345s` | Running |
| `✓` | `ok` | Finished |
| `✗` | `ERR` | Error, timeout, or lost connection |
| `■` | `stop` | Stopped |

A run of 10 seconds or more rings the terminal bell. Change **Bell seconds** in Settings.

## Confirmations

SQLN asks before:

- An `UPDATE` or `DELETE` without `WHERE`, also after `EXPLAIN ANALYZE` and the `ANALYZE` of MariaDB, which run the statement, in a `WITH` part, in a MySQL executable comment (`/*! … */`), in the body of a `DO` block, and after `PREPARE … AS` or the MySQL `PREPARE … FROM '…'`. An `EXECUTE` of a prepared statement does not ask. In MongoDB, an `updateMany` or a `deleteMany` with the empty filter `{}`.
- Any change on a connection marked as **Production**.

The focus starts on **Cancel**.

![Confirmation window for a DELETE without WHERE](images/confirm-no-where.png)

These checks help you. They are not a security boundary. Use database permissions and backups.

## Query parameters

Write `:name` in the SQL. A panel opens under the editor.
SQLN sends the values apart from the SQL text, so a value cannot change the query.

```sql
SELECT * FROM orders
WHERE total > :min_total AND status = :status;
```

![Parameters panel with two fields that have no value](images/parameters.png)

| Step | Key |
|---|---|
| Focus the panel | `Ctrl+W P` |
| Next or previous parameter | `Down`, `Up` |
| Next or previous column | `Tab`, `Shift+Tab` |
| Change the type | `Enter` or `Space` on the type |
| Use empty text | `Enter` on the value |
| Switch **Set** and **Unset** | `Enter` or `Space` on the state |
| Return to the editor | `Esc` |

- The types are **Text**, **Number**, **Boolean**, and **NULL**.
- Each parameter of the statements that run needs a value. The focus moves to the first missing one.
- Parameters work in SQLite, DuckDB, PostgreSQL, and MySQL consoles, and in the SQL statements of Elasticsearch.
- Table filters have no parameters.
- Query history keeps the `:name` text, not the values.

## Query history

Press `Ctrl+W H`.

![Query history window with two earlier statements](images/history.png)

- The list shows the statements of the console connection, newest first.
- Each row shows success or failure, the age, and the start of the SQL.
- Type words to filter. `Enter` inserts the statement at the cursor and does not run it.
- History saves statements of saved connections only. It leaves out plans, imports, internal reads, and immediate repeats.
- It leaves out statements that it recognizes as secrets. Other literals can still hold private data.
- Turn it off with **Query history** in Settings. Old entries stay in `history.jsonl`.

### Profile of the statements

With **Query history** on, each statement that succeeded also leaves its time in `profiles.jsonl`, under a fingerprint of its text: lower case, one space between tokens, and `?` in place of each number and string. The file holds no value.

- A run that takes 1.5 times the last run of the same statement, and at least 50 ms more, adds **Slower than the last run** to **Messages**. A run that is faster by the same measure adds **Faster than the last run**.
- A plan (`Ctrl+W Shift+E`) saves its steps. When the steps differ from the last plan of the same statement, **Messages** names the first step that changed, such as `SCAN t -> SEARCH t USING COVERING INDEX t_a (a=?)`.
- The file stays under 2 MiB: the start of the file goes first. A statement with a recognized secret never enters it, and a command of a language without SQL, such as Redis, never enters it: its values are bare words.

## Query plans

![Plan tab with the steps of a SQLite query](images/query-plan.png)

`Ctrl+W E` shows the plan without running the statement. `Ctrl+W A` runs it and shows real time and rows. The **Hint** column marks `hot`, `seq scan`, and `estimate off` nodes.
See [Query plans](../README.md#query-plans) for the support of each database.

## Transactions

| Task | Key |
|---|---|
| Switch autocommit and manual mode | `Ctrl+W m` |
| Commit | `Ctrl+W C` |
| Roll back | `Ctrl+W R` |

![Console in manual mode with an open transaction](images/manual-transaction.png)

**Commit and roll back act at once, without a question.**
Closing a console with an open transaction asks you to commit, roll back, or cancel.
The status line shows the age of an open transaction after 1 minute. It uses the error color after 5 minutes.
See [Transactions and execution](../README.md#transactions-and-execution) for the pool and row limits.

### Keep the session between runs

Each run takes a session from the pool and returns it cleaned, so a `SET`, a `USE`, or a temporary table does not reach the next run. The `pinSession` command of the palette keeps the session of the console on screen open between runs; run it again to release it. **Pin sessions** in [Settings](SETTINGS.md) pins each console when it receives a connection. That preference keeps one place of the pool free for table tabs and other work: a console beyond that runs on the pool, and its first run says so. A pinned session holds a place of the pool, and **Disconnect** releases it.

When a console that is not pinned, holds no transaction, and has no startup SQL runs a session `SET`, a `USE`, or `CREATE TEMP TABLE`, the status bar says once that the session does not stay between runs. The **Startup SQL** of a [connection](CONNECTIONS.md) runs the same statements on each session.

## Repeat a run

Run **Auto-refresh** from the palette. Choose Off, 1s, 2s, 5s, 10s, 30s, or 60s. **Cancel** and `Esc` keep the current choice.
![Auto-refresh window with its interval choices](images/auto-refresh.png)

It repeats only reads. It turns off after a failure, a connection change, or in manual mode.

## Saved consoles and SQL files

- A saved console autosaves 500 ms after the last edit.
- SQLN does not overwrite a script that another program changed. It reports the conflict.
- **Open a SQL file as a console** (palette, or `--script <file>`) does not run the file.
  SQLN asks whether to open a **copy** of the text, or a **link** to the file.
  A linked console writes the file on each `Ctrl+S`. It has no autosave, and it closes with SQLN.

## AI help

AI completion is optional and off by default. See [AI completion](AI_COMPLETION.md).
With a configured provider, `Ctrl+W M` explains the last error, and `Ctrl+W T` explains the plan on screen.
To let a local assistant use SQLN, see [Local MCP assistant](MCP.md).
