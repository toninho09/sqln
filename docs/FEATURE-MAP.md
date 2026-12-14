# SQLN — Feature map

<!-- Agents: this file is long. Read the map, then one feature: scripts/doc-section.sh docs/FEATURE-MAP.md '## Map', then '<feature name>'. -->

## State of this document

This document lists each feature of the application, its main files, and how it works.
The [architecture](ARCHITECTURE.md) gives the deep rules; the [plan](INITIAL_PLAN.md) gives the functional rules.
The file paths are relative to the `src/` folder of the crate that holds the module. The [architecture](ARCHITECTURE.md#2-crates-and-modules) lists the crate of each module. A driver file, such as `postgres.rs`, is in its driver crate, such as `crates/postgres/src`. The system vault is `crates/vault/src/lib.rs`.

## Map

| # | Feature | Main files |
|---|---|---|
| 1 | Application shell and main loop | `app.rs`, `app/state.rs`, `app/main_loop.rs`, `app/events.rs`, `app/draw.rs`, `app/modal.rs`, `app/modal/`, `app/keys.rs`, `app/keys/chain.rs`, `app/mouse.rs`, `app/mouse/windows.rs`, `app/hints.rs`, `app/close.rs`, `terminal.rs` |
| 2 | Key map and discovery | `input.rs`, `input/*.rs`, `app/commands.rs`, `ui/which_key.rs`, `palette.rs`, `filter_list.rs`, `settings/shortcuts.rs`, `app/menus.rs`, `app/search.rs`, `app/key_help.rs`, `text/`, `ui/text.rs`, `ui/text/*.rs` |
| 3 | Navigator and tree filter | `navigator.rs`, `navigator/*.rs`, `ui/navigator.rs`, `catalog.rs`, `generate.rs`, `arrange.rs`, `app/folders.rs` |
| 4 | Connections and connection form | `connection.rs`, `form.rs`, `form/*.rs`, `ui/form.rs`, `app/connections.rs`, `app/connections/*.rs`, `connector/target.rs`, `connector/target/*.rs`, `connector/token.rs` |
| 5 | Database connectors | `connector/mod.rs`, `connector/*.rs`, `connector/tunnel.rs`, `lang/src/kafka.rs`, `lang/src/kafka/*.rs` (sqln-lang), `postgres.rs`, `postgres/*.rs` (`postgres/copy.rs`: COPY with the client), `mysql.rs`, `sqlite.rs`, `duckdb.rs`, `redis.rs`, `redis/live.rs`, `kafka.rs`, `kafka/*.rs`, `databricks.rs`, `databricks/*.rs`, `mongodb.rs`, `mongodb/*.rs`, `cassandra.rs`, `cassandra/*.rs` (driver crates), `http/src/clickhouse.rs`, `http/src/libsql.rs`, `http/src/elasticsearch.rs`, `http/src/prometheus.rs`, `http/src/loki.rs` and their folders (sqln-http, one feature each), `connector.rs` (sqln-connector) |
| 6 | Connection pool | `pool.rs` |
| 7 | Script execution | `exec/mod.rs`, `exec/runner.rs` (with `exec/runner/admission.rs`, `exec/runner/statement.rs`), `sink.rs`, `progress.rs`, `console.rs` (with `console/events.rs`, `console/view.rs`) |
| 7a | Query plan | `plan.rs`, `console.rs`, `result.rs`, `app/run_sql.rs`, `app/profile.rs`, `store/profile.rs`, `sql/fingerprint.rs` |
| 7b | Messages command history | `command_log.rs`, `trace.rs`, `limited.rs`, `console.rs`, `ui/messages.rs`, `exec/runner.rs` |
| 7c | Result differences | `exec/analysis.rs`, `exec/analysis/diff.rs`, `app/analysis.rs`, `console.rs`, `result.rs` |
| 8 | Run protection | `app/guard.rs`, `sql/classify.rs`, `sql/no_where.rs` |
| 9 | Transactions | `exec/runner.rs`, `ui/statusline.rs` |
| 10 | SQL editor | `editor/mod.rs`, `editor/suggestions.rs`, `editor/marks.rs`, `editor/pointer.rs`, `editor/replace.rs`, `editor/conventional.rs`, `editor/undo.rs`, `editor/buffer.rs`, `editor/search.rs`, `find.rs` |
| 10a | Query parameters | `parameters.rs`, `sql/parameters.rs`, `ui/parameters.rs`, `postgres/text_io.rs`, `postgres/parameters.rs`, `exec/runner.rs` |
| 11 | SQL analysis and formatter | `sql/lexer.rs`, `sql/statement.rs`, `sql/classify.rs`, `sql/no_where.rs`, `sql/format.rs`, `sql/request.rs`, `sql/cql.rs`, `crates/lang/src/mongodb/*.rs`, `crates/lang/src/{elasticsearch,loki,prometheus}/*.rs` (registered by `sqln_lang::install`) |
| 12 | Autocomplete | `complete/mod.rs`, `complete/context.rs`, `complete/grammar.rs`, `complete/vocabulary.rs`, `complete/keywords.rs`, `complete/items.rs`, `complete/kafka.rs`, `complete/mongodb.rs`, `complete/elasticsearch.rs`, `complete/prometheus.rs`, `complete/loki.rs`, `complete/selector.rs`, `catalog.rs` |
| 13 | Catalog and structure tab | `catalog.rs`, `structure.rs` |
| 13d | DDL of an object | `definition.rs`, `app/definition.rs`, `compare/ddl.rs`, `compare/sql.rs` |
| 13a | Server sessions | `structure.rs`, `table.rs`, `table_sql.rs`, `app/tables.rs`, `app/tables/structure.rs` |
| 13b | ER diagram | `diagram/mod.rs`, `diagram/sql.rs`, `diagram/layout.rs`, `diagram/mermaid.rs`, `diagram/svg.rs`, `diagram_tab.rs`, `ui/diagram.rs`, `app/diagram.rs`, `app/modal/diagram_save.rs` |
| 13c | Structure and data compare | `compare/mod.rs`, `compare/sql.rs`, `compare/schema.rs`, `compare/ddl.rs`, `compare/data.rs`, `compare/form.rs`, `compare_tab.rs`, `ui/compare.rs`, `app/compare.rs` |
| 14 | Results grid | `result.rs`, `grid/mod.rs`, `grid/row.rs`, `grid/budget.rs`, `grid/search.rs`, `grid/tsv.rs`, `grid/json.rs`, `clipboard.rs` |
| 15 | Table view and key navigation | `table.rs`, `table_sql.rs`, `app/tables.rs`, `app/tables/*.rs`, `ui/table.rs` |
| 16 | Export and file explorer | `export/lib.rs` (sqln-export), `export/copy.rs`, `export_form.rs`, `ui/export.rs`, `app/export/mod.rs`, `app/export/runs.rs`, `browser.rs`, `ui/browser.rs`, `app/browse.rs` |
| 16a | Import | `import/mod.rs`, `import/delimited.rs`, `import/json.rs`, `import/statement.rs`, `import/feed.rs`, `import/infer.rs`, `import_form.rs`, `exec/runner/import.rs`, `app/import.rs`, `ui/import.rs` |
| 17 | Query history | `history.rs`, `store/history.rs`, `app/history.rs`, `ui/history.rs` |
| 18 | Folders and configuration | `store/mod.rs`, `store/config.rs`, `store/config/*.rs`, `store/file.rs`, `app/persist.rs` (with `persist/{configuration,settings,consoles,exit}.rs`), `app/persist/saves.rs`, `settings.rs` (with `settings/fields.rs`), `ui/settings.rs` |
| 19 | Console saving and saved consoles | `script_file.rs`, `script_file/external.rs`, `store/scripts.rs`, `store/workspace.rs`, `app/scripts.rs`, `app/sql_file.rs`, `app/conflicts.rs`, `ui/conflicts.rs`, `prompt.rs`, `ui/prompt.rs`, `app/session.rs` |
| 20 | Credentials and trust | `creds.rs`, `lib.rs` (sqln-vault), `trust.rs`, `app/auth.rs`, `app/auth/*.rs`, `prompt.rs`, `ui/prompt.rs` |
| 21 | Appearance and themes | `ui/theme.rs`, `ui/schemes.rs` (with `ui/schemes/builtin.rs`), `ui/icons.rs`, `ui/statusline.rs`, `wrap.rs` |
| 22 | Operation and diagnostics | `main.rs`, `cli.rs`, `terminal.rs`, `log.rs` |
| 23 | Local MCP assistant | `agent/`, `mcp.rs`, `app/agent/`, `editor/agent.rs`, `ui/agent.rs`; see [MCP](MCP.md) |
| 24 | Auto-refresh | `app/auto_refresh.rs`, `console.rs`, `table.rs`, `app/persist.rs` (with `persist/{configuration,settings,consoles,exit}.rs`), `app/commands.rs`, `ui/statusline.rs`, `ui/table.rs` |
| 25 | Commands without the interface | `batch.rs`, `batch/auth.rs`, `batch/describe.rs`, `batch/watch.rs`, `batch/check.rs`, `batch/output.rs`, `main.rs`, `exec/runner.rs`, `export/mod.rs` |

## 1. Application shell and main loop

Files: `app.rs`, `app/state.rs`, `app/main_loop.rs`, `app/events.rs`, `app/draw.rs`, `app/modal.rs`, `app/modal/`, `app/keys.rs`, `app/keys/chain.rs`, `app/mouse.rs`, `app/mouse/windows.rs`, `app/hints.rs`, `app/close.rs`, `terminal.rs`.

`run` owns the application state and the screen. The main loop sleeps until a key, a signal, a wake from background work, or its next timer, and then drains execution events for up to 8 ms per frame. The application draws only after a change. `app/keys` applies the key priority of [KEYMAP](KEYMAP.md), and `app/mouse` handles clicks, the wheel, and the drag of dividers and columns. `app/hints` builds the hint row from the state on screen. `app/close` asks the exit questions in order, one tab at a time, and applies each answer at once. One query, `open_work` in `app/tables`, gives the work that a close or a quit asks about first: the edits of a table, an export of a table or compare tab, or a console that runs or has a transaction. `terminal` sets up the terminal and restores it at exit and on panic.

## 2. Key map and discovery

Files: `input.rs`, `app/commands.rs`, `app/keys.rs`, `app/menus.rs`, `app/key_help.rs`, `app/hints.rs`, `ui/which_key.rs`, `palette.rs`, `filter_list.rs`, `text/`, `ui/text.rs`, `ui/text/*.rs`.

`input` maps each key to an action in each focus region. It supports multi-key sequences and reads the user `keymap` rules from `config.json`. `Ctrl+W` opens the prefix menu (`ui/which_key`) with the second keys in groups. `fits_cursor` keeps the commands that have an effect now and belong to the panel of the cursor, and the keys of the other commands keep their action. `Ctrl+W Tab` opens its explorer page: `explorer_commands` lists what acts on the current row, and a key of the page goes through the `Navigator` region of the key map, so the page needs no bindings of its own. `Ctrl+W Space` opens the functional commands of the current panel with effective local shortcuts. `app/commands` shares availability, ordering, and target labels between discovery paths; `Action` remains the catalog. The palette includes editor and grid commands and keeps actions without shortcuts. Explorer row actions require explorer focus; add connection and scripts remain global. `filter_list` matches label, key, action name, and technical aliases. The normal hint row reserves the palette shortcut and fits more whole commands as width grows. The palette also goes to each relation of a catalog in memory and to each saved console (`app/menus`); it connects nothing. `app/search` builds **Search every connection** (`Ctrl+W G`) on the same window: columns, objects, console text, and the history of all connections arrive in slices from a blocking task, and `Palette::search` drops a slice of an older search. The same list filter core serves the history window. `ui/text` keeps all interface text in one file. A new console without text shows the first screen (`ui/welcome`), with the main keys, and the first character ends it. Without a tab, the same widget draws the home screen with a logo: the active console is then the hidden console, `App::home` is true, and `home_allows` keeps only the explorer commands and the commands that need no tab.

## 3. Navigator and tree filter

Files: `navigator.rs`, `navigator/*.rs`, `ui/navigator.rs`, `catalog.rs`, `generate.rs`, `arrange.rs`, `app/folders.rs`.

The navigator shows the tree of connections, consoles, schemas, relations, columns, and the groups of the other objects of a schema. `Connection::consoles` holds the console rows, so a read of the tree does not read the disk. `refresh_tree_consoles` rebuilds them after a change of a console, only for the connections open in the tree. `/` filters the tree in memory, from the loaded catalogs, and opens no connection. `g` lists the SQL templates of a relation and the **DDL** entry, and the application inserts the generated text. `y` copies the row name without quotes. An object copy omits routine arguments and the table of a trigger.

`RowKind::Folder` is a folder of saved connections, with its first connection as `Row::connection`. `arrange::top_items` puts a folder at the place of its first connection and gathers its other connections, in one scope. `Row::in_folder` adds one indent level, and `Row::depth` stays the level below the connection, so the cursor key does not change. Each move gives an `Arrangement`: the new order of one file. `App::arrange` writes it with `Change::Arrange`, and then applies it in memory. A refusal or a failed write changes nothing. `apply_connections` sorts the list in the order of the files, so a reload shows the new order. The closed folders go to `workspace.json` with the layout.

`RowKind::Group` is a group of one kind (`catalog::Group`) under a schema, and `RowKind::Object` is one object of `Schema::objects`, with `Row::relation` as its place. `push_groups` adds the groups after the relations, and a group without objects stays out. The cursor key keeps the group and the label of the object, which is unique in its group (`Object::label`), so the cursor stays on an overload after a new read.

## 4. Connections and connection form

Files: `connection.rs`, `form.rs`, `form/*.rs`, `ui/form.rs`, `app/connections.rs`, `app/connections/*.rs`, `connector/target.rs`, `connector/target/*.rs`.

`Definition` holds the connection settings, and `Source` selects a SQLite file, a DuckDB file, or a network target. A network connection can hold a command that runs before it (**Run before connecting**, `preConnect`); `connector/tunnel::check` gives the rules of the form and of `config.json`. A PostgreSQL or MySQL connection can instead hold a password command (**Password command**, `passwordCommand`): `connector/token.rs` runs it at each new session, and `Definition::trusted_command` gives the text that the trust step confirms.
`ConnectionKey` holds the saved connection ID and its global or project scope. `connector/target/kind.rs` holds `SourceKind`, the one list of connection types: the `kind` of `config.json`, the type choice of the form (`SourceKind::FORM_ORDER`), and the link to `Engine`. The form holds text only and builds a definition on request. `app/connections` owns the catalogs and the actions of the navigator and the form. A file or a URI from the command line enters `connector/target`; that connection lives for the session only and writes no file. `sqln -c <name>` opens or selects a console of a saved connection after the tabs come back. `p` in the navigator erases the saved password, and the removal of a connection offers that deletion separately.

## 5. Database connectors

Files: `connector/mod.rs`, `connector/*.rs`, `lang/src/kafka.rs`, `lang/src/kafka/*.rs` (sqln-lang), `postgres.rs`, `postgres/*.rs`, `mysql.rs`, `sqlite.rs`, `duckdb.rs`, `redis.rs`, `redis/live.rs`, `kafka.rs`, `kafka/*.rs`, `databricks.rs`, `databricks/*.rs`, `clickhouse.rs`, `clickhouse/*.rs`, `trino.rs`, `libsql.rs`, `libsql/*.rs`, `cassandra.rs`, `cassandra/*.rs`, `prometheus.rs`, `prometheus/*.rs` (driver crates), `connector.rs` (sqln-connector).

`Connector` declares the dialect and the `Capabilities`. `Session` runs one statement, delivers the rows to `ResultSink`, and reports the transaction state. `ResultSink::mask` hides the columns that `maskColumns` of the connection names (`core/src/mask.rs`), so the grid, a capture, and an export all receive `********`; `App::masked_refusal` blocks the edit of such a table. Only this module knows driver types. PostgreSQL reads through the simple protocol, so each value keeps the database text. MySQL keeps the text and reads notices with `SHOW WARNINGS`. `COPY TO STDOUT` gives rows of one `data` column, and `COPY FROM STDIN` reads the file that `app/copy_file.rs` asks for before the run (`RunOptions::copy_input`). A MySQL session reads `@@SESSION.sql_mode` when it opens, and the modes `NO_BACKSLASH_ESCAPES` and `ANSI_QUOTES` give the dialect `MySqlNoBackslash`, `MySqlAnsiQuotes`, or `MySqlAnsiNoBackslash` to the connection and its consoles. Before the first session, a run opens one to read the mode, then splits and checks the text (`App::start_dialect_read`). SQLite runs `rusqlite` on its own thread, because the driver is synchronous; DuckDB follows the same pattern with `duckdb`, and it reads the result through Arrow, so a list, a struct, and a timestamp keep the text of the database. A data file (CSV, TSV, JSON, or Parquet) opens a database in memory with a view of the file (`DuckdbSource::Data`). `DuckdbSource::DataUrl` reads a URL with a DuckDB extension; the path of a bucket URL can hold `*` and `**` (`DataUrl::is_glob`), and the view then reads with `union_by_name`. A missing extension requires confirmation. HTTP and HTTPS offer a temporary copy. The copy stays with its source pool. Disconnect removes the copy and restores the URL. Both sources accept `.gz` and `.zst` on text data files. The `:memory:` file text opens one database in memory, which lives in the only session of its pool: `Capabilities::single_session` limits the pool to one place, no idle timeout closes it, and the session returns clean instead of discarded, so temporary tables persist until a disconnect. Redis runs one command per line, with the quote rules of `connector::words::split_words`. `HGETALL`, `SMEMBERS`, and `LRANGE` or `ZRANGE` by index read in parts (`RedisSession::read_paged`), so the grid limit stops a large reply before it fills the memory. Kafka keeps its native commands, one per line: `lang/src/kafka/command.rs` reads `TOPICS`, `PARTITIONS`, `CONSUME`, `TAIL`, `GROUPS`, and `GROUP`. `lang/src/kafka/command/select.rs` maps multiline `SELECT` and `SELECT … EMIT CHANGES` to the same finite and continuous reads, with column projections. `lang/src/kafka/filter.rs` checks each decoded message in the client, one blocking task per batch of up to 256 messages or 1 MiB (`batchMessages` and `batchBytes` of the connection), with the JSON of each part parsed once and the headers built only for a reader of them, `lang/src/kafka/filter/parse.rs` reads the conditions, and `lang/src/kafka/filter/expr.rs` visits the values of the filter and of the SELECT columns on demand. `lang/src/kafka/filter/functions.rs` holds the Postgres functions, and `lang/src/kafka/filter/time.rs` reads intervals and `TO_CHAR` formats. `lang/src/kafka/filter/evaluation.rs` checks cancellation and bounds generated text buffers, including streaming output. A read assigns partitions to its own librdkafka consumer and never commits, so the cluster creates no group. `connector/kafka/registry.rs` reads Avro, JSON Schema, and Protobuf schemas by id, and `connector/kafka/decode.rs` turns the Confluent wire format into JSON. A continuous command (`sql::is_continuous`) grows a live result until **Stop**: Pub/Sub, `MONITOR`, `SYNC`, and `PSYNC` read on an own RESP2 connection in `connector/redis/live.rs`, and `XREAD` with `BLOCK`, or `XREADGROUP` with `BLOCK` and `>`, reads again on the session. MongoDB reads a subset of the `mongosh` syntax: `sqln_lang::mongodb` turns each statement into one database command with the fields in the order of the text, and the `sqln-mongodb` driver runs it, reads a cursor document by document, and writes each document as relaxed Extended JSON in the `document` column. Elasticsearch and OpenSearch take REST requests in the form of the Kibana console and SQL: `sqln_lang::elasticsearch` splits and reads them, and the `sqln_http::elasticsearch` driver sends each one with `reqwest` and turns the JSON answer into a grid (`elasticsearch/convert.rs`): hits as `_index`, `_id`, and `_source`, SQL pages with their cursor, and flat lists as tables. Prometheus runs PromQL and REST requests over the HTTP API: `sqln_lang::prometheus` splits the text (a line with a method and one path is a REST request, the rest is PromQL with an `OVER` or `AT` clause at the end), and the `sqln_http::prometheus` driver sends each request with `reqwest`, turns the samples into rows of `__name__`, labels, `time`, and `value` (`prometheus/convert.rs`), and reads the connect version from `/api/v1/status/buildinfo`. It limits the HTTP body and decoded JSON, sends server notices to `ResultSink`, and reads metric details from `/api/v1/metadata`. It reads metric labels with an exact `__name__` selector. REST rows from an object list keep the other fields of the object. Mixed lists and nested fields keep their JSON values. Cassandra and ScyllaDB run CQL with the `scylla` driver (`sqln-cassandra`): one driver session for each SQLN session, prepared statements for parameters, and a table page that drops the rows of the earlier pages, because CQL has no `OFFSET` (`sql::cql`). Databricks sends each statement to a SQL warehouse through the SQL Statement Execution API (`databricks/api.rs`) and reads the result parts in the Arrow format (`databricks/arrow.rs`); each request carries the catalog and the schema of the session, because the API keeps no session. Without a TLS choice, `Tls::Auto` applies: `connector/auto_tls` tries verified TLS on a remote address and no TLS on `localhost`, loopback, and Unix sockets (`NetworkTarget::first_tls`; a command before the connection counts as remote), and tries the other mode once when the driver reports that the server refused the first mode (`ConnectError::tls_refused`). A certificate error never falls back. Kafka, Databricks, MongoDB, and Cassandra use only the first mode. `connector/tls` reads CA and client certificate files.

Loki `TAIL` uses a WebSocket and sends `time`, `line`, and all labels in one `labels` cell per row.

With a command before the connection, `connector/tunnel::TunnelConnector` wraps the driver. The first session chooses a free local port, starts `sh -c` with `SQLN_LOCAL_PORT`, `SQLN_HOST`, and `SQLN_PORT`, and waits for the port. `NetworkTarget::local_port` sends only the TCP traffic to `127.0.0.1`: TLS, trust, and the password keep the host of the connection. The HTTP sources keep the name in the URL and in the `Host` header (`connector/http`). Kafka and MongoDB refuse the command.

Cancellation uses a `Canceller` separate from the session: `CancelToken` on PostgreSQL, `KILL QUERY` on a temporary connection on MySQL, `InterruptHandle` on SQLite and DuckDB, `CLIENT UNBLOCK` on Redis, the stop token of the sink on Kafka, `POST /statements/{id}/cancel` on Databricks, `KILL QUERY` with the query id on ClickHouse, `killOp` of the operation with the comment of the statement on MongoDB, `_tasks/<id>/_cancel` of the task with the `X-Opaque-Id` of the request on Elasticsearch (or a closed connection without the privilege), the drop of the current request on Prometheus, the end of the wait on libSQL, which then closes the session, and the end of the wait on Cassandra, whose session stays. Cleaning returns the session to its base state (`DISCARD ALL` without `DEALLOCATE ALL`, `Conn::reset`, drop, or `DISCARD`, the `CLIENT` modes, and `UNWATCH`).

## 6. Connection pool

Files: `pool.rs`.

Each connection definition has one pool. The default limit is five. The pool serves a free idle connection, opens below the limit with a 30 s deadline, or queues the request in arrival order. On reuse, `is_alive` removes a lost connection. Cleaning happens before the return, and a session with unconfirmed cleaning is dropped. **Disconnect** closes the idle sessions and raises the generation; sessions of an old generation close on return. After them, `Connector::release` stops what the connector keeps, such as the command before the connection.

## 7. Script execution

Files: `exec/mod.rs`, `exec/runner.rs` (with `exec/runner/admission.rs` for the lease and the refusals, `exec/runner/statement.rs` for one statement), `sink.rs`, `progress.rs`, `console.rs`.

The console sends a copy of the text and receives an `ExecutionId`. `sql` separates the statements, and the pool delivers a reservation or queues the request. Each console has one task (`exec/runner`) that owns the reserved session. The task runs one statement at a time, applies the row cap plus one row, and asks the transaction state after each statement. With `cap_in_sql`, `sql::with_row_limit` adds that number as `LIMIT` to a plain read without its own limit, and `ExecEvent::LimitAdded` reports it. On error, timeout, or stop, the sequence ends. `exec/sink` batches 200 rows, applies the cap and the budget, and sends notices before the end of the statement; a cap cancellation is not a statement error.

Stop triggers the `Canceller` and starts a 5 s deadline. The task keeps reading and discards the rows. Without an answer and without a transaction, `exec` closes the connection. With an open transaction, the interface asks for confirmation. The application drops an event whose `ExecutionId` is not current, so an old response never refills a grid.

## 7b. Messages command history

Files: `command_log.rs`, `trace.rs`, `limited.rs`, `console.rs`, `ui/messages.rs`, `exec/runner.rs`.

Each console keeps a 10 MiB in-memory command history. New runs and connection changes keep it; closing the console discards it.
Records show effective commands, separate parameters, results, and elapsed time. Oversized text has an explicit truncation marker.
Internal and shared records stay hidden until **System commands** is on in Settings > Results. Hidden records still use the budget.
Shared operations capture the active console of the same connection at operation start. Import, authentication, and hidden driver operations stay out.
The view follows new records only at the end. This history is separate from diagnostic logs and `history.jsonl`.

## 7a. Query plan

Files: `plan.rs`, `console.rs`, `result.rs`, `app/run_sql.rs`.

`Ctrl+W E` and `Ctrl+W A` follow the path of a run with a `RunTarget::Plan`. `plan::Explain` adds the prefix of the dialect, and the editor marks keep the text of the user. A plan needs one statement, and a statement with `EXPLAIN` is refused.

`Console::explain` marks the execution. When the result ends, `plan_view` reads the text of the database and `ResultTab::show_plan` replaces the grid with the tree. PostgreSQL gives JSON, MySQL gives the tree text, and SQLite gives rows with a parent. The text stays after a limit, a text that the reader refuses, or a full budget, and **Messages** explains the reason. The `Share` column subtracts the children of each node, because a database reports a value with the nodes under it. It uses the real time when the plan has it, and the cost when it does not. `Removed`, `Buffers hit/read`, and `Hint` come from the same nodes. `hints` writes the labels `hot`, `seq scan`, and `estimate off` as text.

A plan has no statement for a new read, so an export uses the loaded rows. The query history does not record a plan.

## 7c. Result differences

Files: `crates/exec/src/analysis.rs`, `crates/exec/src/analysis/diff.rs`, `app/analysis.rs`, `console.rs`, `result.rs`.

`X` (`app/remote_run.rs`) runs the statement of a complete plain read that ran alone on another connection of the same dialect, in a temporary task of the pool as `app/definition.rs` does, and `Console::show_remote` adds the rows as a tab with `ResultTab::remote` set, owning their reserved bytes. When the columns are the same, the run was not cut, and the result has no hidden column (`maskColumns` would make both sides read equal), the key picker of `D` opens at once. `D` picks the other tab and the key columns, then `Job::diff` reads both tables in bounded steps. Each added, removed, or changed row is built with a `RowWriter` and reserved in the data budget at once, so a row that does not fit ends the job with the memory reason. `Report.table` carries the rows to `Console::show_diff`, which opens a read-only tab with `ResultTab::diff` set. The tab owns the reserved bytes, and `remove_group` or a close releases them. A diff tab is no source of profile, chart, or comparison. The grid marks with `*` each cell of a `~ before` or `~ after` row that differs from its pair (`changed_cell`).

## 8. Run protection

Files: `app/guard.rs`, `sql/classify.rs`, `sql/no_where.rs`.

Before a run, the application asks one question in two cases: a write without `WHERE` (`sql::lacks_where`: the main statement, also after `EXPLAIN ANALYZE` or `PREPARE … AS`, a part in parentheses such as `WITH`, a MySQL executable comment, the body of a `DO` block, and a MongoDB `updateMany` or `deleteMany` with `{}`), or a state change on a production connection (`sql::changes_state`). A connection with `"production": true` shows the badge. On a production connection, Redis and Kafka ask before a command outside their read lists, MongoDB before a method outside its read list (`sqln_lang::mongodb::is_known_read`), Elasticsearch before a request or SQL statement outside its read list (`sqln_lang::elasticsearch::is_known_read`), Prometheus before a REST request outside its read list (`sqln_lang::prometheus::is_known_read`), and Cassandra before a statement outside its read list (`sql::cql::is_known_read`), except `USE`.

## 9. Transactions

Files: `exec/runner.rs`, the `Session` methods of each connector, `ui/statusline.rs`.

A console runs in autocommit by default. Manual mode sends `TransactionCommand` for commit and rollback. Each driver reports its state its own way: `is_autocommit` on SQLite, `SERVER_STATUS_IN_TRANS` on MySQL, and a clock probe through the simple protocol on PostgreSQL. An unknown state demands confirmation before the next run. The status line shows the age of an open transaction, with the error color from 5 min.

## 10. SQL editor

Files: `editor/mod.rs`, `editor/conventional.rs`, `editor/undo.rs`, `editor/buffer.rs`, `editor/search.rs`, `find.rs`.

EdTUI holds the text. In the conventional mode, `editor/conventional` owns the selection with IDE keys, and EdTUI stays in insert mode. The Vim mode is the alternative; both modes share the run actions. `editor/buffer` holds the text operations on `Lines`. Search is literal and without case (`find.rs`), with one shared bar for both modes and replace support. `editor/undo` holds the history of the conventional mode, and `undoLimitBytes` limits its size. The Vim mode uses the stacks of EdTUI, which have no memory cap, and [ARCHITECTURE](ARCHITECTURE.md) lists that debt.

## 10a. Query parameters

Files: `parameters.rs`, `sql/parameters.rs`, `ui/parameters.rs`, `postgres/text_io.rs`, `postgres/parameters.rs`, `exec/runner.rs`.

`sql/parameters` finds `:name` occurrences with the shared lexer, outside quotes and comments, and `bind` rewrites each statement to the markers of the dialect with the values kept separate. Numbers keep their text and take a typed cast in SQL, or an exact `DECIMAL` binding in DuckDB; PostgreSQL binds through the extended protocol, MySQL through prepared statements, and SQLite through `raw_bind_parameter`. The rewrite records each replacement range, so a database error offset maps back to the editor text.

`parameters` at the root holds the panel of one console: fields by name, type, value, and Set state. The `tick` of `app/persist` polls detection on a blocking task 200 ms after the last edit; a run validates only the names of the chosen statements and focuses the first missing field. `ui/parameters` draws the panel between the editor and the result tabs, with the collapse title, up to five rows, and the error row. `Capabilities::parameters` controls which sources offer the panel.

`connector/postgres/text_io` wraps the socket or the TLS stream and changes the result-format words of marked `Bind` frames to text, so results keep the database text without per-type decoders. The executor binds each statement after the added `LIMIT`, and **Messages** records the original SQL with the separate values; `history.jsonl` keeps the `:name` text. The captured bindings serve a full export reread and clear with the results.

## 11. SQL analysis and formatter

Files: `sql/lexer.rs`, `sql/statement.rs`, `sql/classify.rs`, `sql/no_where.rs`, `sql/format.rs`.

The lexer tokenizes per dialect. The statement splitter keeps the positions and handles `DELIMITER`; the table view refuses a text with a second command or an open token. `sql/classify` decides three classes: a plain read (`is_plain_read`), a missing `WHERE` (`lacks_where`, in `sql/no_where`), and a state change (`changes_state`). The formatter moves only line breaks and spaces, so each token stays the same.

## 12. Autocomplete

Files: `complete/mod.rs`, `complete/context.rs`, `complete/grammar.rs`, `complete/keywords.rs`, `complete/vocabulary.rs`, `catalog.rs`.

`complete/context` reads the text around the cursor and finds the expected kind of name. The suggestions come from the catalog: schemas, tables, views, and columns read on demand, with aliases, quotes, and the keywords of the dialect. After `ON`, the suggestion uses the foreign keys that the application reads together with the columns. After `JOIN`, `add_join_candidates` offers the relations that those keys join to the relations of the statement, with alias and condition. `add_routines` offers the user functions of the catalog. The `suggestionKeys` preference chooses the key.

`complete/grammar` selects built-in types for `CREATE TABLE`, `ALTER TABLE`, and `CAST` per dialect. Column options and query clauses use the cursor context. Functions show parameter signatures in the list. Acceptance inserts empty parentheses and puts the cursor inside. Existing parentheses and arguments stay unchanged. The console and table fields use the same rules. These suggestions use local lists, with no database request.

For Loki, `complete/loki` reads label names and stream selectors from the catalog.

For Prometheus, `complete/prometheus` inserts metric names and label names from the catalog. It keeps colons in recording rule names. It uses an exact `__name__` matcher for metric names that need quotes.

`complete/selector` holds what the completions of LogQL and PromQL share: the label names of a selector, the quoting of a name, and the tokens around the cursor.

## 12a. AI completion

Files: `ai/`, `app/ai/mod.rs`, `editor/ai.rs`, `exec/ai.rs`, `prompt.rs`, `ui/prompt.rs`.

The editor adds an explicit Action above local suggestions: the plain row starts a request at once, and the request row above it opens a one-line modal whose text travels as `request` in the body. `app/ai` captures a revision-checked interval, obtains local consent, and coordinates schema reads and HTTP requests. `exec/ai` reads complete structural snapshots through an authorized pool lease. The memory cache follows catalog refresh generations. `ai` prepares bounded context for the OpenAI-compatible chat protocol, with a system message of common rules and the language of the dialect (the Kafka guide of `lang/src/kafka/guide.md` for Kafka, and the MongoDB guide of `lang/src/mongodb/guide.md` for MongoDB), with OpenRouter as the default endpoint, and carries the reasoning effort of the provider in the request body. The editor shows ghost text at the cursor only. Several ghosts wait at once, bounded by the Max simultaneous setting, with parallel requests. Each acceptance is one undo step and never runs SQL. Global and project settings use vault references or rotating key-file paths. A Kafka request focuses on the topic of the statement at the cursor, with `complete::statement_topic`, and sends the field paths of that topic only. See [AI completion](AI_COMPLETION.md).

## 12b. AI explanations

Files: `ai/explain.rs`, `ai/client.rs`, `command_log.rs`, `app/ai/explain.rs`, `console.rs`.

`aiExplainError` (`Ctrl+W M`) explains the newest failed user command since the console's current connection association. A connection change keeps earlier history but excludes its errors from explanations. `aiExplainPlan` (`Ctrl+W T`) explains the plan grid with the original executed statement, not the current editor text. Both use the configured AI provider and ask for consent on each request. Redis and Valkey qualify for error explanations. The request includes an already loaded AI schema snapshot, but starts no schema read. Preparation runs in a blocking task with context and memory limits. The answer opens a text window and never changes or executes SQL. A new execution, tab change, close, or cancellation rejects a late answer. See [AI explanations](AI_COMPLETION.md#explain-an-error-or-a-plan).

## 13. Catalog and structure tab

Files: `catalog.rs`, `structure.rs`.

The catalog is a cache in memory, outside the disk. Schemas and tables load first; columns and foreign keys load on demand. A key failure does not fail the columns. The structure tab runs the catalog queries of `structure`, per database, scope, and section. `Section::sections` lists the sections of a dialect: PostgreSQL and MySQL add the statistics section, with one metric per row (`name`, `value`); SQLite, DuckDB, and Databricks show no statistics section. The statistics run no `COUNT`: the count of rows is an estimate of the database (`reltuples` and `pg_stat_user_tables` on PostgreSQL, `information_schema.TABLES` on MySQL), and the sizes come from the catalog or the storage engine.

## 13d. DDL of an object

Files: `definition.rs`, `app/definition.rs`, `compare/ddl.rs`, `compare/sql.rs`.

`definition::definition_sql` gives the queries of the DDL of a `Target`: a table, a view, or an object of `Schema::objects`. A database function gives the text where the database has one: `pg_get_functiondef`, `pg_get_triggerdef`, and `pg_get_viewdef` on PostgreSQL, `SHOW CREATE` on MySQL, and `sqlite_schema.sql` on SQLite. For a PostgreSQL table, `compare::sql::postgres_table_sql` reads the model of the compare for one table, and `compare::ddl::create_text` writes the table, its indexes, and its foreign keys. SQLN also writes a sequence, an enum, and a domain of PostgreSQL. `definition_text` adds the header and ends each statement with one semicolon.

`app/definition` opens a task of the pool for the read only (`Manager::open_console`), and the password gate passes it as `Use::Definition`. The read runs with only the schema in the path of PostgreSQL, as the compare does, so the names of that schema have no schema. `on_definition_event` takes the events of that task before the tabs. At the end, the task closes, and `open_text_console` opens a new console of the connection with the text, as the script of a compare does.

## 13a. Server sessions

Files: `structure.rs`, `table.rs`, `app/tables.rs`, `app/tables/structure.rs`.

`S` in the navigator opens a structure tab with `Scope::Sessions`, so the tab reuses the pages, stop, budget, search, copy, and export. PostgreSQL reads `pg_stat_activity`, and MySQL reads `information_schema.PROCESSLIST`. The query leaves out the session that reads the list. The first column is the number of a session, the second is its user, and the last is its query.

`L` and `Ctrl+W L` open `Scope::Locks` in the same kind of tab. PostgreSQL joins `pg_stat_activity` with `pg_blocking_pids` and the lock that is not granted; MySQL reads `sys.innodb_lock_waits`. Each row is one wait, and the first two columns are the number and the user of the session that **blocks**, and the last is its query, so the signal path below serves both tabs: `Scope::takes_signals` and `TableTab::takes_signals` mark them. The session that reads the list is never offered as a blocker. The question names the blocking session. A recursive query (`WITH RECURSIVE` in `dialect/postgres.rs` and `dialect/mysql.rs`) walks the waits from the sessions that wait for no one, so the rows follow the line of waits and the `chain` column, after the two users, shows it as `5 > 7 > 9`; `ask_session_signal` reads that column by its name and `session_signal_body` names the line when it holds more than two sessions. The query needs MySQL 8.0 or MariaDB 10.6.

`Ctrl+W Q`, `Ctrl+W Z`, `Ctrl+W U`, and `Ctrl+W W` open `Scope::Queries`, `Scope::TableSizes`, `Scope::UnusedIndexes`, and `Scope::Statements` in the same kind of tab, on PostgreSQL and MySQL only (`has_monitor` in `structure.rs`, `App::open_monitor` in `app/tables/structure.rs`). The running queries use the columns of the sessions tab, so `Scope::takes_signals` marks them too; the sizes, the unused indexes, and the statements take no signal. `Scope::Statements` ranks `pg_stat_statements` (PostgreSQL 13+) or the digest summary of `performance_schema` (MySQL) by total time, with `LIMIT 200`; when the read fails because the server does not have the source that the error names, `TableTab::failure_text` adds `statements_setup(dialect)`, the steps that the server needs. The sizes come in bytes, so the grid sorts them as numbers.

`q` and `K` read the row of the cursor and ask first. The answer sends a `PageKind::Signal` request through the task of the tab. `signal_sql` receives a `u64`, so no text of a cell reaches the SQL. A signal that the database accepts marks the tab as `pending`: the tab on screen reads the sessions again at once, and another tab reads them when it comes back. An error of the database stays in the tab, and the rows stay.

## 13b. ER diagram

Files: `diagram/mod.rs`, `diagram/sql.rs`, `diagram/layout.rs`, `diagram/mermaid.rs`, `diagram/svg.rs`, `diagram_tab.rs`, `ui/diagram.rs`, `app/diagram.rs`, `app/modal/diagram_save.rs`.

`d` in the navigator, or `Ctrl+W D`, opens a `Tab::Diagram`, a third kind of main tab. `row_diagram` and `diagram_target` give the target and the reason of a refusal, so the key, the hint row, and the menu agree. A connection without its catalog waits in `pending_diagrams`, and the catalog read opens the diagram of the current schema. Each connection keeps its place in the list, so a second request does not cancel the first. The tab has its own executor task, so the read has the time limit, `Ctrl+W x`, the pool queue, the password, and the budget of a page. `diagram/sql` writes two queries per database: the columns of each table of a schema with their place in the primary key, and each pair of columns of the foreign keys that leave or reach the schema. One execution runs both, with no row cap, and the tab parses the rows only at the end. `Model::build` joins the pairs of each key by table and name, gives a SQLite key without target columns the primary key of its target, and makes a stub of each table of another schema. A table focus keeps the table and the tables that its keys join.

`diagram/layout` is pure and gives the same picture for the same model. The parent of a key stands on the left of its child: a depth search turns the keys of a cycle, and the longest path gives the layers. A key that crosses layers passes one row of each layer between. Four sweeps order each layer by the mean place of its neighbors. Each gutter gives each vertical part of a line its own track, from the left, and a line that meets the left layer on a row where another line meets the right layer takes a track on the left of it. The pieces of the lines stay in one list per row, and the glyph of a cell joins the arms of each piece. The tables without keys stand in rows under the layers. An arrow selects the nearest box that starts past the edge of the selected box.

`Detail` (names, keys, all) is the zoom: `Layout::new` and the exports take it, so the picture, the Mermaid text, and the SVG agree. `DiagramTab.search` holds the query and the matching boxes; while it is typed, `panel()` gives no region, so the keys are text. `diagram/svg` places its own layout for marks of two columns (`PK`, `FK`), draws it in fixed cells (`to_svg`), escapes each name and drops control characters. `e` opens `app/modal/diagram_save.rs`; `save_diagram` writes a new file with `write_atomic` and `Expect::Missing`, so an existing file is refused with the reason.

`diagram/mermaid` writes the `erDiagram` text of the boxes on screen. Each entity uses an `e<n>` id and its name as an alias, because a database name can hold any character. A type or a column name keeps only the characters that Mermaid accepts, and a changed name keeps the original name as a comment.

## 13c. Structure and data compare

Files: `compare/mod.rs`, `compare/sql.rs`, `compare/schema.rs`, `compare/ddl.rs`, `compare/data.rs`, `compare/form.rs`, `compare_tab.rs`, `ui/compare.rs`, `app/compare.rs`.

`c` in the explorer, or `Ctrl+W v` in any panel, opens the dialog. `compare_here` gives the source of `Ctrl+W v`: the row of the explorer with the focus, the sides of a compare tab, the focus of a diagram, the table of a table tab, or the current schema of a console. The row gives the source: a connection gives its current schema, a schema gives itself, and a table or a column gives its table. A table starts a data compare, and a connection or a schema starts a structure compare. The target is the next connection, with the same schema and table, and each field can change. The dialog reads the catalog of a connection that has none. A connection, a schema, and a table field open a `FieldList` with the focus: the names that the text keeps (`filter_list::holds_words`), and a mark. The application gives each schema its tables (`SchemaChoice`), without views. `draw_anchored_list` in `ui/mod.rs` draws the list, as it draws the suggestions of the editor. Redis, Valkey, a view, and a console row refuse with a reason.

The tab is a fourth kind of main tab (`Tab::Compare`). It has one executor task for each side, so each read has the pool, the password, the stop, and the budget of its own connection. `compare/sql` writes the queries of each database: the columns, the keys and checks, the indexes, and on SQLite the text of each table and index. Each side runs them in one execution, with the schema in the context of the session and no row cap. On PostgreSQL that context is `search_path`, so the definitions name the objects of the schema without the schema.

`compare/schema` builds one model per side and compares them. Tables and columns match by name. Keys and indexes match by name on PostgreSQL and MySQL, and by their columns on SQLite and between two dialects. Between two dialects, the type and the default of a column do not count, and the checks stay out. A table focus keeps only that table, and the source table takes the name of the target table.

The grid has one row per difference: the change, the object, the table, the name, and a short text of each side. `S` opens the script of `compare/ddl` in a new console of the target, with the schema of the target, and `Y` copies it. Nothing runs the script, so the run protection acts when the user runs the console. The script removes the keys first, then the columns and the tables, creates the tables, changes the columns, and adds the indexes and the foreign keys last. A removal stays a comment unless the dialog asks for statements. SQLite rebuilds a table for a change that `ALTER TABLE` cannot make. Two dialects give no script.

A data compare reads in three steps. First, each side reads the columns of its table, and `compare::data::plan` checks the primary key of the source, the same primary key in the target, and the columns of the target. Then the source reads each row, and `DataCompare` keeps the rows in the budget with an index of their keys. Last, the target reads each row, with no time limit, and each batch meets the source rows at once: an equal row leaves the budget. A full budget ends the compare with no result. NULL equals only NULL, two numbers compare by their decimal value (`decimal`), and other values compare by their bytes. The grid has a `Change` column and the columns of the source: an update takes two rows, the source row and the target row. The script has one statement per row in one transaction, with the literals of the target dialect. A column that the target makes itself stays out of the script, and a PostgreSQL key with `GENERATED ALWAYS AS IDENTITY` gets `OVERRIDING SYSTEM VALUE`.

## 14. Results grid

Files: `result.rs`, `grid/mod.rs`, `grid/row.rs`, `grid/budget.rs`, `grid/search.rs`, `grid/tsv.rs`, `grid/json.rs`, `clipboard.rs`, `chart/`, `chart_view.rs`, `ui/chart.rs`.

A console result and a table page share `result::ResultTab`: one grid with cursor, selection, and search. The grid keeps result tabs, the **Messages** tab, and a detail view. `grid/row` keeps each row in one block, and a read gets a `Value` that borrows from it. `grid/budget` counts the bytes of the loaded rows; a reservation frees its cost on drop. `grid/search` searches the loaded rows only, never the database, and advances 8 ms per loop turn. `r` opens the row window. `f` formats a JSON value with `grid/json`; only the white space changes. `grid/tsv` builds the copy text, with the DataGrip shape and the data that DataGrip loses; `clipboard` prefers the system clipboard and falls back to OSC 52. `C` opens **Copy as** (`export/copy.rs`): CSV, JSON, Markdown, `INSERT`, or an `IN` list of the selected cells. `V` shows a console result as a chart: the connector can send a `ChartHint` with the columns, `ChartSpec::detect` chooses the columns, and `ChartBuild` reads the loaded rows in slices into series or bars charged to the grid budget. On a Loki log count, `chartServerCount` runs `loki::volume_statement` as a new statement number, and `Console::chart_number` opens its answer as a chart.

The range bar of a Prometheus or Loki result (`result::RangeBar`, `ui/searchbar.rs`) comes from `dialect::Features::time_range`: `TimeRange` reads the `OVER`, `STEP`, and `LIMIT` texts of the expression, checks that a statement is an expression, and decides whether an empty range keeps the `AT` time. `ResultTab::range_statement` and `App::run_expression` build and check the new statement through it, so a new time series language needs no change in `ui`.

## 15. Table view

Files: `table.rs`, `table_sql.rs`, `app/tables.rs`, `app/tables/*.rs`, `ui/table.rs`.

`table::page_sql` builds `SELECT *` with `WHERE`, `ORDER BY`, and `LIMIT n+1 OFFSET k`, each clause on one line. The extra row proves that a next page exists, and **Load more** uses the loaded rows as the offset. `c` counts the rows with `COUNT(*)` on the same path. The header sorts, and the filter bar accepts SQL with autocomplete. A source without `Capabilities::table_filters` hides `WHERE`, `ORDER BY`, **Clear filters**, and sorting, and turns **Apply filters** into **Reload**.

`F` and `Ctrl+W F` follow a foreign key of the row of the cursor. `Relation::foreign_keys` holds the keys that leave the table, and `Relation::referencing` the keys of other tables that reach it; both arrive with the columns (`Manager::load_columns`, `Session::read_referencing_keys`). `table::follow_choices` writes one `Follow` for each key without `NULL` in the row, with a filter of `quote_identifier` and `value_literal`. `open_relation` with a filter gives the filter to an open tab of the target, or opens a tab with it. Keys that are not in memory make `F` wait in `pending_follow` for `ColumnsLoaded`.

`+` and `-` in a table of a SQL source add the value of the cell to the `WHERE` field (`table::value_condition`, `table::and_filter`) and read the table again. A Redis key tab pages values by type, with the internal `SQLN.VALUE` text of `connector::redis::value_page`; that text is not a server command. A MongoDB collection tab reads pages with `find`, a filter document, a sort document, `skip`, and `limit` (`sqln_lang::mongodb::collection_page`).

## 15a. Grid editing

Files: `data_edit.rs`, `edit_form.rs`, `app/data_edit.rs`, `exec/runner/data_edit.rs`, `ui/data_edit.rs`, `ui/console.rs` (with `ui/console/grid.rs` and `ui/console/dialogs.rs`).

Table tabs offer local updates, inserts, and deletes through `Action`, gated by connector capabilities and table metadata.
The compare column reader supplies the primary key and protected-column information.
`Edits` keeps three sets: cell updates with budgeted original and submitted snapshots, rows marked for delete with the original row that the executor verifies, and appended pending rows with the columns the user provided; an empty cell of a pending row uses the table default and stays out of the `INSERT`.
The grid marks a pending row with `+` or `-` beside its number, and the summary counts updates, deletes, and inserts.
`d` on a row with cell changes restores the original values, because the delete wins; a second `d` on a pending row removes it.
The modal editor reuses conventional and Vim editing. A separate read-only review shows values and SQL.
Review formatting runs off the interface thread, without database access.
Apply uses one reserved session and a short transaction, with row locks and original-value checks, in the order updates, deletes, inserts.
A confirmed commit reloads the first page; failures keep pending values.
An unknown commit blocks another submission. Close and exit ask before discarding pending values.
No pending value reaches a workspace file.

## 24. Auto-refresh

Files: `app/auto_refresh.rs`, `console.rs`, `table.rs`, `app/persist.rs` (with `persist/{configuration,settings,consoles,exit}.rs`), `app/commands.rs`, `ui/statusline.rs`, `ui/table.rs`.

The `autoRefresh` action, listed by the palette and the grid page of `Ctrl+W Space`, opens a dialog with Off and six intervals. A console repeats the exact statements of its last run, captured when the run starts, with the current parameter values; a table tab reads the page of the cursor again. A last run that is not all plain reads — or, on Redis, Kafka, MongoDB, Elasticsearch, Prometheus, and Cassandra, not all known reads — refuses to arm. The check runs again before each repetition, and a write turns the refresh off. A change of connection also turns it off. A connection that needs a sign-in, for example after an edit or a refused password, turns it off with a status note. A console in manual mode or with an open transaction refuses to arm, and a later one turns it off. The tick of the main loop fires the due repetition of the tab on screen, and a busy tab, an open modal, a blocked configuration, pending grid edits, or an unknown transaction skips the moment in silence. An execution that does not complete turns the refresh off with a status note. The status line and the table summary show `auto Ns`. The state lives for the session, and a repetition writes no line in `history.jsonl`.

## 16. Export

Files: `export/lib.rs` (sqln-export), `export_form.rs`, `ui/export.rs`, `app/export/mod.rs`, `app/export/runs.rs`, `browser.rs`, `ui/browser.rs`, `app/browse.rs`.

The dialog holds the choices and writes nothing. The formats are CSV, TSV, JSON, JSON Lines, and SQL inserts. The rows come from the selection, the loaded rows, or all rows; a full read of all rows needs a new read only when the grid does not hold each row. The options cover header, delimiter, null text, BOM, grouping, and batch. A confirmation writes the choices to `preferences.export` in the global file. `app/export` runs the flow: dialog, questions, rows, and the end of the file. `app/export/runs.rs` keeps the exports in progress and the owner of each temporary file: the tab while the rows go to the file, or the question while it waits for its answer. A close of the tab and the end of the application follow that owner. A comparison exports its differences from the grid. A new export file does not replace a file that appears after confirmation. The file explorer of `browser` serves the path fields of the export and of the connection form; `Ctrl+O` or the `...` button opens it.

## 16a. Import

Files: `import/mod.rs`, `import/delimited.rs`, `import/json.rs`, `import/statement.rs`, `import/feed.rs`, `import_form.rs`, `exec/runner/import.rs`, `app/import.rs`, `ui/import.rs`.

`I` opens the import dialog for an existing writable SQL table. CSV, TSV, JSON, and JSON Lines use column mapping and a preview. `Destination` can be a new table: `import/infer.rs` reads the types from the first rows, `Features::import_type` names them, and `ImportJob.create` holds the `CREATE TABLE` that the runner runs after `BEGIN` (`Features::ddl_commits` marks MySQL, which commits it). `Conflict` (`Skip`, `Update`) adds an `ON CONFLICT` / `ON DUPLICATE KEY UPDATE` tail (MySQL skips with `c = c`, never `INSERT IGNORE`, which hides other row errors) through `Features::upsert`. SQL files open as consoles; opening them does not run them, and **Copy and run** (`DialogAction::SqlFileRun`) runs the copy through the normal run path after the question. `dialect::Features::import` chooses the style: `Rows` writes `INSERT` statements, and `Documents` (Elasticsearch) writes one `_bulk` request for each batch, with the `_id` column as the id, without **All or nothing**. `Features::copy_import` (PostgreSQL) makes `Target::copies` true when the key fails: `Feed::copy_batch` builds `Target::copy_head` and the text lines of `Target::copy_line`, and the runner sends them as `COPY ... FROM STDIN` through `CopyInput::Bytes`. A refused batch goes row by row as an `INSERT`. `Session::take_rejected` gives the documents of a `_bulk` that the server refused, so the log mode writes them without a second request.
The executor writes batches with no SQL time limit. All or nothing rolls back on failure; By batch keeps completed batches.
Log errors retries a failed batch of rows row by row, without a retry for documents, and writes failed rows to the chosen log, up to the error limit. The batch size limit includes the source text kept for this log. A row above the batch size limit goes alone.
Only the Import button starts writes. Production asks first. Completion shows the result and reloads the table.
The start reads the columns of the file again, and a change after the dialog stops the import before its first write.
A record above **Record (MiB)** ends the read with its line, so an open quote or bracket cannot put the rest of the file in memory.
The global `preferences.import` stores format choices and the record limit, not the failure mode. Each dialog starts with All or nothing.

## 17. Query history

Files: `history.rs`, `store/history.rs`, `app/history.rs`, `ui/history.rs`.

Eligible user statements from saved connections append a JSON line to global `history.jsonl`, with `at`, `connection`, `ok`, and `sql`.
Plans, imports, internal reads, oversized statements, and immediate repeats stay out. `app/history` writes the note of each statement. `Ctrl+W H` opens the window, and the filter uses the same core as the palette. The secret filter excludes recognized secret-bearing statements. It does not remove sensitive values inside arbitrary SQL literals. The `queryHistory` option turns the feature off.

The audit log is separate: with `auditProduction` on, `store/audit` appends one JSON line to global `audit.jsonl` for each statement that the execution task sends on a production connection (`runtime/exec/runner/statement.rs` records it through the `AuditSink` in `Settings`; `Definition::settings` gives the sink only to a production connection). `src/app/persist.rs` owns the writer, and `src/batch.rs` starts one for `--execute`. See the decision of 2026-12-12 in `docs/decisions/files-and-persistence.md`.

## 18. Folders and configuration

Files: `store/mod.rs`, `store/config.rs`, `store/config/*.rs`, `store/file.rs`, `app/persist.rs` (with `persist/{configuration,settings,consoles,exit}.rs`), `app/persist/saves.rs`, `settings.rs` (with `settings/fields.rs`), `ui/settings.rs`.

The store has the global folder and, when it exists, the project `.sqln/` folder; `--project` chooses another project. The load reads both files, and one error blocks the start with the file and the position in the message. Each write of `config.json` takes `locks/config.lock`, rereads the file, applies the change, and writes atomically: exclusive temporary, permission `0600` on Unix, sync, and rename. `app/persist` checks each second for external changes and offers **Reload**. The settings dialog edits the preferences of one scope, shows the inherited values, and removes a project definition.

## 19. Console saving and saved consoles

Files: `script_file.rs`, `script_file/external.rs`, `store/scripts.rs`, `store/workspace.rs`, `app/scripts.rs`, `app/sql_file.rs`, `app/conflicts.rs`, `ui/conflicts.rs`, `prompt.rs`, `ui/prompt.rs`, `app/session.rs`.

Each console has a `consoles/<id>.sql` file and a `consoles/<id>.json` file; the UUID is the `id` and the base of both names. The autosave waits 500 ms after the last edit and retries after 5 s on failure; `Ctrl+S` saves at once. The write is atomic, and a failure keeps the text and shows the alert. A `locks/<id>.lock` file with `flock` keeps one instance per console. `ScriptFile::poll` rereads the file only when the size or the date changed, and then compares the hash; one question lists the scripts that another program changed or removed. `workspace.json` keeps cursor, scroll, layout, and open tabs; at startup, the application reopens the tabs of the last session when `reopenTabs` is on. `app/scripts` lists the consoles, opens them, and manages the scripts without a connection; the rename prompt (`prompt::NamePrompt`, drawn by `ui/prompt`) serves the tab and the rows of the lists. The attach flow copies both files, verifies them, removes the originals, and runs no SQL.

The palette command `openSqlFile` and `--script` open an external `.sql` file as a console, after a question: a copy, which follows the rules above, or a link (`script_file/external`). A linked console writes the file only on `Ctrl+S` and on the questions of a close, with the hash of the bytes that it read: a change by another program asks reload or overwrite, and a removed file asks to recreate. A link lives in the session only, the tab row marks its changes, and `ensure_file` skips it, so it never becomes a script of the store.

## 20. Credentials and trust

Files: `creds.rs`, `lib.rs` (sqln-vault), `trust.rs`, `app/auth.rs`, `app/auth/*.rs`, `prompt.rs`, `ui/prompt.rs`.

`app/auth` is the gate before each operation that needs a session: execution, catalog, columns, pages, and connection test. It checks the trust on the destination and the project path, asks the confirmations, and then gets the password from the `credential` reference: `none`, `session`, `vault`, or `globalPlainText`. The vault account is the service `sqln` with scope, ID, engine, address, user, and TLS in the name; a change of any part asks for a new password. The blocking calls run one at a time on `Manager::spawn_blocking`, off the interface thread, and a token stops a cancelled job.

A vault failure offers retry, session use, or cancel, never silent plain text. Without a vault, `credentials.json` serves, with migration to the vault after a confirmation. A refused password (`28P01` on PostgreSQL, `1045` and `1698` on MySQL) opens the prompt; the new password passes a test before any write, and the second refusal suspends the automatic reads. `Secret` and the passwords zeroize their buffers on drop. `trust.json` keeps the confirmed destinations, the canonical paths of the projects, and the confirmed commands before a connection (per connection and project folder), written under `trust.lock`; an invalid file authorizes nothing. A command always needs a confirmation, also when the form saved it.

## 21. Appearance and themes

Files: `ui/theme.rs`, `ui/schemes.rs` (with `ui/schemes/builtin.rs`), `ui/icons.rs`, `ui/statusline.rs`, `wrap.rs`, `store/themes.rs`, `settings/themes.rs`.

The themes are `auto`, `astrodark`, `ansi`, `tokyo-night`, `catppuccin-mocha`, `catppuccin-latte`, `gruvbox`, `nord`, `dracula`, `one-dark`, `monokai`, `solarized-dark`, `solarized-light`, `github-dark`, `rose-pine`, `high-contrast`, `high-contrast-light`, `everforest`, `kanagawa`, `night-owl`, `rose-pine-dawn`, `everforest-light`, and `ember`, and the custom themes of the `themes` folder of each scope, created and edited in `Settings > Appearance` with a live preview. The RGB schemes need a truecolor terminal, and `NO_COLOR` removes the colors. Each connection can select a theme and an icon. The icons come in Unicode and Nerd Font sets. The status line shows the focus, the connection, the state, and the use of resources. `ui/wrap` wraps the text of a window row by row, on demand.

## 22. Operation and diagnostics

Files: `main.rs`, `cli.rs`, `text/cli.rs` (sqln-core), `terminal.rs`, `log.rs`.

The command line accepts `--project`, `--script`, `--log`, `--help`, and `--version`, and one target: a SQLite file, a DuckDB target, a data file, or a connection URI. `-c` or `--connection`, with `--scope`, names a saved connection. `--read-only` is the one connection option of a saved connection, for this session. `sqln help [topic]`, `sqln <command> --help`, `sqln version`, `sqln connections list [--project <folder>] [--output json]`, and `sqln completions bash|zsh|fish` (`cli.rs`) write to standard output. The topics `kafka`, `mongodb`, `elasticsearch`, and `cassandra` are the syntax guides, which AI completion and MCP also read. A usage error names `sqln --help` and does not print the help. `--execute`, `describe`, and `connections test` select the path of feature 25. `--dialect` serves an unconnected console. The setup covers mouse, paste, and the small terminal warning. The restore runs at exit and on panic, with a panic report. Shutdown signals save pending text and exit without questions. Interface quit uses the close and transaction questions. `--log` records kinds of events, never SQL, values, or passwords. The BEL sounds after `bellAfterSeconds`, with a default of 10 s.

## 25. Commands without the interface

Files: `batch.rs`, `batch/auth.rs`, `batch/describe.rs`, `batch/watch.rs`, `batch/check.rs`, `batch/output.rs`, `main.rs`, `exec/runner.rs`, `export/lib.rs`.

`sqln describe (<target> | -c <name>) [<object>]` opens a read-only session. Without an object, it writes `schema`, `name`, `kind`, and `detail` of each relation and object, of the visible schemas of a saved connection or of `--schema`. With an object, it writes one result set for each section of the structure view, the fields of a Kafka topic, or, with `--ddl`, the DDL. TSV is the default, and `--output csv|json` selects another format. `sqln connections test <name>` opens one session inside the connect limit and runs no SQL. Both use the password and trust rules of `--execute`. `describe` takes `--read-only`, `--connect-timeout`, `--sql-timeout`, and `--registry-user` of the connection options, and refuses the others. A Kafka consumer group has the kind `group` in its list.

`--execute` runs one instruction or a script without the terminal interface, with `--output csv|json` optional and `-` reading the script from standard input up to 10 MiB. `--connection <name>`, with optional `--scope global|project`, selects a saved definition instead of a target. `--password-file` and `SQLN_PASSWORD` feed the password, and `--yes` authorizes protected execution and missing file creation. The script runs in one execution, in order, on one reserved session, so session state such as variables stays. Every result set is written in order: `Encoder::start_set` closes the previous set, CSV and TSV repeat the header, and JSON writes one array per set. Without `--output`, standard output stays empty and each set reports its row count on the error stream; `rows affected` and `rows returned` carry the instruction number. The default stops at the first failed instruction; `--continue-on-error` keeps the run going through statement errors and reports each one, while a timeout, a stop, or a closed connection still ends it. `--single-transaction` opens the transaction with the session control, holds it past the run with `RunOptions::hold_transaction`, and ends it with one `COMMIT` or `ROLLBACK` statement; Redis, Kafka, and MongoDB refuse the flag, and a signal keeps the first-delivery rule of dropping the session. See the decision record for the full rules.

`sqln watch (<target> | -c <name>) --execute <SQL>` runs one read again every `--interval` seconds (10 by default, 1 at least) on one read-only session. `Condition::parse` reads `--when`: `rows>0`, `rows=0`, `changed`, or `<column> <op> <number>` on the first row. The run goes through the `Sinks` of `--execute`; a `Collector` keeps only the row count, the first row, and a hash, so no result is stored. Each run writes `time<TAB>rows<TAB>match` or `no match`. `--exec` runs through the shell on the change from no match to match, with the values in `SQLN_WATCH_*` variables. Three failures in a row end the command with exit code 1, a signal with 0. The audit source is `watch`.
