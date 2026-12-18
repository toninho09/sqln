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

## Table form

`T` on a table or a column row of the explorer opens the form of its table. On a schema or a connection row, it opens the form of a new table, with a **Name** row at the top. The form reads the table in a temporary task of the pool, so the screen does not wait. It is a window over the screen; `Esc` closes it.

```text
╭ Alter table orders ──────────────────────────────────────────────────────────╮
│   Columns                                                                    │
│   Name                  Type               NULL Key Default                  │
│   id                    integer            [ ]  [x]                          │
│   customer_id           integer            [x]  [ ]                          │
│   total                 numeric(10,2)      [x]  [ ]  0                       │
│   Indexes                                                                    │
│   Name                          Unique Columns                               │
│   orders_customer               [ ]    customer_id                           │
│   Foreign keys                                                               │
│   (none: press a to add)                                                     │
│                                                                              │
│   [Write DDL]  [Close]                                                       │
╰──────────────────────────────────────────────────────────────────────────────╯
```

- The cell with the focus has the focus style; a cell in edit shows the cursor. A section without a row shows how to add one.
- `a` adds a row to the section and starts the edit of its first text cell: a column of a table comes at the end, an index gets the name `ix_<table>_<n>`, and a foreign key `fk_<table>_<n>`.
- A foreign key row has the columns **Name**, **Columns**, **Target table**, **Target columns**, and **On delete**. `Space` changes the rule on delete.
- A new column name keeps the first name of the column, so the DDL renames it. The lists of the indexes and of the foreign keys follow the new name.
- **Write DDL** (`Ctrl+S`) checks the form. A problem shows its reason in the line over the buttons, in the color of an error. Without a problem, the DDL opens in a new console of the connection, and nothing runs.
- More rows than the window holds scroll with the focus; the buttons stay at the bottom.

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
 value by time
 value
 1.2┤·····························
 1.0┤        ⡠⠊⠉⠢⡀  ●
 0.6┤·····⡠⠊·······⠈⠢⣀⣀⡠⠤⠒··········
 0.2┤⠤⠤⠒⠉           │
 0.0┼───────────────┼───────────── time
    10:00         10:30         11:00
 ■1 up{job="api"}  ■2 up{job="db"}
 2026-12-07 10:40:00.000Z  ■1 0.82  ■2 2.4
```

The first line is the title: the values, the X column, and the aggregate with its interval. The Y axis has round ticks, with a dotted grid on their rows; the name of the value column is above the axis, and the name of the X column is at the right end of the X axis. The ticks of a time axis are round times. The legend numbers each series, so a terminal without colors still tells them apart. A series takes the metric name with its labels, `up{job="api"}`; a result without a metric names a series by its labels alone, `status="paid"`. The selected series has the reverse style; a hidden series has `·` in place of `■`. The cursor has a `●` on the point of the selected series, and the footer shows the X and the value of each visible series at it. Without a cursor, the footer shows the count of series, the bucket of a log count, and the rows that the chart left out. An area smaller than 24×5 shows a message in place of the chart. An area under 8 rows has no title.

A bar chart has one row per bar: the label, the bar in blocks of 1/8, and the full value. It has no grid, because each row shows its full value. A negative bar goes left of a `│` zero axis. With two value columns or a series column, each label has one row for each series: the label shows on the first row only, and each row has the number and the color of its series, with a legend under the bars.

```text
 sales by region
 north  1 ██████████████▍      12 345.5
        2 ████████▊             7 100
 south  1 ████▌                 3 200
        2     ▐███│            -1 500
 ■1 sales  ■2 costs
```

The full values use the setting **Chart numbers**; the axes keep the `k` and `M` suffixes.

A click on an item of the legend of grouped bars selects its series and hides or shows it: the legend shows `·2 costs`, and the bars of that series leave the chart. `Up` and `Down` select a series of grouped bars, and `Enter` hides or shows it; the cursor stays on its bar. While the chart has no cursor, the footer counts the hidden series, as `1 hidden`. A new run of the same statement hides the series with the same names again, and so does the chart that comes back after `V`. `a` shows all the hidden series, and the status line shows `All series shown`. The SVG export writes the count of the hidden series under its legend.

`t` shows the next chart type that fits the columns: Line, Bars, Volume, in a loop. The status line names the new type, as `Chart type: Bars`.

`B` opens the panel of the chart columns at the right of the chart, 36 columns wide. A results area under 72 columns shows the panel over the right part of the chart. Each change redraws the chart under the panel.

```text
                          ╭ Chart ───────────────────────────╮
                          │   Type      Bars                 │
                          │   X         region · text·2      │
                          │   Values    [x] sales · number   │
                          │             sales, costs         │
                          │   Series    [ ] region · text·2  │
                          │             —                    │
                          │   Aggregate Sum                  │
                          │   Order     Value                │
                          │  [ Apply ]  [ Cancel ]           │
                          ╰──────────────────────────────────╯
```

Each column shows its type from the first rows: time, number, or text with its count of distinct values. A column that does not fit the row has a `✗`. **Values** and **Series** show the column under their pointer, with its mark, and the chosen columns under it. **Interval** shows only with a time X and an aggregate, and the line under it shows the label of the first interval, as `2026-12-07 (Mon)`; **Order** shows only for bars; **Values** and **Aggregate** do not show for a volume. A choice that makes no chart keeps the chart of before and shows the reason in red above the buttons. A short panel leaves out the lines of the chosen columns first, then scrolls with the focus.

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

