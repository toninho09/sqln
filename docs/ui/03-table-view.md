# 3. Table view

Double click on a table opens a tab in the same strip of the consoles.
Opening the same table again selects that tab, without duplicating.

```text
┌─ Connections ──────┬─ console-1 ─ [users (table)] ──────────────────────────────────────┐
│ app (local)        │ app_db.public.users                                                │
│   public           │ WHERE    [active = true                                          ] │
│     users          │ ORDER BY [                                                       ] │
│     orders         │ [✓ Apply filters]  [✕ Clear filters]  [↓ Load more]  [■ Stop]            │
│ app (global)       ├─────┬──────────┬───────────────────────────────────────────────────│
│ warehouse          │ id  │ name     │ active                                            │
│                    │ 101 │ Ana      │ true                                              │
│                    │ 102 │ Bruno    │ true                                              │
│                    │ ...                                                                │
│                    │ 200 rows loaded          [◀ Previous]  Page 2 of 2+  [▶ Next]      │
│                    │ No ORDER BY: rows can repeat or be missing between pages.          │
├────────────────────┴────────────────────────────────────────────────────────────────────┤
│ App (local) · Grid data: 1/256 MiB                                                     │
└────────────────────────────────────────────────────────────────────────────────────────┘
```

The example shows a filter that the user already applied.
Keep filters and sorting only while that tab stays open.
Closing the tab discards those values; reopening starts without filters or sorting.
A table tab of the last session comes back without rows, without a filter, and without sorting.
The first selection of the tab loads the rows. A tab that already starts on screen shows `Enter loads the rows.` and waits for `Enter` or **Apply filters**, so the opening does not connect or ask for a password.
A new table does not receive automatic sorting, not even by primary key.

Bar rules:

- Typing does not run queries.
- Refuse a filter with another statement.
- `Ctrl+W x` stops a table query in progress.
- `Tab` accepts an autocomplete suggestion. The **Autocomplete** option changes that key to `Enter` or to both.
- `Enter` applies the fields unless **Autocomplete** uses `enter` or `both`. Then it accepts a suggestion first.
- `[Apply filters]` has the same effect as `Enter`.
- `[Clear filters]` clears the fields and applies the query without a filter or sorting.
- With pending cell edits, the bar adds **Apply changes**, **Review**, and **Discard**. A narrow bar hides the last buttons; the keys still work.
- In the database mode of **Header sort**, a click on the header applies sorting at once, keeping the `WHERE` already applied.
- Do not apply a `WHERE` draft as an effect of the header click.
- Invalid filter or sorting leave the grid empty, with the error and the fields available for correction.

Current implementation, from top to bottom: title, `WHERE` field, `ORDER BY` field, buttons
**Apply filters**, **Clear filters**, the pending-edit buttons, **Load more**, and **Stop**, grid, summary, and one warning line.
The title appears only with 30 lines or more. The pool and data use stays in the status bar.
The tab label is `name (table)` or `name (view)`.
The strip mixes consoles, tables, diagrams, and compares in opening order.
Closing the last console with another tab open selects a remaining tab, without creating an empty console.
The summary shows the loaded rows and the state.
The `F` key follows a foreign key of the row of the cursor. With one key, it goes there at once. With more keys, a list opens:

```text
┌ Follow a key ──────────────┐
│ → customers (id)           │
│ ← items (order_id)         │
│ ← payments (order_id)      │
└────────────────────────────┘
```

`→` marks a key that leaves the table, and `←` marks a key of another table that reads the row. The keys of the column of the cursor come first, and a key with `NULL` in the row stays out.
The choice opens the tab of the other table with a filter such as `"customer_id" = 1`. An open tab of that table gets the focus and the new filter, keeps its `ORDER BY`, and reads the first page. A busy tab refuses.
The keys of a table arrive with its columns. When they are not in memory, `F` reads them first and then acts.
The `+` key keeps the rows with the value of the cell of the cursor, and `-` leaves them out. The `WHERE` field gets the condition, and the table reads at once:

```text
WHERE    [(active = true) AND "name" <> 'Ana'                                    ]
```

A `NULL` cell gives `IS NULL` or `IS NOT NULL`. A `WHERE` field with a line comment, an open quote, or a semicolon refuses the action, with the reason.
The `c` key counts the rows of the applied filter, and the summary starts to show `100 of 12,345 rows loaded`. The key only acts when more rows exist to load.
The count uses the deadline, Stop, the pool queue, and the password of a page, and does not change the grid. **Apply filters** and **Clear filters** clear the total, and sorting keeps the total.
The warning line shows the risk of the unstable order, or the message of the last query.
The error of a first page takes the grid area.
A click on the header sorts in ascending order, then descending, and then removes the order.
With **Header sort** set to **Memory** (default), the click orders the loaded rows, runs no SQL, and does not change the `ORDER BY` field. The rows of **Load more** take their place in the order. When more pages exist, the tab tells that the order applies to the loaded rows. With **Database**, the click reads the first page again with `ORDER BY`. A Kafka topic, a MongoDB collection, and an Elasticsearch index have no order of a click, so they always order the loaded rows.
The header of the sorted column shows `↑` or `↓`. The sorted column is 2 cells wider for the arrow. In a column that the user made narrow, the arrow stays and the name is cut.

Scrolling and navigation walk the already loaded data.
More rows need **Load more** or **Next**.
With more than one page, the line under the grid shows **Previous**, `Page 2 of 3+`, and **Next**. The `+` says that the table may have more rows.
Each page is a slice of the accumulated rows, and the button puts the first row of the page at the top of the grid.
**Next** shows an already loaded page without a query. If the page did not come yet, **Next** loads the page and then shows it.
**Previous** never queries the database. The page number follows the cursor.
The line prioritizes the load state. Without space, the buttons use the short form `◀ 2/3+ ▶`, and the `more rows available` note leaves first. A long state takes the buttons off the line, and `[` and `]` keep working.
Loading a page makes a new query, without keeping a read open between pages.
**Load more** keeps the current cursor and scroll.
**Load more** may wait for a free connection.
Without a unique sort, rows can repeat or go missing between pages.
Show that warning when no sorting is applied.
The global cap of 256 MiB can suspend new loads, without erasing the existing rows.
If a value goes above the limit, report the reason without representing it as null, empty, or truncated content without a warning.
The copy follows the TSV format confirmed in section 10 of the plan, without headers.

## Grid editing

Only keyed, writable SQL table tabs offer cell editing.
`F2` opens a modal value editor; `Enter` still opens the read-only value window.
Valid JSON objects and arrays use the theme colors for keys, strings, numbers, booleans, and `null`.
The editor updates these colors after an edit. Color detection reads up to 1 MiB and does not change text.
The JSON status shows validity or the error line, column, and reason. Values above 1 MiB show a skipped-check label.
The check does not add a save restriction; the existing column validation still applies.
**Format JSON** uses the configured `formatSql` shortcut, `Ctrl+W f` by default, or its button.
Formatting changes only whitespace, keeps key order and number digits, and creates one undo step.
Formatting does not keep or save the value. A refusal keeps the text and shows the next action.
The modal uses the selected keyboard mode. Global navigation and run shortcuts do not reach the application.
`Tab` walks the editor and the Keep value, Set NULL, Cancel, and Format JSON buttons.
The hint row shows the selected character count. The console status shows the same count when space permits.
`Esc` closes an editor search before it closes the cell editor.
`F2` or `Ctrl+S` keeps the value locally. In Vim insert mode, `Esc` first enters normal mode.
Changed cells show a `*`, a different style, and underline. The summary names pending rows and cells.

`Ctrl+S` or `Ctrl+R` opens a read-only, scrollable review of old values, new values, and SQL.
The review has Apply and Cancel buttons. `F2` or `Ctrl+S` applies; production asks for confirmation.
Errors keep local values visible. Conflicts require discard and reload before a new edit.
A commit without a confirmed response shows Commit result unknown and blocks submission.
Discard does not claim to undo a commit.

Tab switches preserve edits. Page changes, reload, filters, sorting, copy, export, and import require resolution.
Closing a dirty tab or exiting offers Apply, Discard, and Cancel.
An active edit operation blocks immediate close.
After a confirmed commit, the first page reloads with applied fields; draft text stays unchanged.
Cursor and selection return by primary key when their rows remain on that page.
All modal controls fit an 80 × 24 terminal and support the mouse.

## Structure tab

`i` on a navigator row, or in the grid of a table, opens the structure tab.
The tab label is `name (structure)`. Opening the same structure again selects the tab.
The table tab and the structure tab stay open together.

```text
│ [console-1] [users (table)] [users (structure)]                                        │
│ app · users · structure                                                                │
│ [✓ Reload]  [↓ Load more]  [■ Stop]                                                    │
│ ─ Columns ─ Indexes ─ Foreign keys ─ Statistics ─────────────────────────────────────  │
│ name    type     nullable  default  key                                                │
│ id      integer  no                 PK                                                 │
│ email   text     no                                                                    │
│ active  boolean  yes       true                                                        │
```

| Navigator row | Content |
|---|---|
| Table, view, or column | Four sections: columns, indexes, foreign keys, and statistics |
| Schema | All the columns of the schema, without sections |
| Connection | All the columns of the schemas the navigator shows, without sections |

| Grid | Columns |
|---|---|
| Table columns | `name`, `type`, `nullable`, `default`, `key` |
| Indexes | `name`, `columns`, `unique` |
| Foreign keys | `name`, `columns`, `references`, `on_update`, `on_delete` |
| Statistics | `name`, `value`, one metric per row |
| Schema or connection | `schema`, `relation`, `name`, `type`, `nullable`, `default` |

- The title of a connection shows `all schemas` in the place of the name.
- The tab has no `WHERE` and `ORDER BY` fields. A click on the header, or `s`, orders the loaded rows in each mode of **Header sort**.
- `[` and `]`, or a click on the section name, switch the section. The switch rereads the grid.
- On a schema or a connection, `[` and `]` change the page.
- **Reload** rereads the grid. DDL does not update the tab on its own.
- The statistics section exists on PostgreSQL and MySQL. PostgreSQL shows sizes from
  `pg_size_pretty`, estimates from the catalog, and scan counts and dates from
  `pg_stat_user_tables`. MySQL shows the estimates and sizes of `information_schema.TABLES`.
  The count of rows is an estimate, not a `COUNT`: the section runs no count query.
  SQLite, libSQL, DuckDB, Databricks, and ClickHouse connections show no statistics section.
  ClickHouse shows only the columns section.
- The grid uses the pagination, the budget, the search, the copy, and the export of the table tab.
- The export has no target table, as in a console.
- The tab does not come back in the next session.
- Redis, Valkey, and Kafka have no structure. `i` shows the reason in the status bar.

## Diagram tab

`d` on a navigator row, or `Ctrl+W D` in any panel, opens the ER diagram tab. `Ctrl+W D` uses the row with the focus in the navigator, the table of a table tab, or the current schema of a console. The tab label is `name (diagram)`. Opening the same diagram again selects the tab.

```text
│ [console-1] [main (diagram)]                                                           │
│ shop.db · main · diagram                                                               │
│┌ customers ───────┐           ┌ orders ────────────────┐                               │
││ ◆ id     INTEGER │◀──────┐   │ ◆ id           INTEGER │◀─┐                            │
││   name   TEXT    │       └───┤ ◇ customer_id  INTEGER │  │    ┌ order_items ────────┐ │
│└──────────────────┘           │   total        NUMERIC │  └────┤ ◆ order_id  INTEGER │ │
│                               └────────────────────────┘       └─────────────────────┘ │
│┌ employees ────────────┐                                                               │
││ ◆ id          INTEGER │◀─┐                                                            │
││ ◇ manager_id  INTEGER ├──┘                                                            │
│└───────────────────────┘                                                               │
│ 4 tables · 3 keys                                                                      │
```

| Navigator row | Content |
|---|---|
| Schema | All the tables of the schema |
| Table or column | The table, and the tables that its foreign keys join, one step away |
| Connection | The tables of the current schema |

- A box has the table name on its top border and one row per column: the key mark, the name, and the type. `◆` marks the primary key and `◇` marks a foreign key. Without color, the marks are `PK` and `FK`.
- A line joins the row of the foreign key column to the row of the column that it reads. The arrow stands at the table that the key reads.
- The parent of a key stands on the left of its child. A cycle turns one key to the other side. A key to the same table makes a loop on the right border.
- The tables without keys stand in rows under the others.
- A table of another schema is a box with `schema.table` only, in a dim style.
- The selected box has the color of the focus, and so do its lines.
- Views, and the partitions of a PostgreSQL table, stay out.
- The row under the picture shows the count of tables and keys, `keys only` or `names only`, the search (`/text (2/3)`), and `partial` when a limit stopped the read.
- `+` and `-` step through three levels of detail: names, keys, and all columns.
- `/` opens a search of table and column names. A box that matches shows `[name]` in its title, and a stub shows `[schema.table]`. `Enter` keeps the matches, `n` and `N` step through them, and `Esc` closes the search.
- `e` opens a prompt for the name of a new SVG file. A file that exists is never overwritten.
- **Reload** (`R`) reads the diagram again. DDL does not update the tab on its own.
- The tab does not come back in the next session.
- Redis, Valkey, and Kafka have no diagram. `d` shows the reason in the status bar.

