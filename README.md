# SQLN

A terminal database client with several connections, SQL consoles, and table tabs.

SQLN brings an editor, a database explorer, and a results grid into one terminal.
Use familiar editor keys or Vim mode. Keep scripts with a project, or use global connections across projects.

**Databases:** SQLite, DuckDB, PostgreSQL, MySQL, Redis, Valkey, Kafka with the Schema Registry, Databricks SQL warehouses, ClickHouse, Trino, libSQL (Turso and `sqld`), MongoDB, Elasticsearch or OpenSearch, Cassandra or ScyllaDB, Prometheus, and Grafana Loki.

**Compatible servers, best effort:** CockroachDB and YugabyteDB with the PostgreSQL type, and MariaDB and TiDB with the MySQL type. Use their `postgresql://` or `mysql://` connection text. Neon, Supabase, AlloyDB, and TimescaleDB run PostgreSQL, so they use the PostgreSQL type. See the [known limitations](#known-limitations).

> SQLN is in development. This repository supports source installation and unsigned workflow binaries.
> Review the [known limitations](#known-limitations) before use with important data.

![SQLN SQL console with a highlighted query, database explorer, and results grid](docs/images/query-console.png)

*Write SQL, browse the catalog, and inspect results in one terminal.*

## User guide

Start here if SQLN is new to you.

| Guide | Content |
|---|---|
| [Getting started](docs/GETTING_STARTED.md) | A first session, step by step, with screenshots |
| [Connections](docs/CONNECTIONS.md) | Each field of the connection form, its default, and its rules |
| [Consoles and execution](docs/CONSOLES.md) | Editor, runs, parameters, history, plans, and transactions |
| [Data](docs/DATA.md) | Tables, grid edits, copy, analysis, export, and import |
| [Settings](docs/SETTINGS.md) | Each preference, theme, shortcut, and file |
| [Command line](docs/CLI.md) | Options, connection texts, scripts, and CI |
| [Security](docs/SECURITY.md) | Passwords, TLS, and the command before a connection |
| [Keyboard reference](docs/KEYMAP.md) | All keys |

## Contents

- [User guide](#user-guide)
- [Features](#features)
- [Screenshots](#screenshots)
- [Installation](#installation)
- [Quick start](#quick-start)
- [Keyboard guide](#keyboard-guide)
- [Tables and results](#tables-and-results)
- [Transactions and execution](#transactions-and-execution)
- [Configuration and saved work](#configuration-and-saved-work)
- [Credentials and connection security](#credentials-and-connection-security)
- [Local MCP assistant](#local-mcp-assistant)
- [Command-line reference](#command-line-reference)
- [Troubleshooting](#troubleshooting)
- [Known limitations](#known-limitations)
- [Development and automation](#development-and-automation)
- [Documentation](#documentation)
- [License](#license)

## Features

- **Several connections and consoles.** Keep independent scripts and table tabs open together. The command palette goes to a loaded table or a saved console.
- **Data files.** Query a CSV, TSV, JSON, JSON Lines, or Parquet file with `sqln sales.csv`.
- **Two editor modes.** Use conventional keys or Vim, with search, replace, undo, and SQL highlighting.
- **Catalog autocomplete.** Complete schemas, tables, views, columns, aliases, SQL keywords, built-in types, and functions with signatures. After `JOIN`, it suggests the related table with its alias and the condition of the foreign key.
- **SQL tools.** Format statements, toggle comments, and generate SQL templates from the explorer.
- **Local syntax warnings.** Check SQL after a typing pause, without executing it. Open full warnings from the command palette.
- **AI explanations.** Ask the configured AI provider to explain the last error of a console, or the plan on screen. The answer shows in a window, never in the editor.
- **Query parameters.** Write `:name` values, fill the panel under the editor, and run with native bindings that keep values out of the SQL text.
- **Table browsing.** Apply SQL filters, filter by the value of a cell, sort columns, move between pages, and count rows on request.
- **Grid editing.** Change, insert, and delete table rows locally, review the SQL, and apply checked changes in one transaction.
- **Key navigation.** Go from a row to the row that its foreign key reads, or to the rows of other tables that read it.
- **Database objects.** See routines, sequences, triggers, and types in the explorer, and open the DDL of an object in a new console.
- **Table statistics.** See sizes, row estimates, scan counts, and maintenance dates of a table in its structure tab. PostgreSQL and MySQL only.
- **Results inspection.** Select cells, search loaded rows, inspect a row vertically, and format JSON values.
- **Local analysis.** Profile a column, draw text charts, chart time series of Prometheus and Loki, and compare two result tabs as a grid of differences without another query.
- **Export.** Write CSV, TSV, JSON, JSON Lines, Markdown, Parquet, XLSX, or SQL inserts from the export dialog.
- **Transfer.** Send the rows of a table (with its filter) or a result to an existing table of another connection as one transaction, with a preview grid, an insert or upsert mode, and a script.
- **Copy as.** Copy cells as CSV, JSON, a Markdown table, SQL inserts, or an `IN` list.
- **Import.** Load CSV, TSV, JSON, or JSON Lines into a table, with column mapping and a preview.
- **Execution controls.** Run a statement, a selection, or a script, with row limits, deadlines, and cancellation.
- **Auto-refresh.** Repeat the last run of a console, or the page of a table, at a fixed interval.
- **Query plans.** See the plan of a statement as a tree, with the share of each node.
- **Server sessions.** List the sessions of PostgreSQL or MySQL, cancel a query, or end a session.
- **Lock waits.** See which session blocks which on PostgreSQL or MySQL, and cancel or end the session that blocks.
- **Server monitor.** List the running queries, the slowest statements, the size of each table, and the indexes that no statement reads on PostgreSQL or MySQL.
- **ER diagrams.** Draw the tables and foreign keys of a schema or a table, and search it, save it as an SVG file, and copy it as Mermaid text.
- **Compare.** Compare table structures or data across SQL connections, and open a sync script without running it.
- **Table form.** Change the columns, the primary key, the indexes, and the foreign keys of a table, or make a new table, and open the DDL in a console without running it. PostgreSQL, MySQL, MariaDB, and SQLite.
- **Transactions.** Use autocommit or manual mode, with transaction state and age on screen.
- **Saved work.** Save consoles automatically and reopen tabs with their cursor, scroll, and layout.
- **External SQL files.** Open a `.sql` file from disk as a console: a copy of its text, or a link that writes the file on `Ctrl+S` with change checks.
- **Credential storage.** Use session passwords, macOS Keychain, or Linux Secret Service.
- **Command before a connection.** Reach a database through `ssh`, `kubectl`, or a cloud proxy.
- **Appearance.** Choose themes, per-connection colors and icons, and optional Nerd Font symbols.
- **Local MCP assistant.** Connect Claude Code or OpenCode to an open SQLN instance. Approve read access, review SQL edits, or give full access.
- **No telemetry.** SQLN does not send usage reports.

## Screenshots

These captures use sample SQLite data and the Astrodark theme.
A virtual terminal captures the running application. Font appearance can differ in your terminal.

### Table browsing

Browse rows in a table tab, filter and sort them, and load the next page without changing your SQL console.

![SQLN table browser showing the orders table, with filter fields and database objects in the explorer](docs/images/table-browser.png)

### Autocomplete

![SQLN autocomplete list with the columns of the customers table](docs/images/autocomplete.png)

### Review table changes

![SQLN review window with the pending update and delete statements](docs/images/review-changes.png)

### ER diagram

![SQLN ER diagram with three tables and their foreign keys](docs/images/er-diagram.png)

### Export

Choose the output format, rows, file, and formatting options before writing an export.

![SQLN export dialog with CSV, TSV, JSON, JSON Lines, and SQL INSERT formats](docs/images/export-dialog.png)

### Command palette and key guide

`Ctrl+P` opens every command, each loaded table, and each saved console. `Ctrl+W` alone shows the second keys of the panels.
The filter orders the rows by relevance: a whole word or the start of a word comes first. One word can also give its letters in order: `usrem` finds `user_email`.

![SQLN command palette](docs/images/command-palette.png)

![The Ctrl+W menu with the keys of each panel](docs/images/panel-commands.png)

### Grid tools

Search the loaded rows, follow a foreign key, or keep the rows that share the value of a cell.
Click a column header to sort: ascending, descending, then the order of the read. **Header sort** in Settings orders the loaded rows (default) or runs the query again with `ORDER BY`.
A grid with columns out of view shows a horizontal bar on its last row: click its track or drag its thumb to move the columns.
`M` formats the column of the cursor for the session: a color scale with the step marks `▁▂▃▅▇`, negative values in bold, or the values equal to the current cell underlined. The marks show without colors.
In a console result, `z` freezes the columns up to the cursor, `H` hides a column, and `{` and `}` move it; **Show all columns** in the palette shows them again. These change only the view, and the copy follows it. `J` expands the JSON objects of a column into new columns in a new result tab.
In a table tab, `P` shows the row that a foreign key of the current row reaches, in a window, without a new tab.
Select two or more cells to see their count, sum, average, minimum, and maximum in the status line. On a date and time cell, the status line shows the relative time ("3 h ago").

![The find bar of a results grid with its matches highlighted](docs/images/grid-find.png)

![The list of the foreign keys of the current row](docs/images/follow-key.png)

![A table tab with a filter on the column of the current cell](docs/images/column-filter.png)

### Chart view

`V` draws a console result as a chart: here a line per order status over time, with the legend of the series.

![The chart view of a console result with one line per order status](docs/images/chart-view.png)

### Transactions

A console in manual mode keeps one transaction open until a commit or a rollback.

![A console in manual mode with an open transaction and its result](docs/images/manual-transaction.png)

### AI completion

An OpenAI-compatible endpoint completes the statement at the cursor. The first request of a connection asks for consent, and the answer shows as ghost text.

![The consent dialog before the first AI request](docs/images/ai-consent.png)

![AI completion shown as ghost text under the statement](docs/images/ai-completion.png)

### Vim mode

The mode of the editor shows in the status line.

![The editor in Vim mode, in normal mode](docs/images/vim-mode.png)

### Without the interface

`sqln` also runs one script and writes the result to standard output.

![The CSV result of a script run with --execute](docs/images/cli-execute.png)

## Installation

### Requirements

- macOS or Linux.
- A terminal with Unicode support. Truecolor is optional; Nerd Fonts are optional.
- Rust 1.99 or later, with Cargo, for source installation.
- A native compiler and linker. SQLite is bundled and needs a C compiler.
- `cmake` and `perl`. The Kafka client builds librdkafka and OpenSSL from source.

Each manifest declares this minimum version. CI builds with the current stable toolchain.

On macOS, install the command-line development tools if you do not have them:

```sh
xcode-select --install
```

On Debian or Ubuntu, install the native build tools and the libcurl headers:

```sh
sudo apt-get update
sudo apt-get install --yes build-essential libcurl4-openssl-dev
```

Install Rust with [rustup](https://rustup.rs/) if needed.
A database server is not required to build SQLN or to use SQLite.
Linux password storage needs a running Secret Service in the desktop session.

### Install from source

Run these commands from a checkout of this repository:

```sh
cargo install --path . --locked
sqln --version
sqln
```

Cargo places the executable in `~/.cargo/bin` by default. Add that folder to `PATH` if needed.

To run without installation:

```sh
cargo run --release --locked
```

To pass an application argument through Cargo:

```sh
cargo run --release --locked -- ./existing.db
```

For a missing SQLite file, SQLN asks before allowing creation. Cancel leaves the console without that database.

#### Build with selected drivers

Each database driver is a Cargo feature: `postgres`, `mysql`, `sqlite`, `duckdb`, `redis`, `kafka`, `databricks`, `clickhouse`, `trino`, `libsql`, `mongodb`, `elasticsearch`, `cassandra`, `prometheus`, and `loki`. All are on by default. A build with fewer drivers compiles faster and is smaller. DuckDB and Kafka take the most time to compile.

```sh
cargo install --path . --locked --no-default-features --features postgres,sqlite
```

Saved connections of a missing driver stay visible and editable. Connecting to one shows which feature the build lacks. The tests and benches need the default features.

### Workflow build artifacts

The **Build binaries** workflow produces archives for:

| Platform | Target |
|---|---|
| Linux, x86-64, GNU libc | `x86_64-unknown-linux-gnu` |
| macOS, Apple Silicon | `aarch64-apple-darwin` |

Manual runs provide workflow artifacts. Version-tag runs also attach the archives to a GitHub Release.
See [manual binary builds](#manual-binary-builds) and [releases](#releases) for instructions.
Linux artifacts use Ubuntu 24.04 and are not static binaries. Older Linux systems can require a source build.
macOS artifacts target Apple Silicon. Intel Macs require a source build.
The macOS artifacts are not signed or notarized. They do not replace signed release binaries.

## Quick start

### Try the demo

Open a small shop database with a guide console. The guide shows the keys of your key map:

```sh
sqln --demo
```

The file `demo.db` stays in the global folder and keeps your changes. The `demo` connection lasts for this session.

### Open a database

Open an existing SQLite file:

```sh
sqln ./existing.db
```

Open a DuckDB file, or one database in memory:

```sh
sqln duckdb:./analytics.duckdb
sqln duckdb:
```

Query a data file without a database:

```sh
sqln sales.csv
sqln events.parquet
sqln logs.ndjson --execute 'SELECT count(*) FROM logs' --output csv
```

SQLN opens a DuckDB database in memory with one view of the file. The view has the name of the file without its suffix: `sales.csv` is `sales`. Another character than a letter, a digit, or `_` becomes `_`, and a name with a leading digit gets `t_`.
The suffixes are `.csv`, `.tsv`, `.json`, `.jsonl`, `.ndjson`, and `.parquet`. Add `.gz` or `.zst` to a text format for a compressed file. Parquet supports internal compression, not an outer `.gz` or `.zst` file. The view name omits both suffixes.

Use the `duckdb:` prefix to open a URL:

```sh
sqln 'duckdb:https://example.com/sales.parquet'
```

SQLN asks before it downloads a missing DuckDB extension. For HTTP and HTTPS, you can copy the file to a temporary folder instead. Disconnect to remove the copy and return to the URL. See [Data URLs](docs/CONNECTIONS.md#data-urls) for supported addresses and credentials.

Or connect to a server:

```sh
sqln 'postgres://alice@localhost/my_database'
sqln 'mysql://alice@localhost/my_database'
sqln 'redis://localhost/0'
sqln 'valkey://localhost/0'
sqln 'kafka://localhost:9092'
sqln 'databricks://adb-1234.azuredatabricks.net/main?warehouse=abc123'
sqln 'clickhouse://default@localhost/my_database'
sqln 'libsql://my-db-my-org.turso.io'
sqln 'mongodb://alice@localhost/my_database'
sqln 'mongodb+srv://alice@cluster0.example.mongodb.net/my_database'
sqln 'scylladb://alice@localhost/my_keyspace'
```

SQLN asks for a missing PostgreSQL or MySQL password in an interactive terminal.
Each database has its own address rules, such as a default port or a token. See [connection texts](docs/CLI.md#connection-texts).

A command-line connection lasts for the session only. It does not create a saved connection or saved consoles for that target.
A target also takes the options of the connection form, such as `--read-only` or `--pool 2`. See [options of a target](docs/CLI.md#options-of-a-target).
To save a connection, start `sqln` and add it through the explorer.

**Do not place passwords in shell commands.** A URI password can appear in shell history and process arguments.

### Use a saved connection

1. Start `sqln`.
2. Press `Ctrl+W`, then `h`, to focus the explorer.
3. Press `a` to open the connection form.
4. Select the database type.
5. Enter the address and other connection fields.
6. Use **Test** to check the connection.
7. Save the connection in the global or project scope.
8. Press `Enter` on the connection to open a console.

To start on a saved connection, give its name:

```sh
sqln -c app
```

SQLN opens the tabs of the last session, and then opens or selects a console of `app`. No SQL runs.

Use `Tab` to move through form fields. Passwords stay in the session unless you explicitly select storage.

![Options section of the connection form](docs/images/connection-options.png)

See [Connections](docs/CONNECTIONS.md) for each field, its default, and its rules.

The home screen groups connection tasks and saved work. It shows your effective shortcuts.
Use the **Open a SQL file** command through the palette, or assign it a shortcut.
SQL files require a connection. Opening a file does not execute it.
Saved consoles and scripts without a connection keep separate lists.

![The home screen with the commands of a new console](docs/images/home.png)

### Run your first query

For SQLite, PostgreSQL, or MySQL, enter:

```sql
SELECT 1 AS example;
```

Press `F5`, or press `Ctrl+W`, then `e`, to run it.
The action shows **Run selection** or **Run statement**, according to the editor selection.
A row above the editor shows the executable line range. **Run script** always uses the whole script.
**Run subquery**, in the command palette, asks before it runs the smallest parenthesized `SELECT` or `WITH` query at the cursor.
It does not add outer aliases or CTE dependencies. The normal Run scopes stay unchanged.
Without a selection, the line-number column highlights the statement under the cursor. Execution-state symbols stay visible.
The results appear below the editor. Use `Ctrl+W j` to move down to the grid.
Each result tab carries the number of its statement in the script, such as `#3`. Running that statement again replaces only its tab; the other tabs stay until you close them with `x` or `Delete`.

For Redis or Valkey, use a command instead:

```text
PING
```

Each Redis command occupies one line. Redis consoles do not run SQL.

![Redis console with the fields and values of the `user:1` hash](docs/images/redis-grid.png)

Continuous commands such as `MONITOR` grow their result live until you press **Stop**.

![Redis console with `MONITOR` showing the commands of the server as they arrive](docs/images/redis-live.png)

MongoDB accepts a subset of the `mongosh` syntax. A line that starts with `.` continues the command:

```javascript
db.orders.find({status: "FAILED", total: {$gt: 100}})
  .sort({createdAt: -1})
  .limit(20)
```

Each document appears as relaxed Extended JSON in one `document` column. See the [MongoDB guide](docs/MONGODB.md).

Elasticsearch and OpenSearch accept REST requests in the form of the Kibana console, and SQL. A line with a method and one path starts a request, and the JSON body follows:

```text
GET /orders/_search
{"query": {"match": {"status": "FAILED"}}, "size": 20}

SELECT status, COUNT(*) FROM orders GROUP BY status;
```

A search shows the columns `_index`, `_id`, and `_source`. See the [Elasticsearch guide](docs/ELASTICSEARCH.md).

Cassandra and ScyllaDB run CQL. `BEGIN BATCH … APPLY BATCH` is one statement:

```sql
SELECT * FROM shop.orders WHERE customer_id = 42;
```

See the [Cassandra and ScyllaDB guide](docs/CASSANDRA.md).

Kafka accepts a read-only SELECT subset and native commands. It does not need a SQL server or ksqlDB:

```sql
SELECT *
FROM orders
WHERE value.status = 'failed'
LIMIT 100;
```

SQLN never joins a consumer group and never commits an offset.
See the [Kafka guide](docs/KAFKA.md) for live reads, filters, functions, the Schema Registry, and consumer groups.

Press `Ctrl+P` for the command palette or `F1` for help in the main panels.
The palette also finds each field of the current connection and of the Settings dialog: type `pool limit` and press `Enter` to open the field.

## Keyboard guide

See [Consoles and execution](docs/CONSOLES.md) for parameters, query history, and confirmations.

`Ctrl+W e` means: press `Ctrl+W`, release it, then press `e`.
The prefix menu shows the available second keys. Press `Esc` to cancel it. `Ctrl+W Space` shows the commands of the panel in focus.

![The commands of the editor](docs/images/editor-commands.png)
Uppercase keys matter: `Ctrl+W C` and `Ctrl+W c` are different actions.

### Main actions

| Action | Shortcut |
|---|---|
| Command palette | `Ctrl+P` or `Ctrl+W :` |
| Search every connection | `Ctrl+W G` |
| Help | `F1` or `Ctrl+W ?` |
| Change panel | `Ctrl+W h/j/k/l` or `Ctrl+W`, then an arrow |
| Next / previous main tab | `Ctrl+W n` / `Ctrl+W p` |
| Run selection or current statement | `F5` or `Ctrl+W e` |
| Run the whole script | `Shift+F5` or `Ctrl+W s` |
| Show the sessions of the server | `Ctrl+W S` |
| Show the lock waits of the server | `Ctrl+W L` |
| Show the running queries of the server | `Ctrl+W Q` |
| Show the table sizes of the server | `Ctrl+W Z` |
| Show the unused indexes of the server | `Ctrl+W U` |
| Show the slowest statements of the server | `Ctrl+W W` |
| Show the ER diagram of the tab or the row | `Ctrl+W D` |
| Compare the tab or the row | `Ctrl+W v` |
| Follow a key of the row of a table tab | `Ctrl+W F` |
| Open the commands of the explorer | `Ctrl+W Tab` |
| Open the commands of the current panel | `Ctrl+W Space` |
| Show the plan of a statement | `Ctrl+W E` |
| Run a statement and show its plan | `Ctrl+W A` |
| Stop execution | `Ctrl+W x` |
| Save console now | `Ctrl+S` |
| Rename console | `Ctrl+W N` |
| Change or attach console connection | `Ctrl+W a` |
| Format SQL | `Ctrl+W f` |
| Toggle line comments | `Ctrl+W /` |
| Query history | `Ctrl+W H` |
| Settings | `Ctrl+W ,` |
| Close tab | `Ctrl+W c` |
| Quit | `Ctrl+W q` |

The command palette also lists each table of the loaded catalogs and each saved console. It opens no connection for that list. **Search every connection** (`Ctrl+W G`) also finds columns, objects, the text of saved consoles, and the history of all connections. `@table`, `@column`, `@object`, `@console`, `@history`, and `@snippet` narrow it.

A snippet is a saved SQL text in `snippets/<name>.sql` of the project `.sqln` folder or of the global folder; a first line `-- text` is its description. **Insert a snippet at the cursor** in the palette lists them, and `Enter` puts the text at the cursor without a run. A snippet can have fields, `${1:name}` or `${1}`: the first field is selected, `Tab` goes to the next field, `Shift+Tab` goes back, and `Esc` stops. **Save the selection as a snippet** writes a new file with an empty description line and refuses a selection over 256 KiB; it never replaces a file.

`Ctrl+Enter` also runs the current query when the terminal supports enhanced keyboard input.
Use the prefix alternatives if the terminal does not deliver a shortcut.

**`Ctrl+C` copies; it does not stop execution or quit SQLN.** Use `Ctrl+W x` to stop and `Ctrl+W q` to quit.

### Editor

Conventional mode is the default. Change **Keyboard** in Settings to select Vim mode.

| Action | Conventional | Vim |
|---|---|---|
| Insert text | Type | `i`, `a`, or `o` |
| Select text | `Shift` + arrows | `v` |
| Undo | `Ctrl+Z` | `u` |
| Redo | `Ctrl+Y` | `Ctrl+R` |
| Copy / cut / paste | `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | `y` / `d` / `p` |
| Search | `Ctrl+F` | `/` |
| Search and replace | `Ctrl+F`, then `Tab` | `Ctrl+F`, then `Tab` |
| Open suggestions | `Ctrl+Space` | `Ctrl+Space` in insert mode |

![The search bar of the editor with its matches](docs/images/editor-find.png)

Suggestions also appear as you type. `Tab` accepts a suggestion by default; `Enter` inserts a new line.
Change **Autocomplete** in Settings if you prefer `Enter` or both keys to accept suggestions.

**AI completion** is optional. Configure it in **Settings > Autocomplete**, globally or per project.
Open suggestions, press `Up` from the first local item to select **Complete with AI…**, and use the acceptance key.
The answer shows as ghost text in the editor. Press `Tab` to accept it and `Esc` to reject it. Completion works at the cursor only and never runs generated SQL.
**Complete with AI with a request…**, the row above, opens a dialog for an instruction of one line. Its answer shows as ghost text in the same way.
One OpenAI-compatible chat endpoint serves the requests, with OpenRouter as the default. Local servers use their OpenAI-compatible base. Keys use the system vault or a rotating key file.
It works in SQL and Kafka consoles. A Kafka request sends the syntax guide of the SQLN Kafka language and the fields of the topic at the cursor.
See [AI completion](docs/AI_COMPLETION.md) for consent, context limits, and configuration.

### Explorer

| Action | Key |
|---|---|
| Open connection, table, or view | `Enter` |
| Open the DDL of a routine, sequence, trigger, or type | `Enter` |
| Open console list / create console | `n` |
| Add / edit connection | `a` / `e` |
| Refresh catalog | `r` |
| Filter loaded tables, views, and other objects | `/` |
| Inspect structure | `i` |
| Show the ER diagram | `d` |
| Compare structure or data | `c` |
| Change a table, or make a new table, in a form that writes the DDL | `T` |
| Show server sessions | `S` |
| Generate SQL templates or the DDL | `g` |
| Copy object name | `y` |
| Where the table or column is used | `Ctrl+W u` |
| Columns of the table, in a window | `Ctrl+W K` |
| Disconnect | `D` |
| Remove saved password, with confirmation | `p` |

![The filter of the explorer with one matching table](docs/images/explorer-filter.png)

The tree filter searches loaded catalogs only. It does not open a connection to find more objects.

On PostgreSQL and MySQL, the explorer shows the comment of a table, a view, or a column after its name, when the width lets it. Autocomplete shows the type and the comment of a column, and the status line of a table tab shows the comment of the column of the cursor.
`Ctrl+W u` lists where the table or the column is used: the views, routines, and triggers of the database (PostgreSQL, MySQL, and SQLite), the foreign keys of other tables, the saved consoles of the connection, and the snippets. A row marked `(text match)` comes from a search in the text of the object. `Enter` opens the DDL, the table, the console at its line, or the snippet. `Ctrl+W K` shows the columns of the table under the cursor with their type, key, and comment; `Enter` opens the table.

Under each schema, the explorer shows a group for each kind of object after the tables and views: **Routines**, **Sequences**, **Triggers**, and **Types**. An empty group does not appear.
The **DDL** entry of the `g` list, or `Enter` on an object, reads the DDL and opens it in a new console of the connection. Nothing runs.
PostgreSQL has no function that gives the DDL of a table, a sequence, or a type, so SQLN writes that text from the catalog, and a comment at the top says so.

The hint row puts common commands first and shows more commands on wider terminals. It keeps the command palette shortcut visible.
Press `Ctrl+W Space` for the current panel commands. Press `Ctrl+W Tab` for the commands of the selected explorer row.
The explorer page uses the same keys as the table above and works from any panel. Its title names the target row.
The palette offers explorer row actions only with explorer focus. Add connection and scripts without a connection stay global.

The [full key map](docs/KEYMAP.md) covers forms, dialogs, export, mouse controls, and custom shortcuts.

## Tables and results

Press `Enter` on a table or view to open its table tab.
See [Data](docs/DATA.md) for screenshots and the fields of export and import.

![A table tab with a WHERE filter and a sort](docs/images/table-filter.png)

- Press `f` for the `WHERE` field, or `o` for `ORDER BY`.
- Enter a SQL expression in `WHERE`, without the `WHERE` keyword.
- Press `Enter` to apply the filter and order.
- Press `s` to sort the current column, or click a column header.
- Press `[` and `]` for previous and next pages.
- Press `m` to load more rows.
- Press `c` to count rows for the applied filter. SQLN does not count automatically.
- Press `F` to follow a foreign key of the current row. `→` marks a key that leaves the table, and `←` marks a key of another table that reads the row.
- Press `+` to keep the rows with the value of the current cell, or `-` to leave them out.

`+` and `-` add the condition to `WHERE` with `AND`, and they read the table. A `NULL` cell gives `IS NULL` or `IS NOT NULL`. `-` writes `<>`, so it also leaves out the rows with `NULL`. These keys act on SQL sources.

`F` opens the tab of the other table with a `WHERE` filter of the key values. An open tab of that table keeps its `ORDER BY` and gets the new filter.
With one key, SQLN goes there at once; with more keys, it shows a list. A key with `NULL` in the row stays out of the list.

Use an explicit, unique `ORDER BY` when stable page order matters.
Pages use offsets; concurrent database changes can still move rows between pages.
Redis and Valkey use key-value views instead of SQL filter fields.

![Redis explorer with the keys of the database](docs/images/redis-explorer.png)

### Edit table values

Grid editing supports SQLite, PostgreSQL, and MySQL InnoDB tables with a primary key.
Views, console results, bit columns, key columns, identities, and generated columns stay protected. Binary columns (`blob`, `binary`, `bytea`) edit as hex text in the cell editor, and `F2` in the value window or row window edits the cell.
Read-only connections do not offer editing.

1. Select a non-key cell in a table tab.
2. Press `F2` to open its value editor.
3. Change the value.
4. Press `F2` or `Ctrl+S` to keep the value locally.
5. Press `Ctrl+S` in the grid to review the pending values and SQL.
6. Press `F2` in the review to apply the changes.

Production connections ask for another confirmation.
A table with a column that the connection hides (**Hide columns**) cannot be edited in the grid.
`Ctrl+N` sets a cell to SQL `NULL`; empty text and the text `NULL` remain different.

![A new row waiting for insert at the end of a table](docs/images/new-row.png)
`n` appends one pending row for insert; an empty cell of a pending row uses the table default, and a natural key stays editable.
`d` marks a row for delete, or removes a pending row; a marked row returns to its original values, and a second press removes the mark.
`Ctrl+R` opens the review. `Ctrl+D` asks before discarding pending changes.
Use the palette if your terminal does not send a `Ctrl` shortcut.

Apply checks the original rows under database locks and updates all pending rows in one transaction.
A conflict or error keeps the local values and rolls back the transaction.
A confirmed commit reloads the first page, including trigger changes, without applying draft filter text.
The cursor and selection return by primary key when their rows remain on that page.
An unknown commit result blocks another apply. Verify the database, then discard the local changes and reload.
SQLN never retries a write automatically.
Triggers and functions with external or nontransactional effects cannot provide an all-or-nothing guarantee.

A `*` and underline mark each changed cell; `+` and `-` beside a row number mark a pending insert and a pending delete.
The summary shows the pending update, delete, and insert counts.
Typing and keeping a value do not write to the database.
Copy, export, import, filtering, sorting, and page changes require resolving pending changes first.

### Repeat a view

The `autoRefresh` command, in the palette and in the page of `Ctrl+W Space`, repeats the
tab on screen at a fixed interval: Off, 1s, 2s, 5s, 10s, 30s, or 60s.
A console repeats the exact statements of its last run with the current parameter values;
a table tab reads the page of the cursor again with the same filter and order.
A last run that can change data refuses to arm, and a failed repetition turns the
refresh off. The status line and the table summary show `auto Ns`.
Each repetition marks what changed: `*` before a changed cell and `+` in place of the number of a new row.
The summary line adds the counts, such as "3 rows changed, 1 new, 2 gone". A table finds its rows by the primary key; a console result compares row N with row N.
Closing a tab with pending changes offers Apply, Discard, and Cancel.

![The auto-refresh dialog](docs/images/auto-refresh.png)

![A table after an auto-refresh, with a changed cell and a new row](docs/images/refresh-marks.png)

### Inspect, copy, and export

In a results grid:

- Press `Enter` to inspect a cell, or `r` to inspect a row vertically.
- Press `f` in a value window to toggle JSON formatting. Row windows keep JSON compact.
- Press `Ctrl+F` in conventional mode, or `/` in Vim mode, to search loaded rows.
- Copy a selection as TSV with `Ctrl+C`, or `y` in Vim mode.
- Press `C` to copy a selection as CSV, JSON, a Markdown table, SQL `INSERT`, or an `IN` list. In a console result, **Markdown with the query** puts the statement in a SQL block before the table.
- Press `e` to open the export dialog.

Without a selection, copy uses the current cell. Grid search never queries the database.
CSV and Markdown copies have a header. An `IN` list takes one column and leaves out `NULL`. In a console result, `INSERT` writes `table_name`: replace it. Redis, Kafka, MongoDB, and Elasticsearch offer CSV, JSON, and Markdown.

Export supports CSV, TSV, JSON, JSON Lines, Markdown, Parquet, XLSX, and SQL inserts.
Choose a selection, loaded rows, or all rows. An all-rows export can run a new read and observe newer data.
Only the **Export** button writes the file. `Esc` cancels the dialog. Confirm replacement before the export can replace a file.

### Analyze loaded results

Use these commands in an idle console result or table grid:

| Key | Command |
|---|---|
| `p` | Profile the current column: NULL count and percentage, distinct values without NULL, numeric min/max, and histogram |
| `b` | Choose a bar or line chart and two numeric columns |
| `D` | Compare the current result tab with another result tab of the console |
| `V` | Switch a console result between the grid and the chart view |
| `B` | Choose the chart type and its columns |
| `t` | Show the next chart type that fits the columns |

The palette and `Ctrl+W Space` offer the same commands and show custom shortcuts.
Profiles and charts use only loaded rows, or the current table page. An incomplete result carries a label.
Distinct counts use the same value equality as data comparison. Numeric min/max keep decimal precision.
Histograms and chart positions use approximate numbers; non-finite or out-of-range chart pairs stay out with a count.
Charts preserve row order. Each repeated X has its own position; X spacing does not represent numeric distance.
Line charts use consecutive sections without sampling. Scroll to see every section and its point values.

The chart view draws lines over time, a count of log lines per time bucket, or bars. A Prometheus or Loki range result opens as a chart; the setting **Time charts** turns it off. On a Loki log count, **Count the log lines on the server** in the palette counts all the lines, not only the loaded ones, in a new tab. For other results, the chart guesses its columns, `B` opens a panel that chooses them with a preview, and `t` shows the next chart type. Left and right move a cursor over the points, up and down select a series of lines or of grouped bars, `Enter` hides it, `a` shows all the hidden series, and `Ctrl+C` copies the point. See [Analyze loaded rows](docs/DATA.md#analyze-loaded-rows) for the panel, the aggregates, and the grouped bars. The chart draws at most 12 series, and its points count in the memory limit of the grid. The [chart view](#chart-view) capture of the tour shows a line per order status.

For result comparison:

1. Keep two complete results with the same columns in the console, for example two statements of the script (`#1` and `#2`).
2. In one of them, press `D` and choose the other tab.
3. Select key columns with `Enter`, and choose **Compare with selected key columns**.

To compare the same read on two connections (for example a staging and a production database), press `X` instead of `D`, choose the other connection of the same database kind, and wait. SQLN runs the statement once there, opens its rows in a new tab named after that connection, and then asks for the key columns. Only a plain read that ran alone can run there: a script, a write, or a plan is refused with a reason. The run on the other connection is audited and follows its credential, trust, and timeout rules. The statement uses the schema and the parameters of the original run.

Comparison requires complete data results, the same column names and order, and unique selected keys.
The result opens as a new read-only tab `Diff #N.P`, after the grids of the statement. Its first column, `Change`, marks each row: `+ added`, `- removed`, and a pair `~ before` and `~ after` for a changed row, with `*` on each cell that differs. The grid keeps the search, the copy, and the export. Row order alone does not count as a change.
A memory limit or a failure cancels the comparison without a partial grid, a retry, or another query. The source grids remain available. Pending table edits block analysis.
A new run of the statement removes the diff tab. Close it with the usual close command to free its memory.

### Import a file

Press `I` on a table in the explorer, or in the grid of a table tab.

1. Choose a file. The dialog detects the format and the delimiter.
2. Check the mapping in **Columns**. A column without a file column keeps its default.
3. Choose what a failure does in **Options**.
4. Check the first rows in **Preview**, and press **Import**.

| Mode | On a failed row |
|---|---|
| All or nothing | The first error undoes the whole import. This mode is the start of each dialog |
| By batch | The first error stops the import. The saved batches stay |
| Log errors | The bad row goes to a log file, and the import continues. It stops after the error limit |

The import adds rows to the table of the tab, or to a new table. In **Options**, **Existing key** chooses what a row does when its key exists in the table: **Fail** (the start), **Skip the row**, or **Update the row**. In **Columns**, press `Space` on the columns of the key. PostgreSQL, SQLite, DuckDB, and MySQL accept the choice; the other databases show the reason. **Destination** (**A new table**) takes its columns and their types from the file: write the name, and change a type with `Left` and `Right`. MySQL commits the new table at once, so a failed import keeps the empty table.
**Record (MiB)** in **Options** limits the size of one record, with 16 as its default. An open quote or bracket ends the import at that size, with the line of the record.
The log holds the rows of the file in plain text.
A connection marked as production asks before the import.

For a `.sql` file, use **Open a SQL file as a console** in the command palette or start SQLN with `--script <file>`. Opening the file does not run it; review it and use `Shift+F5` or `Ctrl+W s` to run the script. The question of the open also offers **Copy and run**, which opens the copy and runs all its statements with the protections of the console. The question shows the number of statements, and nothing runs before you choose it.

### Query plans

Press `Ctrl+W E` to see the plan of the selection or of the statement at the cursor.
The **Plan** tab shows a tree. The **Share** column shows the part of the work of each node. The **Hint** column names what to look at: `hot` for the node that does most of the work, `seq scan` for a full scan of 10 000 rows or more (with the filtered columns of a possible index, such as `seq scan, index? (status, created_at)`), and `estimate off` when the real rows are more than ten times away from the estimate.
The database does not run the statement for this plan.

![The plan of a statement](docs/images/query-plan.png)

Press `Ctrl+W A` (`explainAnalyze` in the palette) to run the statement and see the real time and rows of each node.
Node times include their child nodes and multiply the average loop time by the loop count.
SQLN asks first when the statement can write. On PostgreSQL, the change stays.

| Database | `Ctrl+W E` | `Ctrl+W A` |
|---|---|---|
| PostgreSQL | Cost and rows | Cost, rows, time, loops, rows removed by a filter, and buffers |
| MySQL 8.0.16 or newer | Cost and rows | Cost, rows, time, and loops |
| SQLite | Steps only | Not available |

A plan uses one statement. The query history does not record plans.

### Server sessions

Press `S` in the explorer to open the sessions of a PostgreSQL or MySQL server.
Press `Ctrl+W S` in any panel to open the sessions of the connection of the current tab.
The list shows each session that the database user can see, except the session that reads the list.

- Press `q` to cancel the query of the session under the cursor. The session stays open.
- Press `K` to end the session. The database undoes its open transaction.
- Press `R` to read the list again.

SQLN asks before `q` and `K`. A read-only connection refuses both keys.
The database user needs the right to act on the sessions of other users.

### Lock waits

Press `L` in the explorer, or `Ctrl+W L` in any panel, to see the sessions of a PostgreSQL or MySQL server that wait for a lock.
Each row is one wait: the session that blocks comes first, then the session that waits, the `chain` of waits, the lock, the object, and both queries.
The rows follow the line of waits. The session that waits for no one comes first, with the sessions that wait for it below, and the `chain` column shows the line, as `101 > 102 > 103`. A deadlock that the server has not yet ended shows as a cycle that starts at its lowest session and ends at the session that closes it, as `101 > 102 > 101`. The question of `q` and `K` names the line when the session is in one, so you know that ending it frees the sessions behind it.

- Press `q` to cancel the query of the session that blocks, or `K` to end it. SQLN asks first, and a read-only connection refuses both keys.
- Press `R` to read the waits again. An empty list means that no session waits.

PostgreSQL reads `pg_blocking_pids`. MySQL and MariaDB read `sys.innodb_lock_waits`, so they show InnoDB row locks only, and the database user needs grants on `sys` and `performance_schema`. The chain needs a recursive query: MySQL 8.0 or newer, and MariaDB 10.6 or newer. MySQL 5.7 shows the error of the server.

### Server monitor

Four more lists read the server of the tab, or of the row in the explorer. They work on PostgreSQL and MySQL, and the other sources refuse them with a reason. Each one opens in a tab that has pages, search, copy, and export.

| List | Key | What it shows |
|---|---|---|
| Running queries | `Q` in the explorer, `Ctrl+W Q` | The sessions with a statement in progress, the oldest first. `q` and `K` cancel or end the session, as in the sessions tab |
| Table sizes | `Z` in the explorer, `Ctrl+W Z` | The tables of the user with their size in bytes and an estimate of their rows, the largest first |
| Unused indexes | `U` in the explorer, `Ctrl+W U` | The indexes that no statement has read, without a unique index or a primary key |
| Slowest statements | `W` in the explorer, `Ctrl+W W` | The 200 statements with the most total time: calls, total, mean and maximum time, rows, and the text |

The commands are also in the palette. The counters of the unused indexes start again when the server restarts or the statistics reset, so wait for a representative load before you act on the list. MySQL and MariaDB read `sys.schema_unused_indexes`, so the database user needs grants on `sys` and `performance_schema`.

The slowest statements need the server to keep statistics. PostgreSQL 13 or newer reads `pg_stat_statements`: add it to `shared_preload_libraries`, restart the server, and run `CREATE EXTENSION pg_stat_statements`. MySQL and MariaDB read `performance_schema.events_statements_summary_by_digest`, so `performance_schema` must be on and the `statements_digest` consumer enabled. When the read fails because the server does not have that source, the tab shows these steps with the error of the server.

### ER diagrams

Press `d` in the explorer to draw the tables and the foreign keys of the row.
Press `Ctrl+W D` in any panel to draw the table of the current tab, or the current schema of the console.
A schema shows all its tables. A table shows the table and the tables that its keys join, one step away. A connection shows its current schema.
Each box shows the columns, their types, and the key marks. A line goes from the foreign key column to the column that it reads, and the arrow points to that table.

- Press the arrows, or `h`, `j`, `k`, and `l` in the Vim mode, to select the nearest table in a direction.
- Press `Shift` and an arrow, `PageUp`, or `PageDown` to move the view. The wheel and a drag also move it.
- Press `Enter` to open the data of the selected table, or `i` to open its structure.
- Press `K` to show only the key columns, and press it again to show all the columns.
- Press `+` and `-` to show more or fewer columns in the boxes, down to the names of the tables.
- Press `/` to search the names of the tables and columns. `Enter` keeps the matches, and `n` and `N` select the next and the previous match. `Esc` closes the search.
- Press `e` to save the diagram as an SVG file. SQLN never overwrites a file that exists.
- Press `y` to copy the diagram as Mermaid `erDiagram` text. GitHub and GitLab show that text as a diagram.
- Press `R` to read the diagram again after a schema change.

Views and the partitions of a PostgreSQL table stay out. A table of another schema shows only its name.
Redis and Valkey have no diagram.

### Compare

`c` on a table in the explorer, or `Ctrl+W v` in a table tab, opens the compare dialog. It also starts from a console, for its current schema, and from a diagram.

| Compare | Reads | Result |
|---|---|---|
| **Data** | The rows of the two tables | The rows that differ, with their side |
| **Structure** | The columns of two tables, or the objects of two schemas | Each difference as `create`, `drop`, or `alter` |

1. Choose **Data** or a structure kind.
2. Choose the source and the target: connection, schema, and table. A field with `< >` opens a list of names; write to filter it.
3. Select **Compare**.

![Compare dialog with a source and a target table](docs/images/compare-dialog.png)

Rows match by the primary key of the source table. Without one, each source row counts as missing in the target.
The sync script makes the rows of the target table equal to the rows of the source table. A row that only the target has becomes a `DELETE`, which stays a comment unless **Removals as statements** is on.
The source table must fit in the data budget, and each read needs every row: a limit or a stop shows nothing.

In the compare tab, the keys of the grid work:

| You want to | Press |
|---|---|
| Open the sync script in a new console | `S` |
| Copy the sync script | `Y` |
| Read both sides again | `R` |
| Stop the reads | `Ctrl+W x` |
| Close the tab | `Ctrl+W c` |

`S` and `Y` need differences. Nothing runs: review the script and run it yourself.
The script needs the same database type on both sides; with two types, the tab shows the differences and no script.
DuckDB, Databricks, ClickHouse, MongoDB, Elasticsearch, OpenSearch, Cassandra, ScyllaDB, Prometheus, and Loki have no compare.

## Transactions and execution

Consoles start in autocommit mode. Each console runs one statement at a time within its script.
A statement error, timeout, or stop ends the remaining script.

| Action | Shortcut |
|---|---|
| Toggle autocommit / manual mode | `Ctrl+W m` |
| Commit | `Ctrl+W C` |
| Rollback | `Ctrl+W R` |

**Commit and rollback shortcuts act immediately, without another confirmation.**
The status line shows transaction state and the age of an open transaction.
Closing a console with an open transaction requires a decision.

SQLN uses a connection pool. Do not rely on temporary tables or session settings surviving between separate executions.
A session that waits in the pool for the **Idle limit** of the connection form closes, with 300 seconds as the default. The next use opens a new session. A console with an open transaction keeps its session.
The **Schemas** field of the connection form (**Databases** in MySQL and Redis) limits the schemas that the explorer, the schema selector, the compare dialog, and completion show. `Ctrl+O` opens a list of the server to mark them. The current schema always appears.
Keep dependent statements in one script or an open transaction.
Redis and Valkey do not offer the SQL manual-transaction controls.

Row caps and the result-memory budget limit how much data SQLN loads. A capped result is not the full result set.
By default, SQLN adds `LIMIT` with the row cap and one row to eligible plain reads without their own limit.
This can reduce database work. Sorting without an index can still require a full scan. **Messages** shows each added `LIMIT`. Turn off **Limit in SQL** in Settings > Results to send the text unchanged.
Change limits in Settings and statement deadlines in the connection form.
Cancellation depends on the database response; **Stop** is not a rollback guarantee.

SQLN asks before `UPDATE` or `DELETE` without `WHERE` and before state changes on a production-marked connection.
These checks are aids, not a security boundary. Use database permissions and backups to protect important data.

## Configuration and saved work

See [Settings](docs/SETTINGS.md) for each preference, its default, and its `config.json` key.

### Global and project scopes

| Scope | Folder | Use |
|---|---|---|
| Global | `$XDG_CONFIG_HOME/sqln`, or `~/.config/sqln` | Personal connections and defaults |
| Project | `<project>/.sqln` | Project connections, preferences, and consoles |

The global path also applies on macOS. `XDG_CONFIG_HOME` must be absolute to override the default.
SQLN searches upward from the working folder for the nearest `.sqln` directory.
A `.git` directory alone does not define an SQLN project.

Select a project folder explicitly:

```sh
sqln --project /path/to/project
```

SQLN offers to create the project configuration if the folder has no `.sqln` directory.
Preferences apply in this order: built-in defaults, global settings, then project settings.
Project settings override only the values they declare. Both scopes contribute saved connections.

Use `Ctrl+W ,` for Settings. The dialog shows scopes and inherited values.
Select **Shortcuts** to see the list of all configurable commands and their assigned shortcuts.
Select a command to record key sequences, remove shortcuts, or restore its inherited keys.
Select **Mouse OK** to include `Enter` in a recording.
Settings blocks conflicting shortcuts before saving them to the selected scope's `config.json`.
See [shortcut configuration](docs/KEYMAP.md#configuration) for the complete steps.

### Files

| File or folder | Content |
|---|---|
| `config.json` | Connections and preferences |
| `consoles/<id>.sql` | Saved console text |
| `consoles/<id>.json` | Console identity and metadata |
| `workspace.json` | Open tabs, cursor, scroll, and layout |
| `locks/` | Locks for concurrent instances |
| Global `history.jsonl` | Query history |
| Global `profiles.jsonl` | Time and plan of each statement, to compare runs |
| Global `audit.jsonl` | Audit log of production connections, when **Audit log** is on |
| Global `trust.json` | Confirmed destinations and project paths |
| Global `credentials.json` | Explicitly authorized plain-text fallback passwords, when used |

Saved consoles autosave 500 ms after the last edit. `Ctrl+S` saves immediately.
SQLN reports write failures and detects external script changes instead of silently replacing them.
Tabs reopen by default; turn off **Reopen tabs** in Settings if needed.

Project creation writes `.sqln/.gitignore` for workspace state, locks, and temporary files.
Connection definitions and saved SQL can still enter Git. Review them before sharing a project.
Autosave and history can contain sensitive SQL and literal values. They are not encrypted.

### Configuration example

Prefer Settings for routine changes. This complete minimal `config.json` shows the file format:

```json
{
  "version": 1,
  "preferences": {
    "keyboardMode": "conventional",
    "theme": "auto",
    "icons": "unicode",
    "reopenTabs": true,
    "queryHistory": false,
    "suggestionKeys": "tab"
  },
  "connections": []
}
```

Do not replace an existing configuration with this example: its empty connection list removes saved definitions from that file.
SQLN reports invalid configuration with its file and position. Correct it before restarting or reloading.
Press `Ctrl+W r` to reload configuration.

Available themes: `auto`, `astrodark`, `ansi`, `tokyo-night`, `catppuccin-mocha`, `catppuccin-latte`, `gruvbox`, `nord`, `dracula`, `one-dark`, `monokai`, `solarized-dark`, `solarized-light`, `github-dark`, `rose-pine`, `high-contrast`, `high-contrast-light`, `everforest`, `kanagawa`, `night-owl`, `rose-pine-dawn`, `everforest-light`, and `ember`.
Use `ansi` for the terminal palette. Set `NO_COLOR=1` to remove colors.
Select `nerd` icons only if the terminal uses a Nerd Font.

## Credentials and connection security

- Passwords stay in the session. Saving one in the Keychain or in the Secret Service is an explicit choice.
- A remote address uses verified TLS. SQLN never uses an unverified TLS connection.
- A command such as `ssh` or `kubectl` can run before a connection.
- A new destination, project path, or command needs your trust before use.

Read [Security](docs/SECURITY.md) for [password storage](docs/SECURITY.md#password-storage), [TLS](docs/SECURITY.md#tls),
[the command before a connection](docs/SECURITY.md#command-before-a-connection), and [local data](docs/SECURITY.md#local-data-and-diagnostics).

## Local MCP assistant

Keep SQLN open and configure your client to start `sqln mcp` through stdio.
The bridge discovers instances, including instances without a project. Each client needs approval in SQLN once per run of SQLN.
Agents can read loaded results, execute read-only queries, propose SQL edits, and use metadata and analysis tools.
Tools wait for their result, so one call returns the rows of a query.
**Full access** also lets the agent write to the database. Production runs and writes without `WHERE` still ask you.

See [MCP setup, tools, and security](docs/MCP.md) for global Claude Code and OpenCode configuration.
**Settings > MCP** turns MCP on or off and sets the default and the maximum access, per project or globally.

## Command-line reference

SQLN also works without the terminal interface:

```sh
sqln app.db --execute "SELECT * FROM users" --output csv > users.csv
sqln describe app.db users --output json
sqln watch -c shop --execute "SELECT count(*) AS n FROM jobs WHERE state = 'failed'" --when "n > 0" --exec 'notify-send "failed jobs"'
sqln connections list
sqln connections test production
sqln help kafka
```

![The topic of a command of `sqln help`](docs/images/cli-help.png)

![The structure of a table written by `sqln describe`](docs/images/cli-describe.png)

| Topic | Section of [the command-line guide](docs/CLI.md) |
|---|---|
| All commands and options | [Commands and options](docs/CLI.md#commands-and-options) |
| Connection texts and their options | [Connection texts](docs/CLI.md#connection-texts) |
| Saved connections and shell completions | [Saved connections](docs/CLI.md#saved-connections-and-shell-completions) |
| Schema without the interface | [Schema](docs/CLI.md#schema-without-the-terminal-interface) |
| Scripts, CI, passwords, and exit statuses | [Execution](docs/CLI.md#execution-without-the-terminal-interface) |
| A read that repeats and reacts to its result | [Watch a result](docs/CLI.md#watch-a-result) |

## Troubleshooting

| Problem | What to check |
|---|---|
| `sqln` is not found | Add Cargo's executable folder to `PATH`, or use `cargo run --release --locked` |
| A shortcut does not arrive | Use `Ctrl+W` alternatives, or open the palette with `Ctrl+W :` |
| Copy or paste behaves differently on macOS | `Cmd+C` copies the terminal selection; `Ctrl+C` copies the SQLN selection |
| Native mouse selection does not work | SQLN captures the mouse; iTerm supports native selection while you hold `Option` |
| Icons appear as empty boxes | Choose Unicode icons, or install and select a Nerd Font |
| Theme colors look wrong | Choose `ansi`, or use `NO_COLOR=1 sqln` |
| An error has a `Hint:` line | The failure comes from a setting of the connection or a rule of the server. The hint names the field to change, or the administrator to ask |
| A remote connection fails TLS verification | Check the hostname, CA chain, system clock, and configured CA file. A certificate error never falls back to no TLS |
| SQLN asks "Connection without TLS", or Messages shows "SQLN connected without TLS" | The remote server has no TLS. Turn on TLS on the server, or set TLS to **Off** (`sslmode=disable`) to make the choice explicit |
| The Linux vault is unavailable | Check the session D-Bus and Secret Service; use session-only passwords if necessary |
| SQLite cannot open a file | Check that the file exists and that its folder and file permissions allow access |
| A result contains fewer rows than expected | Check the row cap, page controls, and result-memory budget |
| A temporary table disappears | Keep dependent statements in one script or transaction; pooled sessions reset between executions |
| A query continues after Stop | Cancellation needs a database response; inspect server activity and transaction state |

## Known limitations

- Local syntax warnings use a parser, not the database. They can miss errors or flag valid extensions, including some MySQL routines. See [syntax warnings](docs/ui/02-console-view-2.md#local-sql-syntax-warnings) for limits.
- Windows support is not part of the current CI or binary matrix.
- A `:memory:` SQLite or DuckDB database lives in the single session of its connection: a disconnect or the end of the application loses it.
- A data file opens as a view in a DuckDB database in memory: a disconnect loses the other tables of that database. SQLN refuses a data file path with `*`, `?`, or `[`, because DuckDB reads it as a pattern.
- DuckDB lacks schema compare, ER diagram, the DDL window, `EXPLAIN`, grid editing, and foreign-key reads. A read-only DuckDB connection opens the file with `access_mode = READ_ONLY`; the global read-only preference refuses a write in the connector instead, because a DuckDB connection cannot change its access mode. The bundled build compiles DuckDB and makes the first build long.
- A DuckDB console can `ATTACH` other databases. Their schemas appear in the explorer with the `catalog.schema` name, and SQLN opens their tables with the catalog name, because a schema name alone cannot reach them. An `ATTACH` is not saved in the database file: it ends when the connection closes. A local DuckDB schema whose own name has a dot does not open, because SQLN reads the dot as the catalog separator.
- Databricks connections read and run SQL only: they have no transactions, grid editing, query parameters, `EXPLAIN`, ER diagram, or schema compare. They accept a personal access token only. The API keeps no session, so `SET` and `USE` in a console do not reach the next statement; choose the schema in the explorer. The explorer lists Unity Catalog schemas as `catalog.schema`, without `hive_metastore`.
- Trino connections read and run SQL only: they have no transactions, grid editing, `EXPLAIN`, ER diagram, or schema compare. The server keeps no session, so each statement carries the user, the catalog, and the schema. The **Catalog** of the connection gives the tables of the explorer; without it, the explorer is empty, and a statement names `catalog.schema.table`. A password goes only over TLS, and SQLN refuses to send it over plain HTTP. A stop sends a `DELETE` to the next page of the query.
- ClickHouse connections read and run SQL only: they have no transactions, grid editing, query parameters, `EXPLAIN`, ER diagram, or schema compare. The structure tab shows only the columns. A session keeps `SET` and temporary tables between its statements, but ClickHouse ends an idle session after its `session_timeout` (60 seconds by default), and the pool cleanup starts a new one. A statement with its own `FORMAT` clause shows each line of the answer in one `result` column. A statement without a result shows no count of changed rows.
- MongoDB connections run a subset of the `mongosh` syntax, without JavaScript. They have no transactions, grid editing, query parameters, ER diagram, schema compare, or import. A collection tab shows one `document` column; **Filter** takes a filter document and **Order** a sort document. `use` is refused: choose the database in the console selector. A connection has one host. See the [MongoDB guide](docs/MONGODB.md#limits).
- Elasticsearch and OpenSearch connections take REST requests and SQL. They have no transactions, grid editing, plan, ER diagram, schema compare, or export of all rows. An import uses `_bulk` without **All or nothing**. A structure tab has one page, and a comment cannot stand on the line of a method. There is no AWS SigV4. See the [Elasticsearch guide](docs/ELASTICSEARCH.md#limits).
- Loki connections run LogQL and REST. Use `TAIL` for live logs with `time`, `line`, and `labels` columns. See the [Grafana Loki guide](docs/LOKI.md).
- Prometheus connections run PromQL and REST requests. They have no transactions, grid editing, query parameters, import, ER diagram, schema compare, or click sort. The test stack uses Prometheus 3; Prometheus 2.x, Mimir, Thanos, and VictoriaMetrics are best effort. See the [Prometheus guide](docs/PROMETHEUS.md#limits).
- Redis and Valkey connections run commands and show the keys with their values. They have no transactions, no grid editing, no query parameters, and no AI completion. `MONITOR`, the replication commands, and Pub/Sub grow their result live until **Stop**. See the [Redis and Valkey guide](docs/REDIS.md).
- Cassandra and ScyllaDB connections run CQL. They have no transactions, grid editing, `EXPLAIN`, ER diagram, schema compare, or import. A read-only connection runs only `SELECT`, `DESCRIBE`, `LIST`, and `USE`. CQL has no `OFFSET`, so a late page of a table tab reads the earlier rows again. **Stop** ends the wait only. See the [Cassandra and ScyllaDB guide](docs/CASSANDRA.md#limits).
- libSQL connections use the SQLite rules: transactions, grid editing, query parameters, `EXPLAIN QUERY PLAN`, ER diagram, and schema compare. The server cannot stop a statement: **Stop** ends the wait, and SQLN closes the session. A result arrives in one answer, inside the memory limit. The server closes an idle session after a short time; an open transaction then ends without a commit, and SQLN shows the reason. `sqld` refuses temporary tables and many `PRAGMA` statements. A read-only libSQL connection refuses a write in the connector, because the server has no read-only session.
- Grid editing changes, inserts, and deletes rows of keyed table tabs. Use SQL for bit columns or other grids.
- Parquet export maps declared integer, float, and decimal columns to Arrow numeric types; untyped numeric columns are inferred from the first batch. XLSX writes through a seekable stream.
- Transfer copies the rows of a table tab with its applied filter, or the loaded rows of a console result, into an existing target table. Target generated columns stay out, upsert needs the target primary key, and the target connection needs transactions. It does not create a target table.
- `--output` accepts `csv`, `json`, `markdown`, and `parquet`; XLSX writes from the export dialog only.
- A console linked to an external `.sql` file lives in the session only: closing SQLN closes it, and the file keeps its text. The file must be UTF-8, and the link has no autosave: `Ctrl+S` and the close questions write it.
- There is no integrated SSH client, native IAM authentication, or Kerberos authentication. Use a [command before the connection](docs/SECURITY.md#command-before-a-connection) for `ssh` or a proxy, and a [password command](docs/SECURITY.md#password-command) for the token of Amazon RDS IAM, Cloud SQL IAM, or Azure AD (PostgreSQL and MySQL).
- With a command before the connection, Databricks downloads large results from cloud storage without that command. The HTTP sources use HTTP/1.1 and no system proxy, and libSQL ignores a `base_url` of the server.
- MariaDB has no tree plan, so `Ctrl+W E` shows the error of the server. MySQL has no tree plan for a write on one table.
- CockroachDB has no JSON plan, and TiDB has no tree plan, so `Ctrl+W E` shows the error of the server. A manual `EXPLAIN` in a console still works.
- Lock waits show the error of the server on CockroachDB and TiDB: CockroachDB has no `pg_blocking_pids`, and TiDB has no `sys.innodb_lock_waits`. On CockroachDB, the error adds that the server is not PostgreSQL.
- CockroachDB lists its server sessions, but the cancel and end commands show the error of the server, because it has no `pg_cancel_backend` or `pg_terminate_backend`; the error says so. Use `CANCEL QUERY` or `CANCEL SESSION` in a console.
- The explorer hides the `crdb_internal` schema of CockroachDB and the `METRICS_SCHEMA` schema of TiDB with the other system schemas. A user schema with one of these names stays hidden too.
- PostgreSQL `COPY TO STDOUT` in the binary format is refused, and `COPY FROM STDIN` runs alone and reads a file of the client. `COPY ... PROGRAM` and `COPY` to a server file follow the rules of the server. See [Consoles](docs/CONSOLES.md#copy-with-the-client).
- An ER diagram exports only to SVG, with no PNG. The zoom changes the columns of each box, not the size of the picture. The Mermaid copy and the SVG hold the boxes with the level of detail on screen.
- The lock waits of MySQL and MariaDB show InnoDB row locks from `sys.innodb_lock_waits`, without metadata locks. MariaDB needs version 10.6 or newer for that view. The age of a PostgreSQL wait is the age of the waiting query.
- The DDL of a PostgreSQL table that SQLN writes leaves out partitions, inheritance, comments, grants, the owner, storage options, policies, and triggers. MySQL gives the DDL of a routine or a trigger only with the privilege to see it.
- Key navigation acts only in a table tab. A console result does not tell the table of a column.
- Query parameters support SQLite, DuckDB, PostgreSQL, and MySQL consoles, and the SQL statements of Elasticsearch, with scalar values. Table filters, Redis, and Valkey have none.
- Search in results covers loaded rows only. Exporting all rows can issue a new read.
- Import cannot create a table or update rows on ClickHouse, Databricks, or the document databases. A MyISAM table cannot undo an import.
- Conventional undo uses `undoLimitBytes`, with 64 MiB per console by default. The newest undo and redo steps stay even above that limit.
- Vim undo and redo keep up to 100 full-text entries each, without a memory budget. Large scripts can use substantial memory.
- Native terminals, clipboard behavior, network disks, real network failures, and desktop vault prompts need further manual validation.
- Workflow builds do not provide signing or notarization.

## Development and automation

### Local checks

```sh
make fmt     # Format Rust code.
make lint    # Check formatting, test files, unused pub code, and Clippy.
make test    # Run tests without requiring database servers.
make check   # Run lint and the complete default test suite.
make audit   # Check the dependencies for security advisories. Needs cargo-deny.
make bench   # Print the performance and memory reports and run the latency targets.
```

Development builds, Clippy, and tests use level-one optimization without debug info.
The test profile inherits the development profile to reduce duplicate dependency builds.
Debug assertions and incremental compilation stay enabled.
Set `CARGO_PROFILE_DEV_DEBUG=2` or `CARGO_PROFILE_TEST_DEBUG=2` when a backtrace needs symbols.
Use consistent profiles and compiler flags across agent commands to reuse the cache.
These settings do not remove existing build artifacts.
Test binaries run in parallel, with one binary per two logical CPUs and four test threads each.
The checks of formatting, test files, and unused `pub` code run first, before compilation.
`make lint P=sqln-ui` runs Clippy on one package.
`make test P=sqln T=sqln F=persist::` runs one package, one test target, or the tests whose name contains a filter.
`T` is a test target name: `sqln` for `tests/`, `sqln_<crate>` for the tests of a crate.
With `P`, `T`, or `F`, `cargo test` runs the selection and `make test` fails when no test matched.
Without them, the complete default suite runs and prints one summary line.
The under-20-second target applies to local checks with an up-to-date build cache, without database servers.
The first build takes longer, especially when Cargo compiles bundled DuckDB.
Database-dependent tests skip when their environment is absent. A passing local check alone does not prove database integration.
Native-vault tests require explicit authorization. Performance tests do not run as benchmarks in the default debug suite.

A shared compiler cache shortens clean builds after the first one, for example in a second clone.
[sccache](https://github.com/mozilla/sccache) is optional; the repository does not configure it.
To use it on your machine, put this in `~/.cargo/config.toml`:

```toml
[build]
rustc-wrapper = "sccache"
```

sccache does not cache incremental builds, so it helps clean and release builds more than edit-and-test cycles.
The `cc` crate follows the Rust wrapper for the bundled DuckDB. Set `CMAKE_C_COMPILER_LAUNCHER=sccache` and `CMAKE_CXX_COMPILER_LAUNCHER=sccache` to cache the librdkafka build too.

`make screenshots` writes the images of the documentation again, and `S=settings` writes only one group. It needs macOS or Linux and one font. See [Screenshots of the documentation](scripts/screenshots/README.md).

### Database integration

Docker Compose is required. The test stack uses disposable databases and loopback-only ports.

```sh
make test-integration
make test-integration DB="sql mongodb"
make test-integration TLS=1
```

The command builds the tests first. Then it runs one group of databases at a time: it starts the databases of the group, runs only the tests that use them, and removes the databases with their volumes.
The groups are `sql` (PostgreSQL, MySQL, CockroachDB, TiDB), `redis` (Redis, Valkey), `kafka` (Kafka, Schema Registry), `http` (ClickHouse, Trino, libSQL), `mongodb`, `search` (Elasticsearch, OpenSearch), `metrics` (Prometheus), `logs` (Loki), and `cql` (Cassandra, ScyllaDB). `DB` selects groups; without it, all groups run.
The command does not run the tests without a database. `make test` runs them.
When you add a database test, add its target or module to the group plan in `scripts/test-integration.sh`.
The command fails when a filter of the plan matches no test. It also fails when a test skips, unless the group leaves out its variable on purpose, such as the variable of another group, or `SQLN_TEST_TLS` without `TLS=1`. A test that skips must print `skipped: ` with the name of its variable.
The stack includes CockroachDB and TiDB for the compatible servers. YugabyteDB has no service, because its image is large; check it manually.
It also includes ClickHouse, a libSQL server (`sqld`), MongoDB, Elasticsearch, OpenSearch, Cassandra, ScyllaDB, Prometheus, and Loki. Turso has no service; check it manually.

`TLS=1` gives the TLS coverage. It creates disposable test certificates, starts the TLS services of each group with the group, and sets `SQLN_TEST_TLS=1`, so no TLS test skips.
The TLS services are PostgreSQL, MySQL, Redis, MongoDB, Elasticsearch, ScyllaDB, Prometheus, and Loki endpoints. One group runs at a time, so a Docker with little memory can run them.
The certificate script replaces `.test-certs/` with disposable test certificates. Never use them outside the test stack.

The CI runs `make test-integration TLS=1`: each group, one at a time, with its TLS services.
`scripts/test-integration.sh --running` runs the plan of all groups one time on services that already run. Start them first.

### Continuous integration

[`.github/workflows/ci.yml`](.github/workflows/ci.yml) runs on pushes to any branch, including `main`, and on pull requests from forks:

- Formatting, Clippy, and the default test suite on Linux and macOS.
- The dependency audit of `make audit`.
- Database integration on Linux, one group at a time, with PostgreSQL, MySQL, Redis, Valkey, Kafka, the Schema Registry, ClickHouse, libSQL, MongoDB, Elasticsearch, OpenSearch, Cassandra, ScyllaDB, Prometheus, Loki, and TLS endpoints. Each group starts only its services, runs its tests, and removes the services with their volumes. The logs of a group that does not start are printed.
- sccache on every job, which keeps the Rust and C compiler outputs in the GitHub Actions cache.

A pull request from a branch of this repository does not start another run. It shows the checks of its branch commit.
Those checks test the commit, not a temporary merge with `main`. A merge into `main` starts a new push run.
A pull request from a fork has no push run here, so the pull request starts the jobs.
Tag pushes do not start this workflow.

CI does not run benchmarks or authorized native-vault probes.
It does not replace real-terminal or desktop-vault checks.

### Manual binary builds

[`.github/workflows/binaries.yml`](.github/workflows/binaries.yml) supports manual builds through **workflow_dispatch**.
A manual build does not publish a release, even when you select a tag.
GitHub shows **Run workflow** after the workflow exists on the default branch.

1. Open the repository's **Actions** tab.
2. Select **Build binaries**.
3. Select **Run workflow** and the source ref.
4. Download the artifact for your platform after the job completes.
5. Extract the downloaded artifact ZIP.
6. Verify the archive checksum with `shasum -a 256 -c <archive>.sha256`.
7. Extract the `.tar.gz` archive.
8. Run `./sqln --version` inside the extracted folder.

Each archive includes `sqln`, this README, both license files, and build information with the source commit and Rust version.
Artifacts remain available for 14 days, subject to repository retention settings.
Checksums detect changed archive bytes; they are not signatures or proof of publisher identity.

The workflow builds and checks `--help` and `--version`. Run CI for the same commit before distributing an artifact.
It does not publish to crates.io, sign binaries, or notarize macOS builds.
No additional publishing or signing secrets are required.

### Releases

Pushing a tag that starts with `v` starts the two binary builds in the same workflow.
After both builds pass, a separate job verifies checksums and publishes a GitHub Release for that tag.
The release includes the two `.tar.gz` archives, their checksum files, and generated release notes.

**A version-tag push authorizes public release publication.** Do not push the tag until the version is ready.
The workflow does not wait for branch CI. Confirm its success for the same commit before creating a release tag.

1. Update the package version in `Cargo.toml` and `Cargo.lock`.
2. Commit the version change.
3. Push the commit.
4. Confirm that its CI checks pass.
5. Create the matching tag, such as `git tag v0.1.0`.
6. Push the tag with `git push origin v0.1.0`.
7. Download the archives from the repository's **Releases** page after the workflow completes.

The release job alone has `contents: write` permission. It uses GitHub's built-in `GITHUB_TOKEN`.
Build jobs have read-only repository access. Manual runs skip the release job.
A failed build prevents publication. This process does not publish to crates.io or sign or notarize binaries.

### Contributing

Keep changes small and add tests for changed behavior. Run `make check` before submitting a change.
Run integration tests when a change affects connectors or database integration.
Coding agents read the rules in `AGENTS.md` and the recipes in `.agents/skills/`. `.claude/skills` is a symbolic link to that folder. On Windows, turn on Developer Mode and clone with `git clone -c core.symlinks=true`, so Git makes the link and not a text file.
Report the OS, terminal, SQLN version, and reproduction steps for a defect. Remove secrets from reports and sample SQL.

## Documentation

The site at <https://toninho09.github.io/sqln/> shows SQLN with recorded screens that you can control. Its [documentation](https://toninho09.github.io/sqln/introduction.html) is these documents with a menu and a search. `make docs-serve` builds the site and serves it on your computer.

- [Getting started](docs/GETTING_STARTED.md): a first session with screenshots.
- [Connections](docs/CONNECTIONS.md): the connection form, field by field.
- [Consoles and execution](docs/CONSOLES.md): editor, runs, parameters, history, and transactions.
- [Data](docs/DATA.md): tables, edits, copy, analysis, export, and import.
- [Settings](docs/SETTINGS.md): preferences, themes, shortcuts, and files.
- [Command line](docs/CLI.md): options, connection texts, and execution without the interface.
- [Security](docs/SECURITY.md): passwords, TLS, and the command before a connection.
- [Feature map](docs/FEATURE-MAP.md): features and their source files.
- [Keyboard reference](docs/KEYMAP.md): complete navigation and shortcut guide.
- [Architecture](docs/ARCHITECTURE.md): execution, storage, credentials, and module rules.
- [Decisions](docs/DECISIONS.md): approved choices and tradeoffs.
- [UI reference](docs/UI.md): interface structure and layouts.
- [Kafka guide](docs/KAFKA.md): setup with SASL and the Schema Registry, reads and filters, query examples, and troubleshooting.
- [MongoDB guide](docs/MONGODB.md): setup and sign-in, the shell subset, the grid, query examples, and troubleshooting.
- [Elasticsearch guide](docs/ELASTICSEARCH.md): setup and sign-in, REST requests, SQL, index tabs, the import, query examples, and troubleshooting.
- [Grafana Loki guide](docs/LOKI.md): setup and sign-in, LogQL with query examples, range queries, live logs, the explorer, and troubleshooting.
- [Redis and Valkey guide](docs/REDIS.md): the connection, the key explorer and the value views, the commands, the live reads, and the limits.
- [Prometheus guide](docs/PROMETHEUS.md): setup and sign-in, PromQL with query examples, the range clause, the range bar, the lists, and troubleshooting.
- [Cassandra and ScyllaDB guide](docs/CASSANDRA.md): setup and sign-in, CQL, keyspaces, parameters, table pages, query examples, and troubleshooting.
- [AI completion](docs/AI_COMPLETION.md): setup, providers, limits, and consent.
- [Local MCP assistant](docs/MCP.md): client setup, tools, and security.
- [Consolidated plan](docs/INITIAL_PLAN.md): scope, implementation state, and pending release checks.
- [Technical test results](docs/RESULTS.md): initial driver and terminal investigations.
- [External tools research](docs/TOOLS.md): how other tools solve the same points.
- [Pagination validation](docs/PAGINATION-VALIDATION.md): pagination checks and their limits.

## License

SQLN is available under either the [MIT license](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE), at your option.
