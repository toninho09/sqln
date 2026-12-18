# SQLN — Feature map

<!-- Agents: this file is long. Read the map, then one feature: scripts/doc-section.sh docs/FEATURE-MAP.md '<number>. <feature>'. -->

## State of this document

This document lists each feature of the application, its main files, and how it works.
The [architecture](ARCHITECTURE.md) gives the deep rules; the [plan](INITIAL_PLAN.md) gives the functional rules.
File paths start at the repository root. The system vault is `crates/vault/src/lib.rs`.

## Map

Read only the section of the feature: `scripts/doc-section.sh docs/FEATURE-MAP.md '<number>. <feature>'`. Its "Files:" line lists the main files.

| # | Feature |
|---|---|
| 1 | Application shell and main loop |
| 2 | Key map and discovery |
| 3 | Navigator and tree filter |
| 4 | Connections and connection form |
| 5 | Database connectors |
| 6 | Connection pool |
| 7 | Script execution |
| 8 | Query plan |
| 9 | Messages command history |
| 10 | Result differences |
| 11 | Run protection |
| 12 | Transactions |
| 13 | SQL editor |
| 14 | Query parameters |
| 15 | SQL analysis and formatter |
| 16 | Autocomplete |
| 17 | AI completion |
| 18 | AI explanations |
| 19 | Catalog and structure tab |
| 20 | Server sessions |
| 21 | ER diagram |
| 22 | Structure and data compare |
| 23 | DDL of an object |
| 24 | Results grid |
| 25 | Table view and key navigation |
| 26 | Grid editing |
| 27 | Export and file explorer |
| 28 | Import |
| 29 | Query history |
| 30 | Folders and configuration |
| 31 | Console saving and saved consoles |
| 32 | Credentials and trust |
| 33 | Appearance and themes |
| 34 | Operation and diagnostics |
| 35 | Local MCP assistant |
| 36 | Auto-refresh |
| 37 | Commands without the interface |
| 38 | Transfer between connections |
| 39 | Snippets |
| 40 | Demo database |
| 41 | Table form |
| 42 | Where used and column window |

## 1. Application shell and main loop

Files: `src/app.rs`, `src/app/state.rs`, `src/app/main_loop.rs`, `src/app/events.rs`, `src/app/draw.rs`, `src/app/modal.rs`, `src/app/modal/`, `src/app/keys.rs`, `src/app/keys/chain.rs`, `src/app/mouse.rs`, `src/app/mouse/windows.rs`, `src/app/mouse/context.rs`, `src/app/hints.rs`, `src/app/close.rs`, `src/terminal.rs`.

`run` owns the application state and the screen. The main loop sleeps until a key, a signal, a wake from background work, or its next timer, and then drains execution events for up to 8 ms per frame. The application draws only after a change. `app/keys` applies the key priority of [KEYMAP](KEYMAP.md), and `app/mouse` handles clicks, the wheel, and the drag of dividers and columns; `app/mouse/context` places the cursor on a right click and opens the commands of the panel. `app/hints` builds the hint row from the state on screen. `app/close` asks the exit questions in order, one tab at a time, and applies each answer at once. One query, `open_work` in `app/tables`, gives the work that a close or a quit asks about first: the edits of a table, an export of a table or compare tab, or a console that runs or has a transaction. `terminal` sets up the terminal and restores it at exit and on panic.

## 2. Key map and discovery

Files: `crates/core/src/input.rs`, `src/app/commands.rs`, `src/app/keys.rs`, `src/app/menus.rs`, `src/app/key_help.rs`, `src/app/hints.rs`, `crates/ui/src/ui/which_key.rs`, `crates/ui/src/palette.rs`, `crates/core/src/filter_list.rs`, `crates/core/src/text/`, `crates/ui/src/ui/text.rs`, `crates/ui/src/ui/text/*.rs`, `crates/core/src/input/*.rs`, `crates/ui/src/settings/shortcuts.rs`, `src/app/search.rs`.

`input` maps each key to an action in each focus region. It supports multi-key sequences and reads the user `keymap` rules from `config.json`. `Ctrl+W` opens the prefix menu (`ui/which_key`) with the second keys in groups. `fits_cursor` keeps the commands that have an effect now and belong to the panel of the cursor, and the keys of the other commands keep their action. `Ctrl+W Tab` opens its explorer page: `explorer_commands` lists what acts on the current row, and a key of the page goes through the `Navigator` region of the key map, so the page needs no bindings of its own. `Ctrl+W Space` opens the functional commands of the current panel with effective local shortcuts. `app/commands` shares availability, ordering, and target labels between discovery paths; `Action` remains the catalog. The palette includes editor and grid commands and keeps actions without shortcuts. Explorer row actions require explorer focus; add connection and scripts remain global. `filter_list` matches label, key, action name, and technical aliases. The normal hint row reserves the palette shortcut and fits more whole commands as width grows. The palette also goes to each relation of a catalog in memory and to each saved console (`app/menus`); it connects nothing. `app/search` builds **Search every connection** (`Ctrl+W G`) on the same window: columns, objects, console text, and the history of all connections arrive in slices from a blocking task, and `Palette::search` drops a slice of an older search. The same list filter core serves the history window. `ui/text` keeps all interface text in one file. A new console without text shows the first screen (`ui/welcome`), with the main keys, and the first character ends it. Without a tab, the same widget draws the home screen with a logo: the active console is then the hidden console, `App::home` is true, and `home_allows` keeps only the explorer commands and the commands that need no tab.

## 3. Navigator and tree filter

Files: `crates/exec/src/navigator.rs`, `crates/exec/src/navigator/*.rs`, `crates/ui/src/ui/navigator.rs`, `crates/core/src/catalog.rs`, `crates/ui/src/generate.rs`, `crates/exec/src/arrange.rs`, `src/app/folders.rs`.

The navigator shows the tree of connections, consoles, schemas, relations, columns, and the groups of the other objects of a schema. `Connection::consoles` holds the console rows, so a read of the tree does not read the disk. `refresh_tree_consoles` rebuilds them after a change of a console, only for the connections open in the tree. `/` filters the tree in memory, from the loaded catalogs, and opens no connection. A list shows `LIST_STEP` (50) items and a `RowKind::More` row; `Navigator::show_more` adds the next step, and the filter keeps its own counts. The row above a cut list shows `(50 of 5000)` from `Row::cut`. `Features::prefix_folders` puts Prometheus metrics (prefix up to `_`) and Kafka topics (prefix up to `.`) in `RowKind::Prefix` folders of `PREFIX_MIN` (10) or more, and `Features::shared_parts` with `short_name` write Loki streams without the labels that all streams share. The drawing cuts a long name with `…` and returns the full name of the cursor row for the status line. `g` lists the SQL templates of a relation and the **DDL** entry, and the application inserts the generated text. `y` copies the row name without quotes. An object copy omits routine arguments and the table of a trigger.

`RowKind::Folder` is a folder of saved connections, with its first connection as `Row::connection`. `arrange::top_items` puts a folder at the place of its first connection and gathers its other connections, in one scope. `Row::in_folder` adds one indent level, and `Row::depth` stays the level below the connection, so the cursor key does not change. Each move gives an `Arrangement`: the new order of one file. `App::arrange` writes it with `Change::Arrange`, and then applies it in memory. A refusal or a failed write changes nothing. `apply_connections` sorts the list in the order of the files, so a reload shows the new order. The closed folders go to `workspace.json` with the layout.

`RowKind::Group` is a group of one kind (`catalog::Group`) under a schema, and `RowKind::Object` is one object of `Schema::objects`, with `Row::relation` as its place. `push_groups` adds the groups after the relations, and a group without objects stays out. The cursor key keeps the group and the label of the object, which is unique in its group (`Object::label`), so the cursor stays on an overload after a new read.

## 4. Connections and connection form

Files: `crates/exec/src/connection.rs`, `crates/ui/src/form.rs`, `crates/ui/src/form/*.rs`, `crates/ui/src/ui/form.rs`, `src/app/connections.rs`, `src/app/connections/*.rs`, `crates/session/src/connector/target.rs`, `crates/session/src/connector/target/*.rs`, `crates/session/src/connector/token.rs`.

`Definition` holds the connection settings, and `Source` selects a SQLite file, a DuckDB file, or a network target. A network connection can hold a command that runs before it (**Run before connecting**, `preConnect`); `connector/tunnel::check` gives the rules of the form and of `config.json`. A PostgreSQL or MySQL connection can instead hold a password command (**Password command**, `passwordCommand`): `crates/session/src/connector/token.rs` runs it at each new session, and `Definition::trusted_command` gives the text that the trust step confirms.
`ConnectionKey` holds the saved connection ID and its global or project scope. `crates/session/src/connector/target/kind.rs` holds `SourceKind`, the one list of connection types: the `kind` of `config.json`, the type choice of the form (`SourceKind::FORM_ORDER`), and the link to `Engine`. The form holds text only and builds a definition on request. `app/connections` owns the catalogs and the actions of the navigator and the form. A file or a URI from the command line enters `connector/target`; that connection lives for the session only and writes no file. `sqln -c <name>` opens or selects a console of a saved connection after the tabs come back. `p` in the navigator erases the saved password, and the removal of a connection offers that deletion separately.

## 5. Database connectors

Files: `crates/session/src/connector/mod.rs`, `crates/session/src/connector/*.rs`, `crates/lang/src/kafka.rs`, `crates/lang/src/kafka/*.rs`, `crates/postgres/src/postgres.rs`, `crates/postgres/src/postgres/*.rs`, `crates/mysql/src/mysql.rs`, `crates/sqlite/src/sqlite.rs`, `crates/duckdb/src/duckdb.rs`, `crates/redis/src/redis.rs`, `crates/redis/src/redis/live.rs`, `crates/kafka/src/kafka.rs`, `crates/kafka/src/kafka/*.rs`, `crates/databricks/src/databricks.rs`, `crates/databricks/src/databricks/*.rs`, `crates/http/src/clickhouse.rs`, `crates/http/src/clickhouse/*.rs`, `crates/http/src/trino.rs`, `crates/http/src/libsql.rs`, `crates/http/src/libsql/*.rs`, `crates/cassandra/src/cassandra.rs`, `crates/cassandra/src/cassandra/*.rs`, `crates/http/src/prometheus.rs`, `crates/http/src/prometheus/*.rs`, `crates/connector/src/connector.rs`, `crates/session/src/connector/tunnel.rs`, `crates/postgres/src/postgres/copy.rs` (COPY with the client), `crates/mongodb/src/mongodb.rs`, `crates/mongodb/src/mongodb/*.rs`, `crates/http/src/elasticsearch.rs`, `crates/http/src/loki.rs`.

`Connector` declares the dialect and the `Capabilities`. `Session` runs one statement, delivers the rows to `ResultSink`, and reports the transaction state. `ResultSink::mask` hides the columns that `maskColumns` of the connection names (`crates/core/src/mask.rs`), so the grid, a capture, and an export all receive `********`; `App::masked_refusal` blocks the edit of such a table. Only this module knows driver types. PostgreSQL reads through the simple protocol, so each value keeps the database text. MySQL keeps the text and reads notices with `SHOW WARNINGS`. `COPY TO STDOUT` gives rows of one `data` column, and a connection with **Hide columns** refuses it before the run; `COPY FROM STDIN` reads the file that `src/app/copy_file.rs` asks for before the run (`RunOptions::copy_input`). A MySQL session reads `@@SESSION.sql_mode` when it opens, and the modes `NO_BACKSLASH_ESCAPES` and `ANSI_QUOTES` give the dialect `MySqlNoBackslash`, `MySqlAnsiQuotes`, or `MySqlAnsiNoBackslash` to the connection and its consoles. Before the first session, a run opens one to read the mode, then splits and checks the text (`App::start_dialect_read`). SQLite runs `rusqlite` on its own thread, because the driver is synchronous; DuckDB follows the same pattern with `duckdb`, and it reads the result through Arrow, so a list, a struct, and a timestamp keep the text of the database. A data file (CSV, TSV, JSON, or Parquet) opens a database in memory with a view of the file (`DuckdbSource::Data`). `DuckdbSource::DataUrl` reads a URL with a DuckDB extension; the path of a bucket URL can hold `*` and `**` (`DataUrl::is_glob`), and the view then reads with `union_by_name`. A missing extension requires confirmation. HTTP and HTTPS offer a temporary copy. The copy stays with its source pool. Disconnect removes the copy and restores the URL. Both sources accept `.gz` and `.zst` on text data files. The `:memory:` file text opens one database in memory, which lives in the only session of its pool: `Capabilities::single_session` limits the pool to one place, no idle timeout closes it, and the session returns clean instead of discarded, so temporary tables persist until a disconnect. Redis runs one command per line, with the quote rules of `connector::words::split_words`. `HGETALL`, `SMEMBERS`, and `LRANGE` or `ZRANGE` by index read in parts (`RedisSession::read_paged`), so the grid limit stops a large reply before it fills the memory. Kafka keeps its native commands, one per line: `crates/lang/src/kafka/command.rs` reads `TOPICS`, `PARTITIONS`, `CONSUME`, `TAIL`, `GROUPS`, and `GROUP`. `crates/lang/src/kafka/command/select.rs` maps multiline `SELECT` and `SELECT … EMIT CHANGES` to the same finite and continuous reads, with column projections. `crates/lang/src/kafka/filter.rs` checks each decoded message in the client, one blocking task per batch of up to 256 messages or 1 MiB (`batchMessages` and `batchBytes` of the connection), with the JSON of each part parsed once and the headers built only for a reader of them, `crates/lang/src/kafka/filter/parse.rs` reads the conditions, and `crates/lang/src/kafka/filter/expr.rs` visits the values of the filter and of the SELECT columns on demand. `crates/lang/src/kafka/filter/functions.rs` holds the Postgres functions, and `crates/lang/src/kafka/filter/time.rs` reads intervals and `TO_CHAR` formats. `crates/lang/src/kafka/filter/evaluation.rs` checks cancellation and bounds generated text buffers, including streaming output. A read assigns partitions to its own librdkafka consumer and never commits, so the cluster creates no group. `crates/kafka/src/kafka/registry.rs` reads Avro, JSON Schema, and Protobuf schemas by id, and `crates/kafka/src/kafka/decode.rs` turns the Confluent wire format into JSON. A continuous command (`sql::is_continuous`) grows a live result until **Stop**: Pub/Sub, `MONITOR`, `SYNC`, and `PSYNC` read on an own RESP2 connection in `crates/redis/src/redis/live.rs`, and `XREAD` with `BLOCK`, or `XREADGROUP` with `BLOCK` and `>`, reads again on the session. MongoDB reads a subset of the `mongosh` syntax: `sqln_lang::mongodb` turns each statement into one database command with the fields in the order of the text, and the `sqln-mongodb` driver runs it, reads a cursor document by document, and writes each document as relaxed Extended JSON in the `document` column. Elasticsearch and OpenSearch take REST requests in the form of the Kibana console and SQL: `sqln_lang::elasticsearch` splits and reads them, and the `sqln_http::elasticsearch` driver sends each one with `reqwest` and turns the JSON answer into a grid (`crates/http/src/elasticsearch/convert.rs`): hits as `_index`, `_id`, and `_source`, SQL pages with their cursor, and flat lists as tables. Prometheus runs PromQL and REST requests over the HTTP API: `sqln_lang::prometheus` splits the text (a line with a method and one path is a REST request, the rest is PromQL with an `OVER` or `AT` clause at the end), and the `sqln_http::prometheus` driver sends each request with `reqwest`, turns the samples into rows of `__name__`, labels, `time`, and `value` (`crates/http/src/prometheus/convert.rs`), and reads the connect version from `/api/v1/status/buildinfo`. It limits the HTTP body and decoded JSON, sends server notices to `ResultSink`, and reads metric details from `/api/v1/metadata`. It reads metric labels with an exact `__name__` selector. REST rows from an object list keep the other fields of the object. Mixed lists and nested fields keep their JSON values. Cassandra and ScyllaDB run CQL with the `scylla` driver (`sqln-cassandra`): one driver session for each SQLN session, prepared statements for parameters, and a table page that drops the rows of the earlier pages, because CQL has no `OFFSET` (`sql::cql`). Databricks sends each statement to a SQL warehouse through the SQL Statement Execution API (`crates/databricks/src/databricks/api.rs`) and reads the result parts in the Arrow format (`crates/databricks/src/databricks/arrow.rs`); each request carries the catalog and the schema of the session, because the API keeps no session. Without a TLS choice, `Tls::Auto` applies: `connector/auto_tls` tries verified TLS on a remote address and no TLS on `localhost`, loopback, and Unix sockets (`NetworkTarget::first_tls`; a command before the connection counts as remote), and tries the other mode once when the driver reports that the server refused the first mode (`ConnectError::tls_refused`). A remote server without TLS first needs the acceptance of the user (`Fix::PlainFallback`, `ExecEvent::PlainTlsOffered`, `src/app/connections/plain_tls.rs`; `--yes` with `--execute`), which `AutoTls::forget` drops at the disconnect. A certificate error never falls back. Kafka, Databricks, MongoDB, and Cassandra use only the first mode. `connector/tls` reads CA and client certificate files.

Loki `TAIL` uses a WebSocket and sends `time`, `line`, and all labels in one `labels` cell per row.

With a command before the connection, `connector/tunnel::TunnelConnector` wraps the driver. The first session chooses a free local port, starts `sh -c` with `SQLN_LOCAL_PORT`, `SQLN_HOST`, and `SQLN_PORT`, and waits for the port. `NetworkTarget::local_port` sends only the TCP traffic to `127.0.0.1`: TLS, trust, and the password keep the host of the connection. The HTTP sources keep the name in the URL and in the `Host` header (`connector/http`). Kafka and MongoDB refuse the command.

Cancellation uses a `Canceller` separate from the session: `CancelToken` on PostgreSQL, `KILL QUERY` on a temporary connection on MySQL, `InterruptHandle` on SQLite and DuckDB, `CLIENT UNBLOCK` on Redis, the stop token of the sink on Kafka, `POST /statements/{id}/cancel` on Databricks, `KILL QUERY` with the query id on ClickHouse, `killOp` of the operation with the comment of the statement on MongoDB, `_tasks/<id>/_cancel` of the task with the `X-Opaque-Id` of the request on Elasticsearch (or a closed connection without the privilege), the drop of the current request on Prometheus, the end of the wait on libSQL, which then closes the session, and the end of the wait on Cassandra, whose session stays. Cleaning returns the session to its base state (`DISCARD ALL` without `DEALLOCATE ALL`, `Conn::reset`, drop, or `DISCARD`, the `CLIENT` modes, and `UNWATCH`).

## 6. Connection pool

Files: `crates/session/src/pool.rs`.

Each connection definition has one pool. The default limit is five. The pool serves a free idle connection, opens below the limit with a 30 s deadline, or queues the request in arrival order. On reuse, `is_alive` removes a lost connection. Each session handed out, new or idle, runs the **Startup SQL** of the connection (`startupSql`, `Session::run_setup`) before the console context, and `Ctrl+O` in its form field opens the window of several lines (`crates/ui/src/ui/startup.rs`, `src/app/modal/startup.rs`); `SourceKind::startup_sql_refusal` gives the rules of the form and of `config.json`, and `sql::is_session_setup` the statements that a read-only or production connection accepts. Cleaning happens before the return, and a session with unconfirmed cleaning is dropped. **Disconnect** closes the idle sessions and raises the generation; sessions of an old generation close on return. After them, `Connector::release` stops what the connector keeps, such as the command before the connection. A pinned console (`src/app/pin.rs`) keeps its lease between runs; the `pinSessions` preference pins a console in `App::bind_console` and after **Disconnect** while the pinned consoles stay below the limit minus one, and `Console::pin_missed` makes the first run of a console beyond that say why. `App::note_lost_session` (`src/app/pin.rs`) says once for each console (`Console::session_hinted`) that a session `SET`, `USE`, or temporary table of `sql::keeps_session_state` does not reach the next run.

## 7. Script execution

Files: `crates/runtime/src/exec/mod.rs`, `crates/runtime/src/exec/runner.rs` (with `crates/runtime/src/exec/runner/admission.rs` for the lease and the refusals, `crates/runtime/src/exec/runner/statement.rs` for one statement), `crates/core/src/sink.rs`, `crates/core/src/progress.rs`, `crates/ui/src/console.rs`, `crates/ui/src/console/events.rs`, `crates/ui/src/console/view.rs`.

The console sends a copy of the text and receives an `ExecutionId`. `sql` separates the statements, and the pool delivers a reservation or queues the request. Each console has one task (`exec/runner`) that owns the reserved session. The task runs one statement at a time, applies the row cap plus one row, and asks the transaction state after each statement. With `cap_in_sql`, `sql::with_row_limit` adds that number as `LIMIT` to a plain read without its own limit, and `ExecEvent::LimitAdded` reports it. On error, timeout, or stop, the sequence ends. `exec/sink` batches 200 rows, applies the cap and the budget, and sends notices before the end of the statement; a cap cancellation is not a statement error.

Stop triggers the `Canceller` and starts a 5 s deadline. The task keeps reading and discards the rows. Without an answer and without a transaction, `exec` closes the connection. With an open transaction, the interface asks for confirmation. The application drops an event whose `ExecutionId` is not current, so an old response never refills a grid.

## 8. Query plan

Files: `crates/exec/src/plan.rs`, `crates/ui/src/console.rs`, `crates/ui/src/result.rs`, `src/app/run_sql.rs`, `src/app/profile.rs`, `crates/store/src/store/profile.rs`, `crates/sql/src/sql/fingerprint.rs`.

`Ctrl+W E` and `Ctrl+W A` follow the path of a run with a `RunTarget::Plan`. `plan::Explain` adds the prefix of the dialect, and the editor marks keep the text of the user. A plan needs one statement, and a statement with `EXPLAIN` is refused.

`Console::explain` marks the execution. When the result ends, `plan_view` reads the text of the database and `ResultTab::show_plan` replaces the grid with the tree. PostgreSQL gives JSON, MySQL gives the tree text, and SQLite gives rows with a parent. The text stays after a limit, a text that the reader refuses, or a full budget, and **Messages** explains the reason. The `Share` column subtracts the children of each node, because a database reports a value with the nodes under it. It uses the real time when the plan has it, and the cost when it does not. `Removed`, `Buffers hit/read`, and `Hint` come from the same nodes. `hints` writes the labels `hot`, `seq scan`, and `estimate off` as text.

A plan has no statement for a new read, so an export uses the loaded rows. The query history does not record a plan.

## 9. Messages command history

Files: `crates/exec/src/command_log.rs`, `crates/session/src/trace.rs`, `crates/core/src/limited.rs`, `crates/ui/src/console.rs`, `crates/ui/src/ui/messages.rs`, `crates/runtime/src/exec/runner.rs`.

Each console keeps a 10 MiB in-memory command history. New runs and connection changes keep it; closing the console discards it.
Records show effective commands, separate parameters, results, and elapsed time. Oversized text has an explicit truncation marker.
Internal and shared records stay hidden until **System commands** is on in Settings > Results. Hidden records still use the budget.
Shared operations capture the active console of the same connection at operation start. Import, authentication, and hidden driver operations stay out.
The view follows new records only at the end. This history is separate from diagnostic logs and `history.jsonl`.

## 10. Result differences

Files: `crates/exec/src/analysis.rs`, `crates/exec/src/analysis/diff.rs`, `src/app/analysis.rs`, `crates/ui/src/console.rs`, `crates/ui/src/result.rs`.

`X` (`src/app/remote_run.rs`) runs the statement of a complete plain read that ran alone on another connection of the same dialect, in a temporary task of the pool as `src/app/definition.rs` does, and `Console::show_remote` adds the rows as a tab with `ResultTab::remote` set, owning their reserved bytes. When the columns are the same, the run was not cut, and the result has no hidden column (`maskColumns` would make both sides read equal), the key picker of `D` opens at once. `D` picks the other tab and the key columns, then `Job::diff` reads both tables in bounded steps. Each added, removed, or changed row is built with a `RowWriter` and reserved in the data budget at once, so a row that does not fit ends the job with the memory reason. `Report.table` carries the rows to `Console::show_diff`, which opens a read-only tab with `ResultTab::diff` set. The tab owns the reserved bytes, and `remove_group` or a close releases them. A diff tab is no source of profile, chart, or comparison. The grid marks with `*` each cell of a `~ before` or `~ after` row that differs from its pair (`changed_cell`).

## 11. Run protection

Files: `src/app/guard.rs`, `crates/sql/src/sql/classify.rs`, `crates/sql/src/sql/no_where.rs`.

Before a run, the application asks one question in two cases: a write without `WHERE` (`sql::lacks_where`: the main statement, also after `EXPLAIN ANALYZE` or `PREPARE … AS`, a part in parentheses such as `WITH`, a MySQL executable comment, the body of a `DO` block, and a MongoDB `updateMany` or `deleteMany` with `{}`), or a state change on a production connection (`sql::changes_state`). A connection with `"production": true` shows the badge. On a production connection, Redis and Kafka ask before a command outside their read lists, MongoDB before a method outside its read list (`sqln_lang::mongodb::is_known_read`), Elasticsearch before a request or SQL statement outside its read list (`sqln_lang::elasticsearch::is_known_read`), Prometheus before a REST request outside its read list (`sqln_lang::prometheus::is_known_read`), and Cassandra before a statement outside its read list (`sql::cql::is_known_read`), except `USE`.

## 12. Transactions

Files: `crates/runtime/src/exec/runner.rs`, the `Session` methods of each connector, `crates/ui/src/ui/statusline.rs`.

A console runs in autocommit by default. Manual mode sends `TransactionCommand` for commit and rollback. Each driver reports its state its own way: `is_autocommit` on SQLite, `SERVER_STATUS_IN_TRANS` on MySQL, and a clock probe through the simple protocol on PostgreSQL. An unknown state demands confirmation before the next run. The status line shows the age of an open transaction, with the error color from 5 min.

## 13. SQL editor

Files: `crates/ui/src/editor/mod.rs`, `crates/ui/src/editor/conventional.rs`, `crates/ui/src/editor/undo.rs`, `crates/ui/src/editor/buffer.rs`, `crates/ui/src/editor/search.rs`, `crates/core/src/find.rs`, `crates/ui/src/editor/suggestions.rs`, `crates/ui/src/editor/marks.rs`, `crates/ui/src/editor/pointer.rs`, `crates/ui/src/editor/replace.rs`, `crates/ui/src/editor/fields.rs`.

EdTUI holds the text. In the conventional mode, `editor/conventional` owns the selection with IDE keys, and EdTUI stays in insert mode. The Vim mode is the alternative; both modes share the run actions. `editor/buffer` holds the text operations on `Lines`. Search is literal and without case (`crates/core/src/find.rs`), with one shared bar for both modes and replace support. `editor/undo` holds the history of the conventional mode, and `undoLimitBytes` limits its size. The Vim mode uses the stacks of EdTUI, which have no memory cap, and [ARCHITECTURE](ARCHITECTURE.md) lists that debt.

## 14. Query parameters

Files: `crates/ui/src/parameters.rs`, `crates/sql/src/sql/parameters.rs`, `crates/ui/src/ui/parameters.rs`, `crates/postgres/src/postgres/text_io.rs`, `crates/postgres/src/postgres/parameters.rs`, `crates/runtime/src/exec/runner.rs`.

`sql/parameters` finds `:name` occurrences with the shared lexer, outside quotes and comments, and `bind` rewrites each statement to the markers of the dialect with the values kept separate. Numbers keep their text and take a typed cast in SQL, or an exact `DECIMAL` binding in DuckDB; PostgreSQL binds through the extended protocol, MySQL through prepared statements, and SQLite through `raw_bind_parameter`. The rewrite records each replacement range, so a database error offset maps back to the editor text.

`parameters` at the root holds the panel of one console: fields by name, type, value, and Set state. The `tick` of `app/persist` polls detection on a blocking task 200 ms after the last edit; a run validates only the names of the chosen statements and focuses the first missing field. `ui/parameters` draws the panel between the editor and the result tabs, with the collapse title, up to five rows, and the error row. `Capabilities::parameters` controls which sources offer the panel.

`connector/postgres/text_io` wraps the socket or the TLS stream and changes the result-format words of marked `Bind` frames to text, so results keep the database text without per-type decoders. The executor binds each statement after the added `LIMIT`, and **Messages** records the original SQL with the separate values; `history.jsonl` keeps the `:name` text. The captured bindings serve a full export reread and clear with the results.

## 15. SQL analysis and formatter

Files: `crates/sql/src/sql/lexer.rs`, `crates/sql/src/sql/statement.rs`, `crates/sql/src/sql/classify.rs`, `crates/sql/src/sql/no_where.rs`, `crates/sql/src/sql/format.rs`, `crates/sql/src/sql/request.rs`, `crates/sql/src/sql/cql.rs`, `crates/lang/src/mongodb/*.rs`, `crates/lang/src/{elasticsearch,loki,prometheus}/*.rs` (registered by `sqln_lang::install`).

The lexer tokenizes per dialect. The statement splitter keeps the positions and handles `DELIMITER`; the table view refuses a text with a second command or an open token. `sql/classify` decides three classes: a plain read (`is_plain_read`), a missing `WHERE` (`lacks_where`, in `sql/no_where`), and a state change (`changes_state`). The formatter moves only line breaks and spaces, so each token stays the same.

## 16. Autocomplete

Files: `crates/exec/src/complete/mod.rs`, `crates/exec/src/complete/context.rs`, `crates/exec/src/complete/grammar.rs`, `crates/exec/src/complete/keywords.rs`, `crates/exec/src/complete/vocabulary.rs`, `crates/core/src/catalog.rs`, `crates/exec/src/complete/items.rs`, `crates/exec/src/complete/kafka.rs`, `crates/exec/src/complete/mongodb.rs`, `crates/exec/src/complete/elasticsearch.rs`, `crates/exec/src/complete/prometheus.rs`, `crates/exec/src/complete/loki.rs`, `crates/exec/src/complete/selector.rs`.

`complete/context` reads the text around the cursor and finds the expected kind of name. The suggestions come from the catalog: schemas, tables, views, and columns read on demand, with aliases, quotes, and the keywords of the dialect. After `ON`, the suggestion uses the foreign keys that the application reads together with the columns. After `JOIN`, `add_join_candidates` offers the relations that those keys join to the relations of the statement, with alias and condition. `add_routines` offers the user functions of the catalog. The `suggestionKeys` preference chooses the key.

`complete/grammar` selects built-in types for `CREATE TABLE`, `ALTER TABLE`, and `CAST` per dialect. Column options and query clauses use the cursor context. Functions show parameter signatures in the list. Acceptance inserts empty parentheses and puts the cursor inside. Existing parentheses and arguments stay unchanged. The console and table fields use the same rules. These suggestions use local lists, with no database request.

For Loki, `complete/loki` reads label names and stream selectors from the catalog.

For Prometheus, `complete/prometheus` inserts metric names and label names from the catalog. It keeps colons in recording rule names. It uses an exact `__name__` matcher for metric names that need quotes.

`complete/selector` holds what the completions of LogQL and PromQL share: the label names of a selector, the quoting of a name, and the tokens around the cursor.

## 17. AI completion

Files: `crates/exec/src/ai/`, `src/app/ai/mod.rs`, `crates/ui/src/editor/ai.rs`, `crates/runtime/src/exec/ai.rs`, `crates/ui/src/prompt.rs`, `crates/ui/src/ui/prompt.rs`.

The editor adds an explicit Action above local suggestions: the plain row starts a request at once, and the request row above it opens a one-line modal whose text travels as `request` in the body. `app/ai` captures a revision-checked interval, obtains local consent, and coordinates schema reads and HTTP requests. `exec/ai` reads complete structural snapshots through an authorized pool lease. The memory cache follows catalog refresh generations. `ai` prepares bounded context for the OpenAI-compatible chat protocol, with a system message of common rules and the language of the dialect (the Kafka guide of `lang/src/kafka/guide.md` for Kafka, and the MongoDB guide of `lang/src/mongodb/guide.md` for MongoDB), with OpenRouter as the default endpoint, and carries the reasoning effort of the provider in the request body. The editor shows ghost text at the cursor only. Several ghosts wait at once, bounded by the Max simultaneous setting, with parallel requests. Each acceptance is one undo step and never runs SQL. Global and project settings use vault references or rotating key-file paths. A Kafka request focuses on the topic of the statement at the cursor, with `complete::statement_topic`, and sends the field paths of that topic only. See [AI completion](AI_COMPLETION.md).

## 18. AI explanations

Files: `crates/exec/src/ai/explain.rs`, `crates/exec/src/ai/client.rs`, `crates/exec/src/command_log.rs`, `src/app/ai/explain.rs`, `crates/ui/src/console.rs`.

`aiExplainError` (`Ctrl+W M`) explains the newest failed user command since the console's current connection association. A connection change keeps earlier history but excludes its errors from explanations. `aiExplainPlan` (`Ctrl+W T`) explains the plan grid with the original executed statement, not the current editor text. Both use the configured AI provider and ask for consent on each request. Redis and Valkey qualify for error explanations. The request includes an already loaded AI schema snapshot, but starts no schema read. Preparation runs in a blocking task with context and memory limits. The answer opens a text window and never changes or executes SQL. A new execution, tab change, close, or cancellation rejects a late answer. See [AI explanations](AI_COMPLETION.md#explain-an-error-or-a-plan).

## 19. Catalog and structure tab

Files: `crates/core/src/catalog.rs`, `crates/sql/src/structure.rs`.

The catalog is a cache in memory, outside the disk. Schemas and tables load first; columns and foreign keys load on demand. On PostgreSQL and MySQL, the columns bring a `ColumnNote` with the type, the comment, and the primary key mark, and `ExecEvent::ColumnsLoaded` brings the comment of the table (`Session::read_relation_comment`) into `Relation::comment`. Autocomplete, the explorer (`navigator::Row::comment`), and the status line of a table tab show the first line of a comment through `printable`. A key failure does not fail the columns. The structure tab runs the catalog queries of `structure`, per database, scope, and section. `Section::sections` lists the sections of a dialect: PostgreSQL and MySQL add the statistics section, with one metric per row (`name`, `value`); SQLite, DuckDB, and Databricks show no statistics section. The statistics run no `COUNT`: the count of rows is an estimate of the database (`reltuples` and `pg_stat_user_tables` on PostgreSQL, `information_schema.TABLES` on MySQL), and the sizes come from the catalog or the storage engine.

## 20. Server sessions

Files: `crates/sql/src/structure.rs`, `crates/ui/src/table.rs`, `src/app/tables.rs`, `src/app/tables/structure.rs`, `crates/exec/src/table_sql.rs`.

`S` in the navigator opens a structure tab with `Scope::Sessions`, so the tab reuses the pages, stop, budget, search, copy, and export. PostgreSQL reads `pg_stat_activity`, and MySQL reads `information_schema.PROCESSLIST`. The query leaves out the session that reads the list. The first column is the number of a session, the second is its user, and the last is its query.

`L` and `Ctrl+W L` open `Scope::Locks` in the same kind of tab. PostgreSQL joins `pg_stat_activity` with `pg_blocking_pids` and the lock that is not granted; MySQL reads `sys.innodb_lock_waits`. Each row is one wait, and the first two columns are the number and the user of the session that **blocks**, and the last is its query, so the signal path below serves both tabs: `Scope::takes_signals` and `TableTab::takes_signals` mark them. The session that reads the list is never offered as a blocker. The question names the blocking session. A recursive query (`WITH RECURSIVE` in `crates/sql/src/sql/dialect/postgres.rs` and `crates/sql/src/sql/dialect/mysql.rs`) walks the waits from the sessions that wait for no one, so the rows follow the line of waits and the `chain` column, after the two users, shows it as `5 > 7 > 9`; `ask_session_signal` reads that column by its name and `session_signal_body` names the line when it holds more than two sessions. The query needs MySQL 8.0 or MariaDB 10.6.

`Ctrl+W Q`, `Ctrl+W Z`, `Ctrl+W U`, and `Ctrl+W W` open `Scope::Queries`, `Scope::TableSizes`, `Scope::UnusedIndexes`, and `Scope::Statements` in the same kind of tab, on PostgreSQL and MySQL only (`has_monitor` in `crates/sql/src/structure.rs`, `App::open_monitor` in `src/app/tables/structure.rs`). The running queries use the columns of the sessions tab, so `Scope::takes_signals` marks them too; the sizes, the unused indexes, and the statements take no signal. `Scope::Statements` ranks `pg_stat_statements` (PostgreSQL 13+) or the digest summary of `performance_schema` (MySQL) by total time, with `LIMIT 200`; when the read fails because the server does not have the source that the error names, `TableTab::failure_text` adds `statements_setup(dialect)`, the steps that the server needs. The sizes come in bytes, so the grid sorts them as numbers.

`q` and `K` read the row of the cursor and ask first. The answer sends a `PageKind::Signal` request through the task of the tab. `signal_sql` receives a `u64`, so no text of a cell reaches the SQL. A signal that the database accepts marks the tab as `pending`: the tab on screen reads the sessions again at once, and another tab reads them when it comes back. An error of the database stays in the tab, and the rows stay.

## 21. ER diagram

Files: `crates/exec/src/diagram/mod.rs`, `crates/exec/src/diagram/sql.rs`, `crates/exec/src/diagram/layout.rs`, `crates/exec/src/diagram/mermaid.rs`, `crates/exec/src/diagram/svg.rs`, `crates/ui/src/diagram_tab.rs`, `crates/ui/src/ui/diagram.rs`, `src/app/diagram/mod.rs`, `src/app/modal/diagram_save.rs`.

`d` in the navigator, or `Ctrl+W D`, opens a `Tab::Diagram`, a third kind of main tab. `row_diagram` and `diagram_target` give the target and the reason of a refusal, so the key, the hint row, and the menu agree. A connection without its catalog waits in `pending_diagrams`, and the catalog read opens the diagram of the current schema. Each connection keeps its place in the list, so a second request does not cancel the first. The tab has its own executor task, so the read has the time limit, `Ctrl+W x`, the pool queue, the password, and the budget of a page. `diagram/sql` writes two queries per database: the columns of each table of a schema with their place in the primary key, and each pair of columns of the foreign keys that leave or reach the schema. One execution runs both, with no row cap, and the tab parses the rows only at the end. `Model::build` joins the pairs of each key by table and name, gives a SQLite key without target columns the primary key of its target, and makes a stub of each table of another schema. A table focus keeps the table and the tables that its keys join.

`diagram/layout` is pure and gives the same picture for the same model. The parent of a key stands on the left of its child: a depth search turns the keys of a cycle, and the longest path gives the layers. A key that crosses layers passes one row of each layer between. Four sweeps order each layer by the mean place of its neighbors. Each gutter gives each vertical part of a line its own track, from the left, and a line that meets the left layer on a row where another line meets the right layer takes a track on the left of it. The pieces of the lines stay in one list per row, and the glyph of a cell joins the arms of each piece. The tables without keys stand in rows under the layers. An arrow selects the nearest box that starts past the edge of the selected box.

`Detail` (names, keys, all) is the zoom: `Layout::new` and the exports take it, so the picture, the Mermaid text, and the SVG agree. `DiagramTab.search` holds the query and the matching boxes; while it is typed, `panel()` gives no region, so the keys are text. `diagram/svg` places its own layout for marks of two columns (`PK`, `FK`), draws it in fixed cells (`to_svg`), escapes each name and drops control characters. `e` opens `src/app/modal/diagram_save.rs`; `save_diagram` writes a new file with `write_atomic` and `Expect::Missing`, so an existing file is refused with the reason.

`diagram/mermaid` writes the `erDiagram` text of the boxes on screen. Each entity uses an `e<n>` id and its name as an alias, because a database name can hold any character. A type or a column name keeps only the characters that Mermaid accepts, and a changed name keeps the original name as a comment.

## 22. Structure and data compare

Files: `crates/exec/src/compare/mod.rs`, `crates/exec/src/compare/sql.rs`, `crates/exec/src/compare/schema.rs`, `crates/exec/src/compare/ddl.rs`, `crates/exec/src/compare/data.rs`, `crates/exec/src/compare/form.rs`, `crates/ui/src/compare_tab.rs`, `crates/ui/src/ui/compare.rs`, `src/app/compare/mod.rs`.

`c` in the explorer, or `Ctrl+W v` in any panel, opens the dialog. `compare_here` gives the source of `Ctrl+W v`: the row of the explorer with the focus, the sides of a compare tab, the focus of a diagram, the table of a table tab, or the current schema of a console. The row gives the source: a connection gives its current schema, a schema gives itself, and a table or a column gives its table. A table starts a data compare, and a connection or a schema starts a structure compare. The target is the next connection, with the same schema and table, and each field can change. The dialog reads the catalog of a connection that has none. A connection, a schema, and a table field open a `FieldList` with the focus: the names that the text keeps (`filter_list::holds_words`), and a mark. The application gives each schema its tables (`SchemaChoice`), without views. `draw_anchored_list` in `crates/ui/src/ui/mod.rs` draws the list, as it draws the suggestions of the editor. Redis, Valkey, a view, and a console row refuse with a reason.

The tab is a fourth kind of main tab (`Tab::Compare`). It has one executor task for each side, so each read has the pool, the password, the stop, and the budget of its own connection. `compare/sql` writes the queries of each database: the columns, the keys and checks, the indexes, and on SQLite the text of each table and index. Each side runs them in one execution, with the schema in the context of the session and no row cap. On PostgreSQL that context is `search_path`, so the definitions name the objects of the schema without the schema.

`compare/schema` builds one model per side and compares them. Tables and columns match by name. Keys and indexes match by name on PostgreSQL and MySQL, and by their columns on SQLite and between two dialects. Between two dialects, the type and the default of a column do not count, and the checks stay out. A table focus keeps only that table, and the source table takes the name of the target table.

The grid has one row per difference: the change, the object, the table, the name, and a short text of each side. `S` opens the script of `compare/ddl` in a new console of the target, with the schema of the target, and `Y` copies it. Nothing runs the script, so the run protection acts when the user runs the console. The script removes the keys first, then the columns and the tables, creates the tables, changes the columns, and adds the indexes and the foreign keys last. A removal stays a comment unless the dialog asks for statements. SQLite rebuilds a table for a change that `ALTER TABLE` cannot make. Two dialects give no script.

A data compare reads in three steps. First, each side reads the columns of its table, and `compare::data::plan` checks the primary key of the source, the same primary key in the target, and the columns of the target. Then the source reads each row, and `DataCompare` keeps the rows in the budget with an index of their keys. Last, the target reads each row, with no time limit, and each batch meets the source rows at once: an equal row leaves the budget. A full budget ends the compare with no result. NULL equals only NULL, two numbers compare by their decimal value (`decimal`), and other values compare by their bytes. The grid has a `Change` column and the columns of the source: an update takes two rows, the source row and the target row. The script has one statement per row in one transaction, with the literals of the target dialect. A column that the target makes itself stays out of the script, and a PostgreSQL key with `GENERATED ALWAYS AS IDENTITY` gets `OVERRIDING SYSTEM VALUE`.

## 23. DDL of an object

Files: `crates/exec/src/definition.rs`, `src/app/definition.rs`, `crates/exec/src/compare/ddl.rs`, `crates/exec/src/compare/sql.rs`.

`definition::definition_sql` gives the queries of the DDL of a `Target`: a table, a view, or an object of `Schema::objects`. A database function gives the text where the database has one: `pg_get_functiondef`, `pg_get_triggerdef`, and `pg_get_viewdef` on PostgreSQL, `SHOW CREATE` on MySQL, and `sqlite_schema.sql` on SQLite. For a PostgreSQL table, `compare::sql::postgres_table_sql` reads the model of the compare for one table, and `compare::ddl::create_text` writes the table, its indexes, and its foreign keys. SQLN also writes a sequence, an enum, and a domain of PostgreSQL. `definition_text` adds the header and ends each statement with one semicolon.

`app/definition` opens a task of the pool for the read only (`Manager::open_console`), and the password gate passes it as `Use::Definition`. The read runs with only the schema in the path of PostgreSQL, as the compare does, so the names of that schema have no schema. `on_definition_event` takes the events of that task before the tabs. At the end, the task closes, and `open_text_console` opens a new console of the connection with the text, as the script of a compare does.

## 24. Results grid

Files: `crates/ui/src/result.rs`, `crates/core/src/grid/mod.rs`, `crates/core/src/grid/row.rs`, `crates/core/src/grid/budget.rs`, `crates/core/src/grid/search.rs`, `crates/core/src/grid/tsv.rs`, `crates/core/src/grid/json.rs`, `crates/core/src/clipboard.rs`, `crates/core/src/chart/`, `crates/ui/src/chart_view.rs`, `crates/ui/src/ui/chart.rs`, `crates/ui/src/chart_panel.rs`, `crates/ui/src/ui/chart_panel.rs`, `src/app/chart.rs`, `src/app/modal/chart_panel.rs`, `crates/core/src/grid/highlight.rs`, `src/app/highlight.rs`, `crates/core/src/grid/layout.rs`, `crates/core/src/grid/stats.rs`, `crates/core/src/grid/json_columns.rs`, `crates/core/src/time_text.rs`, `src/app/json_expand.rs`.

A console result and a table page share `result::ResultTab`: one grid with cursor, selection, and search. The grid keeps result tabs, the **Messages** tab, and a detail view. `grid/row` keeps each row in one block, and a read gets a `Value` that borrows from it. `grid/budget` counts the bytes of the loaded rows; a reservation frees its cost on drop. `grid/search` searches the loaded rows only, never the database, and advances 8 ms per loop turn. `r` opens the row window. `f` formats a JSON value with `grid/json`; only the white space changes. `grid/tsv` builds the copy text, with the DataGrip shape and the data that DataGrip loses; `clipboard` prefers the system clipboard and falls back to OSC 52. `C` opens **Copy as** (`crates/export/src/copy.rs`): CSV, JSON, Markdown, `INSERT`, or an `IN` list of the selected cells. `V` shows a console result as a chart: the connector can send a `ChartHint` with the columns, `ChartSpec::detect` chooses the columns, and `ChartBuild` reads the loaded rows in slices into series or bars charged to the grid budget. On a Loki log count, `chartServerCount` runs `loki::volume_statement` as a new statement number, and `Console::chart_number` opens its answer as a chart. `B` opens `chart_panel::ChartPanel` in the `ResultTab`: each change previews a `ChartView` of the draft, `Enter` calls `show_chart`, and `Esc` restores the chart of before. `t` calls `ChartSpec::next_kind`. `remove_group` keeps the `chart_spec` and the view of each removed tab, and a tab of the new run with the same place and columns takes them back.

`ResultTable::layout` (`grid/layout::ColumnLayout`) holds the order, the hidden columns, and the frozen columns of a console result: `GridView::row`, `col`, and `anchor` stay model indices, and `GridView::left` and `Range` columns are view positions. `z`, `H`, `{`, `}`, and **Show all columns** go through `result::change_layout`. `tsv` and `copy_text` follow the view; the export reads the model. A new run keeps the layout when the column names stay (`ColumnLayout::kept_for`). `grid/stats::selection_stats` gives the numbers of a selection, and `time_text::time_info` the relative and local time of a cell; `App::grid_status` in `src/app/draw.rs` puts them in `StatusData::grid`. `J` calls `json_columns::expand_json`, which reads the first level of each object with `RawValue` and leaves out a `<column>.<key>` that is already a column (so `J` on an expanded column goes one level down), so the keys keep their order and the numbers their digits, and `Console::show_json` opens the result tab after a reservation of the grid budget.

The range bar of a Prometheus or Loki result (`result::RangeBar`, `crates/ui/src/ui/searchbar.rs`) comes from `dialect::Features::time_range`: `TimeRange` reads the `OVER`, `STEP`, and `LIMIT` texts of the expression, checks that a statement is an expression, and decides whether an empty range keeps the `AT` time. `ResultTab::range_statement` and `App::run_expression` build and check the new statement through it, so a new time series language needs no change in `ui`.

## 25. Table view and key navigation

Files: `crates/ui/src/table.rs`, `crates/exec/src/table_sql.rs`, `src/app/tables.rs`, `src/app/tables/*.rs`, `crates/ui/src/ui/table.rs`.

`table::page_sql` builds `SELECT *` with `WHERE`, `ORDER BY`, and `LIMIT n+1 OFFSET k`, each clause on one line. The extra row proves that a next page exists, and **Load more** uses the loaded rows as the offset. `c` counts the rows with `COUNT(*)` on the same path. The header sorts: the `headerSort` preference (default `memory`) orders the loaded rows with `ResultTab::sort_by_header` and `sqln_exec::analysis::sorted_rows`, and `database` reads again with `ORDER BY` (`TableTab::sort_by`); `App::sort_table` in `src/app/tables/paging.rs` chooses. A click on a console header goes through `src/app/header_sort.rs`, and its database mode wraps the query with `table_sql::sorted_sql`. The grid of a compare or a transfer (`App::press_result_header`) and of a structure orders its loaded rows. The filter bar accepts SQL with autocomplete. A source without `Capabilities::table_filters` hides `WHERE`, `ORDER BY`, **Clear filters**, and sorting, and turns **Apply filters** into **Reload**.

`F` and `Ctrl+W F` follow a foreign key of the row of the cursor. `Relation::foreign_keys` holds the keys that leave the table, and `Relation::referencing` the keys of other tables that reach it; both arrive with the columns (`Manager::load_columns`, `Session::read_referencing_keys`). `table::follow_choices` writes one `Follow` for each key without `NULL` in the row, with a filter of `quote_identifier` and `value_literal`. `open_relation` with a filter gives the filter to an open tab of the target, or opens a tab with it. Keys that are not in memory make `F` wait in `pending_follow` for `ColumnsLoaded`. `P` (`Action::GridPeekKey`, `src/app/fk_peek.rs`) chooses a key as `F` does, reads `page_sql` of the target with one row through `App::start_catalog_read`, and shows the row in the row window; `Enter` there calls `go_follow`.

`+` and `-` in a table of a SQL source add the value of the cell to the `WHERE` field (`table::value_condition`, `table::and_filter`) and read the table again. A Redis key tab pages values by type, with the internal `SQLN.VALUE` text of `connector::redis::value_page`; that text is not a server command. A MongoDB collection tab reads pages with `find`, a filter document, a sort document, `skip`, and `limit` (`sqln_lang::mongodb::collection_page`).

## 26. Grid editing

Files: `crates/exec/src/data_edit.rs`, `crates/core/src/grid/paste.rs`, `crates/ui/src/edit_form.rs`, `src/app/data_edit/mod.rs`, `crates/runtime/src/exec/runner/data_edit.rs`, `crates/ui/src/ui/data_edit.rs`, `crates/ui/src/ui/console.rs` (with `crates/ui/src/ui/console/grid.rs` and `crates/ui/src/ui/console/dialogs.rs`), `crates/core/src/grid/binary.rs`.

Table tabs offer local updates, inserts, and deletes through `Action`, gated by connector capabilities and table metadata.
The compare column reader supplies the primary key and protected-column information.
`Edits` keeps three sets: cell updates with budgeted original and submitted snapshots, rows marked for delete with the original row that the executor verifies, and appended pending rows with the columns the user provided; an empty cell of a pending row uses the table default and stays out of the `INSERT`.
The grid marks a pending row with `+` or `-` beside its number, and the summary counts updates, deletes, and inserts.
`d` on a row with cell changes restores the original values, because the delete wins; a second `d` on a pending row removes it.
`u` reverts the cell of the cursor, or clears one column of a pending insert row; a cell without a pending change refuses with a reason.
A TSV block from the clipboard (`gridPaste` or bracketed paste) is parsed by `grid::paste` and applied atomically by `Edits::paste_block` at the cursor or the top left of the selection; the block must fit the loaded rows and columns, unchanged cells are skipped, and a changed protected or deleted cell refuses the whole block.
The modal editor reuses conventional and Vim editing. A separate read-only review shows values and SQL.
Review formatting runs off the interface thread, without database access.
Apply uses one reserved session and a short transaction, with row locks and original-value checks, in the order updates, deletes, inserts.
A confirmed commit reloads the first page; failures keep pending values.
An unknown commit blocks another submission. Close and exit ask before discarding pending values.
No pending value reaches a workspace file.

## 27. Export and file explorer

Files: `crates/export/src/lib.rs`, `crates/ui/src/export_form.rs`, `crates/ui/src/ui/export.rs`, `src/app/export/mod.rs`, `src/app/export/runs.rs`, `crates/ui/src/browser.rs`, `crates/ui/src/ui/browser.rs`, `src/app/browse.rs`, `crates/export/src/copy.rs`, `crates/export/src/markdown.rs`, `crates/export/src/parquet.rs`, `crates/export/src/xlsx.rs`.

The dialog holds the choices and writes nothing. The formats are CSV, TSV, JSON, JSON Lines, and SQL inserts. The rows come from the selection, the loaded rows, or all rows; a full read of all rows needs a new read only when the grid does not hold each row. The options cover header, delimiter, null text, BOM, grouping, and batch. A confirmation writes the choices to `preferences.export` in the global file. `app/export` runs the flow: dialog, questions, rows, and the end of the file. `src/app/export/runs.rs` keeps the exports in progress and the owner of each temporary file: the tab while the rows go to the file, or the question while it waits for its answer. A close of the tab and the end of the application follow that owner. A comparison exports its differences from the grid. A new export file does not replace a file that appears after confirmation. The file explorer of `browser` serves the path fields of the export and of the connection form; `Ctrl+O` or the `...` button opens it.

## 28. Import

Files: `crates/exec/src/import/mod.rs`, `crates/exec/src/import/delimited.rs`, `crates/exec/src/import/json.rs`, `crates/exec/src/import/statement.rs`, `crates/exec/src/import/feed.rs`, `crates/ui/src/import_form.rs`, `crates/runtime/src/exec/runner/import.rs`, `src/app/import/mod.rs`, `crates/ui/src/ui/import.rs`, `crates/exec/src/import/infer.rs`.

`I` opens the import dialog for an existing writable SQL table. CSV, TSV, JSON, and JSON Lines use column mapping and a preview. `Destination` can be a new table: `crates/exec/src/import/infer.rs` reads the types from the first rows, `Features::import_type` names them, and `ImportJob.create` holds the `CREATE TABLE` that the runner runs after `BEGIN` (`Features::ddl_commits` marks MySQL, which commits it). `Conflict` (`Skip`, `Update`) adds an `ON CONFLICT` / `ON DUPLICATE KEY UPDATE` tail (MySQL skips with `c = c`, never `INSERT IGNORE`, which hides other row errors) through `Features::upsert`. SQL files open as consoles; opening them does not run them, and **Copy and run** (`DialogAction::SqlFileRun`) runs the copy through the normal run path after the question. `dialect::Features::import` chooses the style: `Rows` writes `INSERT` statements, and `Documents` (Elasticsearch) writes one `_bulk` request for each batch, with the `_id` column as the id, without **All or nothing**. `Features::copy_import` (PostgreSQL) makes `Target::copies` true when the key fails: `Feed::copy_batch` builds `Target::copy_head` and the text lines of `Target::copy_line`, and the runner sends them as `COPY ... FROM STDIN` through `CopyInput::Bytes`. A refused batch goes row by row as an `INSERT`. `Session::take_rejected` gives the documents of a `_bulk` that the server refused, so the log mode writes them without a second request.
The executor writes batches with no SQL time limit. All or nothing rolls back on failure; By batch keeps completed batches.
Log errors retries a failed batch of rows row by row, without a retry for documents, and writes failed rows to the chosen log, up to the error limit. The batch size limit includes the source text kept for this log. A row above the batch size limit goes alone.
Only the Import button starts writes. Production asks first. Completion shows the result and reloads the table.
The start reads the columns of the file again, and a change after the dialog stops the import before its first write.
A record above **Record (MiB)** ends the read with its line, so an open quote or bracket cannot put the rest of the file in memory.
The global `preferences.import` stores format choices and the record limit, not the failure mode. Each dialog starts with All or nothing.

## 29. Query history

Files: `crates/ui/src/history.rs`, `crates/store/src/store/history.rs`, `src/app/history/mod.rs`, `crates/ui/src/ui/history.rs`.

Eligible user statements from saved connections append a JSON line to global `history.jsonl`, with `at`, `connection`, `ok`, and `sql`.
Plans, imports, internal reads, oversized statements, and immediate repeats stay out. `app/history` writes the note of each statement. `Ctrl+W H` opens the window, and the filter uses the same core as the palette. The secret filter excludes recognized secret-bearing statements. It does not remove sensitive values inside arbitrary SQL literals. The `queryHistory` option turns the feature off.

The audit log is separate: with `auditProduction` on, `store/audit` appends one JSON line to global `audit.jsonl` for each statement that the execution task sends on a production connection (`crates/runtime/src/exec/runner/statement.rs` records it through the `AuditSink` in `Settings`; `Definition::settings` gives the sink only to a production connection). `src/app/persist.rs` owns the writer, and `src/batch.rs` starts one for `--execute`. See the decision of 2026-12-12 in `docs/decisions/files-and-persistence.md`.

## 30. Folders and configuration

Files: `crates/store/src/store/mod.rs`, `crates/store/src/store/config.rs`, `crates/store/src/store/config/*.rs`, `crates/store/src/store/file.rs`, `src/app/persist.rs` (with `src/app/persist/configuration.rs`, `src/app/persist/settings.rs`, `src/app/persist/consoles.rs`, `src/app/persist/exit.rs`), `src/app/persist/saves.rs`, `crates/ui/src/settings.rs` (with `crates/ui/src/settings/fields.rs`), `crates/ui/src/ui/settings.rs`.

The store has the global folder and, when it exists, the project `.sqln/` folder; `--project` chooses another project. The load reads both files, and one error blocks the start with the file and the position in the message. Each write of `config.json` takes `locks/config.lock`, rereads the file, applies the change, and writes atomically: exclusive temporary, permission `0600` on Unix, sync, and rename. `app/persist` checks each second for external changes and offers **Reload**. The settings dialog edits the preferences of one scope, shows the inherited values, and removes a project definition.

## 31. Console saving and saved consoles

Files: `crates/store/src/script_file.rs`, `crates/store/src/script_file/external.rs`, `crates/store/src/store/scripts.rs`, `crates/store/src/store/workspace.rs`, `src/app/scripts/mod.rs`, `src/app/sql_file/mod.rs`, `src/app/conflicts/mod.rs`, `crates/ui/src/ui/conflicts.rs`, `crates/ui/src/prompt.rs`, `crates/ui/src/ui/prompt.rs`, `src/app/session.rs`.

Each console has a `consoles/<id>.sql` file and a `consoles/<id>.json` file; the UUID is the `id` and the base of both names. The autosave waits 500 ms after the last edit and retries after 5 s on failure; `Ctrl+S` saves at once. The write is atomic, and a failure keeps the text and shows the alert. A `locks/<id>.lock` file with `flock` keeps one instance per console. `ScriptFile::poll` rereads the file only when the size or the date changed, and then compares the hash; one question lists the scripts that another program changed or removed. `workspace.json` keeps cursor, scroll, layout, and open tabs; at startup, the application reopens the tabs of the last session when `reopenTabs` is on. `app/scripts` lists the consoles, opens them, and manages the scripts without a connection; the rename prompt (`prompt::NamePrompt`, drawn by `ui/prompt`) serves the tab and the rows of the lists. The attach flow copies both files, verifies them, removes the originals, and runs no SQL.

The palette command `openSqlFile` and `--script` open an external `.sql` file as a console, after a question: a copy, which follows the rules above, or a link (`script_file/external`). A linked console writes the file only on `Ctrl+S` and on the questions of a close, with the hash of the bytes that it read: a change by another program asks reload or overwrite, and a removed file asks to recreate. A link lives in the session only, the tab row marks its changes, and `ensure_file` skips it, so it never becomes a script of the store.

## 32. Credentials and trust

Files: `crates/store/src/creds.rs`, `crates/vault/src/lib.rs`, `crates/store/src/trust.rs`, `src/app/auth.rs`, `src/app/auth/*.rs`, `crates/ui/src/prompt.rs`, `crates/ui/src/ui/prompt.rs`.

`app/auth` is the gate before each operation that needs a session: execution, catalog, columns, pages, and connection test. It checks the trust on the destination and the project path, asks the confirmations, and then gets the password from the `credential` reference: `none`, `session`, `vault`, or `globalPlainText`. The vault account is the service `sqln` with scope, ID, engine, address, user, and TLS in the name; a change of any part asks for a new password. The blocking calls run one at a time on `Manager::spawn_blocking`, off the interface thread, and a token stops a cancelled job.

A vault failure offers retry, session use, or cancel, never silent plain text. Without a vault, `credentials.json` serves, with migration to the vault after a confirmation. A refused password (`28P01` on PostgreSQL, `1045` and `1698` on MySQL) opens the prompt; the new password passes a test before any write, and the second refusal suspends the automatic reads. `Secret` and the passwords zeroize their buffers on drop. `trust.json` keeps the confirmed destinations, the canonical paths of the projects, and the confirmed commands before a connection (per connection and project folder), written under `trust.lock`; an invalid file authorizes nothing. A command always needs a confirmation, also when the form saved it.

## 33. Appearance and themes

Files: `crates/ui/src/ui/theme.rs`, `crates/ui/src/ui/schemes.rs` (with `crates/ui/src/ui/schemes/builtin.rs`), `crates/ui/src/ui/icons.rs`, `crates/ui/src/ui/statusline.rs`, `crates/core/src/wrap.rs`, `crates/store/src/store/themes.rs`, `crates/ui/src/settings/themes.rs`.

The themes are `auto`, `astrodark`, `ansi`, `tokyo-night`, `catppuccin-mocha`, `catppuccin-latte`, `gruvbox`, `nord`, `dracula`, `one-dark`, `monokai`, `solarized-dark`, `solarized-light`, `github-dark`, `rose-pine`, `high-contrast`, `high-contrast-light`, `everforest`, `kanagawa`, `night-owl`, `rose-pine-dawn`, `everforest-light`, and `ember`, and the custom themes of the `themes` folder of each scope, created and edited in `Settings > Appearance` with a live preview. The RGB schemes need a truecolor terminal, and `NO_COLOR` removes the colors. Each connection can select a theme and an icon. The icons come in Unicode and Nerd Font sets. The status line shows the focus, the connection, the state, and the use of resources. `ui/wrap` wraps the text of a window row by row, on demand.

## 34. Operation and diagnostics

Files: `src/main.rs`, `src/cli.rs`, `crates/core/src/text/cli.rs`, `src/terminal.rs`, `crates/core/src/log.rs`.

The command line accepts `--project`, `--script`, `--log`, `--help`, and `--version`, and one target: a SQLite file, a DuckDB target, a data file, or a connection URI. `-c` or `--connection`, with `--scope`, names a saved connection. `--read-only` is the one connection option of a saved connection, for this session. `sqln help [topic]`, `sqln <command> --help`, `sqln version`, `sqln connections list [--project <folder>] [--output json]`, and `sqln completions bash|zsh|fish` (`src/cli.rs`) write to standard output. The topics `kafka`, `mongodb`, `elasticsearch`, and `cassandra` are the syntax guides, which AI completion and MCP also read. A usage error names `sqln --help` and does not print the help. `--execute`, `describe`, and `connections test` select the path of feature 37. `--dialect` serves an unconnected console. The setup covers mouse, paste, and the small terminal warning. The restore runs at exit and on panic, with a panic report. Shutdown signals save pending text and exit without questions. Interface quit uses the close and transaction questions. `--log` records kinds of events, never SQL, values, or passwords. The BEL sounds after `bellAfterSeconds`, with a default of 10 s.

## 35. Local MCP assistant

Files: `crates/agent/`, `src/mcp.rs`, `src/app/agent/`, `crates/ui/src/editor/agent.rs`, `crates/ui/src/ui/agent.rs`.

The tools, the trust rules, and the agent flow are in [MCP](MCP.md) and in `docs/decisions/ai-mcp-agent.md`.

## 36. Auto-refresh

Files: `src/app/auto_refresh/mod.rs`, `crates/ui/src/console.rs`, `crates/ui/src/table.rs`, `src/app/persist.rs` (with `src/app/persist/configuration.rs`, `src/app/persist/settings.rs`, `src/app/persist/consoles.rs`, `src/app/persist/exit.rs`), `src/app/commands.rs`, `crates/ui/src/ui/statusline.rs`, `crates/ui/src/ui/table.rs`, `crates/exec/src/analysis/refresh.rs`.

The `autoRefresh` action, listed by the palette and the grid page of `Ctrl+W Space`, opens a dialog with Off and six intervals. A console repeats the exact statements of its last run, captured when the run starts, with the current parameter values; a table tab reads the page of the cursor again. A last run that is not all plain reads — or, on Redis, Kafka, MongoDB, Elasticsearch, Prometheus, and Cassandra, not all known reads — refuses to arm. The check runs again before each repetition, and a write turns the refresh off. A change of connection also turns it off. A connection that needs a sign-in, for example after an edit or a refused password, turns it off with a status note. A console in manual mode or with an open transaction refuses to arm, and a later one turns it off. The tick of the main loop fires the due repetition of the tab on screen, and a busy tab, an open modal, a blocked configuration, pending grid edits, or an unknown transaction skips the moment in silence. An execution that does not complete turns the refresh off with a status note. The status line and the table summary show `auto Ns`. The state lives for the session, and a repetition writes no line in `history.jsonl`.

## 37. Commands without the interface

Files: `src/batch.rs`, `src/batch/auth.rs`, `src/batch/describe.rs`, `src/batch/watch.rs`, `src/batch/check.rs`, `src/batch/output.rs`, `src/main.rs`, `crates/runtime/src/exec/runner.rs`, `crates/export/src/lib.rs`, `src/app/export/mod.rs`.

`sqln describe (<target> | -c <name>) [<object>]` opens a read-only session. Without an object, it writes `schema`, `name`, `kind`, and `detail` of each relation and object, of the visible schemas of a saved connection or of `--schema`. With an object, it writes one result set for each section of the structure view, the fields of a Kafka topic, or, with `--ddl`, the DDL. TSV is the default, and `--output csv|json|markdown|parquet` selects another format. `sqln connections test <name>` opens one session inside the connect limit and runs no SQL. Both use the password and trust rules of `--execute`. `describe` takes `--read-only`, `--connect-timeout`, `--sql-timeout`, and `--registry-user` of the connection options, and refuses the others. A Kafka consumer group has the kind `group` in its list.

`--execute` runs one instruction or a script without the terminal interface, with `--output csv|json|markdown|parquet` optional and `-` reading the script from standard input up to 10 MiB. `--connection <name>`, with optional `--scope global|project`, selects a saved definition instead of a target. `--password-file` and `SQLN_PASSWORD` feed the password, and `--yes` authorizes protected execution and missing file creation. The script runs in one execution, in order, on one reserved session, so session state such as variables stays. Every result set is written in order: `Encoder::start_set` closes the previous set, CSV and TSV repeat the header, and JSON writes one array per set. Without `--output`, standard output stays empty and each set reports its row count on the error stream; `rows affected` and `rows returned` carry the instruction number. The default stops at the first failed instruction; `--continue-on-error` keeps the run going through statement errors and reports each one, while a timeout, a stop, or a closed connection still ends it. `--single-transaction` opens the transaction with the session control, holds it past the run with `RunOptions::hold_transaction`, and ends it with one `COMMIT` or `ROLLBACK` statement; Redis, Kafka, and MongoDB refuse the flag, and a signal keeps the first-delivery rule of dropping the session. See the decision record for the full rules.

`sqln watch (<target> | -c <name>) --execute <SQL>` runs one read again every `--interval` seconds (10 by default, 1 at least) on one read-only session. `Condition::parse` reads `--when`: `rows>0`, `rows=0`, `changed`, or `<column> <op> <number>` on the first row. The run goes through the `Sinks` of `--execute`; a `Collector` keeps only the row count, the first row, and a hash, so no result is stored. Each run writes `time<TAB>rows<TAB>match` or `no match`. `--exec` runs through the shell on the change from no match to match, with the values in `SQLN_WATCH_*` variables. Three failures in a row end the command with exit code 1, a signal with 0. The audit source is `watch`.

## 38. Transfer between connections

Files: `crates/exec/src/transfer.rs`, `crates/ui/src/transfer_form.rs`, `crates/ui/src/ui/transfer.rs`, `src/app/transfer.rs`, `src/app/modal/transfer.rs`, `crates/ui/src/transfer_tab.rs`.

`Action::Transfer` opens a dialog for an eligible connection with transactions and a mode of Insert or Upsert. The transfer tab reads the chosen rows (all rows of a table tab's applied filter, or the loaded rows of a console result) and the target columns in temporary console tasks, builds a plan (target names, where a source column without an exact match takes the one target column of the same name in another case and two candidates refuse; target types; omitted generated columns, upsert key from the **Key** field of the dialog or the primary key, overriding identity, and `row_alias` when `transfer::reads_row_alias` finds MySQL 8.0.19 or later in the `VERSION()` column of `compare::sql::transfer_columns_sql`; its column 11 lists the unique indexes, read by `transfer::unique_keys`, and `transfer::key_refusal` refuses another key), the upsert form from `transfer::upsert_form` in the summary line, the column list of **Key** (`TransferForm::key_list`, `App::open_key_list`, `App::fill_key_list` from `on_columns_loaded`, drawn by `draw_key_list` in `crates/ui/src/ui/transfer.rs`), a preview grid, and a script. `transfer::target_literal` writes a boolean as `TRUE` or `FALSE` for a `boolean`, `tinyint(1)`, or `bit(1)` target, and a short offset such as `+00` as `+00:00` for a MySQL `datetime` or `timestamp` target. `transfer::script_plan` writes `BEGIN`, batched `INSERT` statements with the optional conflict clause, and `COMMIT`. `F5` runs the script through a new transfer authorization; the streamed run rolls back a transaction that an error leaves open. `S` opens the script in a console, `Y` copies it, `R` rereads, and `Ctrl+W x` stops. A read-only target, a masked grid, a console result cut short by the row cap or the data budget, pending table edits, and a connection without transactions refuse with a reason.

## 39. Snippets

Files: `crates/store/src/store/snippets.rs`, `src/app/snippets.rs`, `src/app/search.rs`, `crates/ui/src/palette.rs`, `crates/core/src/snippet_fields.rs`, `crates/ui/src/editor/fields.rs`.

`store::snippets` reads `snippets/*.sql` of the project `.sqln` folder and of the global folder; a project snippet hides a global snippet of the same name, and a first line `-- text` is the description. The global search lists them with the word `@snippet`; `Enter` inserts the text at the cursor of the console and runs nothing. `snippet_fields::expand` turns `${N}` and `${N:text}` into fields; `Editor::insert_snippet` selects the first one, and `editor/fields` moves with `Tab` and `Shift+Tab` and ends with `Esc` or a cursor outside the field. The save command writes the selected text to a new snippet file after a name prompt, in the project folder, or in the global folder without a project; it writes an empty description line, refuses content over 256 KiB, and refuses an existing file.

## 40. Demo database

Files: `src/app/demo.rs`, `src/app/demo/shop.sql`, `src/main.rs`, `crates/core/src/text/workspace.rs`.

`sqln --demo` creates `demo.db` in the global folder from `demo/shop.sql` when the file does not exist, through a temporary file and a rename. It opens a session connection `demo`, which never goes to `config.json`, and a guide console whose text shows the keys of the key map. A target, `--connection`, `--script`, or `--execute` with `--demo` is refused with the reason.

## 41. Table form

Files: `crates/exec/src/compare/table_form.rs`, `crates/exec/src/compare/edit.rs`, `crates/exec/src/compare/ddl.rs`, `crates/ui/src/ui/table_form.rs`, `src/app/table_form.rs`, `src/app/modal/table_form.rs`, `src/app/definition.rs`, `crates/core/src/text/table_form.rs`.

`Action::NavigatorTableForm` (`T`) on a table or a column row reads the table with `compare_table_sql` for the three dialects through `App::start_catalog_read`, builds the model with `schema::build`, and opens `TableForm::alter`; a schema or a connection row opens `TableForm::new_table`. The form edits columns, the primary key, simple indexes, and foreign keys; each column keeps its first name, so a rename gives `RENAME COLUMN`, and a column cannot take the original name of a removed column. `TableForm::script` checks the form, then `ddl::alter_script` writes the renames and the DDL of `schema::diff` (a SQLite rebuild when needed, refused when it would lose CHECK, COLLATE, a trigger, or a generated column). A complex index stays read-only. `Ctrl+S` or **Write DDL** opens the script in a new console and runs nothing. A view, a source without the schema compare, and a connection without a known schema refuse with a reason.

## 42. Where used and column window

Files: `src/app/objects.rs`, `src/app/usages.rs`, `crates/exec/src/usage.rs`, `crates/exec/src/complete/lookup.rs`, `crates/ui/src/peek.rs`, `src/app/modal/overlay.rs`.

`Ctrl+W u` (`Action::WhereUsed`) and `Ctrl+W K` (`Action::PeekObject`) take the name under the cursor of the editor (`complete::lookup::resolve`) or the table, view, or column row of the explorer (`App::explorer_inspected`). `App::start_usages` opens a list that collects three sources: the query of `usage::usage_sql` (PostgreSQL `pg_depend` and `pg_rewrite` with a text search of the routines, MySQL `information_schema` texts, SQLite `sqlite_schema`), run through `App::start_catalog_read` with `Purpose::Usages`; the keys of `Relation::referencing`; and a blocking task that searches the saved consoles of the connection and the snippets with `usage::naming_line`. A text search marks its row `(text match)`. `Enter` opens the DDL, the table tab, the console at its line, or the snippet in a new console. `App::peek_columns` shows `peek::column_window` in the row window, with the type, `PK`, the foreign keys, and the comment of each column; `Enter` opens the table.
