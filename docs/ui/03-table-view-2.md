# 3. Table view (part 2)

## Compare tab

`c` on a navigator row, or `Ctrl+W v` in any panel, opens the **Compare** dialog. `Ctrl+W v` uses the row with the focus in the navigator, the table of a table tab, the focus of a diagram, the current schema of a console, or the sides of a compare tab. The source comes from the row, and the target is the next connection with the same schema and table. The first field chooses **Structure** or **Data**: a table row starts with **Data**, and a connection or a schema row starts with **Structure**. An empty table compares the whole schema. A data compare needs a table. The script makes the target equal to the source.

A connection, a schema, and a table field show a list below the field when they get the focus. The text filters the list: each word must be in the name, with no case. A connection or a schema has a search text. A table field filters with its own text, and the table list holds only tables. `Enter` or `Tab` choose the marked name and move to the next field, so a connection leads to its schemas, and a schema to its tables. A click on a row also chooses it. `Esc` closes the list and keeps the value. A table can keep a name that the list does not hold: `Esc`, then `Tab`.

```text
╭─ Compare ────────────────────────────────────────────────────────────╮
│                                                                      │
│   Compare                < Structure >                               │
│ > Source connection      < shop >                                    │
│   Source schema          < public >                                  │
│   Source table                                                       │
│   Target connection      < shop-staging >                            │
│   Target schema          < public >                                  │
│   Target table                                                       │
│   Removals as statements [ ]                                         │
│                                                                      │
│   The script makes the target equal to the source. An empty table    │
│   compares the schema.                                               │
│   [ Compare ]  [ Cancel ]                                            │
╰──────────────────────────────────────────────────────────────────────╯
```

The tab label is `name (compare)`. Opening the same compare again selects the tab and reads both sides again.

```text
│ [console-1] [public (compare)]                                                         │
│ shop · public → shop-staging · public · compare                                        │
│ Change │ Object  │ Table  │ Name  │ Source             │ Target                         │
│ create │ table   │ items  │ items │ 3 columns          │ NULL                           │
│ drop   │ table   │ old    │ old   │ NULL               │ 1 column                       │
│ alter  │ column  │ owners │ name  │ text NOT NULL      │ character varying(5)           │
│ 3 differences                                                                          │
```

- The grid has the search, the copy, the row window, and the export of the other grids. It holds each difference, so **All rows** reads nothing.
- `S` opens the script in a new console of the target and does not run it. `Y` copies it.
- A removal stays a comment unless **Removals as statements** is on.
- Between two dialects, the grid shows the differences of names, `NULL` rules, keys, and indexes, and the row under the grid says `no script: two dialects`.
- **Reload** (`R`) reads both sides again.
- The tab does not come back in the next session.

A data compare has the label `name (data)`. The grid has a `Change` column and the columns of the source table.

```text
│ shop · public.prices → shop-staging · public.prices · data compare                      │
│ Change            │ id │ name     │ price │ note                                       │
│ update name, note │ 2  │ old name │ 3.00  │ x                                          │
│   target          │ 2  │ name     │ 3.00  │ NULL                                       │
│ delete            │ 4  │ gone     │ 9.00  │ NULL                                       │
│ insert            │ 3  │ new      │ 1.00  │ it's                                       │
│ 3 differences                                                                          │
```

- The rows match by the primary key of the source. A table without a primary key, a target without the table, and a target without a column of the source refuse with the reason.
- An update takes two rows: the source row with the names of the changed columns, and the target row under it.
- The script has one statement per row in one transaction. A `DELETE` stays a comment unless **Removals as statements** is on.
- A source table that does not fit in the data budget ends the compare with the reason, and no result.
- The script uses the literals of the target, so a data compare also works between two dialects.

## Copy as

`C` in the grid, or **Copy as** in the palette, opens a list. It copies the selected cells, or the cell of the cursor.

```text
┌ Copy as ───────────────────┐
│ CSV                        │
│ JSON                       │
│ Markdown table             │
│ SQL INSERT                 │
│ IN (...) list              │
└────────────────────────────┘
```

CSV and Markdown have a header. The `IN` list needs cells of one column, and it leaves out `NULL`, with a note. A console result writes `INSERT INTO table_name`, with a note. Redis, Kafka, MongoDB, and Elasticsearch offer only the first three formats.

## Chart view

`V` in a console result shows the chart in place of the grid, and `V` again shows the grid. A Prometheus or Loki range result opens as a chart.

```text
 1 ┤        ⡠⠊⠉⠢⡀
   │     ⡠⠊      ⠈⠢⣀⣀⡠⠤⠒
0.5┤⠤⠤⠒⠉
   │                 │
 0 ┼─────────────────┼─────────────
   10:00         10:30         11:00
 ■1 up{job="api"}  ■2 up{job="db"}
 up{job="api"}  2026-12-07 10:40:00.000Z  0.82
```

The legend numbers each series, so a terminal without colors still tells them apart. A series takes the metric name with its labels, `up{job="api"}`; a result without a metric names a series by its labels alone, `status="paid"`. The selected series has the reverse style; a hidden series has `·` in place of `■`. Without a cursor, the footer shows the count of series, the bucket of a log count, and the rows that the chart left out. A bar chart has one row per bar: the label, the bar, and the value. An area smaller than 24×5 shows a message in place of the chart.

`B` opens a list: the chart type, then the X column, then the value columns and the series columns, with a check mark for each chosen column.

## Export

`e` in the grid, or **Export the result to a file** in the palette, opens the modal. The export covers the active result and generates a file.

```text
╭─ Export ───────┬─────────────────────────────────────────────────────╮
│ > CSV          │   Rows             < All rows >                     │
│   TSV          │   File             sers-2026-10-31-1530.csv [...]  │
│   JSON         │   Header           < On >                           │
│   JSON Lines   │   Delimiter        < , >                            │
│   SQL INSERT   │   NULL text        < Empty >                        │
│                │   UTF-8 BOM        < Off >                          │
│                │                                                     │
│                │   [Export]  [Cancel]                                │
╰────────────────┴─────────────────────────────────────────────────────╯
```

| Range | What it writes |
|---|---|
| **Selection** | The selected rows and columns |
| **Loaded rows** | The rows of the grid |
| **All rows** | All the rows and columns, with a new read. The table uses the applied filter and order |

The modal opens at **Selection**, when it exists. Otherwise, it opens at **All rows**, when available, and last at **Loaded rows**.
**All rows** disappears when the grid already has everything.
In the console, **All rows** needs a plain read and a command in the execution, or an open transaction. In the other cases, the modal explains the reason.
Redis, Valkey, and Kafka offer only the loaded rows, without SQL INSERT.

| Format | Options |
|---|---|
| CSV | Header, delimiter, NULL text, and BOM |
| TSV | Header, NULL text, and BOM |
| JSON and JSON Lines | None |
| SQL INSERT | Table, one per row or grouped, and rows per `INSERT` |

The modal has 72 columns and grows to 140 on a larger screen, with 8 free columns. The height does not change, because it already shows all the fields.
The **File** field accepts `~` and a path relative to the current folder, and creates the missing folders. The extension follows the format until the user edits the path.
An existing file asks for **Replace** or **Cancel**. Without confirmation, an export does not replace a file that appears later.
The `...` button and `Ctrl+O` open the file explorer.

After **Export**, the modal closes, the tab becomes busy, and the hint line shows the written rows. Each tab can have one export, and the modal refuses a destination in use.
**All rows** has no time limit, and **Stop** cancels. The grid keeps the result.
The write uses `<name>.tmp` and renames at the end. After **Stop** or an error, a window offers **Keep** and **Delete**, and `Esc` keeps the file. When the rename fails, the **Export not saved** window offers **Try again**, **Replace** (only when another program created the file during the export), and **Delete**, and `Esc` tries again. Without written rows, the temporary file disappears without a question. A close of the tab during the export asks first, as a running console does.

## Import

`I` in the navigator or in a table grid, or the import action of the palette, opens the modal. The navigator first opens the table. The modal reads the columns of the table first, so the rows of the grid stay.

```text
╭ Import ────────┬──────────────────────────────────────────────────────────╮
│                │   Import to people                                       │
│   File         │   Column                Type              File column    │
│   Format       │   id                    INTEGER           < ID >         │
│ > Columns      │   name                  TEXT              < Name >       │
│   Options      │   age                   INTEGER           < age >        │
│   Preview      │   photo                 BLOB              < ignore >     │
│                │                                                          │
│                │   [Import]  [Cancel]                                     │
╰────────────────┴──────────────────────────────────────────────────────────╯
```

The modal has 78 columns and grows to 140 on a larger screen, with 8 free columns.
The sections are **File**, **Format**, **Columns**, **Options**, and **Preview**.
**File** reads the path when the focus leaves the field. The name of the file and its first line choose the format and the delimiter, and the user can change them.
**Columns** starts with **Destination** (**The table of the tab** or **A new table**, with the name of the new table), then the mapping. With a new table, `Left` and `Right` change the type of a column, and a note says when the database commits the table at once. `Space` marks a column of the key for **Existing key**. The mapping starts by name, or by position in a file without a header. A table column with **ignore** keeps its default.
**Options** starts with **All or nothing** in each dialog, and **Existing key** (**Fail**, **Skip the row**, **Update the row**) comes after the log fields. **Record (MiB)** is the size limit of one record, with 16 as its default. A larger record ends the import with its line. **Log errors** adds the log path, with the `...` button and `Ctrl+O`, and the error limit.
**Preview** shows the first 50 rows with the current choices, and a row with a problem shows its reason.

After **Import**, the modal closes, the tab becomes busy, and the hint line shows the progress. **Stop** ends the import.
At the end, a window shows the inserted rows, the rows with errors, and the path of the log. The tab then reads the table again.
A connection marked as production asks before the import, with the file, the table, and the connection.

## File explorer

The path fields have a `...` button. The button and `Ctrl+O` open this window above the modal:

```text
╭ Choose a file ───────────────────────────────────────────────╮
│ /home/ana/projects/store                                     │
│ >                                                            │
│ Use this folder                                              │
│ ../                                                          │
│ docs/                                                        │
│ src/                                                         │
│ Cargo.toml                                                   │
│ store.db                                                     │
╰──────────────────────────────────────────────────────────────╯
```

The window stays 8 columns narrower than the modal, and the list shows 14 to 35 rows, according to the screen height.
The fields are **File** of Export, **File** and **Log file** of Import, **File** of SQLite, **CA file**, **Client certificate**, and **Client key**.
The window opens in the folder of the field path. Without it, it opens in the closest existing folder, and with an empty field it opens in the current folder.
Folders come first, and the order ignores case. All files appear, except the hidden ones. A filter that starts with `.` shows the hidden ones.
`Enter` on a folder enters it. `Enter` on a file fills the field with the absolute path and closes the window. `Esc` closes the window, and the field does not change.

**Use this folder** appears only in Export, **Log file** of Import, and SQLite, because those fields accept a new file. The row changes the folder and keeps the name of the field. With an empty field, it receives the folder, and the user types the name.
In Export, the extension keeps following the format after **Use this folder**, and stops following after picking a file.
Closing the tab or exiting erases the temporary file.

## Redis or Valkey key

In the navigator, each numbered database shows up to 1,000 keys. `(partial list)` beside the database marks an incomplete list.
`Enter` on a key opens the value in a tab with the label `<key> (key)`.
The tab uses the grid, the pages, and **Load more**, without `WHERE`, `ORDER BY`, **Clear filters**, and sorting.
**Reload** reads the value again.
In the console, each line is one command, as in `redis-cli`. A `#` at the start of the line makes a comment.

## Kafka topic or group

In the navigator, a Kafka connection shows two schemas: `topics` and `groups`. Internal topics, which start with `__`, stay out.
`Enter` on a topic opens a tab with the label `<topic> (topic)`. It shows the last 500 messages, newest first, in one page.
The tab has a `WHERE` field with the Kafka filter, such as `value.status = 'failed'`, without `ORDER BY` and sorting. **Apply filters** reads again with the filter.
`Enter` on a group opens a tab with the label `<group> (group)`. It shows the committed offset, the end offset, and the lag of each partition.
In the console, Kafka accepts multiline `SELECT` statements, separated by semicolons, and native commands, one per line. `SELECT` uses the finite `CONSUME` read. `SELECT … EMIT CHANGES` and `TAIL` show `Live` until **Stop**, as a continuous Redis command. Both forms use the same filters and execution. SELECT completion offers message columns, catalog topics, and clause words. A `value.` or `key.` path offers the fields of the latest registry schema of the topic, with their types. A compared enum field offers its values, and an open `ANY` or `EVERY` item offers the fields of its list. See the [Kafka guide](../KAFKA.md) for start positions, projections, and limits.

## Loki lists

The navigator shows `streams`, `labels`, `rules`, and `alerts`. Enter opens a structure tab.

## Prometheus lists

In the navigator, a Prometheus connection shows four lists side by side: `metrics`, `targets`, `rules`, and `alerts`. A fifth list, `labels`, feeds the autocomplete and stays out of the tree.
`Enter` on an item opens a structure tab. It shows the labels and metadata of a metric, the labels and scrape fields of a target, or the fields of a rule or an alert. There is no rows tab. See the [Prometheus guide](../PROMETHEUS.md) for the items of each list.

