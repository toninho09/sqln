# SQLN

A terminal database client with several connections, SQL consoles, and table tabs.

SQLN brings an editor, a database navigator, and a results grid into one terminal.
Use familiar editor keys or Vim mode. Keep scripts with a project, or use global connections across projects.

**Databases:** SQLite, DuckDB, PostgreSQL, MySQL, Redis, Valkey, Kafka with the Schema Registry, Databricks SQL warehouses, ClickHouse, libSQL (Turso and `sqld`), MongoDB, Elasticsearch or OpenSearch, and Cassandra or ScyllaDB.

**Compatible servers, best effort:** CockroachDB and YugabyteDB with the PostgreSQL type, and MariaDB and TiDB with the MySQL type. Use their `postgresql://` or `mysql://` connection text. Neon, Supabase, AlloyDB, and TimescaleDB run PostgreSQL, so they use the PostgreSQL type. See the [known limitations](#known-limitations).

> SQLN is in development. This repository supports source installation and unsigned workflow binaries.
> Review the [known limitations](#known-limitations) before use with important data.

![SQLN SQL console with a highlighted query, database navigator, and results grid](docs/images/query-console.png)

*Write SQL, browse the catalog, and inspect results in one terminal.*

## Contents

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
- **Catalog autocomplete.** Complete schemas, tables, views, columns, aliases, SQL keywords, built-in types, and functions with signatures.
- **SQL tools.** Format statements, toggle comments, and generate SQL templates from the navigator.
- **Local syntax warnings.** Check SQL after a typing pause, without executing it. Open full warnings from the command palette.
- **AI explanations.** Ask the configured AI provider to explain the last error of a console, or the plan on screen. The answer shows in a window, never in the editor.
- **Query parameters.** Write `:name` values, fill the panel under the editor, and run with native bindings that keep values out of the SQL text.
- **Table browsing.** Apply SQL filters, filter by the value of a cell, sort columns, move between pages, and count rows on request.
- **Grid editing.** Change, insert, and delete table rows locally, review the SQL, and apply checked changes in one transaction.
- **Key navigation.** Go from a row to the row that its foreign key reads, or to the rows of other tables that read it.
- **Database objects.** See routines, sequences, triggers, and types in the navigator, and open the DDL of an object in a new console.
- **Table statistics.** See sizes, row estimates, scan counts, and maintenance dates of a table in its structure tab. PostgreSQL and MySQL only.
- **Results inspection.** Select cells, search loaded rows, inspect a row vertically, and format JSON values.
- **Local analysis.** Profile a column, draw text charts, and compare two console executions without another query.
- **Export.** Write CSV, TSV, JSON, JSON Lines, or SQL inserts from the export dialog.
- **Copy as.** Copy cells as CSV, JSON, a Markdown table, SQL inserts, or an `IN` list.
- **Import.** Load CSV, TSV, JSON, or JSON Lines into a table, with column mapping and a preview.
- **Execution controls.** Run a statement, a selection, or a script, with row limits, deadlines, and cancellation.
- **Auto-refresh.** Repeat the last run of a console, or the page of a table, at a fixed interval.
- **Query plans.** See the plan of a statement as a tree, with the share of each node.
- **Server sessions.** List the sessions of PostgreSQL or MySQL, cancel a query, or end a session.
- **Lock waits.** See which session blocks which on PostgreSQL or MySQL, and cancel or end the session that blocks.
- **ER diagrams.** Draw the tables and foreign keys of a schema or a table, and copy the diagram as Mermaid text.
- **Compare.** Compare table structures or data across SQL connections, and open a sync script without running it.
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

Browse rows in a table tab, set the sort order, and load the next page without changing your SQL console.

![SQLN table browser showing orders sorted by total, with page controls and database objects in the navigator](docs/images/table-browser.png)

### Export

Choose the output format, rows, file, and formatting options before writing an export.

![SQLN export dialog with CSV, TSV, JSON, JSON Lines, and SQL INSERT formats](docs/images/export-dialog.png)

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

Each database driver is a Cargo feature: `postgres`, `mysql`, `sqlite`, `duckdb`, `redis`, `kafka`, `databricks`, `clickhouse`, `libsql`, `mongodb`, and `elasticsearch`. All are on by default. A build with fewer drivers compiles faster and is smaller. DuckDB and Kafka take the most time to compile.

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
The suffixes are `.csv`, `.tsv`, `.json`, `.jsonl`, `.ndjson`, and `.parquet`. A saved DuckDB connection takes such a file too.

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

For PostgreSQL and MySQL, SQLN asks for a password when the URI omits it in an interactive terminal.
For password-protected Redis, Valkey, or Kafka with SASL, use the connection form to enter the password without shell-history exposure.
For Databricks, type a personal access token in the **Token** field of the form. The path of the connection text is the start catalog, and `warehouse=<id>` is the SQL warehouse.
ClickHouse uses its HTTP interface. The default port is 8123; ClickHouse Cloud uses 8443, so write the port in the connection text. The path is the start database.
For Turso, type the database token in the **Token** field of the form. A connection text has no database path, because each libSQL database has its own URL. A local `sqld` runs without a token, for example `libsql://127.0.0.1:8080`.
MongoDB uses port 27017. The path is the start database of the consoles, `test` without a path, and also the authentication database without `authSource`. Write one host: for a replica set, add `replicaSet=<name>`, or use `mongodb+srv://`, which uses TLS unless the text has `tls=false`. The connection text also accepts `authSource`, `authMechanism`, `readPreference`, `retryWrites`, `retryReads`, `w`, `appName`, `directConnection`, and `tls=true|false`. The **SRV record** field of the form is the `+srv` form.
Elasticsearch and OpenSearch use port 9200, with `elasticsearch://` or `opensearch://`. A user is optional. `auth=apikey` reads the password as an API key, and `cloud_id=<id>` gives the host of an Elastic Cloud deployment, always with TLS.
Cassandra and ScyllaDB use port 9042, with `cassandra://` or `scylladb://`. A user is optional. The path is the keyspace of the consoles, and it keeps the case that you write. SQLN uses each node of the cluster.

A command-line connection lasts for the session only. It does not create a saved connection or saved consoles for that target.

A command-line target also takes the options of the connection form, as flags or as URI parameters:

```sh
sqln app.db --read-only --busy-timeout 10 --foreign-keys on
sqln 'postgres://alice@db.example.com/app' --production --pool 2 --sql-timeout 0
sqln 'mysql://alice@db.example.com/app?read_only=true&connect_timeout=5'
sqln 'kafkas://kafka.example.com:9093?registry=https://registry.example.com' --registry-user reader --max-scan 5000
```

| Flag | URI parameter | Applies to |
|---|---|---|
| `--read-only` | `read_only=true` | All, except Kafka |
| `--production` | `production=true` | All |
| `--pool <n>` | `pool=<n>` | All |
| `--connect-timeout <s>` | `connect_timeout=<s>` | Network connections |
| `--sql-timeout <s>` (0 removes the limit) | `sql_timeout=<s>` | All |
| `--idle-timeout <s>` (0 keeps sessions open) | `idle_timeout=<s>` | All |
| `--foreign-keys on\|off` | — | SQLite |
| `--busy-timeout <s>` | — | SQLite |
| `--registry-user <user>` | `registry_user=<user>` | Kafka with `registry=` |
| `--max-scan <n>` | `max_scan=<n>` | Kafka, not with `--execute` or `describe` |
| `--batch-messages <n>` | `batch_messages=<n>` | Kafka, not with `describe` |
| `--batch-bytes <n>` | `batch_bytes=<n>` | Kafka, not with `describe` |

Set each option in the URI or in its flag, not in both. The options need a target: a saved connection keeps the options of its form.
The exception is `--read-only`: `sqln --connection production --read-only` keeps that connection read-only for this start, and saves nothing. The form shows the saved value.
With `--registry-user`, SQLN asks for the Schema Registry password on the terminal.
The URI field of the connection form refuses these parameters; use the form fields there.
To save a connection, start `sqln` and add it through the navigator.

**Do not place passwords in shell commands.** A URI password can appear in shell history and process arguments.

### Use a saved connection

1. Start `sqln`.
2. Press `Ctrl+W`, then `h`, to focus the navigator.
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

The home screen groups connection tasks and saved work. It shows your effective shortcuts.
Use the **Open a SQL file** command through the palette, or assign it a shortcut.
SQL files require a connection. Opening a file does not execute it.
Saved consoles and scripts without a connection keep separate lists.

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

Kafka accepts a read-only SELECT subset. It does not need a SQL server or ksqlDB:

```sql
SELECT *
FROM orders
START AT EARLIEST
WHERE value.status = 'failed'
LIMIT 100
SCAN 50000;

SELECT timestamp, key, value.customer.id AS customer_id
FROM orders
EMIT CHANGES;

SELECT key, value.items[*].sku AS skus, SIZE(value.items) AS count
FROM orders
WHERE 'vip' IN value.tags;

SELECT key.id AS id, value.price * value.qty AS total, COALESCE(value.nick, value.name) AS name
FROM orders
WHERE ANY i IN value.items SATISFIES i.sku = 'a' AND i.qty > 2 END
  AND headers.source IN ('web', 'app')
  AND timestamp >= '2026-11-10T12:00:00Z';
```

- Plain SELECT uses a finite read, as CONSUME. It starts at EARLIEST by default.
- EMIT CHANGES uses a continuous read, as TAIL. It starts at LATEST by default and waits until **Stop**.
- Use `START AT OFFSET 1500` or `START AT TIMESTAMP '2026-11-10T12:00:00Z'` for another start. `PARTITION 2` restricts the read to one partition.
- LIMIT caps matching rows. SCAN caps examined messages. EMIT CHANGES accepts neither; its live row cap removes the oldest rows.
- Select `*` or a list of values, each with an optional `AS alias`. A value is a message column, a field such as `value.customer.id`, `key.id`, or `headers.trace`, a literal, arithmetic, or a function. Missing paths, tombstones, and values without JSON return NULL. Whole columns keep bytes and NULL unchanged.
- A path reads list items: `value.items[0]`, `value.items[-1]` (the last item), and `value.items[*].sku`. A column with `[*]` shows a JSON list of the found values.
- SELECT can span lines. End it with `;` before another statement. A final SELECT can omit `;`. Use `#` at the start of a line for comments.
- A name with spaces, dots, or brackets goes between double quotes after the dot: `value."order id"`.
- Filters still run locally. Joins, aggregates, and ORDER BY are not supported. Reads have no global order across partitions.

The native commands remain available, one per line. Each command only reads:

```text
TOPICS
PARTITIONS orders
CONSUME orders FROM earliest WHERE value.customer.id = 42 AND key CONTAINS 'eu' LIMIT 100
CONSUME orders PARTITION 2 FROM @2026-11-10T12:00:00Z SCAN 50000
TAIL orders WHERE value.status = 'failed'
GROUPS
GROUP billing
```

- `CONSUME` reads to the last message of each partition at its start. `TAIL` waits for new messages until **Stop**.
- `FROM` takes `earliest`, `latest`, an offset, or `@` and a UTC time.
- Both SELECT and the native commands use the same filter in SQLN, after the decoding. A condition compares two values with `=`, `!=`, `<`, `<=`, `>`, or `>=`, such as `value.paid < value.total` or `key = 'a'`. Use `AND`, `OR`, `NOT`, and parentheses.
- Other conditions: `IS [NOT] NULL` (absent or null), `IS [NOT] MISSING` (absent), `[NOT] IN ('a', 'b')`, `'vip' IN value.tags`, `[NOT] BETWEEN 1 AND 5`, `[NOT] LIKE 'a%'`, `[NOT] ILIKE 'a%'` (without case), `CONTAINS 'text'` (without case), and `MATCHES 'regex'`.
- `ANY i IN value.items SATISFIES <condition> END` is true when one item matches all of the condition. `EVERY … END` needs all items.
- Values: `partition`, `offset`, `timestamp` (compare it with a UTC time in quotes), `key`, `value`, `headers`, `schema`, fields, `+ - * / %` with spaces, `||` for texts, `CAST(x AS NUMBER|TEXT|BOOLEAN)`, and `CASE WHEN … THEN … ELSE … END`.
- Functions, with the rules of Postgres: `LOWER`, `UPPER`, `LENGTH`, `SIZE`, `COALESCE`, `TYPEOF`, `SPLIT_PART`, `SUBSTRING`, `LEFT`, `RIGHT`, `TRIM`, `LTRIM`, `RTRIM`, `REPLACE`, `REGEXP_REPLACE`, `CONCAT`, `CONCAT_WS`, `OCTET_LENGTH`, `ABS`, `ROUND`, `FLOOR`, `CEIL`, `GREATEST`, `LEAST`, `NULLIF`, `KEYS`, and `ARRAY_TO_STRING`.
- Time: `NOW()`, `INTERVAL '1 hour'`, `TO_TIMESTAMP` (seconds), `TO_TIMESTAMP_MS`, `EPOCH`, `EPOCH_MS`, and `TO_CHAR`, such as `timestamp >= NOW() - INTERVAL '1 hour'`. A time column shows UTC text; an interval shows milliseconds.
- For lists, `value.items[*].sku = 'a'` is true when one item matches, `value.items[0:2]` reads a slice, `'vip' IN value.tags` finds an item, and `SIZE(value.items) > 2` counts the items.
- Expressions generate values on demand. Large list combinations remain available, with Stop and the normal statement timeout. Generated text buffers use the configured memory limit, including live reads, export, and streaming. An oversized projection fails without a partial row; reduce it or increase the limit.
- With a Schema Registry, Avro, JSON Schema, and Protobuf values become JSON. A value that does not decode stays as bytes, with a note in **Messages**.
- SQLN never joins a consumer group and never commits an offset. `GROUP <id>` shows the committed offsets and the lag.
- The explorer lists `topics` and `groups`. `Enter` on a topic opens its last 500 messages, newest first, with a filter field.

See the [Kafka guide](docs/KAFKA.md) for a full walk-through with more examples.

Press `Ctrl+P` for the command palette or `F1` for help in the main panels.
The palette also finds each field of the current connection and of the Settings dialog: type `pool limit` and press `Enter` to open the field.

## Keyboard guide

`Ctrl+W e` means: press `Ctrl+W`, release it, then press `e`.
The prefix menu shows the available second keys. Press `Esc` to cancel it.
Uppercase keys matter: `Ctrl+W C` and `Ctrl+W c` are different actions.

### Main actions

| Action | Shortcut |
|---|---|
| Command palette | `Ctrl+P` or `Ctrl+W :` |
| Help | `F1` or `Ctrl+W ?` |
| Change panel | `Ctrl+W h/j/k/l` or `Ctrl+W`, then an arrow |
| Next / previous main tab | `Ctrl+W n` / `Ctrl+W p` |
| Run selection or current statement | `F5` or `Ctrl+W e` |
| Run the whole script | `Shift+F5` or `Ctrl+W s` |
| Show the sessions of the server | `Ctrl+W S` |
| Show the lock waits of the server | `Ctrl+W L` |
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

The command palette also lists each table of the loaded catalogs and each saved console. It opens no connection for that list.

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

Suggestions also appear as you type. `Tab` accepts a suggestion by default; `Enter` inserts a new line.
Change **Autocomplete** in Settings if you prefer `Enter` or both keys to accept suggestions.

**AI completion** is optional. Configure it in **Settings > Autocomplete**, globally or per project.
Open suggestions, press `Up` from the first local item to select **Complete with AI…**, and use the acceptance key.
The answer shows as ghost text in the editor. Press `Tab` to accept it and `Esc` to reject it. Completion works at the cursor only and never runs generated SQL.
One OpenAI-compatible chat endpoint serves the requests, with OpenRouter as the default. Local servers use their OpenAI-compatible base. Keys use the system vault or a rotating key file.
It works in SQL and Kafka consoles. A Kafka request sends the syntax guide of the SQLN Kafka language and the fields of the topic at the cursor.
See [AI completion](docs/AI_COMPLETION.md) for consent, context limits, and configuration.

### Navigator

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
| Show server sessions | `S` |
| Generate SQL templates or the DDL | `g` |
| Copy object name | `y` |
| Disconnect | `D` |
| Remove saved password, with confirmation | `p` |

The tree filter searches loaded catalogs only. It does not open a connection to find more objects.

Under each schema, the navigator shows a group for each kind of object after the tables and views: **Routines**, **Sequences**, **Triggers**, and **Types**. An empty group does not appear.
The **DDL** entry of the `g` list, or `Enter` on an object, reads the DDL and opens it in a new console of the connection. Nothing runs.
PostgreSQL has no function that gives the DDL of a table, a sequence, or a type, so SQLN writes that text from the catalog, and a comment at the top says so.

The hint row puts common commands first and shows more commands on wider terminals. It keeps the command palette shortcut visible.
Press `Ctrl+W Space` for the current panel commands. Press `Ctrl+W Tab` for the commands of the selected explorer row.
The explorer page uses the same keys as the table above and works from any panel. Its title names the target row.
The palette offers explorer row actions only with explorer focus. Add connection and scripts without a connection stay global.

The [full key map](docs/KEYMAP.md) covers forms, dialogs, export, mouse controls, and custom shortcuts.

## Tables and results

Press `Enter` on a table or view to open its table tab.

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

### Edit table values

Grid editing supports SQLite, PostgreSQL, and MySQL InnoDB tables with a primary key.
Views, console results, binary values, key columns, identities, and generated columns stay protected.
Read-only connections do not offer editing.

1. Select a non-key cell in a table tab.
2. Press `F2` to open its value editor.
3. Change the value.
4. Press `F2` or `Ctrl+S` to keep the value locally.
5. Press `Ctrl+S` in the grid to review the pending values and SQL.
6. Press `F2` in the review to apply the changes.

Production connections ask for another confirmation.
`Ctrl+N` sets a cell to SQL `NULL`; empty text and the text `NULL` remain different.
`n` appends one pending row for insert; an empty cell of a pending row uses the table default, and a natural key stays editable.
`d` marks a row for delete, or removes a pending row; a marked row returns to its original values, and a second press removes the mark.
`Ctrl+R` opens the review. `Ctrl+D` asks before discarding pending changes.
Use the palette if your terminal does not send a `Ctrl` shortcut.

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
Closing a dirty table offers Apply, Discard, and Cancel. Pending changes stay in memory only.

Apply checks the original rows under database locks and updates all pending rows in one transaction.
A conflict or error keeps the local values and rolls back the transaction.
A confirmed commit reloads the first page, including trigger changes, without applying draft filter text.
The cursor and selection return by primary key when their rows remain on that page.
An unknown commit result blocks another apply. Verify the database, then discard the local changes and reload.
SQLN never retries a write automatically.
Triggers and functions with external or nontransactional effects cannot provide an all-or-nothing guarantee.

### Inspect, copy, and export

In a results grid:

- Press `Enter` to inspect a cell, or `r` to inspect a row vertically.
- Press `f` in a value window to toggle JSON formatting. Row windows keep JSON compact.
- Press `Ctrl+F` in conventional mode, or `/` in Vim mode, to search loaded rows.
- Copy a selection as TSV with `Ctrl+C`, or `y` in Vim mode.
- Press `C` to copy a selection as CSV, JSON, a Markdown table, SQL `INSERT`, or an `IN` list.
- Press `e` to open the export dialog.

Without a selection, copy uses the current cell. Grid search never queries the database.
CSV and Markdown copies have a header. An `IN` list takes one column and leaves out `NULL`. In a console result, `INSERT` writes `table_name`: replace it. Redis, Kafka, MongoDB, and Elasticsearch offer CSV, JSON, and Markdown.

Export supports CSV, TSV, JSON, JSON Lines, and SQL inserts.
Choose a selection, loaded rows, or all rows. An all-rows export can run a new read and observe newer data.
Only the **Export** button writes the file. `Esc` cancels the dialog. Confirm replacement before the export can replace a file.

### Analyze loaded results

Use these commands in an idle console result or table grid:

| Key | Command |
|---|---|
| `p` | Profile the current column: NULL count and percentage, distinct values without NULL, numeric min/max, and histogram |
| `b` | Choose a bar or line chart and two numeric columns |
| `D` | Compare the current result tab with another result tab of the console |

The palette and `Ctrl+W Space` offer the same commands and show custom shortcuts.
Profiles and charts use only loaded rows, or the current table page. An incomplete result carries a label.
Distinct counts use the same value equality as data comparison. Numeric min/max keep decimal precision.
Histograms and chart positions use approximate numbers; non-finite or out-of-range chart pairs stay out with a count.
Charts preserve row order. Each repeated X has its own position; X spacing does not represent numeric distance.
Line charts use consecutive sections without sampling. Scroll to see every section and its point values.

For result comparison:

1. Keep two complete results with the same columns in the console, for example two statements of the script (`#1` and `#2`).
2. In one of them, press `D` and choose the other tab.
3. Select key columns with `Enter`, and choose **Compare with selected key columns**.

Comparison requires complete data results, the same column names and order, and unique selected keys.
It reports added, removed, and changed rows; row order alone does not count as a change.
An analysis failure or memory limit cancels the report without partial differences, retries, or another query.
The current grid remains available. Pending table edits block analysis.
Press `Esc` to cancel or close, use arrows, PageUp/PageDown, or the mouse wheel to scroll, and `Ctrl+C` to copy.

### Import a file

Press `I` on a table in the navigator, or in the grid of a table tab.

1. Choose a file. The dialog detects the format and the delimiter.
2. Check the mapping in **Columns**. A column without a file column keeps its default.
3. Choose what a failure does in **Options**.
4. Check the first rows in **Preview**, and press **Import**.

| Mode | On a failed row |
|---|---|
| All or nothing | The first error undoes the whole import. This mode is the start of each dialog |
| By batch | The first error stops the import. The saved batches stay |
| Log errors | The bad row goes to a log file, and the import continues. It stops after the error limit |

The import only adds rows to an existing table.
**Record (MiB)** in **Options** limits the size of one record, with 16 as its default. An open quote or bracket ends the import at that size, with the line of the record.
The log holds the rows of the file in plain text.
A connection marked as production asks before the import.

For a `.sql` file, use **Open a SQL file as a console** in the command palette or start SQLN with `--script <file>`. Opening the file does not run it; review it and use `Shift+F5` or `Ctrl+W S` to run the script.

### Query plans

Press `Ctrl+W E` to see the plan of the selection or of the statement at the cursor.
The **Plan** tab shows a tree. The **Share** column shows the part of the work of each node.
The database does not run the statement for this plan.

Press `Ctrl+W A` (`explainAnalyze` in the palette) to run the statement and see the real time and rows of each node.
Node times include their child nodes and multiply the average loop time by the loop count.
SQLN asks first when the statement can write. On PostgreSQL, the change stays.

| Database | `Ctrl+W E` | `Ctrl+W A` |
|---|---|---|
| PostgreSQL | Cost and rows | Cost, rows, time, and loops |
| MySQL 8.0.16 or newer | Cost and rows | Cost, rows, time, and loops |
| SQLite | Steps only | Not available |

A plan uses one statement. The query history does not record plans.

### Server sessions

Press `S` in the navigator to open the sessions of a PostgreSQL or MySQL server.
Press `Ctrl+W S` in any panel to open the sessions of the connection of the current tab.
The list shows each session that the database user can see, except the session that reads the list.

- Press `q` to cancel the query of the session under the cursor. The session stays open.
- Press `K` to end the session. The database undoes its open transaction.
- Press `R` to read the list again.

SQLN asks before `q` and `K`. A read-only connection refuses both keys.
The database user needs the right to act on the sessions of other users.

### Lock waits

Press `L` in the navigator, or `Ctrl+W L` in any panel, to see the sessions of a PostgreSQL or MySQL server that wait for a lock.
Each row is one wait: the session that blocks comes first, then the session that waits, the lock, the object, and both queries.

- Press `q` to cancel the query of the session that blocks, or `K` to end it. SQLN asks first, and a read-only connection refuses both keys.
- Press `R` to read the waits again. An empty list means that no session waits.

PostgreSQL reads `pg_blocking_pids`. MySQL and MariaDB read `sys.innodb_lock_waits`, so they show InnoDB row locks only, and the database user needs grants on `sys` and `performance_schema`.

### ER diagrams

Press `d` in the navigator to draw the tables and the foreign keys of the row.
Press `Ctrl+W D` in any panel to draw the table of the current tab, or the current schema of the console.
A schema shows all its tables. A table shows the table and the tables that its keys join, one step away. A connection shows its current schema.
Each box shows the columns, their types, and the key marks. A line goes from the foreign key column to the column that it reads, and the arrow points to that table.

- Press the arrows, or `h`, `j`, `k`, and `l` in the Vim mode, to select the nearest table in a direction.
- Press `Shift` and an arrow, `PageUp`, or `PageDown` to move the view. The wheel and a drag also move it.
- Press `Enter` to open the data of the selected table, or `i` to open its structure.
- Press `K` to show only the key columns, and press it again to show all the columns.
- Press `y` to copy the diagram as Mermaid `erDiagram` text. GitHub and GitLab show that text as a diagram.
- Press `R` to read the diagram again after a schema change.

Views and the partitions of a PostgreSQL table stay out. A table of another schema shows only its name.
Redis and Valkey have no diagram.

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

### Password storage

Passwords stay in the session by default. Saving requires an explicit choice.

- **macOS:** system Keychain.
- **Linux:** Secret Service, such as GNOME Keyring, in the user session.
- **No supported vault:** SQLN can offer a global plain-text fallback after explicit confirmation.

A vault error does not silently enable plain-text storage. SQLN offers retry, session use, or cancellation.
A real Linux desktop unlock dialog still needs manual validation; container tests do not cover that dialog.

Imported destinations and new project paths require trust confirmation before stored-credential access.
Use `p` in the navigator to remove a saved password. Removing a connection asks about password deletion separately.

### TLS

Without a TLS choice, SQLN uses the automatic mode:

- A remote address uses TLS with certificate and hostname verification. When the server answers that it has no TLS, SQLN connects without TLS and writes a notice in **Messages** (stderr in batch mode).
- `localhost`, loopback IP addresses, and Unix sockets start without TLS. When the server refuses a connection without TLS, SQLN connects with verified TLS.
- A certificate or hostname error never causes a connection without TLS.
- Kafka, Databricks, ClickHouse, libSQL, Cassandra, and ScyllaDB do not retry: a remote address uses verified TLS, and a local address uses no TLS.

The automatic mode applies when the connection text has no `sslmode` and no TLS files, when the form TLS field is **Automatic**, and when `config.json` has no `tls` object.
Use `sslmode=verify-full` to require verified TLS explicitly, including for a local endpoint:

```sh
sqln 'postgres://alice@db.example.com/app?sslmode=verify-full'
sqln 'mysql://alice@db.example.com/app?sslmode=verify-full&sslrootcert=/path/to/ca.crt'
sqln 'rediss://redis.example.com/0'
sqln 'valkeys://valkey.example.com/0'
```

The form also accepts CA files and client certificates.
URI parameters include `sslrootcert`, `sslcert`, and `sslkey`; a client certificate requires both certificate and key.
MySQL client keys can use PKCS#1, PKCS#8, or SEC1 format. PostgreSQL client keys use PKCS#8 in the test setup.

SQLN does not use an unverified TLS connection. Even `sslmode=require` and `verify-ca` use full verification, and they never fall back to no TLS.
`sslmode=prefer` and `allow` are refused, because they fall back after any TLS error; omit `sslmode` for the automatic mode.
An explicit `sslmode=disable` removes TLS; use it only when the connection environment permits unencrypted traffic.
`rediss`, `valkeys`, and `kafkas` always require verified TLS.
Kafka takes `sasl=plain`, `sasl=scram-sha-256`, or `sasl=scram-sha-512` (the default) for a user, and `registry=<url>` for the Schema Registry.
Kafka takes `group=<id>` for the consumer group id of the reads, such as a group with the prefix that the cluster permits. The form has the same **Consumer group** field. Without it, the reads use `sqln-read`. SQLN never joins the group and never commits. The **Max scan** field (`maxScan` in `config.json`) sets the `SCAN` that SQLN adds to a read without its own `SCAN`, from a console or an MCP agent. Empty uses **Kafka max scan** of Settings, 100000 by default.
Kafka takes `topics=<patterns>` to show only some topics in the catalog, such as `topics=orders.*,!*.dlq`. The form has the same **Topics** field. Reads of other topics still run.
A read with a filter or with selected columns examines its messages in batches, and one task for blocking work examines each batch. **Batch messages** and **Batch bytes** in Settings (global or project; 256 and 1048576 by default) bound a batch, `batchMessages` and `batchBytes` of a connection in `config.json` replace them for that connection, and `--batch-messages <n>` and `--batch-bytes <n>` (or `batch_messages=` and `batch_bytes=` in the connection text) replace them on the command line. One message or one byte is the least. The connection form has no field for them. A larger batch pays the handoff of the task fewer times; a smaller one holds fewer messages in memory at once. A change reaches the connections that open after it. Stop still answers within one message.
Without a CA file, Kafka and MongoDB verify with the system roots only.
MongoDB reads the client certificate and its key from one PEM file: give that file as the certificate and as the key.

### Command before a connection

The **Run before connecting** field of a network connection holds one command. SQLN runs it before the first session, to reach a database behind a bastion host or a cluster:

```sh
ssh -N -o BatchMode=yes -o ExitOnForwardFailure=yes -L $SQLN_LOCAL_PORT:$SQLN_HOST:$SQLN_PORT user@bastion.example.com
kubectl port-forward service/postgres $SQLN_LOCAL_PORT:5432
```

SQLN chooses a free local port and runs the command with `sh -c`. The command gets these variables:

| Variable | Value |
|---|---|
| `SQLN_LOCAL_PORT` | The free port on `127.0.0.1` that the command must open |
| `SQLN_HOST` | The host of the connection |
| `SQLN_PORT` | The port of the connection |

Keep the host and the port of the real database in the connection. Only the TCP traffic goes to `127.0.0.1`. TLS checks the certificate for the real host name, and the password belongs to that host.

- The command must use `SQLN_LOCAL_PORT` and stay in the foreground. Do not use `ssh -f`.
- The command has no terminal, so it cannot ask for a password. Use an SSH key or an agent.
- SQLN waits until the local port accepts a connection, inside the connect limit.
- SQLN shows the command and asks for confirmation before its first run, and again when its text or the project folder changes. In batch mode, `--yes` does not give this confirmation.
- One command serves all sessions of a connection. It stops on **Disconnect**, on a change of the connection, and at the end of SQLN. A command that ended starts again at the next session.
- PostgreSQL, MySQL, Redis, Valkey, ClickHouse, libSQL, Elasticsearch, OpenSearch, and Databricks accept the command. Kafka, MongoDB, Cassandra, ScyllaDB, and sockets do not. An HTTP source needs a host name, not an IP address.

In `config.json`, the command is the `preConnect` field of the connection. An older SQLN refuses a configuration with this field.

### Local data and diagnostics

Query history is on by default. SQLN filters recognized secret-bearing statements, but SQL literals can still contain sensitive data.
Disable **Query history** when needed. This does not remove old history or saved console text.

`--log` records event kinds without SQL, result values, or passwords.
Before sharing any diagnostic file, inspect it for private paths and connection details.

## Local MCP assistant

Keep SQLN open and configure your client to start `sqln mcp` through stdio.
The bridge discovers instances, including instances without a project. Each client needs approval in SQLN once per run of SQLN.
Agents can read loaded results, execute read-only queries, propose SQL edits, and use metadata and analysis tools.
Tools wait for their result, so one call returns the rows of a query.
**Full access** also lets the agent write to the database. Production runs and writes without `WHERE` still ask you.

See [MCP setup, tools, and security](docs/MCP.md) for global Claude Code and OpenCode configuration.
**Settings > MCP** turns MCP on or off and sets the default and the maximum access, per project or globally.

## Command-line reference

```text
sqln [options] [target]
sqln <target> --execute <SQL> [--output csv|json]
sqln describe <target> [<object>] [options]
sqln connections list [--project <folder>] [--output json]
sqln connections test <name> [options]
sqln completions bash|zsh|fish
sqln mcp
sqln help [topic]
sqln version
```

`target` is one SQLite file path, one DuckDB target with the `duckdb:` scheme, one data file, or one connection URI. SQLN asks before creating a missing database file.
Supported URI schemes include `postgres`, `postgresql`, `mysql`, `mariadb`, `redis`, `rediss`, `valkey`, `valkeys`, `kafka`, `kafkas`, `databricks`, `clickhouse`, `libsql`, `mongodb`, and `mongodb+srv`.

| Option | Purpose |
|---|---|
| `--project <folder>` | Select the project root |
| `--script <file>` | Open a `.sql` file as a console at the start; it needs a target or a saved connection |
| `--execute <SQL>` | Run SQL without the terminal interface; `-` reads the script from standard input |
| `--output csv\|json` | Set the result format for `--execute` and `describe`; optional |
| `-c <name>`, `--connection <name>` | Open the interface on a saved connection, or select it for `--execute` or `describe` instead of a target |
| `--scope global\|project` | Select the scope when a saved connection name is ambiguous |
| `--schema <name>` | Read only this schema with `describe` |
| `--ddl` | Write the DDL of one object with `describe` |
| `--single-transaction` | Run the whole script in one transaction that rolls back on any failure |
| `--continue-on-error` | Keep running after a failed instruction and report every failure |
| `--yes` | Authorize protected execution and missing database creation; it does not authorize trust |
| `--password-file <file>` | Read the password of a command without the interface from a UTF-8 file |
| `--log <file>` | Write the event log |
| `-h`, `--help` | Show command-line help; after a command, show its topic |
| `-V`, `--version` | Show the version |
| `--dialect <name>` | Set `postgres`, `mysql`, `sqlite`, `duckdb`, `redis`, `kafka`, `databricks`, `clickhouse`, `mongodb`, `elasticsearch`, or `cassandra` for an unconnected console; development option |

`sqln help` prints the command-line help, and `sqln <command> --help` prints the topic of a command.
`sqln help [topic]` prints the topic `describe`, `execute`, `connections`, `completions`, or `mcp`.
`sqln help kafka`, `sqln help mongodb`, and `sqln help elasticsearch` print the syntax guide of that query language, so a script or an agent can read it.
An invalid command line prints the reason and the line `Run sqln --help for the usage.`
A start of the interface without a terminal fails and names the commands that need none.

### Saved connections and shell completions

`-c` opens the interface on a saved connection. Do not combine it with a target. With `--script`, the file opens on that connection.

`sqln connections list` writes one line for each saved connection: the name, the scope, and the kind, with a tab between them. It writes no address and no password.
`--output json` writes one array with `name`, `scope`, `kind`, `readOnly`, and `production`.
It reads the global scope and the project of the current folder. `--project <folder>` selects the project of another folder, as in the other commands.
The shell completions call it from the current folder, so they list the project of that folder.
A file with the name of a command, such as `connections`, `describe`, `help`, or `version`, needs a path, such as `./describe`.

`sqln connections test <name>` opens one session of a saved connection inside its connect limit, and closes it. It runs no SQL and creates no database.
It uses the password and the trust rules of `--execute`. In a terminal, it asks for the trust of a new destination, project, or command, so run it one time before a script or CI uses the connection.
It takes `--scope`, `--project`, `--password-file`, and `--log`.

Install the completions of your shell. They complete the commands, the options, the help topics, and the names of the saved connections.

```bash
# bash: add to ~/.bashrc
eval "$(sqln completions bash)"
```

```zsh
# zsh: add to ~/.zshrc, after compinit
source <(sqln completions zsh)
```

```fish
# fish
sqln completions fish > ~/.config/fish/completions/sqln.fish
```

### Schema without the terminal interface

```bash
sqln describe app.db
sqln describe app.db users --output json
sqln describe -c shop --schema public
sqln describe -c shop users --ddl
```

`sqln describe` without an object writes one row for each relation and object, with the columns `schema`, `name`, `kind`, and `detail`.
A saved connection with visible schemas gives those schemas and the current schema. `--schema` reads one schema.

With an object, `describe` writes the sections of the structure view, one result set for each section: columns, indexes, foreign keys, and statistics.
A source without a section leaves it out, and standard error names each section. A Kafka topic gives its field paths and types, and a consumer group has the kind `group`. Redis and MongoDB have no structure of an object.
`--ddl` writes the DDL of a table, a view, or another object, such as each overload of a function. PostgreSQL, MySQL, SQLite, and libSQL give it.

The default output is TSV with a header. `--output csv|json` selects another format.
`describe` opens a read-only session and creates no database. It uses the password and the trust rules of `--execute`, and it takes the same exit statuses.
Of the connection options, `describe` takes `--read-only`, `--connect-timeout`, `--sql-timeout`, and `--registry-user`; it refuses the others, because they change nothing in a read.

### Execution without the terminal interface

```bash
sqln app.db --execute "SELECT * FROM users" --output csv > users.csv
sqln --connection production --execute "SELECT count(*) FROM users" --output json
sqln --connection production --read-only --execute "SELECT * FROM users" --output csv
sqln --connection staging --execute "DELETE FROM logs" --output json --yes
SQLN_PASSWORD="$DB_PASSWORD" sqln --connection app --execute "SELECT 1" --output json
sqln --connection app --password-file /run/secrets/db-password --execute "SELECT 1" --output csv
sqln app.db --execute - --output csv < migration.sql
sqln app.db --execute - --single-transaction --continue-on-error < migration.sql
```

`--execute` runs one instruction or a script of several instructions, in order, on one session.
It accepts a final semicolon, comments, and the `DELIMITER` rule. Use `-` to read the SQL from standard input,
up to 10 MiB; an empty input is an invalid argument. Do not combine `--execute` with `--script` or `--dialect`.
Supply exactly one target or `--connection`. Names ignore case. Use `--scope global` or `--scope project` for an ambiguous name.
A saved connection takes one connection option, `--read-only`, for this command. It saves nothing. Kafka refuses it.
Relative paths of saved connections keep their configured base folder.

Standard output contains only CSV or JSON, and it stays empty without `--output`. CSV has a header, a comma delimiter, UTF-8, and no BOM.
JSON is one array of objects per result set, one set per line, and uses the existing export rules for numbers, binary values, and repeated names.
Several result sets are written in order: CSV repeats the header for each set.
An empty result writes the CSV header or `[]`. A command without columns leaves standard output empty and reports affected rows on standard error.
Without `--output`, every result set reports its row count on standard error.
Database notices and failures also go to standard error. Export dialog preferences do not change these formats.
CSV preserves control bytes and formula-like text. Redirect output to a file or pipe when values are untrusted.

Execution streams all rows, without the grid cap or an added `LIMIT`. The connection SQL timeout still applies.
On Unix, the statement deadline stays active through the final output flush, including blocked output after the query returns.
Notices and affected-row messages on standard error also stop after cancellation or timeout.
The default stops the script at the first failed instruction. `--continue-on-error` runs the rest and reports every failure with its number.
`--single-transaction` opens one transaction, commits when every instruction succeeds, and rolls back on any failure or signal; Redis, Kafka, MongoDB, and Elasticsearch refuse the flag.
SQLN finishes and flushes result output before the final `COMMIT`; a failure during that flush triggers rollback.
Output can reach the consumer before `COMMIT`, even when `COMMIT` later fails. A successful flush does not guarantee consumer storage.
A script that ends its own transaction makes the final `COMMIT` fail. On PostgreSQL, a failure inside the transaction can make later instructions fail with the server message.
An instruction outside `--single-transaction` that leaves a transaction open fails and SQLN rolls it back.

Without `--yes`, protected execution and missing database creation need a terminal confirmation. The default answer is No.
The question uses the controlling terminal, so redirected input and output stay separate.
Without a terminal, SQLN refuses the operation and reports the required authorization.
`--yes` does not remove read-only or TLS protection. Trust for a saved network connection remains a separate terminal confirmation.
For CI, first confirm the saved destination and project interactively on that machine.

Password priority is `--password-file`, then `SQLN_PASSWORD`, then the saved credential or URI password, then a hidden terminal question.
The file is UTF-8. SQLN removes one final LF or CRLF and preserves other whitespace.
A file read failure does not fall back to another source. SQLN does not save passwords from these sources.
Without a credential or terminal, password-free authentication remains available. A missing referenced credential fails with instructions.
A URI password remains visible in shell history and process arguments. SQL text in `--execute` can also appear there.

SIGINT and SIGTERM request cancellation. A broken pipe or output failure also stops execution.
An error can leave partial or invalid output. Database changes can already be committed when output fails or cancellation arrives.
A full or broken standard error stream can prevent the final error message from appearing. The exit status still reports failure.
Always check the exit status: `0` means success, `1` means an operational failure or refusal, and `2` means invalid arguments.
SQLN does not restore tabs, start MCP, or write workspace, console, history, or export-preference files in this mode.

The terminal interface does not read SQL scripts from standard input.
`sqln mcp` uses standard input and output only for MCP. It does not accept raw SQL.
A positional `.sql` path is not a script-opening argument; a positional file target is a SQLite database, except a data file. Use `--script` to open a `.sql` file as a console.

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
| Messages shows "SQLN connected without TLS" | The server has no TLS. Turn on TLS on the server, or set TLS to **Off** (`sslmode=disable`) to make the choice explicit |
| The Linux vault is unavailable | Check the session D-Bus and Secret Service; use session-only passwords if necessary |
| SQLite cannot open a file | Check that the file exists and that its folder and file permissions allow access |
| A result contains fewer rows than expected | Check the row cap, page controls, and result-memory budget |
| A temporary table disappears | Keep dependent statements in one script or transaction; pooled sessions reset between executions |
| A query continues after Stop | Cancellation needs a database response; inspect server activity and transaction state |

## Known limitations

- Local syntax warnings use a parser, not the database. They can miss errors or flag valid extensions, including some MySQL routines. See [syntax warnings](docs/UI.md#local-sql-syntax-warnings) for limits.
- Windows support is not part of the current CI or binary matrix.
- A `:memory:` SQLite or DuckDB database lives in the single session of its connection: a disconnect or the end of the application loses it.
- A data file opens as a view in a DuckDB database in memory: a disconnect loses the other tables of that database. SQLN refuses a data file path with `*`, `?`, or `[`, because DuckDB reads it as a pattern.
- DuckDB lacks schema compare, ER diagram, the DDL window, `EXPLAIN`, grid editing, and foreign-key reads. A read-only DuckDB connection opens the file with `access_mode = READ_ONLY`; the global read-only preference refuses a write in the connector instead, because a DuckDB connection cannot change its access mode. The bundled build compiles DuckDB and makes the first build long.
- A DuckDB console can `ATTACH` other databases. Their schemas appear in the navigator with the `catalog.schema` name, and SQLN opens their tables with the catalog name, because a schema name alone cannot reach them. An `ATTACH` is not saved in the database file: it ends when the connection closes. A local DuckDB schema whose own name has a dot does not open, because SQLN reads the dot as the catalog separator.
- Databricks connections read and run SQL only: they have no transactions, grid editing, query parameters, `EXPLAIN`, ER diagram, or schema compare. They accept a personal access token only. The API keeps no session, so `SET` and `USE` in a console do not reach the next statement; choose the schema in the navigator. The navigator lists Unity Catalog schemas as `catalog.schema`, without `hive_metastore`.
- ClickHouse connections read and run SQL only: they have no transactions, grid editing, query parameters, `EXPLAIN`, ER diagram, or schema compare. The structure tab shows only the columns. A session keeps `SET` and temporary tables between its statements, but ClickHouse ends an idle session after its `session_timeout` (60 seconds by default), and the pool cleanup starts a new one. A statement with its own `FORMAT` clause shows each line of the answer in one `result` column. A statement without a result shows no count of changed rows.
- MongoDB connections run a subset of the `mongosh` syntax, without JavaScript. They have no transactions, grid editing, query parameters, ER diagram, schema compare, or import. A collection tab shows one `document` column; **Filter** takes a filter document and **Order** a sort document. `use` is refused: choose the database in the console selector. A connection has one host. See the [MongoDB guide](docs/MONGODB.md#limits).
- Elasticsearch and OpenSearch connections take REST requests and SQL. They have no transactions, grid editing, plan, ER diagram, schema compare, or export of all rows. An import uses `_bulk` without **All or nothing**. A structure tab has one page, and a comment cannot stand on the line of a method. There is no AWS SigV4. See the [Elasticsearch guide](docs/ELASTICSEARCH.md#limits).
- Cassandra and ScyllaDB connections run CQL. They have no transactions, grid editing, `EXPLAIN`, ER diagram, schema compare, or import. A read-only connection runs only `SELECT`, `DESCRIBE`, `LIST`, and `USE`. CQL has no `OFFSET`, so a late page of a table tab reads the earlier rows again. **Stop** ends the wait only. See the [Cassandra and ScyllaDB guide](docs/CASSANDRA.md#limits).
- libSQL connections use the SQLite rules: transactions, grid editing, query parameters, `EXPLAIN QUERY PLAN`, ER diagram, and schema compare. The server cannot stop a statement: **Stop** ends the wait, and SQLN closes the session. A result arrives in one answer, inside the memory limit. The server closes an idle session after a short time; an open transaction then ends without a commit, and SQLN shows the reason. `sqld` refuses temporary tables and many `PRAGMA` statements. A read-only libSQL connection refuses a write in the connector, because the server has no read-only session.
- Grid editing changes, inserts, and deletes rows of keyed table tabs. Use SQL for binary values or other grids.
- A console linked to an external `.sql` file lives in the session only: closing SQLN closes it, and the file keeps its text. The file must be UTF-8, and the link has no autosave: `Ctrl+S` and the close questions write it.
- There is no integrated SSH client, IAM authentication, or Kerberos authentication. Use a [command before the connection](#command-before-a-connection) for `ssh` or a proxy.
- With a command before the connection, Databricks downloads large results from cloud storage without that command. The HTTP sources use HTTP/1.1 and no system proxy, and libSQL ignores a `base_url` of the server.
- MariaDB has no tree plan, so `Ctrl+W E` shows the error of the server. MySQL has no tree plan for a write on one table.
- CockroachDB has no JSON plan, and TiDB has no tree plan, so `Ctrl+W E` shows the error of the server. A manual `EXPLAIN` in a console still works.
- Lock waits show the error of the server on CockroachDB and TiDB: CockroachDB has no `pg_blocking_pids`, and TiDB has no `sys.innodb_lock_waits`.
- CockroachDB lists its server sessions, but the cancel and end commands show the error of the server, because it has no `pg_cancel_backend` or `pg_terminate_backend`. Use `CANCEL QUERY` or `CANCEL SESSION` in a console.
- The navigator hides the `crdb_internal` schema of CockroachDB and the `METRICS_SCHEMA` schema of TiDB with the other system schemas. A user schema with one of these names stays hidden too.
- PostgreSQL `COPY FROM STDIN` and `COPY TO STDOUT` are not supported.
- An ER diagram has no search, no zoom, and no export to an image file. The Mermaid copy holds the boxes on screen.
- The lock waits of MySQL and MariaDB show InnoDB row locks from `sys.innodb_lock_waits`, without metadata locks. MariaDB needs version 10.6 or newer for that view. The age of a PostgreSQL wait is the age of the waiting query.
- The DDL of a PostgreSQL table that SQLN writes leaves out partitions, inheritance, comments, grants, the owner, storage options, policies, and triggers. MySQL gives the DDL of a routine or a trigger only with the privilege to see it.
- Key navigation acts only in a table tab. A console result does not tell the table of a column.
- Query parameters support SQLite, DuckDB, PostgreSQL, and MySQL consoles, and the SQL statements of Elasticsearch, with scalar values. Table filters, Redis, and Valkey have none.
- Search in results covers loaded rows only. Exporting all rows can issue a new read.
- Import cannot create a table, update rows, or read SQL files. A MyISAM table cannot undo an import.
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

### Database integration

Docker Compose is required. The test stack uses disposable databases and loopback-only ports.

```sh
make test-integration
make test-integration DB="sql mongodb"
make test-integration TLS=1
```

The command builds the tests first. Then it runs one group of databases at a time: it starts the databases of the group, runs only the tests that use them, and removes the databases with their volumes.
The groups are `sql` (PostgreSQL, MySQL, CockroachDB, TiDB), `redis` (Redis, Valkey), `kafka` (Kafka, Schema Registry), `http` (ClickHouse, libSQL), `mongodb`, `search` (Elasticsearch, OpenSearch), and `cql` (Cassandra, ScyllaDB). `DB` selects groups; without it, all groups run.
The command does not run the tests without a database. `make test` runs them.
When you add a database test, add its target or module to the group plan in `scripts/test-integration.sh`.
The command fails when a filter of the plan matches no test. It also fails when a test skips, unless the group leaves out its variable on purpose, such as the variable of another group, or `SQLN_TEST_TLS` without `TLS=1`. A test that skips must print `skipped: ` with the name of its variable.
The stack includes CockroachDB and TiDB for the compatible servers. YugabyteDB has no service, because its image is large; check it manually.
It also includes ClickHouse, a libSQL server (`sqld`), MongoDB, Elasticsearch, OpenSearch, Cassandra, and ScyllaDB. Turso has no service; check it manually.

`TLS=1` gives the TLS coverage. It creates disposable test certificates, starts the TLS services of each group with the group, and sets `SQLN_TEST_TLS=1`, so no TLS test skips.
The TLS services are PostgreSQL, MySQL, Redis, MongoDB, Elasticsearch, and ScyllaDB endpoints. One group runs at a time, so a Docker with little memory can run them.
The certificate script replaces `.test-certs/` with disposable test certificates. Never use them outside the test stack.

The CI starts all services at the same time. Then `scripts/test-integration.sh --running` runs the plan of all groups one time on the services that already run.

### Continuous integration

[`.github/workflows/ci.yml`](.github/workflows/ci.yml) runs on pushes to any branch, including `main`, and on pull requests from forks:

- Formatting, Clippy, and the default test suite on Linux and macOS.
- The dependency audit of `make audit`.
- Database integration on Linux, with PostgreSQL, MySQL, Redis, Valkey, Kafka, the Schema Registry, ClickHouse, libSQL, MongoDB, Elasticsearch, OpenSearch, Cassandra, ScyllaDB, and TLS endpoints.
- Database logs on failure and stack cleanup after the integration job.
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
Report the OS, terminal, SQLN version, and reproduction steps for a defect. Remove secrets from reports and sample SQL.

## Documentation

The rendered documentation site lives at <https://toninho09.github.io/sqln/>.

- [Feature map](docs/FEATURE-MAP.md): features and their source files.
- [Keyboard reference](docs/KEYMAP.md): complete navigation and shortcut guide.
- [Architecture](docs/ARCHITECTURE.md): execution, storage, credentials, and module rules.
- [Decisions](docs/DECISIONS.md): approved choices and tradeoffs.
- [UI reference](docs/UI.md): interface structure and layouts.
- [Kafka guide](docs/KAFKA.md): Kafka reads, filters, and examples.
- [MongoDB guide](docs/MONGODB.md): the shell subset, the grid, and the limits.
- [Elasticsearch guide](docs/ELASTICSEARCH.md): REST requests, SQL, index tabs, the import, and the limits.
- [Cassandra and ScyllaDB guide](docs/CASSANDRA.md): CQL, keyspaces, parameters, table pages, and the limits.
- [AI completion](docs/AI_COMPLETION.md): setup, providers, limits, and consent.
- [Local MCP assistant](docs/MCP.md): client setup, tools, and security.
- [Consolidated plan](docs/INITIAL_PLAN.md): scope, implementation state, and pending release checks.
- [Technical test results](docs/RESULTS.md): initial driver and terminal investigations.
- [External tools research](docs/TOOLS.md): how other tools solve the same points.
- [Pagination validation](docs/PAGINATION-VALIDATION.md): pagination checks and their limits.

## License

SQLN is available under either the [MIT license](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE), at your option.
