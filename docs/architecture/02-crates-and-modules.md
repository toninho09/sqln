# 2. Crates and modules

Each crate depends only on the crates below it in this graph. Cargo refuses a cycle, so the compiler keeps the graph:

```text
sqln-core ← sqln-sql ← sqln-session ─┬─ sqln-postgres, sqln-mysql, sqln-sqlite,
sqln-vault                           │  sqln-duckdb, sqln-redis, sqln-kafka,
                                     │  sqln-databricks, sqln-mongodb,
                                     │  sqln-cassandra, sqln-http                     ┐
                                     ├─ sqln-store ← sqln-exec ─┬─ sqln-ui ───────┤
                                     │                          └─ sqln-runtime ──┤
                                     └─ sqln-connector ────────────────────────────┴─ sqln
```

`sqln-lang` sits on `sqln-sql`, beside `sqln-session`. The request line of Elasticsearch, Loki, and Prometheus (`sqln_sql::sql::request`) is in `sqln-sql`, so the HTTP base of `sqln-session` reads it without the languages. The drivers of Kafka, MongoDB, Elasticsearch, Loki, and Prometheus, `sqln-store`, `sqln-agent`, `sqln-exec`, `sqln-ui`, `sqln-runtime`, and `sqln-connector` use it.
`sqln-agent` (on `sqln-session` and `sqln-lang`) and `sqln-export` (on `sqln-store`) sit under `sqln-exec`. `sqln-exec`, `sqln-runtime`, `sqln-ui`, and `sqln` depend on them directly and name them `agent` and `export` at their roots. A change to one of them does not recompile the other.

| Crate | Folder | Contents |
|---|---|---|
| `sqln-core` | `crates/core` | `catalog`, `chart`, `clipboard`, `cycle`, `failure` (with `ExecError` and `ErrorKind`), `filter_list`, `find`, `grid`, `input`, `limited`, `line_input`, `log`, `mark_list`, `message`, `progress`, `sink`, `snippet_fields` (the fields `${1:name}` of a snippet), `text`, `time_text` (the local and relative time of a cell), `wake`, `words` (the `redis-cli` word reader), `wrap` |
| `sqln-sql` | `crates/sql` | `sql`, `structure` |
| `sqln-session` | `crates/session` | `connector` (the contract, connection targets, `tls`, `tunnel` (the command before a connection), `http` (the `reqwest` client of the HTTP connectors), `worker` (the thread that owns a blocking connection, which the SQLite and DuckDB drivers use), the SQLite catalog queries that both SQLite drivers use, and the parts of the Redis driver that need no driver library), `pool`, `trace`. `connector` re-exports `ExecError`, `ErrorKind`, and `words` of `sqln-core` |
| `sqln-lang` | `crates/lang` | The languages without a driver library, one module each with its `guide.md`. `kafka`: `command` (the parser of the console commands), `filter` (the `WHERE` filter and the expressions), and the names of the explorer; `sqln-connector` re-exports it as `connector::kafka`. `mongodb`: the shell parser into a value tree that keeps the order of the fields, the read, secret, and filter rules, and the collection page and count. `elasticsearch`, `loki`, and `prometheus`: the languages that send HTTP requests. MongoDB and the HTTP languages have a `SqlDialect`, and `install` registers them in `sqln-sql`, which keeps the request line of a console (`sql::request`) for its lexer and splitter |
| `sqln-vault` | `crates/vault` | The system vault. `sqln-store` and `sqln-kafka` use it |
| `sqln-postgres`, `sqln-mysql`, `sqln-sqlite`, `sqln-duckdb`, `sqln-redis`, `sqln-kafka`, `sqln-databricks`, `sqln-mongodb`, `sqln-cassandra`, `sqln-http` | `crates/<driver>`, `crates/http` | One connector each, with its driver library. `sqln-http` holds the connectors over HTTP, one module and one Cargo feature each: `clickhouse`, `libsql`, `elasticsearch`, `prometheus`, and `loki`. `sqln-connector` turns on the feature of each driver that the build names. `sqln-databricks` uses `reqwest` and the Arrow crates, so it stays apart. `clickhouse` uses the HTTP interface of ClickHouse, and `libsql` uses the Hrana protocol over HTTP; both use `reqwest` only. `sqln-mongodb` uses the official `mongodb` driver, and `sqln_lang::mongodb` reads its shell subset. `sqln_http::elasticsearch` uses the REST API with `reqwest` only, and `sqln_lang::elasticsearch` reads the REST requests and the SQL statements of its console. `sqln-cassandra` uses the `scylla` driver for Cassandra and ScyllaDB, and `sqln_sql::sql::cql` holds the read rules and the page text of CQL. `sqln_http::prometheus` uses the HTTP API with `reqwest` only, and `sqln_lang::prometheus` reads the PromQL expressions, the range clause, and the REST requests of its console. `sqln_http::loki` uses the HTTP API and the WebSocket of the live queries with `reqwest` and `tokio-tungstenite`, and `sqln_sql::sql::loki` reads the LogQL clauses and the REST requests of its console |
| `sqln-connector` | `crates/connector` | Facade: `connector` joins the contract and the drivers at the old paths. `connector::open` opens the connector of a saved definition. Each driver is an optional feature; without one, `open` returns `connector::Unavailable`, which keeps the dialect and explains the missing feature on connect |
| `sqln-store` | `crates/store` | `creds`, `script_file`, `store`, `trust` |
| `sqln-agent` | `crates/agent` | The local assistant: `protocol` (the requests and the replies), `policy` (what a request may read or change), and `ipc` (the private socket) |
| `sqln-export` | `crates/export` | The export writers (`ExportWriter`, `Encoder`) and the formats of "Copy as" |
| `sqln-exec` | `crates/exec` | `ai`, `analysis`, `arrange`, `command_log`, `compare`, `complete`, `connection`, `data_edit`, `definition`, `diagram`, `dialect`, `exec` (types only), `import`, `navigator`, `plan`, `table_sql`, `usage` (the usage queries of "Where used" and the match in saved texts) |
| `sqln-runtime` | `crates/runtime` | `exec`: the types of `sqln-exec` and `Manager`, with the console tasks and jobs |
| `sqln-ui` | `crates/ui` | `browser`, `chart_panel`, `chart_view`, `compare_tab`, `console`, `diagram_tab`, `edit_form`, `editor`, `export_form`, `form`, `generate`, `help`, `history`, `import_form`, `palette`, `parameters`, `peek` (the text of the column window), `prompt` (the state of the text, name, and password prompts; `ui::prompt` draws them), `result`, `settings`, `tab_item`, `table`, `ui` |
| `sqln` | root, `src/` | `app`, `batch`, `cli`, `mcp`, `terminal`, and the binary |

A change recompiles the changed crate and the crates above it in the graph:

- A driver: that driver, `sqln-connector`, and `sqln`.
- `sqln-runtime`: `sqln-runtime` and `sqln`.
- `sqln-ui`: `sqln-ui` and `sqln`.
- `sqln-session` is below most crates, so a change there recompiles almost everything.

The `sqln` crate re-exports every module at the root, so `sqln::grid` and `crate::grid` in `app` keep their paths.
Each lower crate re-exports the modules of its dependencies with `pub(crate) use`, so its code keeps `crate::` paths.
Only the crates in the table know their dependencies. A lower crate cannot name a type of a higher crate:

- Only `sqln-connector` and `sqln` know the drivers. The other crates use the contract of `sqln-session`.
- Only `sqln` knows `Manager`. `sqln-ui` uses the event and request types of `sqln-exec`.

- A connector writes rows to `sink::ResultSink`, which sends `sink::SinkEvent`. `ExecEvent::Sink` wraps it, and `ExecEvent` implements `From<SinkEvent>`, so the channel and the event order do not change.
- `trace::TraceContext` sends `trace::TraceEvent` in the same way.
- `store` owns the saved types: connection definitions and execution limits (`store::connection`), AI settings (`store::ai`), and the export and import choices (`store::choices`). The modules that use them re-export them.
- `text` holds the interface text. `ui::text` re-exports it and adds the text that needs interface types.
- The state of a screen, tab, or dialog is in `sqln-ui`, such as `compare_tab` and `export_form`. Its job model stays in `sqln-exec`.

A test helper that the unit tests of another crate need uses a `test-support` feature, which only a dev-dependency enables.

Each integration test is in the lowest crate that has all its dependencies:

- A crate with integration tests has one test binary, `tests/sqln_<crate>/main.rs`. `sqln-store` also has the `vault_probe` target, a manual probe that the vault scripts run.
- A test that needs a driver lists the driver crate, or `sqln-connector`, as a dev-dependency. Only the test build depends on it.
- `tests/` of the `sqln` crate holds the tests that use `App` or the `sqln` binary. They form one test binary, `sqln`, with `tests/sqln.rs` as its root. Run one file with its module name, for example `cargo test --test sqln -- servers::`. A large file keeps its shared helpers and has one file per area in the folder with its name, for example `tests/servers/catalog.rs`.
- A crate without unit tests has `test = false`, so it links no unit test binary. `scripts/check-test-files.sh` fails if such a crate has a unit test.
- `scripts/check-unused-pub.sh` fails if no production code uses a `pub` item or builds a variant of a `pub` enum. `scripts/unused-pub-allow.txt` lists the items and the variants that only the tests use.
- `sqln-testkit` holds the shared helpers. Its `mock` feature adds the fake connector, its `editor` feature adds the editor fixture, its `events` feature adds `next_event` and `wait_event`, the waits for an event with a deadline, its `run` feature adds `Run`, the result of an execution from its events, its `sink` feature adds `sink::new_sink`, a result sink for a driver test, with `received`, `received_types`, and `cells`, the readers of its events, and its `stop` feature adds the contract of a stop before the start and includes `events` and `sink`. `forward::forwarding_command` gives a command before a connection that forwards the local port in the database tests. The macros `temp_dir!`, `temp_db!`, and `temp_db_path!` read the folder of the calling test binary. `TempDir` gives a folder with a unique name in the folder of the system, and removes it at the drop; a unit test, which has no folder of a test binary, uses it. `install_languages` gives `sqln-sql` the rules of the languages that live in their own crates, for a test that reads them without an `App` or a connector.

Every crate uses the lints of `[workspace.lints]`. They deny `unsafe_code`, `unwrap_used`, `expect_used`, `dbg_macro`, and `todo`. Production code handles a missing value with `let ... else`, or with a status message when the user waits for a result. A real invariant uses `#[expect(clippy::expect_used, reason = "...")]` on the function. Test code may unwrap: `clippy.toml` allows it in `#[test]` functions, and the roots of the test binaries, the benches, and `sqln-testkit` allow it for their helpers. Each `unsafe` block has a local `#[allow(unsafe_code)]` or `#[expect(unsafe_code)]` and a `SAFETY` comment.

| Module | Responsibility |
|---|---|
| `agent` | Transport-independent assistant operations, read policy, private instance registry, and IPC |
| `mcp` | MCP schemas and stdio bridge to authorized open instances |
| `app/agent` | Access decisions, tasks, loaded-state reads, and edit proposals |
| `app` | Application state, actions, and state updates |
| `ui` | Drawing of the screens and the widgets, themes (`theme`), color schemes (`schemes`), symbols (`icons`), status bar (`statusline`), and prefix menu (`which_key`) |
| `ui/kit` | Shared geometry, semantic styles, modal chrome, form rows, buttons, inputs, lists, prompts, feedback, measurement, and panel titles |
| `app/commands` | Shared command availability, contextual lists, priority, and target labels; `Action` remains the catalog |
| `palette` | State and word filter of functional commands, including action names and technical aliases; `ui` draws it |
| `filter_list` | Filtered list core, used by the palette, the history window, and the compare dialog lists |
| `help` | State of the `F1` help: guide topics, key groups, sidebar page, filter, and scroll |
| `browser` | State of the file explorer of the path fields: folder, rows, and filter |
| `input` | Key map: regions, actions, sequences, and `keymap` rules |
| `navigator` | Tree of connections, consoles, schemas, relations, columns, and other database objects |
| `form` | Fields and validation of the connection form |
| `connection` | Connection definitions and the state of each connection in the application |
| `editor` | EdTUI, conventional layer, search, replace, and the fields of an inserted snippet (`fields`) |
| `sql` | Tokenizer, statement separation, subquery ranges, statement classes, and local syntax diagnostics |
| `complete` | Local autocomplete suggestions |
| `ai` | One OpenAI-compatible chat protocol, credentials, bounded completion and explanation prompts, and metadata transforms. The Settings dialog edits the provider fields |
| `catalog` | In-memory cache; schemas, tables, routines, sequences, triggers, and types first, columns and foreign keys on demand |
| `definition` | DDL of one object: the queries per database and the text with its header |
| `generate` | SQL templates of the navigator |
| `console` | Editor, results, messages, and state of a console |
| `parameters` | Panel of the query parameters of one console: fields, kinds, values, and Set state |
| `command_log` | In-memory command history and the Messages viewport |
| `trace` | Command traces: `TraceContext`, spans, and the traced canceller |
| `limited` | Bounded text for events and logs |
| `plan` | Query plan commands, database output readers, and tree rows |
| `cycle` | Moves in a list that goes around at the ends: the focus of a dialog, the choice of a field (`step`, `next_choice`, `next_optional`) |
| `mark_list` | Searchable list with a mark for each selected name |
| `chart` | Chart columns, column types, aggregates and intervals, hints of the connectors, round axis ticks, number formats, and bounded builds of series, buckets, and bars from loaded rows |
| `chart_view` | Chart view of a console result: build, cursor, selected and hidden series |
| `chart_panel` | Panel of the chart columns: the draft, the column types, the focus, and the chart of before |
| `result` | Grid of one result with cursor and search, used by consoles and tables |
| `analysis` | Bounded jobs for column profiles, ordered text charts, loaded-result differences, and the changed cells after an auto-refresh (`refresh`); shared-budget scratch data and reports |
| `arrange` | Order of the saved connections and their folders: top-level items, moves, folder names, and the new order of one file |
| `app/folders` | Keys, folder list, folder names, and folder removal of the explorer |
| `app/analysis` | Analysis command availability, column and key choices, job coordination, and report windows |
| `table` | Table tab: pages, fields, sorting, suggestions, and query |
| `table_sql` | SQL of a table tab: the count, the pages, the structure pages, the filters, the order, the follow choices, and the rules of each language for them |
| `data_edit` | Pending rows, budgeted snapshots, key predicates, update SQL, review, and cursor restoration |
| `structure` | Catalog queries of the structure tab, per database, scope, and section |
| `diagram` | ER diagram: catalog queries, model, layout of boxes and lines, Mermaid text. `diagram_tab` holds the state of a diagram tab |
| `compare` | Structure and data compare: catalog queries, model of a schema, differences, sync DDL, rows by key, and the dialog. `compare::table_form` is the model of the table form, and `compare::edit` changes a table model for its DDL. `compare_tab` holds the state of a compare tab |
| `line_input` | Single-line text field, used by the filter bar fields |
| `batch` | The commands without the interface: `--execute`, `describe`, and `connections test`; saved-name resolution, terminal authorization, credentials, and result delivery |
| `cli` | The commands that only write to standard output: `help`, `connections list`, and `completions` |
| `exec` | Executions, scripts, cap, and cancellation |
| `sink` | Result sink, statement keys, and read limits |
| `progress` | Read counts that the screen shows during a read |
| `pool` | Limit, queue, reservation, and cleaning |
| `connector` | Contract and PostgreSQL, MySQL, SQLite, DuckDB, Redis/Valkey, Kafka, Databricks, ClickHouse, Trino, libSQL, MongoDB, Elasticsearch, Cassandra/ScyllaDB, Prometheus, and Loki connectors, with the Schema Registry client and the field paths of a schema (`kafka/fields.rs`), which are the columns of a topic |
| `grid` | Rows in one block each (`row`), widths, search, budget, TSV, readable JSON shape (`json`), the conditional formats of a column (`highlight`), the view order, hidden and frozen columns (`layout`), the statistics of a selection (`stats`), and the JSON keys as columns (`json_columns`) |
| `export` | Export formats and temporary file, and the text of **Copy as** (`copy`). `export_form` holds the modal form |
| `import` | File readers, `INSERT` text, batches, and the error log. `import_form` holds the modal form |
| `find` | Text comparison of the two searches |
| `clipboard` | System clipboard and OSC 52 |
| `terminal` | Terminal setup and restore |
| `store` | Folders of the scopes, `config.json`, console scripts, snippets (`snippets`), `workspace.json`, atomic writes, and locks |
| `script_file` | Saved state of a console: hash, line ending, save wait, and write problem |
| `creds` | Credential identities, session passwords, and the vault adapters, with `zeroize` |
| `vault` | System vault access, without provider text in its errors |
| `trust` | Confirmed destinations, known paths, and confirmed commands before a connection |
| `settings` | Form of the preferences per scope, with the autocomplete provider fields |
| `log` | Optional event log, without SQL or values |

`ui` uses driver-independent connector models, such as `Namespace` and `TransactionState`, plus target helpers.
`store::config` uses SQLite, DuckDB, and network target definitions. Neither layer uses native driver connections.
Only `connector` knows native driver types.

`app::auth` integrates `creds` and `trust` into first use, with the password and trust dialogs.
`creds` offers identities, session passwords, and the vault adapters.
`trust` offers the reading and the writing of global confirmations.
The vault calls are synchronous, but `Manager::spawn_blocking` runs them off the interface thread.
`app` applies the key priority and the mouse. `app/keys/chain.rs` holds the key priority as one ordered list of stages: each stage takes the key or passes it to the next one. `app/modal.rs` lists the windows over the screen in one order: the first open window gets the keys, the mouse, the paste, and the hint, and it is drawn on top. Each window has one file in `app/modal/` with a `ModalView`: how it knows it is open, its keys, mouse, paste, drawing, and hint, and the flags `blocks` (stops the background work), `over_ai` (gets the keys before the AI prompts), `ai_under` (the AI prompts are drawn under it), and `keeps_sequence` (keeps a pending key sequence). To add a window, add its file and its line in `Modal::ALL`.
`App::screen` holds the tab on screen as one `Screen` value. `sqln_ui::tab_item::TabItem` is the shared contract of the table, diagram, and compare tabs; `App::close_item` closes any of them with the same steps.
The `DEFAULTS` table of `input` limits a grid action to some grids with `only(...)`; `Action::on_grid` reads it.
`app/agent`, `app/ai`, `app/analysis.rs`, `app/auth.rs` (with `app/auth/`), `app/auto_refresh`, `app/browse.rs`, `app/close.rs`, `app/commands.rs`, `app/compare`, `app/conflicts`, `app/connections.rs` (with `app/connections/`), `app/data_edit`, `app/definition.rs`, `app/diagram`, `app/draw.rs`, `app/effects.rs`, `app/events.rs`, `app/export`, `app/fk_peek.rs`, `app/folders.rs`, `app/guard.rs`, `app/header_sort.rs`, `app/hints.rs`, `app/history`, `app/import`, `app/json_expand.rs`, `app/key_help.rs`, `app/keys.rs` (with `app/keys/`), `app/main_loop.rs`, `app/menus.rs`, `app/modal.rs` (with `app/modal/`), `app/mouse.rs` (with `app/mouse/`), `app/objects.rs`, `app/persist.rs` (with `app/persist/`), `app/review.rs`, `app/run_sql.rs`, `app/scripts`, `app/session.rs`, `app/settings.rs`, `app/sql_file`, `app/table_form.rs`, `app/tables.rs`, and `app/usages.rs` divide that code. `App` groups the window state in `Modals` (`app/modal.rs`) and the tabs in `Tabs` (`app/tables.rs`).
A feature can keep its decisions in a `rules` module that reads plain data (connections, a tab, a catalog) and never `App`, and return `Effect` values (`app/effects.rs`): a status message, a note after it, a copy, or a new console with a text. The state of a feature can hold the same decisions as methods that take plain inputs and return effects, as `HistoryLog::note` and `HistoryLog::write` do, so the `impl App` part only reads the inputs and applies the effects. New feature code follows that shape, and old code moves to it when it changes. `App::apply` is the one place that performs them, and the unit tests of `rules` check the effects without an `App`. `app/auto_refresh`, `app/compare`, `app/conflicts`, `app/data_edit`, `app/diagram`, `app/export`, `app/history`, `app/import`, `app/scripts`, and `app/sql_file` each keep such a `rules.rs` beside their `mod.rs`. The `mod.rs` keeps the work that needs the services of `App`: authorization, the manager, the agent, the tab order, and the files.
`store` keeps the folders and files. It does not depend on `app` or `ui`.
Its configuration reader uses driver-independent connector target types.

