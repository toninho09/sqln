# Decisions — Interface

<!-- Agents: newest first. List the headings with scripts/doc-section.sh --toc docs/decisions/interface.md, then read one: scripts/doc-section.sh docs/decisions/interface.md 'heading'. -->

Part of the [decision record](../DECISIONS.md). The rules at the top of that file apply here.

## Where used and the column window — 2026-12-18

The owner asked to see what uses a table or a column before a change, and to see the columns of a table without leaving the editor. The plan approved the sources, the keys, and the window.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Where used key | `whereUsed` (`Ctrl+W u`, global) acts on the name under the cursor of the editor, or on a table, view, or column row of the explorer. | A key of the explorer only | Both places name tables. |
| Sources | The views, routines, and triggers of the database; the keys of other tables from the catalog; the saved consoles of the connection; the snippets. | The database only | A rename breaks the saved texts too. |
| Database query | PostgreSQL: views through `pg_depend` and `pg_rewrite` (with the column number for a column), routines by a text match of `prosrc` (a trigger function is a routine). MySQL and MariaDB: a text match of `VIEW_DEFINITION`, `ROUTINE_DEFINITION`, and `ACTION_STATEMENT`. SQLite: a text match of `sqlite_schema.sql`. Other databases: keys and files only. A text match shows `(text match)`. | A text match of all | The PostgreSQL dependencies are exact for views. |
| Files | A whole word, case ignored. A column counts only when the text names its table too. A console over 256 KiB is skipped. | A part of a word | `orders` must not find `orders_old`. |
| Window | One list that fills while the sources answer, with rows such as `view public.v_orders`, `routine public.total_of (text match)`, `fk public.items(order_id) → orders(id)`, `console reports.sql:12`, and `snippet top-orders`. Without a row it closes with "No view, routine, key, console, or snippet uses {name}." | A wait for all the sources | The first rows show at once. |
| Enter | A view, a routine, or a trigger opens its DDL; a key opens the table tab; a console opens at the line; a snippet opens in a new console. | Run the object | Nothing runs from the window. |
| Column window | `peekObject` (`Ctrl+W K`) shows the columns of the table under the cursor in a read-only window: name, type, `PK`, `FK → target`, and the first line of the comment. A column puts the cursor on its line. Missing columns are read first. Arrows, `j`, and `k` scroll, `Enter` opens the table tab, and `Esc` closes. | A tab | A look at the columns must keep the editor. |

## Read-only key of auto-refresh — 2026-12-18

A table on a read-only connection could not read its primary key, so the changed cells compared by position. The owner approved reading the key on a read-only table too.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Read-only table | `read_refresh_key` allows a read-only table (not a view) and reads the primary key metadata | Match by position only | A new first row moves every position |
| Permission | Only `Job::Inspect` with the refresh flag passes the read-only refusal of edit jobs; every other edit job still refuses | Allow all metadata jobs | Edits stay refused |

## Table form protections — 2026-12-18

The review found that complex indexes blocked the form, a rename to a removed column made invalid DDL, and a SQLite rebuild lost checks, triggers, or generated columns. The owner approved protecting complex indexes and refusing unsafe SQLite changes.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Complex indexes | An index with an expression, a method other than btree, a WHERE clause, opclass, prefix, sort order, or collation stays read-only; edit and flag keys refuse with the reason, `d` still drops it, and the base definition is reused when untouched | Recreate the index from its columns | Recreating loses attributes |
| Removed names | A column cannot take the original name of a column removed in the same form | Rename before the drop | The database refuses the duplicate name |
| CHECK constraints | Removing a column named by a CHECK on MySQL or PostgreSQL is refused | Drop the check | The check is not an edited part of the form |
| SQLite refusal | A rebuild or column drop that would lose a CHECK, COLLATE, trigger, or generated column is refused with the reason before the console opens | Comment-only warning | The DDL must not lose objects silently |
| Read | Each dialect reads one table with filtered queries (`compare_table_sql`) | Read the whole schema | A large schema waits and keeps memory |

## Table form — 2026-12-17

Partly replaced by [Table form protections — 2026-12-18](#table-form-protections--2026-12-18).

The owner asked for a form that changes the columns, the primary key, the indexes, and the foreign keys of a table, or makes a new table. The form writes the DDL in a new console and runs nothing.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Window | A modal window over the screen, like the transfer form | A new tab | A tab needs a new kind in each tab list, close, visit, and draw path; the form is short work that ends in a console |
| Open | `T` in the explorer, the row menu "Table form", and the palette; a table or a column row changes its table; a schema or a connection row makes a new table | Two commands "Alter table" and "New table" | One key; the row tells which form |
| Schema of a new table | The schema of the row; for a connection, its saved schema, else the schema of the session, else `main` for SQLite; else a refusal with the reason | Ask for the schema in the form | The explorer already shows the schemas |
| Sources | PostgreSQL, MySQL, MariaDB, and SQLite, the dialects of the schema compare; another source and a view get a refusal with the reason | Each SQL source | The form reuses the model and the DDL writer of the schema compare |
| Read | The read of the schema compare in a temporary task of the pool, like "Show DDL" | A read on the interface thread | The interface never waits for the database |
| Parts | Columns (name, type, NULL, key, default), indexes (name, unique, columns), foreign keys (name, columns, target table, target columns, on delete) | Checks, triggers, and comments | The owner asked for these parts; the other constraints of the table stay as they are |
| SQLite key name | A SQLite foreign key shows `(no name)`; its name cell refuses an edit with the reason, and a refusal names the key by its place (`Foreign key 2`) | The number that SQLite reads (`0`, `1`) | SQLite keeps no name for a foreign key; the number only matches the keys of the read |
| Rename | Each column keeps its first name; a new name gives `ALTER TABLE … RENAME COLUMN` before the other changes, and the indexes and foreign keys of the form follow the new name | A drop and an add | A drop loses the data of the column |
| Order | `Alt+Up` and `Alt+Down` move a column of a new table; a table that exists refuses with the reason | A rebuild to move a column | The database adds a column at the end; a rebuild for an order is a large change |
| DDL | `compare::schema::diff` of the changed model and the read model, then `compare::ddl::alter_script`; SQLite gets the rebuild of the schema compare when `ALTER TABLE` cannot do the change | A second DDL writer | One writer for the schema compare and the form |
| Write | `Ctrl+S` or "Write DDL" checks the form, explains the first problem, and opens the script in a new console of the connection; nothing runs | Run the script from the form | The user reads the DDL first; the run protection of the console applies |
| Close | `Esc` closes; with changes, the first `Esc` shows that a second `Esc` discards them | A confirmation window | A short way back, with a clear warning |
| Mouse | A click on a cell moves the focus; a second click or a click on a button works as `Enter` | Keys only | The interface supports the mouse |

## Demo database — 2026-12-17

The owner asked for a way to try SQLN without a database: `sqln --demo` opens a SQLite shop database and a guide console with commented steps.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Command | `sqln --demo`, alone or with `--project`; a target, `--connection`, `--script`, or `--execute` is refused with the reason | A palette command | A first try starts from the shell, before any connection exists |
| File | `demo.db` in the global folder, created from an embedded script when it does not exist; an existing file stays | A new file at each start | The changes of the user stay; a deleted file comes back at the next `--demo` |
| Data | Customers, products, orders, and order items with foreign keys; 2000 orders over 12 months from fixed formulas | Random data | The same rows at each creation, and enough months for charts and grouped bars |
| Creation | The SQLite driver crate writes a temporary file, then renames it; a build without SQLite refuses | rusqlite in the application crate | Driver types stay in their driver crate; a failure leaves no half file |
| Connection | A session target named `demo`; nothing goes to `config.json` | A saved connection | A demo must not change the saved work of the user |
| Guide | The first console gets the guide text; nothing runs. The keys come from the key map of the user | Fixed key names | A custom key map and the Vim mode show the keys that work |

## Back and forward through tabs — 2026-12-17

The owner asked to go back to the tab before a jump, such as a foreign key jump with `F`, and forward again. The first and last column keys of the grid move to make room.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Keys | `Alt+Left` goes back and `Alt+Right` goes forward, region Global, in both modes. Palette commands **Go back to the previous tab** and **Go forward to the next tab of the history**, and the `Ctrl+W` prefix keys `o` and `i` | A new prefix key only | User choice. Browsers use the same keys |
| Grid columns | `Home` and `End` go to the first and the last column; Vim mode keeps `0` and `$` | `Alt+Left`/`Alt+Right` on the grid | User choice: the arrows with `Alt` go to the history |
| Editor | `Alt+Left` and `Alt+Right` stay word moves in the conventional editor | History in the editor | A word move is a frequent edit key |
| Record | After each event, a change of the tab on screen puts the old tab on the back list and clears the forward list. Each list keeps at most 50 tabs, by their place in the order of opening | A record only on `F` | Each change of tab is a step that the user can want to undo |
| Closed tabs | A move skips a closed tab. An empty list shows "No tab to go back to." or "No tab to go forward to." | Remove the tab from the lists on close | A skip needs no work on each close |
| Place in a tab | Each tab keeps its cursor and scroll, so a back after `F` shows the source row | A saved cursor in the lists | The tab already keeps its view |

## Changed cells after an auto-refresh — 2026-12-17

Partly replaced by [Read-only key of auto-refresh — 2026-12-18](#read-only-key-of-auto-refresh--2026-12-18).

The owner asked to see what an auto-refresh changed. The row key is the primary key when the tab knows it, else the row position.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Marks | A changed cell gets the diff style: hint style, underline, and `*`. A new row gets `+` in place of its number. The summary line adds "3 rows changed, 1 new, 2 gone"; a zero count leaves its part out | A color only | The marks show without colors |
| Row key | A table tab reads the primary key in the background when the auto-refresh turns on, with the query of a cell edit. Until it arrives, and for a console result, row N compares with row N. A key that repeats keeps its first row | Position only | User choice. A new first row moves all rows, and the key still finds them |
| Memory | Before the old rows leave, the tab keeps one hash for each cell (at most 200 000 cells). The old rows return to the budget before the new rows arrive | Keep the old table | Two copies of a large result double its memory |
| Limit | Rows after the limit get no mark. A row that the hashes do not hold is new only when the hashes hold every old row; the gone count needs both results inside the limit | Marks on all rows | The compare runs on the interface thread at the start and at the end of the refresh, so it stays short |
| Life | Only an auto-refresh makes marks. A manual run, a sort, an edit, or new rows change the table generation and hide the marks; the next auto-refresh replaces them | Marks until a key | The marks belong to one version of the rows |
| Columns | When the columns change, the refresh makes no marks | Compare by column name | The cells of other columns do not match |

## Ranked filter of lists — 2026-12-17

The owner asked for a fuzzy match and an order by relevance in the palette and the global search. Before, a row matched when its text held each word, in the order of the items.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Match | Each word must match. Per word, the best of: the whole text, the whole first part, a prefix, a whole part, the start of a part, any place, then the letters of the word in order (`usrem` finds `user_email`). A part starts after a character that is not a letter or a digit | Only the words that a text holds | User choice: fuzzy match with ranking |
| Letters in order | Only a filter of one word, and at most 2 characters of spread per letter | Letters in order for each word | Letters in order of short words match almost any long text |
| Order | The score orders the rows, a lower score first. Equal scores keep the order of the items. An empty filter keeps the order of the items | A sort by name | The item order already groups the rows; a stable order keeps it |
| Global search slices | Each new slice of rows merges into the shown rows by score, and the cursor stays on the same row | Order only at the end | The cursor must not jump while the files load |
| Cost | Lowercase texts once per item; the match of ASCII text needs no allocation | A fuzzy library | The match is short code and needs no new dependency |

## Explorer list counts and Kafka prefixes — 2026-12-17

Completes "Explorer long lists and long names" below.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Count of a cut list | The row above a cut list (schema, prefix folder, group) shows `(50 of 5000)`: the items that show and all the items of the list. A list that shows all its items keeps its old note, such as `(12)`. A partial schema keeps `(partial list)` | A count in the row of more items only | User choice (suggestion 3). The size of the list shows at its start |
| Kafka prefixes | Topics with the same text up to the first `.` go in a folder `orders. (60)` when 10 or more topics have it, as the Prometheus folders. `Features::prefix_folders` gives the schema and the character that ends a prefix | `_` or `-` as the end of a prefix | User choice (suggestion 4). `.` separates the parts of a topic name by convention |

## Explorer long lists and long names — 2026-12-17

Partly replaced by "Explorer list counts and Kafka prefixes — 2026-12-17".

A large catalog, such as a Kafka cluster with 5 000 topics, does not fill the whole tree, and a long name shows its cut.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Long list | The relations of a schema, the metrics of a prefix folder, and the objects of a group show their first 50 items, then a row `… 4950 more` | A fixed limit of the catalog; a page of the list | User choice (step 50, all connections). One list stays short, and the other items stay one key away |
| Row of more items | `Enter`, `Right`, or a click on the row shows the next 50 items; the cursor stays on the place of the row, so it is on the first new item | Showing all the items | A step keeps the tree short after each key |
| Count of shown items | Not saved. It resets when the schema, the folder, or the group closes, and when the catalog reloads | A count in `config.json` | KISS: the count is a view of the moment |
| Filter | `/` still searches the whole catalog, also the items that are not shown. Its result lists use the same step of 50. `Esc` on a hidden item opens its list up to the step that holds it | Searching only the shown items | User choice. The filter finds any item |
| Cut name | A name that does not fit ends with `…`; the note after it (`(12)`, `(loading)`, `(view)`) and the engine mark always show | Cutting at the right edge | The cut shows, and the note keeps its meaning |
| Full name | When the cursor row shows a cut name or a short name, the status line shows `EXPLORER  <full name>` in place of the connection, the schema, and the state; the right part stays when it fits | A tooltip; a wider panel | User choice. The status line is always on the screen |
| Loki streams | The tree writes each stream without the `label="value"` pairs that all the streams of the list share. A stream of only shared pairs, or a list of one stream, keeps its full name | The full selector | Streams that start with the same labels looked the same |
| Prometheus prefixes | Metrics with the same text up to the first `_` go in a folder `http_ (12)` when 10 or more metrics have it; the other metrics follow the folders. The filter shows no folders | A folder for each prefix | User choice. A folder of two metrics adds a level without a gain |

## Command entries by mouse — 2026-12-16

Every command is reachable with the mouse, through the palette or through the menu of a panel.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Menu button | `[Menu]` stands before `[Quit]` at the right end of the tab row, also on the home screen, and opens the palette as `Ctrl+P` | A menu bar; a clickable status line | User choice (option B). One button reaches every command, and the text button works without colors and Nerd Fonts |
| Right button | It places the cursor as the left button (tree row, grid cell, editor, diagram box), without a drag or a double click, then opens the commands of the focused panel in a list | Only `Ctrl+W Space` | The mouse alone reaches the commands of the place under the pointer |
| Editor selection | A right click inside the selection keeps it; outside it, the cursor moves there | Moving the cursor always | "Copy", "Run selection" and "Format" act on the selected text |
| Menu rows | The commands of `context_commands`, also those without a key, with the key when one runs it. A running task puts `Stop` first in any panel. The editor lists its SQL commands first (run, script, plan, format, comment) | Only the commands with a key, as `Ctrl+W Space` | The mouse needs no key |
| Bars of a panel | The buttons of a console open the commands of its editor and keep the cursor; the WHERE and ORDER BY fields, the buttons, the sections and the pager of a table open the commands of the table and keep the cursor of the grid | The palette | The bar acts on that panel |
| Parameters | A right click on the parameters selects the row under the pointer and opens their commands: Stop while running, Run statement, Run script, and Collapse or expand. A left click on the name of a parameter selects its row and keeps the field in focus; the status line shows `PARAMETERS` | The palette | The panel has its own commands, and the text of its fields stays |
| Outside a panel | The tab row, the explorer filter and a panel without commands open the palette | Doing nothing | Each right click leads to commands |
| Stale command | The choice checks the panel and the availability again; a command that no longer applies shows a refusal and does nothing | Running it anyway | The state can change while the list is open |
| Modals | A right click in a modal does nothing; a click outside a modal does not close it, except in the lists below | Closing on an outside click | The typed text of a form stays |
| Menu of the right button | The menu opens at the pointer, below and to the right, or above and to the left at the edge of the screen; it is as wide as its longest command, each key stands at the right edge in the hint style, and past 16 rows it scrolls with a scrollbar | A centered list with the key after the label | A menu next to the click reads as the menu of that place, and aligned keys read at a glance |
| Command lists | A left or right click outside the menu of the right button, another list of choices, the command palette, the query history, the statement runs, or the help closes it, as `Esc`; a click on its border keeps it | A close button | These lists hold no typed value, so the mouse needs a way out without the keyboard |
| Double click | On a connection it opens the console, as `Enter`; on a grid cell it opens the value window (`GridOpenValue`), as `Enter`. The header and the row number keep their single click | Editing the cell | `Enter` is the meaning users know; the edit stays in the menu and on `F2` |
| List filters | A click on the filter of the palette, history, statement runs, file browser and help puts the cursor under the pointer, by display width | Focus only | The same rule as the fields of a form |
| Theme list | The wheel on the list of themes in the settings moves the selection, as `Up` and `Down` | Scrolling without selecting | The list shows the selected row in its middle |

## Chart SVG and diagram scale — 2026-12-15

The chart view exports SVG and the diagram SVG gains a scale.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Chart export | `e` (`GridExport`) with the chart on screen opens the SVG save prompt and writes the visible series, bars, axes, and legend | Exporting the hidden grid instead | The user sees the chart and expects its picture |
| Shared prompt | The diagram and chart use `DiagramSave` with an image kind, a path, and an `Up`/`Down` scale from 1 to 8 | A second dialog | The path, overwrite refusal, and messages stay the same |
| Scale | The scale multiplies the SVG width and height while the view box keeps the logical coordinates | Multiplying every coordinate | Vector scaling keeps the layout and the file smaller |
| PNG | Remains out of scope, requiring a rasterizer dependency | Adding a new dependency | The 2026-12-13 decision keeps SVG only |
| Empty chart | Reading, failed, or empty charts refuse with a reason and write no file | Writing an empty picture | The user would not see that the chart had no data |
| Bars | Each bar starts at the zero line, clamped to the edge of the range when zero is outside it | Growing the bar from the bottom axis | A negative value below zero must read against zero |
| Legend | Each name stops at 24 columns with an ellipsis, and the entries that do not fit give their place to a `+N` count | Drawing names past the right edge | The legend stays inside the picture and still shows that more series exist |
The decisions of this area are in 3 files, newest first: part 1 · [part 2](interface-2.md) · [part 3](interface-3.md).

## Global search — 2026-12-13

Partly replaced by [Ranked filter of lists — 2026-12-17](#ranked-filter-of-lists--2026-12-17), [Snippet library — 2026-12-17](files-and-persistence.md#snippet-library--2026-12-17).

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Window | **Search every connection** (`Ctrl+W G`) reuses the palette window with other rows. The palette keeps its list | Fill the palette with all these rows | The palette lists commands first. A thousand columns would bury them |
| Rows | Tables, views, columns, and objects of the catalogs in memory; saved consoles by name and text; history of all connections | Search the DDL text; load the catalogs of closed connections | The DDL needs a read of the database. A search opens no connection |
| Narrowing | The words `@table`, `@column`, `@object`, `@console`, and `@history` in the filter | A mode key | The words are text, so the state is visible and the filter needs no new key |
| Cost | The file reads run in a blocking task and arrive in slices of 100. A console above 256 KiB matches by name. The history reads 2000 statements. Memory rows are capped at 50,000 columns | Read on the interface thread | The interface never waits for a file or a database. A late slice of an older search is dropped |
| Open | A history row opens a new console with the text and runs nothing | Run the statement | Restoring text never runs SQL |

## ER diagram zoom, search, and SVG — 2026-12-13

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Zoom | Three levels of detail: names, keys, and all columns, on `+` and `-`. `K` toggles keys and all | A scale of the picture | The layout counts terminal cells, so a scale has no meaning |
| Search | `/` matches table and column names without case. The matches show their name in brackets, and `n` and `N` step through them | Highlight by color only | A state needs a text label |
| Export | SVG only, written by `e` to a new file. A file that exists is refused with the reason | PNG; overwrite after a question | User choice: no new dependency. A save never overwrites a file silently |

## Interface answers of the project review — 2026-12-03

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Data compare key | The target needs the primary key of the source, with the same columns in any order. Another key refuses with the reason. This applies decision 5 of "Database compare" | Compare with the other key | User choice. An `UPDATE` or a `DELETE` could change more than one target row |
| Auto-refresh dialog | **Cancel** is the first option and keeps the current choice, so `Esc` changes nothing. Off and the intervals follow | Off first | User choice. The first option of a dialog changes nothing |
| Incomplete export | **Keep** is the first option, so `Esc` keeps the partial file. **Delete** follows | **Delete** first | User choice. The first option of a dialog changes nothing on the disk |
| Close of a table tab during an export | The close asks with the question of a running console: **Cancel** or **Stop and close**. This applies "Close during the export" of the export decisions | Close without a question | User choice |
| `Space` in a list | A list of marks marks with `Space`. A list with one choice, such as the name list of the compare dialog, keeps `Space` as text of the filter | One key for both | User choice. The texts of the decisions now agree |

## The palette goes to tables and consoles — 2026-12-02

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Items | Each relation of the catalogs in memory, also Redis keys, topics, collections, and indices, and each saved console | Load the catalog of each connection | User choice: the palette connects nothing |
| Consoles without a connection | Not in the list | Show them | They cannot open without a choice of connection |
| Label | The kind, `schema.name`, and the connection, as `Table: public.users — prod` | Name only | Equal names stay apart |

## Auto-refresh and transactions — 2026-11-28

A review found that the repetitions of a console in manual mode run in one transaction. This entry completes "Auto-refresh of the tab on screen".

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Manual mode or an open transaction | The console refuses to arm, with the reason. When it starts later, the next repetition turns the refresh off, with the reason | Repeat in the open transaction | User choice. The snapshot of the first read can hide new data, and the open transaction can keep locks |

## Groups in the help sidebar — 2026-11-27

The user asked to put the items of the `F1` sidebar in groups, to find the topics more easily.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Groups | **Getting started**: Connect, Run SQL, Tables, Scripts. **Features**: Query, Data, Schema, Kafka. **AI**: AI, MCP. **Keys**: All keys and the key groups | Three groups in the old order; two groups | User choice |
| Order | **Kafka** moves after **Schema**. The numbers of the titles follow the new order, 1 to 10 | Keep the old numbers | A title number shows the place of the topic |
| Heading | An uppercase row in the hint style, one column after the border. The uppercase text is the label without colors | A divider line with the name | User choice |
| Behavior | A heading is not a page. `Tab`, `Shift+Tab`, a click, and the palette skip it. When the sidebar scrolls up to the first page of a group, the heading shows too | A heading that the cursor can select | A heading opens no content |
| Model | Each guide topic has a `group` field. A heading shows where the group changes. The key pages always have the **Keys** heading | A separate list of groups | A new topic needs only its group |
| Scripts text | The sentence "The docs folder explains Kafka, AI, and MCP" goes away | Keep it | The guide now has these topics. The sentence made **Help: Scripts** come before **Help: Kafka** for `help kafka` |

## More guide topics — 2026-11-27

The user asked for tutorials in `F1` that teach how to use the application.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Form | More topics in the guide of `F1`, with the same parts: title, text, steps with the effective key, and examples | An interactive tutorial that waits for each step | User choice. A topic is data, with no new `Action` and no new shortcut |
| Topics | **Query**: parameters, plans, format, diagnostics, find, and history. **Data**: export, import, grid edits, load more, count, auto-refresh, and `--execute`. **Schema**: structure, DDL, ER diagram, compare, foreign keys, sessions, and locks. **AI**: suggestions, AI completion, and AI explanations. **MCP**: client setup, `request_access`, the access levels, the agent commands, and the fields of **Settings > MCP** with their keys and defaults | Keep AI out, as the decision of 2026-11-13 did | User choice |
| Place | In the groups of the sidebar. See [Groups in the help sidebar](#groups-in-the-help-sidebar--2026-11-27). `F1` still opens on the first topic | After **Scripts**, with the numbers 6 to 10 | The first version. The groups replaced it on the same day |
| Visibility | Always shown, on each connection | Hide a topic when the connection does not have the feature | The same rule as the Kafka topic |

## Settings in the palette — 2026-11-27

The user asked to type a setting in `Ctrl+P`, such as `pool limit`, and open that field in its section.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Scope | The fields of the current connection form and the fields of the Settings dialog | Only the connection | User choice |
| Row | **Connection: <field> = <value> — <connection>** and **Setting: <field> = <value> — <section>**, after the commands and before the help pages. A secret field and the provider key show no value | No value | User choice |
| Current connection | The explorer row while the explorer has the focus, else the connection of the open tab. A connection without a saved definition has no rows | The connection of the console only | The same rule as the sessions and the locks |
| Connected connection | The restricted form opens. When it does not show the field, the focus goes to **Disconnect**, with the note "Disconnect to change <field>." | A question that disconnects; only the visible fields | User choice |
| Model | A palette row holds a field. No new `Action` and no new shortcut | One `Action` per field | The rule of the help pages. A new field needs no new command |
| Settings rows | The palette reads the files as the Settings dialog does. A configuration that the dialog cannot open gives no setting rows | Show rows that fail | The dialog gives the reason when the user opens it |

## Help pages in the palette — 2026-11-27

The user asked to find help from `Ctrl+P`. For example, the words of a Kafka statement find the help page that explains it.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Pages | The palette lists each page of the help as **Help: <page>**: the guide topics, **All keys**, and each key group, after the commands | Only the guide topics | User choice |
| Search | The filter of a help row reads the full text of the page: title, text, steps, and examples, or the keys of a group | Only the name and the title | User choice. `emit changes` finds **Help: Kafka** |
| Model | A palette row holds a command or a help page. The guide stays data, with no new `Action` and no new shortcut | One `Action` per topic | User choice. A new topic needs no new command |
| Open | A help row opens `F1` on its page. The rows show only when the help is available | A separate window | The help keeps its keys, filter, and copy |

## Connection order and folders — 2026-11-16

The user asked to change the order of the connections in the explorer and to group them in folders, in the most friendly way. The user chose the points below.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Folder model | Each connection has an optional `folder` name. A folder exists while it holds a connection. One level only | A `folders` list with empty folders; nested folders | User choice. Less code and fewer rules |
| Scopes | The global connections come first, then the project connections. Each folder belongs to one scope. A name in both scopes shows `(global)` or `(local)`, as connection names do. A move never crosses the scope, and the refusal says why | Folders that join both scopes; free order across scopes | A global item and a project item cannot change places, because each file keeps its own list |
| Storage | The order is the order of `connections` in `config.json`, and `folder` is a field of the entry. `version` stays 1. An earlier SQLN refuses a file with `folder` | `workspace.json` | User choice. The project file shares the order with the team. Same rule as `consumerGroup` |
| Keys | `navigatorMoveUp` and `navigatorMoveDown`: `Alt+Up` and `Alt+Down` in both maps, and also `K` and `J` in the Vim mode. `navigatorMoveToFolder`: `m` | `K` and `J` in both maps | User choice |
| Neighbors | A move swaps the item with the item above or below it at the same level: in its folder, or at the top level of its scope. A folder moves as one block. At an edge, the move refuses and names `m` and the mouse | A move that enters or leaves a folder | A predictable step. `m` and the mouse change the folder |
| Folder list | `m` lists **+ New folder**, **No folder** (for a connection in a folder), and the other folders of the scope. A connection that enters a folder goes to its end. **No folder** puts it after its folder | Free text only | One list for all cases |
| Mouse | A drag starts on a connection or folder row and begins when the pointer leaves that row, so a click and a double click stay as before. The target row shows `>`, and the status line says what the release does or why it refuses. A folder row takes a connection at its end. The row of its own folder takes a connection out of the folder, at the place of the folder, so a connection can leave a folder when the scope has no loose connection. The empty area below the last row takes the item to the end of its scope, at the top level: a connection leaves its folder, and a folder moves with its connections. While the pointer is there, the first empty row shows `> End of global` or `> End of project`. When the tree fills the panel, no empty area stays, and the row of the folder takes a connection out. Another row gives the item its place: above it when the item moves up, below it when the item moves down. A connection takes the folder of a connection row, and a folder takes the place of the top-level item of the row | Release always above the row | The last place stays reachable |
| Folder row | `e` renames the folder. A name that another folder of the scope uses joins the two folders. `Delete` removes the folder after a question, and its connections stay at its place without a folder. Other connection commands refuse with a reason | Rename refuses a used name | User choice for `e` and `Delete`. A join is the result that the name asks for |
| Open state | A folder starts open. The closed folders go to `closedFolders` of `workspace.json`, with the layout | Session only | User choice |
| Form | **Folder** in the General section, after **Name**, also for a connected connection. An empty field gives no folder | No form field | A connection can get a folder when it is created |
| Filter | The filtered tree shows no folder row and refuses a move with a reason | Folder rows in the filtered tree | The filter lists only the matches |

## Tab close and modal order — 2026-11-14

The user asked for simpler code to add tabs, windows, and grid commands. The change found two rules that the code applied in different ways, and the user chose one rule for each.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Close of the tab on screen | A table, diagram, or compare tab that closes on screen gives the screen to the tab at the same place of the tab row, whatever its kind. With an empty row, the explorer takes the focus | A closed table gives the screen to another table first | User choice. One rule for all tabs that are not consoles |
| Order of the windows | One order decides which window gets the keys, the mouse, the paste, and the hint, and which window is drawn on top: the question dialog, the password, the script conflicts, the palette, the history, the name, the file browser, the settings, the export, the cell edit, the import, the compare, the picker, the help, the text window, and the connection form | Different orders for keys, mouse, paste, and drawing | User choice. The window on top always gets the input. The conflicts question, which opens at any time, is on top of a form |

## Side of the explorer — 2026-11-10

The user asks to choose the side of the explorer and approves the points below.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. Place of the choice | **Explorer side** field in `Settings > Appearance`, after **Default theme**: Left (default) or Right. It goes to `explorerSide` of `preferences`, with the global and project scopes | A command that swaps the side, saved in `workspace.json`; both | User choice |
| 2. Focus keys | They follow the screen. With the explorer on the right, `Ctrl+W l` goes to the explorer and `Ctrl+W h` leaves it | `Ctrl+W h` always goes to the explorer | User choice |

| Implementation point | Decision | Rejected | Reason |
|---|---|---|---|
| Text of the focus keys | "Go to the left panel" and "Go to the right panel" | Text that changes with the side | The help, the palette, and the shortcuts read one static text per command |
| Home screen and hints | The path to the explorer uses the focus key of its side, such as `Ctrl+W l a` | Always `Ctrl+W h` | The shown key must act |
| Divider | A drag of the divider changes the width on both sides; the console keeps its minimum width | — | Same rule as the left side |
| Change | The save of Settings moves the explorer at once | A restart | Same rule as the other preferences |

## Themes with colored bases — 2026-11-08

The user asked for themes with different base colors, to distinguish environments at a glance.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| List | Add Everforest (green dark), Kanagawa (ink blue), Night Owl (navy), Rose Pine Dawn (warm light), Everforest Light (green light), and Ember (red dark) | More neutral dark themes | The tinted bases separate development, staging, and production at a glance |
| Production mark | `ember` uses a red-tinted base | A setting that colors only the status line | The base is visible on every screen, including the grid and the dialogs |
| Contrast | Adjust some original tones to keep 4.5 on body text and 3.0 on marks and labels | Keep the original tones | Bright fills and tinted bases need their own text colors |
| Definition | Each theme remains a `Scheme` constant and a `ThemeName` variant, with a reserved id | Environment-specific settings | The existing per-connection theme already selects a palette |

## More built-in themes — 2026-11-08

The user asked for more themes inspired by popular developer palettes, including high-contrast choices.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| List | Add Dracula, One Dark, Monokai, Solarized Dark, Solarized Light, GitHub Dark, Rose Pine, High Contrast, and High Contrast Light after Nord | Only dark themes; only one high-contrast theme | The palettes cover different tastes, and the two high-contrast themes serve accessibility on dark and light terminals |
| Definition | Each theme is a `Scheme` constant and a `ThemeName` variant, and its id stays reserved | Ship them as custom theme files | Built-in themes do not depend on files or scopes |
| Contrast | Some original tones change to pass 4.5 on body text and 3.0 on marks and labels | Keep every original tone | Some official tones fail the minimum contrast, as the first themes already did |
| Order | Append the names after Nord | Reorder the existing list | Saved values stay valid, and the settings keep their current choices in place |

## Auto-refresh of the tab on screen — 2026-11-06

Partly replaced by [Changed cells after an auto-refresh — 2026-12-17](#changed-cells-after-an-auto-refresh--2026-12-17).

The user asks for a repetition of the current view at a fixed interval.

| # | Point | Approved rule | Rejected | Reason |
|---|---|---|---|---|
| 1 | Target | One command acts on the tab on screen: a console repeats its last run, and a table tab reads its page again with the same filter and order | Every tab at once | The user watches one place; background work needs a queue |
| 2 | Entry | The palette (`Ctrl+P`) and the grid page of `Ctrl+W Space` list `autoRefresh`, with no default shortcut | A fixed key | The feature is occasional |
| 3 | Interval | A dialog offers Off, 1s, 2s, 5s, 10s, 30s, and 60s | A free field | Seven covers the use; a field needs validation |
| 4 | Console repetition | The exact statements of the last run repeat, captured when the run starts. Editing the editor changes nothing until a new run; parameters use the current values | Run the text of the editor | The repetition must be predictable |
| 5 | Reads only | A console with a last run that is not all plain reads — or, on Redis, not all known reads — refuses to arm. The repetition never opens the run question | Ask at each repetition | A question every second stops the work |
| 6 | Table repetition | The tab reads the page of the cursor again, and the grid holds that page again | Reload every loaded page | The memory budget follows the page |
| 7 | Skip | A busy tab, an open modal or dialog, a blocked configuration, pending grid edits, or an unknown transaction skips the moment in silence; the interval stays armed | Stop on the first skip | The condition can pass one second later |
| 8 | Failure | An execution that does not complete turns the refresh off with a status note | Retry | A failing read every second hides the error |
| 9 | State | The status line of a console and the summary of a table show `auto Ns`. The state lives for the session; no configuration or workspace file changes | Persist the interval | The feature is a watch, not a setting |
| 10 | History | A repetition writes no line in `history.jsonl`; the Messages history keeps its budgeted records | Record every repetition | The file would grow without value |

## Autocomplete fields in Settings — 2026-11-06

The user asks to remove the autocomplete modal and to move its fields into the Settings dialog, on one page.
This entry suspends the dialog flow of the inline review entry and of "AI settings in two sections": the Autocomplete section of the sidebar holds the fields directly.

| # | Point | Approved decision | Rejected | Reason |
|---|---|---|---|---|
| 1 | Place | All autocomplete fields live in the Settings dialog, in the Autocomplete section, on one page, without the Provider, Credentials, and Limits pages | Keep the modal | User request; one dialog for all settings |
| 2 | Scope | The Scope choice of Settings selects the scope of the autocomplete fields, as for the other fields | A scope row inside the section | One scope model for the whole dialog |
| 3 | Apply | The button ends. A save of Settings writes the provider and the key; a failed vault write offers retry or a session key before the save continues | Keep Apply | Settings already has Save and Cancel with their protections |
| 4 | Key at save | The save writes a typed key to the system vault first, then the file. The key never goes into `config.json` | Write the key at each edit | The vault write is the point of no return of a save, as the file write is |
| 5 | Untouched scopes | A save of a scope without an AI block and without an edit writes no block | Always write the fields | The file keeps only what the user set, as the other optional keys do |
| 6 | Test | A **Test** row keeps the `/models` connection check; a success goes to the status bar, a failure to the note of the dialog | Remove the test | The check helps before a save |

## Command discovery and width-dependent hints — 2026-11-04

The user approved a complete functional command palette, panel command pages, and a one-line hint row with width-dependent content.
The user chose `Ctrl+W Space` for the panel page and option A for explorer scope.

- `Action` remains the command catalog. Discovery paths share command availability and use the effective shortcuts.
- `Ctrl+W Space` lists the bound commands of the current panel. Existing prefix shortcuts keep their meaning.
- `Ctrl+W Tab` remains the explicit path to explorer row commands from another panel.
- The palette offers explorer row actions only with explorer focus. Add connection and scripts without a connection remain global.
- The palette includes functional editor and grid actions, including actions without shortcuts. Basic movements stay in help.
- The normal hint row reserves the palette shortcut, then fits whole commands by context priority. Wider screens show more commands.
- Stop and transaction actions take priority. A failed transaction offers rollback, not commit.
- The order is fixed, not based on usage history. The hint row does not rotate and does not add a second row.
- Existing confirmations and database execution rules stay unchanged.

## Objects, DDL, and key navigation — 2026-11-04

The user compared SQLN with DataGrip and chose three gaps: more objects in the explorer, the DDL of an object, and the navigation by foreign key from a cell. The user chose points 1 to 4 and approved points 5 to 27 with the plan.

New fact: the DDL of an object needs text that SQLN writes when the server has no function for it. The structure tab rejected a DDL text (Structure tab — 2026-10-31, point 2), and that rule of the structure tab stays. The compare already writes DDL from the catalog.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. Objects | Routines (functions and procedures), sequences, triggers, and types (enum and domain) | Routines, sequences, and triggers only | User choice |
| 2. DDL output | A new console of the connection, as `S` of the compare | Insert at the cursor of the console of the connection, as `g`; a read-only window | User choice |
| 3. Table and sequence of PostgreSQL | SQLN writes the text with the DDL writer of the compare. A comment at the top says so | Refuse with the reason | User choice. PostgreSQL has no `SHOW CREATE` |
| 4. Key direction | Both: the row that the key reads, and the rows of other tables that read this row | Only the row that the key reads | User choice |
| 5. Tree | One group per kind under the schema, after the tables and views: `Routines (n)`, `Sequences (n)`, `Triggers (n)`, `Types (n)`. An empty group does not appear. Tables and views stay where they are | Rows without groups; groups for all kinds, also for tables (DataGrip) | The current navigation does not change. Many functions do not hide the tables |
| 6. Read | The objects come with the read of the catalog, in one more query per database. `r` reads them again | A read when a group opens | The tree filter finds them. One read, with a small cost |
| 7. Extension objects (PostgreSQL) | Not shown (`pg_depend.deptype = 'e'`) | Show them | PostGIS puts hundreds of functions in `public`, and they hide the functions of the user |
| 8. Aggregate and window functions (PostgreSQL) | Not shown (`prokind` `a` and `w`). Internal triggers are not shown either | Show them | `pg_get_functiondef` refuses an aggregate |
| 9. Label | A routine shows `name(arguments)` on PostgreSQL (`pg_get_function_identity_arguments`) and `name` on MySQL. A trigger shows `name (table)`. Each overload has its own row | The name only | Two overloads need two rows and two DDL texts |
| 10. Tree filter | `/` also finds objects by name, under their schema and group | Tables only | The user looks for a function by name |
| 11. Keys on an object | `Enter` opens the DDL. `g` lists only **DDL**. `y` copies the name without the arguments. `i`, `d`, `c`, and `I` have no effect, and the hint row hides them. On a group, `Enter` and `Right` open it | An own key for the DDL | The keys that the user knows |
| 12. DDL of a table and a view | A last entry **DDL** in the `g` list. No new key | An own key `G` | `g generate` is already in the hint row and on the `Ctrl+W Tab` page |
| 13. Content of a table DDL | The table, its keys, and its indexes. Triggers stay separate objects | Include the triggers | The rule of `SHOW CREATE TABLE` of MySQL |
| 14. Header | `-- <kind> <schema>.<name> · <connection>`. A text that SQLN writes also gets `-- SQLN wrote this text from the catalog. The text of the server can differ.` Each statement ends with `;` | No header | The user knows where the text comes from |
| 15. DDL console | A new console of the connection, with the schema of the object, as `open_compare_script`. Nothing runs | — | Point 2. The run protection acts when the user runs the console |
| 16. Read path | A temporary task of the pool, with the password gate, the SQL time limit, and the **Messages** record. On PostgreSQL, `search_path` holds only the schema, as in the compare. The task closes at the end. An error goes to the status line and opens no console | A new `Session` method | The rows arrive as grid rows, so the model of the compare serves. The text stays in a pure module that tests can check |
| 17. MySQL without the privilege | `SHOW CREATE` gives a `NULL` text: the status line says "The server did not give the text. Check the privileges of the user." | An empty console | The reason is clear |
| 18. Key navigation: place | Only the table tab of a table. Not a console result, a structure, a view, or Redis | Also a console result | The simple protocol of PostgreSQL does not give the table of a column |
| 19. Key navigation: key and discovery | `F` in the grid of a table tab, in both modes. `Ctrl+W F` on the first page of the menu, in the table panel. `F follow` in the hint row. Palette and `F1` | Only `F1` and the palette | Lesson of 2026-11-03: the user looks for a new command in `Ctrl+W` and in the hint row |
| 20. Key navigation: choice | A list with each key of the row: `→ customers (id)` for a key that leaves the table, and `← orders (customer_id)` for a key that reaches it. The keys of the column of the cursor come first. With one key, SQLN goes there at once. A key with `NULL` in the row stays out. Without a key, the status line gives the reason | Always the list | Fewer keys in the common case |
| 21. Key navigation: target tab | The tab of the target table. An open tab gets the focus, its `WHERE` gets the new filter, its `ORDER BY` stays, and it reads the first page. A busy tab refuses with the current message | Always a new tab | The rule "A table that is open only gets the focus" |
| 22. Key navigation: filter text | `"column" = literal`, with `AND` for a key with several columns, and the literals of the dialect | A hidden filter | The user sees and edits the filter |
| 23. Key navigation: keys that reach a table | Read with the columns of the table, in one more query. A failure only turns off this use. They stay in `Relation::referencing`, with the shape of `foreign_keys` | A read at the press of `F` | The same path and event as the keys that leave |
| 24. Key navigation: keys not read yet | `F` asks for the columns and acts when they arrive, as a template that waits | Ask the user to press the key again | One key is enough |
| 25. Restart | Nothing new to save. The DDL console is a normal console | — | No new tab kind |
| 26. Delivery | Three parts in order: the tree, the DDL, and the key navigation. Each part with tests and documents | One part | The DDL uses the objects of the tree. The key navigation does not depend on the others |
| 27. Out of scope | Completion of user functions; DDL from a table tab or a structure tab; a return from a navigation; indexes in the tree (the structure tab lists them) | — | Not necessary now |

Implementation decisions:

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Model | `Schema::objects` holds `Object` rows of an `ObjectKind`, with `Group` for the tree. `relations` does not change | Objects as relations of a new kind | Completion, the table tab, and the filter of the tables read `relations` only |
| Label | `Object::label` is `name(arguments)` for a routine with arguments, and `name (table)` for a trigger. A routine without arguments shows its name only | Always `name()` | MySQL gives no arguments, so the two databases look the same |
| Arguments of PostgreSQL | `pg_get_function_identity_arguments`, which keeps the names of the arguments, such as `x integer` | Types only | The DDL query finds the routine by the same text |
| Read path | A task of the pool for the DDL only, with `Use::Definition`, and the events go to `on_definition_event` before the tabs | A new `Session` method | The rows arrive as grid rows, so `compare::schema::build` and `ddl::create_text` serve the table of PostgreSQL |
| Table of PostgreSQL | `compare::sql::postgres_table_sql` filters the three queries of the compare by the table. `compare_sql` gives the same queries as before | Read the whole schema | A large schema reads only one table |
| Column of `SHOW CREATE` | A fixed place: the second for a table and a view, the third for a routine and a trigger | Find the column by its name | The grid rows have no column names. MySQL 8.4 and MariaDB give the same places |
| Console | `open_text_console` serves the DDL and the script of the compare. The text goes into the editor of the new console | The paste path of the application | A dialog that opens during the read does not receive the text |
| `F` without keys | A view, a structure, a sessions tab, and a table whose keys are known to be absent refuse with a reason. The hint row hides `follow` there | Hide the key only | The user knows why nothing happens |
| SQLite key without target columns | Both directions read the primary key of the target, as the diagram does. The `JOIN` suggestions also get these keys | Leave the key out | `REFERENCES customers` is a common form of SQLite |
| Grouping of keys | `group_foreign_keys` joins the pairs of one name and one table | One name only | Two tables can have keys with the same name that reach one table |
| Shared literal | `value_literal` moved from `compare::data` to `sql::literal` | A copy | The compare and the key navigation write the same literals |
| `Ctrl+W F` | In the **Connection** group of the first page, with the label `Follow a key` | A new group | The group already holds the diagram and the compare of the tab |

### Known limitations of the objects, the DDL, and the key navigation

- The DDL of a PostgreSQL table that SQLN writes has the limits of the compare: no partitions, inheritance, comments, grants, owner, storage options, policies, or triggers. The names of its schema have no schema, so the new console has that schema.
- A sequence of an identity column of PostgreSQL gets its `CREATE SEQUENCE` text without the identity. Only the `OWNED BY` of a `serial` column enters the text.
- MySQL gives the DDL of a routine or a trigger only with the privilege to see it. MariaDB sequences do not appear.
- The objects of a schema hidden by the list of visible schemas do not appear, as its tables do not.
- Key navigation acts only in a table tab. A console result does not tell the table of a column.
- A table whose catalog SQLN does not hold, such as a table of a hidden schema, has no keys to follow.
- The filter of a key compares text. A value that the database writes in another form, such as a float with many digits, can give no row.

## Quit button in the tab row — 2026-11-04

The user asked for a button that quits SQLN, at the right end of the tab row.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. Look | The text `Quit` in the style of the console buttons: `[Quit]` without color | Only `×`; the power symbol `⏻` | User choice. `×` already closes each tab, and Monaco can show `⏻` as an empty box |
| 2. Click | The same as `Ctrl+W q`: it quits at once, and it asks only for a running statement or an open transaction | Always ask | User choice. The scripts save, and the tabs reopen at the next start |

Implementation decisions:

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Place | One free column after the button and one before it. The tabs use the rest of the row, so the active tab still scrolls into view | The button over the last tab | A tab never hides the button |
| Home screen | The button stays | Hide it without a tab | The tab row is always on screen |

## Lists with a search in the compare dialog — 2026-11-03

The user asked for a dialog that fills step by step: a connection shows its schemas, and a schema shows its tables, with a search. The user chose point 5 and approved the other points as recommended.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. Form | A list below the field, filtered while the user writes, as in the filter of a table tab | A separate window with a filter, as the palette | User choice |
| 2. Fields | Connection, schema, and table, with the same list | Only schema and table; only table | User choice |
| 3. Open | The list opens when the field gets the focus. It shows all names and marks the current one. `Enter` chooses and moves to the next field, so a connection leads to its schemas and a schema to its tables | Only when the user writes or presses `Ctrl+Space` | User choice |
| 4. `Left`/`Right` on a connection or a schema | They change the choice, as before. `Space` and the Vim keys `h`, `j`, `k`, `l` write in the search | A plain text field | User choice. A connection list keeps its old keys |
| 5. Accept | `Enter` or `Tab` choose the marked name in the three fields. `Esc` closes the list and keeps the value. A table keeps a free text: `Esc`, then `Tab` | `Enter` and `Tab` on a connection or a schema, and `suggestionKeys` on a table | User choice |
| 6. Table list | Only tables | Tables and views | The dialog refuses a view |
| 7. New schema with a table text | The text stays | Clear it; keep it only when the new schema has the table | User choice |
| 8. Search | Each word in any part of the name, with no case, as in the palette | Only the start of the name | User choice |
| 9. Mouse | A click on a row of the list chooses it | Only the keyboard | User choice |

Implementation decisions:

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Mark | The name equal to the text, or, without a text, the current choice. A text without an equal name marks the first name. An empty table marks nothing | Always the first name | `Tab` on an empty table keeps the whole schema, and on an empty target keeps the source table |
| Click on a field with a list | Opens its list | Change the choice, as on **Kind** | The list shows the choices |
| Empty list | A field without a name to show acts as a field without a list: `Up`/`Down` move the focus, and `Esc` closes the dialog | `Esc` closes an empty list first | An empty list is not on the screen |
| Drawing | `draw_anchored_list` draws the list of the dialog and the suggestions of the editor | A second copy | One rule for the place, the scroll, and the mark |

## Compare in the hint row and the `Ctrl+W` menu — 2026-11-03

The user did not find the compare in the `Ctrl+W` menu or in the hint row. This request reopens point 17 of the compare (below), as the ER diagram reopened the rule of 2026-11-02.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. Hint row of the explorer | `c compare` after `d diagram` on the rows of a schema, a table, and a column. The connection row stays as it was | Also on the connection row, which loses `Ctrl+W commands` at 80 columns; at the end of the row, which hides it at 80 columns | User choice. Each of these rows fits in 80 columns |
| 2. First page of `Ctrl+W` | `v Compare` in the **Connection** group, as `D ER diagram` and `S Sessions`. With the focus in the explorer, the row decides. A table tab uses its table (**Data**), a console uses its current schema (**Structure**), a diagram uses its focus, and a compare tab opens the dialog with its own sides | `Ctrl+W V`; `Ctrl+W o` | User choice. `Ctrl+W c` closes the tab, and `Ctrl+W C` commits |

Implementation decisions:

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Palette | `Ctrl+W v` replaces the explorer entry | Both entries | The rule of the ER diagram: one entry acts on the row in the explorer |
| Structure tab | A structure of a table uses its table. Other structures and the sessions use their schema | Refuse | The rule of the ER diagram |
