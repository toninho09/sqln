# SQLN — Architecture

<!-- Agents: this file is long. Find a heading with scripts/doc-section.sh --toc docs/ARCHITECTURE.md 2 (or --find 'text'), then read one section: scripts/doc-section.sh [--top] docs/ARCHITECTURE.md 'heading'. -->

## State of this document

**Defined:** this document is approved.
It details the architecture of the [plan](INITIAL_PLAN.md).
The connector signature below is a summary, not the complete trait. See `crates/session/src/connector/mod.rs` for the contract.
The facts about the drivers come from [RESULTS](RESULTS.md).

## 1. Overview

The project is a Cargo workspace. Its crates form a graph without cycles. See [Crates and modules](#2-crates-and-modules).
The interface runs on the main thread and never waits for the database.
Each console has its own task, owner of the reserved session. This document calls that task an actor.
The execution manager keeps one pool per connection, and all connections use a single runtime and a single event channel.

```text
Main thread                        Tokio runtime
┌─────────────────────┐  Command   ┌───────────────────────────┐
│ Terminal events     │ ─────────▶ │ Execution manager         │
│ Key router          │            │  ├── Script runner        │
│ Application state   │ ◀───────── │  └── Pool per definition  │
│ Drawing             │  Event     │       └── Connection actor│
└─────────────────────┘            └───────────────────────────┘
                                     Own thread: rusqlite
```

## 2. Crates and modules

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
| `sqln-core` | `crates/core` | `catalog`, `chart`, `clipboard`, `cycle`, `failure` (with `ExecError` and `ErrorKind`), `filter_list`, `find`, `grid`, `input`, `limited`, `line_input`, `log`, `mark_list`, `message`, `progress`, `sink`, `text`, `wake`, `words` (the `redis-cli` word reader), `wrap` |
| `sqln-sql` | `crates/sql` | `sql`, `structure` |
| `sqln-session` | `crates/session` | `connector` (the contract, connection targets, `tls`, `tunnel` (the command before a connection), `http` (the `reqwest` client of the HTTP connectors), `worker` (the thread that owns a blocking connection, which the SQLite and DuckDB drivers use), the SQLite catalog queries that both SQLite drivers use, and the parts of the Redis driver that need no driver library), `pool`, `trace`. `connector` re-exports `ExecError`, `ErrorKind`, and `words` of `sqln-core` |
| `sqln-lang` | `crates/lang` | The languages without a driver library, one module each with its `guide.md`. `kafka`: `command` (the parser of the console commands), `filter` (the `WHERE` filter and the expressions), and the names of the explorer; `sqln-connector` re-exports it as `connector::kafka`. `mongodb`: the shell parser into a value tree that keeps the order of the fields, the read, secret, and filter rules, and the collection page and count. `elasticsearch`, `loki`, and `prometheus`: the languages that send HTTP requests. MongoDB and the HTTP languages have a `SqlDialect`, and `install` registers them in `sqln-sql`, which keeps the request line of a console (`sql::request`) for its lexer and splitter |
| `sqln-vault` | `crates/vault` | The system vault. `sqln-store` and `sqln-kafka` use it |
| `sqln-postgres`, `sqln-mysql`, `sqln-sqlite`, `sqln-duckdb`, `sqln-redis`, `sqln-kafka`, `sqln-databricks`, `sqln-mongodb`, `sqln-cassandra`, `sqln-http` | `crates/<driver>`, `crates/http` | One connector each, with its driver library. `sqln-http` holds the connectors over HTTP, one module and one Cargo feature each: `clickhouse`, `libsql`, `elasticsearch`, `prometheus`, and `loki`. `sqln-connector` turns on the feature of each driver that the build names. `sqln-databricks` uses `reqwest` and the Arrow crates, so it stays apart. `clickhouse` uses the HTTP interface of ClickHouse, and `libsql` uses the Hrana protocol over HTTP; both use `reqwest` only. `sqln-mongodb` uses the official `mongodb` driver, and `sqln_lang::mongodb` reads its shell subset. `sqln_http::elasticsearch` uses the REST API with `reqwest` only, and `sqln_lang::elasticsearch` reads the REST requests and the SQL statements of its console. `sqln-cassandra` uses the `scylla` driver for Cassandra and ScyllaDB, and `sqln_sql::sql::cql` holds the read rules and the page text of CQL. `sqln_http::prometheus` uses the HTTP API with `reqwest` only, and `sqln_lang::prometheus` reads the PromQL expressions, the range clause, and the REST requests of its console. `sqln_http::loki` uses the HTTP API and the WebSocket of the live queries with `reqwest` and `tokio-tungstenite`, and `sqln_sql::sql::loki` reads the LogQL clauses and the REST requests of its console |
| `sqln-connector` | `crates/connector` | Facade: `connector` joins the contract and the drivers at the old paths. `connector::open` opens the connector of a saved definition. Each driver is an optional feature; without one, `open` returns `connector::Unavailable`, which keeps the dialect and explains the missing feature on connect |
| `sqln-store` | `crates/store` | `creds`, `script_file`, `store`, `trust` |
| `sqln-agent` | `crates/agent` | The local assistant: `protocol` (the requests and the replies), `policy` (what a request may read or change), and `ipc` (the private socket) |
| `sqln-export` | `crates/export` | The export writers (`ExportWriter`, `Encoder`) and the formats of "Copy as" |
| `sqln-exec` | `crates/exec` | `ai`, `analysis`, `arrange`, `command_log`, `compare`, `complete`, `connection`, `data_edit`, `definition`, `diagram`, `dialect`, `exec` (types only), `import`, `navigator`, `plan`, `table_sql` |
| `sqln-runtime` | `crates/runtime` | `exec`: the types of `sqln-exec` and `Manager`, with the console tasks and jobs |
| `sqln-ui` | `crates/ui` | `browser`, `chart_view`, `compare_tab`, `console`, `diagram_tab`, `edit_form`, `editor`, `export_form`, `form`, `generate`, `help`, `history`, `import_form`, `palette`, `parameters`, `prompt` (the state of the text, name, and password prompts; `ui::prompt` draws them), `result`, `settings`, `tab_item`, `table`, `ui` |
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
| `editor` | EdTUI, conventional layer, search, and replace |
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
| `chart` | Chart columns, hints of the connectors, and bounded builds of series, buckets, and bars from loaded rows |
| `chart_view` | Chart view of a console result: build, cursor, selected and hidden series |
| `result` | Grid of one result with cursor and search, used by consoles and tables |
| `analysis` | Bounded jobs for column profiles, ordered text charts, and loaded-result differences; shared-budget scratch data and reports |
| `arrange` | Order of the saved connections and their folders: top-level items, moves, folder names, and the new order of one file |
| `app/folders` | Keys, folder list, folder names, and folder removal of the explorer |
| `app/analysis` | Analysis command availability, column and key choices, job coordination, and report windows |
| `table` | Table tab: pages, fields, sorting, suggestions, and query |
| `table_sql` | SQL of a table tab: the count, the pages, the structure pages, the filters, the order, the follow choices, and the rules of each language for them |
| `data_edit` | Pending rows, budgeted snapshots, key predicates, update SQL, review, and cursor restoration |
| `structure` | Catalog queries of the structure tab, per database, scope, and section |
| `diagram` | ER diagram: catalog queries, model, layout of boxes and lines, Mermaid text. `diagram_tab` holds the state of a diagram tab |
| `compare` | Structure and data compare: catalog queries, model of a schema, differences, sync DDL, rows by key, and the dialog. `compare_tab` holds the state of a compare tab |
| `line_input` | Single-line text field, used by the filter bar fields |
| `batch` | The commands without the interface: `--execute`, `describe`, and `connections test`; saved-name resolution, terminal authorization, credentials, and result delivery |
| `cli` | The commands that only write to standard output: `help`, `connections list`, and `completions` |
| `exec` | Executions, scripts, cap, and cancellation |
| `sink` | Result sink, statement keys, and read limits |
| `progress` | Read counts that the screen shows during a read |
| `pool` | Limit, queue, reservation, and cleaning |
| `connector` | Contract and PostgreSQL, MySQL, SQLite, DuckDB, Redis/Valkey, Kafka, Databricks, ClickHouse, Trino, libSQL, MongoDB, Elasticsearch, Cassandra/ScyllaDB, Prometheus, and Loki connectors, with the Schema Registry client and the field paths of a schema (`kafka/fields.rs`), which are the columns of a topic |
| `grid` | Rows in one block each (`row`), widths, search, budget, TSV, and readable JSON shape (`json`) |
| `export` | Export formats and temporary file, and the text of **Copy as** (`copy`). `export_form` holds the modal form |
| `import` | File readers, `INSERT` text, batches, and the error log. `import_form` holds the modal form |
| `find` | Text comparison of the two searches |
| `clipboard` | System clipboard and OSC 52 |
| `terminal` | Terminal setup and restore |
| `store` | Folders of the scopes, `config.json`, console scripts, `workspace.json`, atomic writes, and locks |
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
`app/agent`, `app/ai`, `app/analysis.rs`, `app/auth.rs` (with `app/auth/`), `app/auto_refresh`, `app/browse.rs`, `app/close.rs`, `app/commands.rs`, `app/compare`, `app/conflicts`, `app/connections.rs` (with `app/connections/`), `app/data_edit`, `app/definition.rs`, `app/diagram`, `app/draw.rs`, `app/effects.rs`, `app/events.rs`, `app/export`, `app/folders.rs`, `app/guard.rs`, `app/hints.rs`, `app/history`, `app/import`, `app/key_help.rs`, `app/keys.rs` (with `app/keys/`), `app/main_loop.rs`, `app/menus.rs`, `app/modal.rs` (with `app/modal/`), `app/mouse.rs` (with `app/mouse/`), `app/persist.rs` (with `app/persist/`), `app/review.rs`, `app/run_sql.rs`, `app/scripts`, `app/session.rs`, `app/settings.rs`, `app/sql_file`, and `app/tables.rs` divide that code. `App` groups the window state in `Modals` (`app/modal.rs`) and the tabs in `Tabs` (`app/tables.rs`).
A feature can keep its decisions in a `rules` module that reads plain data (connections, a tab, a catalog) and never `App`, and return `Effect` values (`app/effects.rs`): a status message, a note after it, a copy, or a new console with a text. The state of a feature can hold the same decisions as methods that take plain inputs and return effects, as `HistoryLog::note` and `HistoryLog::write` do, so the `impl App` part only reads the inputs and applies the effects. New feature code follows that shape, and old code moves to it when it changes. `App::apply` is the one place that performs them, and the unit tests of `rules` check the effects without an `App`. `app/auto_refresh`, `app/compare`, `app/conflicts`, `app/data_edit`, `app/diagram`, `app/export`, `app/history`, `app/import`, `app/scripts`, and `app/sql_file` each keep such a `rules.rs` beside their `mod.rs`. The `mod.rs` keeps the work that needs the services of `App`: authorization, the manager, the agent, the tab order, and the files.
`store` keeps the folders and files. It does not depend on `app` or `ui`.
Its configuration reader uses driver-independent connector target types.

### Commands without the interface

`main` selects `batch` for `--execute`, `describe`, and `connections test` before it creates application or terminal state.
The three commands share `batch::Access`, so they resolve a connection, check its trust, and get its password in the same way.
`batch` loads the same configuration and connection definitions, then uses `exec::Manager` and the existing pools.
`sql::run_risk` supplies the risk analysis for both `app::guard` and `batch`.
Terminal questions use `/dev/tty`, not the SQL input or the data output. Trust remains separate from `--yes`.
`batch::auth` resolves password-file, environment, and saved credentials without saving or migrating them.

Streaming execution uses a one-event queue. The sink sends one row per event, with backpressure, without grid storage or its cap.
`export::Encoder` writes those original values to standard output. Format defaults do not depend on saved export preferences.
Streaming does not disable the connection timeout. No SQL `LIMIT` is added, and no reread occurs.
The coordinator drains execution events after a failure and uses the existing stop and session-cleanup path.
On Unix, standard output and standard error use nonblocking adapters so signals can stop a full pipe. They restore the original file flags.
Notices and affected-row messages share the statement deadline and cancellation state. Output failures use the same stop-and-drain path.
The final error report attempts a nonblocking write so a full error stream cannot prevent process exit.
The executor shares cancellation and the statement deadline with the output adapter, without waiting for event delivery.
The deadline starts with the statement and stays active through the final output flush, even after the database returns.
Password questions write to the controlling terminal. The terminal input uses the poll backend, including when stdin is redirected.
SIGINT and SIGTERM feed the existing stop command. A transaction that remains open is rolled back and the execution fails.
The three commands write no history, console, workspace, or preference state. Explicit trust confirmation uses the existing private atomic store.
A command before a connection asks on `/dev/tty` before its first run, and `--yes` does not authorize it.
`store::config::find_connection` resolves the name of `--connection` for the batch and for the interface.
`--read-only` with a saved connection changes a copy of the definition. The interface keeps the key of that connection, and `App::connection_settings` and `App::is_read_only` apply the rule, so no save writes it.

`batch::describe` opens a read-only session. It reads the catalog with `Manager::load_catalog`, the sections of an object with `structure_sql`, the fields of a Kafka topic with `Manager::load_columns`, and a DDL with `definition::definition_sql`.
A read outside a console waits for one event and watches the signals. `batch::check` uses `Manager::test_connection`.
The help topics of the query languages are the `guide.md` files, which `cli::guide` also gives to the MCP agent.

### Local assistant operations

`sqln mcp` runs without a terminal. It discovers private Unix sockets. It uses the instance UUID of the call, or the only open instance.
The bridge waits for task ends with repeated state reads. Each IPC request still gets one immediate answer.
The SQLN process owns authorization and application state. Its IPC thread sends typed requests through a bounded queue.
The interface processes at most eight requests or 2 ms per frame. It never waits for a database operation.
Assistant executions carry a cancellation token and a read-only flag. They never inherit a user's reserved transaction, and never leave one open.
Without full access, a parser policy checks submitted SQL; native connector read-only controls provide a second check.
Full access removes both checks for executions only. A read-only connection and the run questions still apply.
Catalog, DDL, diagrams, and comparisons reuse existing readers and transformations under the same credential gate.
Edit proposals use editor revisions. Each accepted change is one undo step. Only UI actions approve access, accept proposals, or enable direct editing.
The shared data budget counts retained snapshots and text artifacts. Results use generation-checked pages without a reread.
No assistant authorization, remembered access, or direct-edit setting enters saved files. See [MCP](MCP.md) for the complete contract.

### Inline review

AI responses and agent proposals use the review in the editor. `editor/review` holds the model: one diff review of line changes (hunks), and a list of ghosts, each an insertion at its anchor. `editor/review/diff.rs` builds the hunks, and `editor/review/ghost.rs` holds the ghosts. It builds the rows of the view, applies an accepted change through the revision-checked edit path, and moves the later changes. A ghost stays until the user decides: an edit on another line moves the anchor, an edit of the anchor line closes only that ghost, and an undo takes them all. Several answers wait at once, bounded by a setting; their requests run in parallel and each shows an animated mark at its anchor. `ui/review` draws the rows, the gutter marks, the buttons of each ghost and of each pending change, and the bar of a diff. `app/review` routes the `Review` key region, the mouse, and paste, and reports each decision to its origin; the decide keys act on the line of the cursor. The editor is read only during a diff review, which ends the AI requests of its console. Diffs are built off the interface thread.

### AI SQL completion

The HTTP client uses `reqwest` 0.13 with the `ring` TLS provider.
It uses only system certificate roots through the shared `connector::tls::system_roots` cache.
It does not use the default platform verifier or additional bundled roots.

AI completion is separate from MCP. `app/ai` captures the editor interval and revisions, checks destination consent, and coordinates the request. The suggestion list holds two AI rows: the plain row starts a request at once, and the request row opens a one-line modal whose text travels as `request` in the body. `editor/ai` exposes immutable targets and applies a proposal through the existing single-undo edit path. Local `complete` suggestions remain independent of providers.

`exec/ai` reads complete structural metadata through the credential gate and an independent pool lease. A Kafka snapshot holds the topics and groups of the catalog, and the field paths of the recent focus topics only. `ai::instruction` writes the system message: the common rules, then the language of the dialect, which is the guide of `lang/src/kafka/guide.md` for Kafka, of `sqln_lang::mongodb::GUIDE` (`crates/lang/src/mongodb/guide.md`) for MongoDB, of `sqln_lang::elasticsearch::GUIDE` (`crates/lang/src/elasticsearch/guide.md`) for Elasticsearch, and of `sqln_sql::sql::cql::GUIDE` (`crates/sql/src/sql/cql/guide.md`) for Cassandra. `ai::focus_topic` finds the topic of the statement at the cursor through `complete::statement_topic`. Snapshots count against the shared budget and follow catalog refresh generations. Unknown session states close their leases. `ai` serializes OpenAI-compatible chat requests, reduces oversized context deterministically, and bounds HTTP responses. Credential files are read again for each request. Vault keys use a separate `sqln-ai` service. Calls, preparation, and diff construction stay off the interface thread.

`ui/ai` renders the request dialog, the waiting states, and scoped settings. A response shows ghost text at the cursor of its console, through the [inline review](#inline-review) model. A review changes the buffer only when the user accepts a change, with checked revisions and no execution. Pending responses never take another dialog's focus.

`preferences.aiCompletion` is optional. Enabled inherits independently; the provider block inherits as a unit. The global private `ai-trust.json` records consent, under its own lock. No SQL, metadata snapshots, responses, or key content enter those files. Scripts and workspace formats do not change. See [AI completion](AI_COMPLETION.md) for the contract and limits.

### Local syntax diagnostics

`sql::diagnostics` checks bounded SQL text with the existing `sqlparser` dependency.
It keeps the editor lexer and splitter, normalizes named parameters without values, and preserves source byte offsets.
Parser location strings have a version-specific adapter; unknown locations produce messages without an underline.
The checker has no database access, execution policy, or logging. Parser warnings never become execution restrictions.

`editor::syntax` tracks one pending job per editor and checks after a 400 ms pause.
The application polls only the console on screen, through the existing blocking executor.
Reports carry editor revision and dialect identity. Stale responses do not change the current report.
Input size, instruction count, warning count, message length, and parser recursion have fixed bounds.
Each instruction has at most 1024 non-whitespace parser tokens before AST construction; comments do not count.
This bounds AST depth and recursive destruction, which the parser recursion limit alone does not bound.
The UI shows a summary and visible underlines. `Action::SqlDiagnostics` opens the existing scrollable text window.
See [local syntax warnings](UI.md#local-sql-syntax-warnings) for coverage and limits.

### Files and saving

`store::Store` has the global folder and, when it exists, the project folder. Each folder is a `Root`, with the folder of the `config.json` (`dir`) and the base of the relative paths (`base`). The project base is the root, not `.sqln/`.

| Part | Responsibility |
|---|---|
| `store::file` | `write_atomic` and `write_private_atomic` (an exclusive temporary file with a unique name, which never follows a link; permission `0600` on Unix for the private one, and a lock while it is written), hash, locks, and cleanup of old `.tmp` files that no process locks, so another instance keeps the file that it writes |
| `store::config` | Reading with `serde`, validation, precedence, `Definition` of each entry, and `change_connections` (reread under lock, change, and write) |
| `store::themes` | `themes/<id>.json`: one custom theme per file, load with notes, save and removal under `locks/themes.lock` with the hash of the load, the manifest hash of the folder, and its stamp of names, sizes, and dates |
| `store::scripts` | `.sql` and `.json` files of a console, list and its cache (`ListCache`), lock per console, copy between scopes, and line ending |
| `store::workspace` | `workspace.json`, optional state with invalid-file detection, written under `config.lock` |
| `store::audit` | `audit.jsonl`: one JSON line per statement of a production connection, written by one thread, rotated at 8 MiB, with ten files kept. The runtime holds only the sink of `AuditSink` in `Settings` |
| `store::profile` | `profiles.jsonl`: one JSON line per statement with its fingerprint, time, and plan steps; appended, read for the last run of each statement, and truncated at the start of the file |
| `store::history` | `history.jsonl`: one JSON line per statement, appended at the end of the file, read per connection, and truncated at the start of the file |
| `script_file::ScriptFile` | Hash, 500 ms wait, 5 s retry, pending write, and problem (`Failed`, `Changed`, or `Removed`) |
| `script_file::worker` | One bounded worker for script text, metadata, and moves between scopes |
| `app::persist` | Load at startup, reload, check each second, close order, and session state |
| `app::scripts` | Console list, scripts without connection, opening, removal, and attaching |
| `app::conflicts` | Question about scripts changed outside SQLN |
| `app::guard` | Question before an execution: statement without `WHERE` and production change |
| `app::history` | Notes of each statement and history window |

Code rules:

1. The load reads both files. An error in one file blocks the whole application, without a partial scope.
2. Each read error carries the file and the position (line and column). The message never carries a value from the file.
3. The write of `config.json` takes `locks/config.lock`, reads the file again, applies the change, and writes with the read hash. The file of the other scope does not change.
4. The `config.json` keeps only what the scope declares. The reading does not rewrite the default values.
5. The `id` of a script is a UUID and is the name of both files. The list ignores a `.json` that is unreadable or whose name differs from the `id`.
6. The lock of a console is the file `locks/<id>.lock`, with `flock`. The system releases it at process end.
7. `ScriptFile::due` compares the editor revision with the last written one. The main loop passes the clock, and the test controls the time.
8. The line ending of the file (`LF` or `CRLF`) stays in the `ScriptFile`. The editor always uses `LF`.
9. A theme file that cannot load gives a note, and the other files load. A damaged or missing theme never blocks the application, and the choice falls back to `auto`.
9. `ScriptFile::poll` reads the file only if the size or the date changed, and then compares the hash.
9. The check of `config.json` and of the themes folder works the same way: it reads and hashes only after a change of the size or the date of the file, or of the names, sizes, and dates of the theme files.
9. `ListCache` keeps the list of saved consoles of each scope while the date of the `consoles` folder stays the same. Each script write renames a file into the folder, which changes that date. A folder date less than 2 s before the last read is not trusted, because a file system with coarse dates can hide a later change.
10. A connection definition carries the base folder. `Definition::connector` resolves the relative paths with it at open time.
11. Script writes use a dedicated worker, separate from credential access. Only one operation runs at a time.
12. Each script keeps at most one pending operation. The interface keeps later requests without additional text snapshots.
13. A write response updates only its captured editor revision. Later edits stay dirty. Close waits for the latest revision.
14. File polling skips a script while its operation runs. Emergency shutdown waits before it writes the remaining text.
15. A pending association blocks new SQL executions and export reads for its console until it succeeds or fails.

### Credential preparation

`app::auth` receives each operation before it sends it to the manager.
The preparation covers executions, catalog, columns, pages, and connection tests of saved definitions.
Ready connectors and local definitions without a file key do not come from imported configuration.

1. Check trust on the destination and the project path.
2. Ask for confirmation when needed, before reading the vault or sending credentials.
3. Get the password according to `credential`, or use passwordless authentication for `none`.
4. Update the connector of the pool without erasing text, schema, or editor state.
5. Send only the operation that still matches the current request.

A local form authorizes its destination. It does not implicitly authorize credential reuse on a new project path.
Testing an existing form also does not skip that confirmation.
The save option starts unchecked; a test with a typed password does not replace the password of the saved definition.

The queue keeps the SQL, the options, and the editor revision at the time of the request.
Editing during the wait does not change the SQL sent and does not assign its marks to the new text.
Each response has a token. The connection has a generation, and the test has a copy of the form.
Cancellation or change invalidates old responses.
Cancel also removes the requests of the same generation that await the same preparation.

`Manager::spawn_blocking` limits the system operations to one at a time, with an async semaphore.
Jobs wait without occupying blocking threads; a token prevents a cancelled job from starting vault access.
The responses use a private preparation channel, separate from the SQL execution events.
A native call already started may continue after cancel, but its response does not start SQL.

The interface offers explicit retry or a session password after a vault failure.
Failure to write the reference after a vault save keeps the credential and reports the incomplete state.
Without a vault, the reading uses `credentials.json`. A write failure without a vault offers plain text after the warning.
A password refusal clears the session and opens a new prompt. The new password passes `test_connection` before any write.

### Table tab

Each table tab has a console task of the execution manager, without a console editor or a manual transaction.
Grid Apply owns a short transaction on that task. It releases no session between validation and commit.
The tab requests a page with `Run`, and receives the same events as a console.
Thus, the deadline, the stop, the cancellation, the pool queue, and the budget apply without new code.
The task keeps the connection only during the query, because a table query never leaves a transaction open.

The count of the `c` key uses the same path, with `PageRequest::count`. `Load::count` prevents the number from changing the grid, `has_more`, `limit`, or `cut_short`.

1. `table::page_sql` builds the query: `SELECT *`, `WHERE`, `ORDER BY`, and `LIMIT n+1 OFFSET k`, each clause on one line.
2. The tokenizer refuses the text with a second command or an open token, before it sends the query.
3. `RunOptions::row_cap` limits the `ResultSink` to `n+1` rows, and the SQL `LIMIT` guarantees that cap. The sink never requests the cancellation.
4. The tab keeps the first `n` rows and drops the extra row, with its cost returned to the budget. The extra row proves that a next page exists.
5. The `OFFSET` of **Load more** is the number of rows already loaded.
6. The first page of a query clears the rows, and the `ExecutionId` drops old responses.

A table query and a console query share the same `ExecEvent`.
The identity of the tab comes from the console counter of the manager, so the numbers do not collide.

A Redis key tab uses the same path, without SQL:

1. `table::page_sql` builds `SQLN.VALUE <database> <key> <offset> <amount>` per `connector::redis::value_page`. That text is not a server command.
2. The session reads `TYPE` on each page, because the key may change between two pages.
3. The session uses the command of the type: `GET`, `LRANGE`, `HSCAN`, `SSCAN`, `ZRANGE`, or `XRANGE`.
4. A false `Capabilities::table_filters` removes `WHERE`, `ORDER BY`, **Clear filters**, and sorting from the tab. **Apply** becomes **Reload**.

A Kafka tab uses the same path, without SQL:

1. A topic tab reads `SQLN.TOPIC <topic> 500 [WHERE <filter>]` per `sqln_lang::kafka::page_text`. That text is not a console command. The session reads older windows of offsets until 500 matches, and it sends them newest first.
2. A group tab reads `GROUP <id>`, the lag command of the console.
3. `TableTab::filter_only` keeps the `WHERE` field of a topic tab and removes `ORDER BY` and sorting. The tab has one page.

A MongoDB collection tab uses the shell subset:

1. `table::page_sql` builds `db.getSiblingDB("<db>").getCollection("<name>").find(<filter>).sort(<order>).skip(<offset>).limit(<amount>)` per `sqln_lang::mongodb::collection_page`. **Filter** and **Order** must each be one document, and each one has its own lines, so a `//` comment cannot remove the rest.
2. The count reads `countDocuments(<filter>)` per `sqln_lang::mongodb::collection_count`.
3. The grid has one column, `document`, so a click on its header does not sort. The tab shows the reason.

An Elasticsearch index tab reads `GET /<index>/_search?from=<offset>&size=<amount>&q=<filter>&sort=<order>` per `sqln_lang::elasticsearch::index_page`, and the count reads `_count`. **Filter** is a Lucene query string. The grid has the columns `_index`, `_id`, and `_source`, so a click on a header explains **Order**. Its structure is one request without a page.

### Grid editing

`ResultTab::edits` keeps the original and current row snapshots for pending table changes.
The displayed result holds the proposed row, so search and value inspection use the same values.
Reference-counted `SavedRow` objects own budget reservations and release them on their last drop.
Discard transfers the original reservation back to the grid without requiring free memory.

`app/data_edit` coordinates editing, review, authorization, submission, and close.
`data_edit/form` holds modal state; `ui/data_edit` draws it.
The cell editor reuses `SqlEditor` without SQL suggestions and never dispatches global commands.
`Action` and `app/commands` control command discovery and effective shortcuts.

`Manager::edit` sends inspection, review, or apply jobs to the table task.
Review formatting uses a blocking task and acquires no database session.
Apply passes the normal credential and trust gate, then reserves one session for the whole operation.
`exec/runner/data_edit` owns begin, locking reads, original-row checks, metadata verification, updates, and commit.
Private `ResultSink` capture keeps validation rows away from the visible grid and inside the budget.
PostgreSQL and MySQL lock rows with `FOR UPDATE`; SQLite begins with `BEGIN IMMEDIATE`.
Any known failure rolls back. A failed cleanup drops the session.
A failed commit response reports uncertainty and never starts an automatic retry.

`EditFinished` carries the operation outcome. The application rejects stale execution identities.
A successful apply reloads applied filters and order; draft fields stay unchanged.
Cursor and selection restoration matches primary keys among the reloaded rows.

### Undo history

The conventional mode has its own history in `editor::undo`. A step keeps only the text that an edit replaced, so a step of typing costs some bytes.
`undoLimitBytes` limits the history of each console, with 64 MiB as the default. Settings shows this value in MiB, in the Editor section.
The oldest steps leave first, and the newest step of the undo and redo lists always stays. Thus, one step can go above the limit, and the last edit always has an undo.
The history has no limit of steps.

Undo and redo are one operation: a step replaces the text between two positions and returns the step that reverses it.
A step of many ranges, such as a replacement of all matches, covers the text from the first range to the last one.

The steps of the conventional mode and the Vim mode stay in one order after a change of keyboard:

1. A change to the Vim mode gives the 100 newest steps to EdTUI, and the steps that wait for a redo end.
2. After a change to the conventional mode, `Ctrl+Z` reads the history first and then EdTUI, because the steps of EdTUI are older. `Ctrl+Y` reads them in the opposite order.

### Known editor limit

**Technical debt:** the undo history of the Vim mode has no memory cap. This item does not block the release.

Each undo entry of EdTUI keeps a full copy of the text, and each console has its own stacks.
`undo` and `redo` keep up to 100 entries each, and EdTUI does not clear `redo` after a new edit.
By measure, a 50,000-line script takes 16.8 MiB per entry and 1.7 GiB in the 100 `undo` entries. By estimate, it takes 3.4 GiB with both stacks full.
In the Vim mode, one entry is one change, and `undoLimitBytes` does not apply.
The entries also stay after a change to the conventional mode.
Common scripts stay far below that, and closing the console frees that memory.

`Stack` and the `undo` and `redo` fields of EdTUI are private, and the public API does not measure or remove entries.
Therefore, SQLN cannot cap that history without an EdTUI change.

**Exit:** when EdTUI publishes an API for it, apply `undoLimitBytes` to the Vim mode.

### Editor frame

EdTUI reads each row of the screen to its end, and it tests each character against a flat list of highlights.
With that rule, the time of a frame grows with the square of the size of the screen.
Therefore, SQLN gives EdTUI no highlights, and `editor::frame` gives it rows that stop at the end of the window.
After the draw, `editor::frame` writes the styles on the cells.
A frame then costs time only for the cells of the screen: a full screen of 300 by 100 cells takes about 3 ms per key.

The text of the user is not complete during the draw, so `FrameState` returns the rows when it drops.
A panic also drops it, because the last save of a panic reads the text.

Two rules copy code of the libraries. Check them after an update of EdTUI or Ratatui:

1. `SqlEditor::next_left` copies `update_viewport_horizontal` of EdTUI.
2. `FrameState::paint_row` copies the cell rule of `Span::render` of Ratatui.

`each_column_of_a_long_row_keeps_its_colors` guards both rules.

### Result rows

A block of memory for each value costs more than the text of a usual value.
Therefore, `grid::Row` keeps all the values of a row in one block, and a read gets a `Value` that borrows from that block.
The connectors write each row through `RowWriter`, so a read also has fewer allocations.
A row of 3 usual values takes about 100 B, and the same row took about 200 B with a block for each value.

Each cell has a head and the bytes of its value, so a read walks the row from its first column.
To read many columns of a row, use `Row::cells` and not `Row::get`, because each `get` starts again.

`Row` holds the only `unsafe` code of `src/`: a read of text skips the check of UTF-8.
That check took a third of the time of a copy or of an export, and each text in a row comes from a `str`.

The budget counts the block of each row, so the same limit holds about twice the rows.
The limit in memory stays the same.

A row can keep its place in the budget after the end of its execution. A data compare keeps each source row until the compare ends, because the target rows meet them in a later execution. A target row that equals its source row leaves the budget at once. The index of the keys stays out of the budget.

### Loaded-result analysis

`analysis::Job` reads the active `ResultTable` in at most 128 steps per call, under the frame deadline.
It checks table generations before each step. Reports use the existing text window; no database task starts.
`app/analysis` opens the chart and key pickers, coordinates jobs, and releases reservations when the window closes or cancels.
Jobs reserve scratch indexes, point arrays, and report text in the shared `Budget`. Completed reports keep only their text reservation.
Profile distinct counts and execution differences reuse the canonical value and key rules of `compare::data`.
Profile distinct indexes refer to loaded rows instead of copying text or binary values.
Hashing and equality checks process at most 4096 bytes per step, including duplicate values.
Numeric min/max compare decimal strings without `f64`; histogram ranges and chart positions use approximate numbers.
Charts keep every finite numeric pair in row order and give repeated X occurrences separate positions.

`Console::retain_result` is session-only and optional. Execution preparation moves one eligible current table into `previous_result`.
The retained rows keep their existing budget charge; credential preparation must not retain or release them twice.
The next preparation releases the older retained table. Toggle-off, connection change, console close, or a failed/incomplete execution releases it too.
`comparison_ready` requires a successful execution with exactly one complete, non-plan data result.
A comparison requires unchanged columns and explicit unique key columns. A failure discards the whole pending report and shows its reason.
Difference reports convert cell values and column names in bounded chunks. Each chunk reserves memory before conversion.

## 3. Concurrency

### Rules

1. The main thread receives terminal events and runtime events.
2. Database input and output stays off the interface thread. Some local file operations still run there; see "File explorer" in `docs/decisions/files-and-persistence.md`.
3. Each console has an actor with a command channel, and that actor keeps the reserved session.
4. Cancellation uses an object separate from the connection, because the actor may be busy.
5. `rusqlite` and `duckdb` run on their own thread, because they are synchronous. `connector::worker` owns that thread and serves the requests of the session in order.
6. Each row batch goes to the interface through a bounded channel.

### Main loop

The main thread sleeps on one channel until a key, a signal, a wake, or its next timer.
A thread reads the terminal into that channel after the terminal queries of the start, and another thread turns the end signals into a message.
Background work wakes the loop through `sqln_core::wake::Wake`: a relay in the runtime moves the execution events to the channel of the interface and wakes the loop after each one, `Manager::spawn_blocking` and `spawn_ai` wake it after their operation, and the agent endpoint wakes it for each request and closed client.
`App::next_wakeup` returns the first timer of the steps of `tick_at`: the frame of a run, the minute of a transaction age, the end of a message, an auto-refresh, the syntax check, the parameter scan, an autosave, the file check, and the card of a long agent task. A timer that passed and still waits, and a file save, which does not wake the loop, ask for a 20 ms poll. The loop never sleeps longer than 250 ms, so a missed wake only delays the screen.
It does not wait while events arrive, because the bounded channel would then stop the database.
It reads events for up to 8 ms per frame, so a large load does not delay the keys.
The limit is a time and not a count, because the number of frames must not grow with the events.
A frame builds only what the screen shows: the visible tabs, the visible messages, and the styles of the visible columns.
The grid search advances 8 ms per loop turn. It checks the deadline after a row or 512 characters.
The search resumes inside a cell and streams binary hexadecimal text without a full copy.
The event channel is bounded, and that controls the speed of the database read.
The application draws only after a change.

### Why an actor per connection

`mysql_async` and `rusqlite` need exclusive access to the connection during a statement.
The actor keeps the read active and keeps consuming rows after a cancellation.
The tests showed that abandoning the read can block the server.

### Old events

Each execution receives an `ExecutionId`.
The application drops an event whose `ExecutionId` is not the current one of the tab.
That prevents an old response from refilling a grid.

## 4. Connector contract

```rust
trait Connector: Send + Sync {
    fn dialect(&self) -> Dialect;
    fn capabilities(&self) -> Capabilities;
    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError>;
    async fn release(&self) {}
}

trait Session: CatalogRead {
    fn canceller(&self) -> Arc<dyn Canceller>;
    async fn apply_context(&mut self, context: &SessionContext) -> Result<(), ExecError>;
    async fn run(&mut self, sql: &str, sink: ResultSink) -> Result<StatementEnd, ExecError>;
    async fn run_parameters(&mut self, sql: &str, parameters: &[Parameter], sink: ResultSink) -> Result<StatementEnd, ExecError>;
    async fn transaction_state(&mut self) -> TransactionState; // default: None
    async fn control(&mut self, command: TransactionCommand) -> Result<(), ExecError>; // default: text::NO_TRANSACTIONS
    async fn reset(&mut self) -> ResetOutcome;
    async fn is_alive(&mut self) -> bool;
}

/// The reads of the catalog. Each session implements it in its own `impl` block.
trait CatalogRead: Send {
    async fn read_catalog(&mut self) -> Result<Catalog, ExecError>;
    async fn read_catalog_of(&mut self, schemas: &[String]) -> Result<Catalog, ExecError>;
    async fn read_schema_names(&mut self) -> Result<Vec<String>, ExecError>;
    async fn read_columns(&mut self, schema: &str, relation: &str) -> Result<Vec<String>, ExecError>;
    async fn read_noted_columns(&mut self, schema: &str, relation: &str) -> Result<(Vec<String>, Vec<ColumnNote>), ExecError>;
    async fn read_foreign_keys(&mut self, schema: &str, relation: &str) -> Result<Vec<ForeignKey>, ExecError>;
    async fn read_referencing_keys(&mut self, schema: &str, relation: &str) -> Result<Vec<ForeignKey>, ExecError>;
}
```

The `async-trait` crate makes `Box<dyn Session>` possible. A `Box<dyn Session>` also gives the methods of `CatalogRead`, its supertrait.
`release` stops what the connector keeps for its sessions. **Disconnect** and the removal of a connection call it through `Pool::release`. Only `connector::tunnel::TunnelConnector` uses it.
`ExecError` and `ConnectError` carry an `ErrorKind`: `Syntax`, `Permission`, `Auth`, `Connection`, `Timeout`, `Canceled`, `Resource`, `Unsupported`, or `Other`. Each driver reads it from the code of its library or server (SQLSTATE, MySQL error number, SQLite and DuckDB result code, Redis error kind, Databricks error code or HTTP status), never from the message text. A `Connection` error closes the session in the runner, because its state is unknown. `ConnectError::password_refused` stays separate from `Auth`: a rule such as `pg_hba.conf` is `Auth`, but a new password does not change it.
`ExecError` and `ConnectError` also carry `fix: Option<Fix>`, the configuration that can correct the failure. `Fix` and `Failure` (a message and its fix) live in `sqln_core::failure`, with the hint texts, and `sqln_session::connector` exports them. A driver reads the fix from a code; `connector::fix::network_fix` reads it from an `io::Error` or a `rustls` certificate error, and `AutoTls` adds the fix of an explicit TLS mode and of a host name that does not resolve, and keeps `Port` only when each address of the host refuses it. The runner adds `SqlTimeout` and decides the source of a read-only refusal. `StatementFinished` and `ExecutionFinished` carry the fix to **Messages**, the agent replies, and batch stderr. The catalog and column reads put the hint at the end of their one-line message.
`read_foreign_keys` and `read_referencing_keys` have an empty default, so a source without keys does not write them. `Manager::load_columns` reads both lists together with the columns, and a key failure does not fail the columns. A key that reaches a relation has the shape of a key that leaves it: `columns` are the columns of the relation, and `target` is the other table.
`read_catalog` also reads the supported routines, sequences, triggers, and types into `Schema::objects`.
`read_catalog_of` keeps the configured schemas and the current schema. Redis skips reads of hidden databases.
`read_schema_names` supplies the connection form list. Redis uses `INFO keyspace` without scanning keys. `catalog::add_objects` gives each row to its schema and puts the objects in the order of the tree.
The DDL of an object runs in a task of the pool that only that read uses (`app/definition`). The task closes at the end of the read, and the text goes to a new console.
`Capabilities` declares whether the source has transactions, whether the console chooses a schema or a database, whether the table tab accepts filter and order in SQL, whether the table tab submits pending changes (`data_edit`), whether consoles accept named scalar parameters (`parameters`), and whether the pool keeps one session only (`single_session`).
Cancellation and pagination enter that declaration when a source needs them, because the connectors use the same contract on those points.
Each console has a Tokio task, which keeps the session between executions while the transaction stays open.
The task keeps the future of `run` alive after a cancellation, to read the database response.
Each driver calls `check_stop` just before it sends the statement, without an `await` between the two. A stop that came first ends the statement with `STOPPED_BEFORE_SEND`, and nothing reaches the database. SQLite and DuckDB run in their own threads, so a short time stays between the check and the start. A server can also miss a cancel that arrives before it starts the statement.
Closing the connection is the only case that abandons that future.

| Database | Cancellation | Cleaning | Transaction state |
|---|---|---|---|
| PostgreSQL | `CancelToken` | The steps of `DISCARD ALL` without `DEALLOCATE ALL`, and `DEALLOCATE` of each `PREPARE`; after a `DISCARD ALL` or `DEALLOCATE` of the user, close the session | Clock probe, through the simple protocol |
| MySQL | `KILL QUERY` on a temporary connection | `Conn::reset` and back to the database of the connection | `SERVER_STATUS_IN_TRANS` of the last response; `DO 0` after an error |
| SQLite | `InterruptHandle` | Drop the connection | `is_autocommit` |
| DuckDB | `InterruptHandle` | Drop the connection, because a temporary table only goes away with a new connection | The session keeps it: the driver reports `is_autocommit` as a constant |
| Redis/Valkey | `CLIENT UNBLOCK` on a temporary connection; no effect, close the session | `DISCARD`, the `CLIENT` name and modes, `UNWATCH`, and back to the database of the connection, in one round trip | Always `None`: the source has no manual transaction |
| Kafka | Nothing: the read watches the stop token of the sink | Nothing: each read owns its consumer | Always `None`: each command only reads |
| Databricks | `POST /statements/{id}/cancel`; `run` polls the status to the final state | Back to the catalog of the connection, without a schema | Always `None`: the API has no session |
| ClickHouse | `KILL QUERY WHERE query_id = …` in a request without the session | A new `session_id`, and back to the database of the connection | Always `None`: the source has no transactions |
| Trino | `DELETE` of the `nextUri` of the last page | Back to the catalog of the connection, without a schema | Always `None`: the source has no transactions |
| MongoDB | `$currentOp` finds the operation by the `sqln-<uuid>` key at the start of its comment, then `killOp` | Back to the database of the connection; the driver client keeps the connections | Always `None`: the source has no transactions in SQLN |
| Cassandra/ScyllaDB | Ends the wait only: CQL has no cancel request. The session stays | Back to the keyspace of the connection; without one, close the session after a `USE` | Always `None`: the source has no transactions |
| libSQL | Ends the wait only: Hrana cannot stop a statement, so the session closes | `close` of the Hrana stream; the next statement opens a new stream | `get_autocommit` on the open stream; `None` without a stream |

Databricks sends each statement with `EXTERNAL_LINKS` and `ARROW_STREAM`. The session polls the status, then downloads one result part at a time, inside `ResultSink::memory_limit`, and sends the rows of each Arrow batch before the next download. A second client downloads the links, so the token never goes to cloud storage.

ClickHouse sends each statement with `default_format=TabSeparatedWithNamesAndTypes`, a `query_id`, and the `session_id` of the session, and reads the answer line by line. A line longer than `ResultSink::memory_limit` fails. An error in the middle of the answer ends the statement. A read-only session sends `readonly=2`.

Cassandra/ScyllaDB opens one driver session for each SQLN session, with one connection for each node. A statement without parameters goes with `query_iter`; a statement with parameters is prepared, and each text becomes the type of its marker. The driver reads the result one page at a time. A page of a table tab is the text `SQLN.PAGE <offset> <count>` with the `SELECT` on the next line: the session drops `offset` rows and sends `count`. A read-only session refuses each statement that is not a known read of `sqln_sql::sql::cql`.

libSQL sends `POST /v3/pipeline` with the `baton` of the stream. The whole answer of a statement must fit in `ResultSink::memory_limit`. `sqld` refuses `PRAGMA query_only`, so a read-only session refuses a write with the shared check, as Databricks does.

`run` sends one statement, delivers the rows to `ResultSink`, and obeys the `Flow::Stop` return.
One statement may deliver several results, such as `CALL` in MySQL, and the cap applies to each one.
`ResultSink` sends `ResultDone` at the end of each result.
`set_columns` starts a result without types. `set_typed_columns` also sends the database type of each column: PostgreSQL, MySQL, SQLite, DuckDB, Databricks, ClickHouse, Cassandra/ScyllaDB, and libSQL send it, and Redis, Kafka, MongoDB, Elasticsearch, Prometheus, and Loki do not. Only the MCP replies show the types.
Dropping `ResultSink` returns the rows still in the batch to the budget.
`ResultSink` applies the cap and the budget, and gathers the rows in batches of 200.
`ResultSink::track` gives the screen a `ReadProgress` with the columns of the next result. The connector writes its atomic counts, and the screen reads them at each frame, so the counts never use the event queue. Kafka uses it for its reads.
`ResultSink::notices` sends `SinkEvent::Notice` before the end of the statement. PostgreSQL keeps the notices in the connection task, with `poll_message`. MySQL reads `SHOW WARNINGS` when the count goes above 0. `MAX_NOTICES` limits both to 100 per statement.
`Value` keeps `Null`, `Text`, `Number`, or `Binary`, always with the database text.
`Conn::reset` keeps the current database, so a `USE` would stay in the session without the next step.
The cleaning reads `DATABASE()` and goes back to the database of the connection. Without a database in the connection, the session closes, because MySQL does not leave a database.
The variant serves presentation only, such as aligning numbers.
`Value::binary` classifies binary bytes once, before they reach the interface. The wrapper preserves the original bytes.
A preview reads only the visible prefix. TSV encoding borrows selected values without cloning the selection.

Loki and Prometheus share the JSON HTTP API client in `connector/api.rs`, the sample grids in `connector/samples.rs`, and the session in `connector/rest.rs`: `RestBase` holds the cancel, the read-only check, the note of the first statement, and the trace, and a source that implements `RestSource` (its parser, its query, its answer grids, and the paths of its queries and lists) gets `Session`. Elasticsearch wraps the same client (`Api::with_scheme` with an `ApiKey` or `Basic` sign-in, and `Api::send_with` for the NDJSON body and the `X-Opaque-Id` header). A source without transactions keeps the default `transaction_state` and `control` of `Session`; Redis, Kafka, and Cassandra override `control` to name their own way to group commands. Loki closes the WebSocket when the stop token ends a live query.

### Command before a connection

`connector::open` wraps the connector of a network driver in `tunnel::TunnelConnector` when the definition has `pre_connect`.

1. Nothing starts at construction. The first session chooses a free port on `127.0.0.1`.
2. `sh -c` runs a wrapper with the command of the user, with `SQLN_LOCAL_PORT`, `SQLN_HOST`, and `SQLN_PORT`.
3. The child calls `setsid`, so the command has no terminal and has its own process group.
4. The wrapper holds a pipe on its standard input. The end of the pipe stops the group, also after a kill of SQLN.
5. The connector tries the local port each 100 ms while the command runs. The connect limit of the pool ends the wait.
6. The command stays after the first session. A failure or a cancel of that session drops it. A command that ended starts again at the next session.
7. A release ends each connect in progress. So **Disconnect** does not wait for the connect limit of a command that opens no port.

`NetworkTarget::local_port` exists only at run time, and `NetworkTarget::dial` gives the address of the TCP traffic. The host of the connection stays for TLS, trust, the password, and the vault account. PostgreSQL sends `hostaddr`. MySQL connects to the local address with the host name for TLS. Redis dials the local address. `connector::http` keeps the name in the URL and the `Host` header, resolves it to `127.0.0.1`, uses HTTP/1.1, and uses no system proxy. `connector::auto_tls` runs no probe of the real host.

### Dialects

`Dialect` names the language of a source. Per-dialect behavior stays in one place, so a new dialect does not need changes in the code that uses it.

- `sqln_sql::sql::dialect` has one file for each SQL dialect, and for Redis, Kafka, and CQL. Each file implements `SqlDialect`, and `Dialect::sql()` is the only `match` that chooses the file.
- The MongoDB, Elasticsearch, Loki, and Prometheus languages live in `sqln-lang`, with their `SqlDialect`. `sqln_lang::install` registers them in `sqln_sql::sql::dialect::register`, and `sqln_connector::connector::install_languages` calls it. `main`, `App::new`, and the connector factory call it, and a test that reads those rules without an `App` or a connector calls `sqln_testkit::install_languages`, which calls it too. Until a language registers, its rules fail safe: no text is a known read, each text is a secret and lacks a filter, and a parameter marker is an error.
- `Syntax` holds the lexical rules (comments, quotes, escapes, parameter markers) and the rules that SQLN uses to write SQL (identifier quote, literals, booleans). The lexer reads it once for each text, not for each token.
- `SqlDialect` holds the behavior that data cannot express: the `sqlparser` dialect, the text literal, the marker of a named parameter, the catalog queries of the structure tab, the session signals, and the command rules of a language that is not SQL, Redis, or Kafka (`is_known_read`, `is_secret`, `is_continuous`, `changes_state`, `lacks_filter`). `classify` and `no_where` call those rules through `Dialect::sql()`, so only the dialect file names the module of the language. The lexer, the splitter, and the parameters still read the request line of Elasticsearch directly, and `Dialect::sql()` names each dialect file, so a language module cannot leave `sqln-sql` yet. `None` means that the source does not have the feature, and the interface hides it (for example, `structure::has_sessions`).
- `sqln_exec::dialect` has one file for each dialect too. Each file implements `Features`, and `dialect::features()` is the only `match` that chooses the file. `Vocabulary` holds the completion words: keywords, statement starters, types, functions, and the grammar choices (`ILIKE`, `ALTER TABLE` actions, column options, `NULLS FIRST`, the extra join, the words at the end of a query). `Features` also gives the completion of SELECT statements of the command line, the AI language line, and the `Engine`, which names the mark of the icon set. Three optional groups are one decision each: `Features::commands` gives the `Commands` of a source with line commands (the completion of command arguments and command lines, Kafka only), and `Features::catalog_sql` gives the `CatalogSql` of a SQL dialect with catalog reads (the `Family`, the plan (`PlanSyntax`: the `EXPLAIN` texts and the `PlanFormat` of the answer), the diagram queries, and the AI comment query), and `Features::time_range` gives the `TimeRange` of a time series language (the clauses of the range bar of a result, Prometheus and Loki). Long per-dialect code, such as a plan reader or the Kafka line completion, can stay in its feature module as a function. The dialect file chooses it.
- The schema compare, the DDL of an object (`definition`), and the data edit have many small differences, so the dialect file chooses a `dialect::Family` (`Postgres`, `MySql`, or `Sqlite`), and these modules match on the family. A dialect like MySQL takes an existing family. A new family needs a new arm in each `match` on `Family`, and the compiler shows each one. A source without a family (DuckDB, Redis, Kafka, Databricks, ClickHouse, MongoDB, Elasticsearch, Cassandra, Prometheus, Loki) has no compare queries, no DDL, and no data edit. libSQL uses the `Sqlite` dialect, so it takes the `Sqlite` family.
- `SqlDialect::language` gives the `Language` of the text: `Sql`, `Cql`, `Redis`, `Kafka`, `Mongodb`, `Elasticsearch`, `Prometheus`, or `Loki`. `Cql` is a command-line language whose statements complete as SQL. The splitter, the lexer, the statement classes, the read policy of the agent, and the table tab match on it. A new language adds a variant, and the compiler shows each `match`.
- The traits have no default methods, including `Commands`, `CatalogSql`, and `TimeRange`, except the command rules of `SqlDialect` (`is_known_read`, `is_secret`, `is_continuous`, `changes_state`, `lacks_filter`), whose defaults fit SQL. The compiler shows each other item that a new dialect must decide.
- A server mode can change the lexical rules. `Dialect::MySqlNoBackslash` is MySQL with `NO_BACKSLASH_ESCAPES`, `Dialect::MySqlAnsiQuotes` is MySQL with `ANSI_QUOTES` (`"…"` is a name), and `Dialect::MySqlAnsiNoBackslash` has both modes (`Dialect::mysql_with_modes`): the MySQL connector reads `@@SESSION.sql_mode` when it opens a session, and `Connector::dialect` then gives the dialect. A failed read fails the session. The application takes it at the end of a run and of a catalog read (`App::sync_dialect`), so the consoles of the connection split and color the text with it. Until the first session reads the mode, `Connector::dialect_known` is false: a run first opens a session with `Manager::read_dialect` and plans and checks the text after `ExecEvent::DialectRead`, and an agent request gets `server_mode_pending`. `Dialect::base` gives `MySql`, for the checks that compare two connections. `Dialect::ALL` does not hold these dialects, because the user cannot choose them.
- Code outside these modules reads the rules and does not compare `Dialect` values. A command-line path matches on `Dialect::language`, or uses `Dialect::is_command_line`.

#### Add a database

1. Create the driver crate `crates/<driver>/`, or a module and a feature of `crates/http` for a driver that needs only `reqwest`, and implement `Connector`, `Session`, and `CatalogRead`. Set its `Capabilities`.
   Keep the connector and its tests in `src/<driver>.rs`, and split the rest by role in `src/<driver>/`: `connect.rs` opens the connection, `error.rs` maps the errors of the server to `ErrorKind` and `Fix`, `cells.rs` turns the values into grid cells, and `session.rs` holds the session. PostgreSQL, MySQL, and DuckDB follow this layout. A driver without SQL sessions, such as Redis, Loki, or Kafka, splits by its own roles.
2. Add the `Engine` variant (network) or a `Source` variant (file), with its `Engine::id` (the `kind` of `config.json`, the engine of the vault account, and the Cargo feature), and connect it in `sqln_connector::connector`: a build without the feature opens `Unavailable::network`. For a network source, decide `Engine::accepts_socket` and `Engine::accepts_pre_connect`: the URI, `config.json`, and the form read them.
3. Add the `Dialect` variant. The compiler then shows the two dispatch matches and the `Engine` sites.
4. Add `crates/sql/src/sql/dialect/<name>.rs` with its `Syntax` and `SqlDialect`. A language that is not SQL can live in `crates/lang`: add its module, register its `SqlDialect` in `sqln_lang::install`, and add a slot for it in `register`.
5. Add `crates/exec/src/dialect/<name>.rs` with its `Vocabulary` and `Features`. Implement `CatalogSql` with an existing `Family`, or give `None` from `catalog_sql`. A time series language implements `TimeRange`; the others give `None` from `time_range`.
6. Add the Cargo feature in `crates/connector/Cargo.toml` and the root `Cargo.toml`, and in the feature loop of the CI.
7. Add the variant of `connector::target::SourceKind`: it is the `kind` of `config.json` and the type of the connection form. Its lowercase name must equal `Engine::id`; fill `SourceKind::engine`, `SourceKind::of`, and its place in `SourceKind::FORM_ORDER`. Then add the fields of the engine in `ConnectionEntry` and their checks in `validate_engine_fields` or `validate_options`, the conversions `network_target` and `network_entry`, and the icon marks of each icon set.
8. Add the database service to `compose.test.yaml`, its variables to `scripts/test-env.sh`, the integration tests of the driver crate, and their group in `scripts/test-integration.sh`. A TLS service also goes in `tls_services()` of that script. The CI runs the plan of all groups. Add a test with `sqln_testkit::stop::refuse_stopped`.

## 5. Script execution

1. The console requests the execution and receives an `ExecutionId`.
2. The console keeps its result tabs. Each statement replaces the tabs of its number, from `RunPlan::ordinals`, when it makes its first grid or ends without one, and the replaced tabs leave the budget.
3. The editor delivers a copy of the text.
4. `sql` separates the statements and keeps their positions.
5. `pool` delivers a reservation, or the execution enters the queue.
6. The actor applies the selected database or schema.
7. For each statement, the actor runs `run`.
8. After each statement, the actor asks for the transaction state.
9. On error, timeout, or stop, the sequence ends.
10. Without an open transaction, `pool` cleans and returns the connection.

### Row cap

With `Settings::cap_in_sql`, the runner first sends `LIMIT` with the cap and one row on a new line at the end of a plain read. `sql::with_row_limit` decides from the text: the read must start with `SELECT`, `WITH`, `VALUES`, or `TABLE` and have no `LIMIT`, `OFFSET`, `FETCH`, `FOR`, or `LOCK` in the main level. `ExecEvent::LimitAdded` puts an `Info` line in **Messages**, and an error place stays inside the text of the user. An export and a run without a cap keep the text.

The consoles of a connection share its settings through `Binding`. A save in Settings calls `Manager::update_settings`, and each execution copies the values at its start, so a running script keeps its cap.

1. The actor delivers rows up to the cap, plus one row to know whether more exist.
2. In a read query without a transaction, the actor triggers the cancellation. `sql::is_plain_read` decides from the text.
3. In the other cases, the actor consumes the rest without keeping the rows.
4. In both cases, the actor reads until the statement response.
5. A cancellation caused by the cap does not become a statement error.

### Interruption

1. `exec` triggers `Canceller` and starts the 5-second deadline.
2. The actor keeps reading and discarding the rows. `Flow::Discard` marks that state.
3. With the response, the actor waits for the cancellation request to finish, and the connection follows the normal flow.
4. Without a response and without a transaction, `exec` closes the connection.
5. Without a response and with a transaction, the interface asks for confirmation.
6. If the request fails, the deadline ends at once.
7. If the request does not finish after the response, the session is dropped, because it could hit the next statement.

### Continuous statements

`sql::is_continuous` names the statements that send rows until the user stops them. A new source adds its rule there.

1. Only a console run sets `RunOptions::live`. The runner refuses a run with a continuous statement that is not the last statement, or a run without `live`.
2. The runner removes the time limit and puts `ResultSink` in live mode. The sink keeps no cap and reserves no budget. `SinkEvent::Columns` carries the row cap in `live`.
3. The connector loops until `ResultSink::stopped` returns. It calls `ResultSink::flush` before a read that can wait.
4. **Stop** cancels only the stop token. The connector ends by itself; the 5-second deadline still closes a session that does not answer.
5. `ResultTab::append_live` reserves each row in the budget. At the cap or at a full budget, the oldest rows leave the grid, and the cursor, the selection, and the search stay on their rows.

Redis opens its own connection for Pub/Sub, `MONITOR`, `SYNC`, and `PSYNC`, with RESP2 and `connector::redis::live`. `XREAD` with `BLOCK`, and `XREADGROUP` with `BLOCK` and `>`, run again on the session connection and stop with `CLIENT UNBLOCK`.

Kafka `TAIL` assigns the partitions to its own consumer, without a commit, and waits for messages until the stop token. It calls `ResultSink::flush` after 200 ms without a message.

Kafka evaluates the expressions of a batch of messages in one blocking task, so the runner can process cancellation and its statement deadline: the first message of a batch waits as before, the others come only when the consumer already holds them, up to 256 messages or 1 MiB of them (`batchMessages` and `batchBytes` of the connection). The visitor checks the stop token on each message, so Stop answers within one message, and the rows before a stop reach the sink. The JSON of the key, of the value, and of the headers is parsed once per message, only for a filter or a column that reads it; the headers are built only for a reader of them. The expression visitor generates Cartesian combinations on demand and checks the stop token during traversal. `lang/src/kafka/filter/evaluation.rs` bounds temporary generated text and projection buffers per read, using `ResultSink::memory_limit`. `filter/functions.rs` holds the function table, the argument checks, and the function evaluation; the parser, the completion, and the keyword colors read the names from that table. `filter/time.rs` reads `INTERVAL` texts and `TO_CHAR` formats. `filter::Meta` carries `NOW()` and the received bytes of each message to the filter and the projection. This ceiling applies to live, export, and streaming delivery too; it does not cap total output. Projection serialization writes each list item directly into a bounded text buffer and sends no partial row on failure.

`Canceller::cancel` returns after the database handles the request.
In PostgreSQL, that requires reading until the server closes the request connection.
In MySQL, the response of `KILL QUERY` already confirms the request.

## 6. Own pool

Each connection definition has a pool, with this state:

| Field | Content |
|---|---|
| `limit` | Configured limit, with a default of five |
| `idle` | Free connections |
| `in_use` | Reserved connections |
| `opening` | Connections being established |
| `cleaning` | Connections being cleaned |
| `waiters` | Queue in arrival order |

The sum of `idle`, `in_use`, `opening`, and `cleaning` never goes above `limit`.
The temporary cancellation connection stays out of that sum.

1. With a free connection, deliver that connection.
2. Below the limit, open a connection with a `timeout` of 30 seconds over the whole operation.
3. At the limit, put the request in the queue, without a deadline.
4. When a slot frees, serve the first request still active.
5. On a connection error, return the error to the request, without a retry.
6. Cancelling a wait removes the request from the queue.
7. On reuse of an idle connection, call `is_alive`. A lost connection gives place to a new one.
8. Each idle session keeps the moment of its return. The last session to return is the first to leave, so the other sessions age.
9. With an idle limit (`idleTimeoutSeconds`, 300 by default), a task of `Manager` calls `Pool::close_expired` and closes each idle session that waited that time. The task holds a `WeakPool`, so it ends after the pool. A session in use stays, also the session of an open transaction. `ExecEvent::IdleClosed` redraws the explorer without a message.

A reserved session does not receive `apply_context` again, because a transaction with an error refuses `SET`.
A session with an unknown state is dropped.
**Disconnect** closes the idle sessions and raises the generation of the pool.
A session of a previous generation closes on return, such as one of an in-flight catalog read.
The `Disconnected` event waits for that session for up to 5 seconds, and the interface reports when it stays in use.

A connection with unconfirmed cleaning is dropped.
The cleaning has the time limit of the connection. A server that stops answering during it gives a dropped connection and a free slot.
The replacement happens only when a new need exists.

## 7. States

| Dimension | Values |
|---|---|
| Execution | Idle, waiting for connection, running, finishing, done, cap reached, error, timeout, stopped, cancelled before start, interrupted for close |
| Transaction mode | Autocommit or manual |
| Transaction | None, open, with error, or unknown |
| Reservation | No connection, waiting, in use, or cleaning |

The interface refuses **Disconnect** and removal before it sends the command, while a console of the connection has an execution or a transaction.

| Command | Response event |
|---|---|
| `Run` | `Queued`, `Started`, `Rows`, `StatementFinished`, `ExecutionFinished` |
| `Stop` | `Stopping`, `ConfirmClose`, `ExecutionFinished` |
| `Commit`, `Rollback` | `TransactionChanged` or `TransactionFailed` |
| `CancelWait` | `ExecutionFinished` |
| `Disconnect` | `Disconnected` |
| `TestConnection` | `ConnectionTested` |

## 8. Files

### `config.json`

This schema applies to the global and project scopes.
No scope receives `password`. The plain-text authorized password stays in `credentials.json`.

```json
{
  "version": 1,
  "preferences": {
    "keyboardMode": "conventional",
    "pageSize": 100,
    "rowCap": 1000,
    "maxScan": 100000,
    "capInSql": true,
    "gridBudgetBytes": 268435456,
    "undoLimitBytes": 67108864,
    "keymap": {},
    "theme": "auto",
    "icons": "unicode",
    "explorerSide": "left",
    "reopenTabs": true,
    "queryHistory": true,
    "auditProduction": false,
    "formatJson": true,
    "showSystemCommands": false,
    "bellAfterSeconds": 10,
    "suggestionKeys": "tab",
    "mcp": true,
    "mcpDefaultAccess": "ask",
    "mcpMaxAccess": "full",
    "mcpRememberClients": true,
    "aiCompletion": { "enabled": false }
  },
  "connections": [
    {
      "id": "0f3726f5-16d2-46af-82f9-54736aaa81f8",
      "name": "app",
      "kind": "postgres",
      "host": "db.example.test",
      "port": 5432,
      "database": "app_db",
      "username": "app_user",
      "credential": "vault",
      "readOnly": false,
      "tls": { "mode": "verify", "caFile": null, "clientCert": null, "clientKey": null },
      "pool": { "maxConnections": 5 },
      "connectTimeoutSeconds": 30,
      "sqlTimeoutSeconds": 30,
      "idleTimeoutSeconds": 300,
      "theme": "nord",
      "schemas": ["public", "sales"]
    },
    {
      "id": "6a1d4c12-7c0e-4f0b-9a55-0c2f4b6f7d10",
      "name": "local",
      "kind": "sqlite",
      "file": "data/app.db",
      "foreignKeys": false,
      "busyTimeoutMillis": 5000,
      "readOnly": false,
      "pool": { "maxConnections": 5 },
      "sqlTimeoutSeconds": 30
    }
  ]
}
```

| Field | Values |
|---|---|
| `kind` | `postgres`, `mysql`, `sqlite`, `duckdb`, `redis`, `kafka`, `databricks`, `clickhouse`, `trino`, `libsql`, `mongodb`, `elasticsearch`, or `cassandra` |
| `elasticAuth` | Optional, only for `elasticsearch`. `basic` (the default) or `apiKey`: the password field holds an API key |
| `cloudId` | Optional, only for `elasticsearch`. The Elastic Cloud ID, which gives the host and the port, and always uses TLS |
| `credential` | `vault`, `session`, `globalPlainText`, or `none` |
| `tls.mode` | `verify` or `disabled` |
| `theme` | Optional. A value of `theme` of `preferences`. Without the field, the connection uses the default theme |
| `icon` | Optional. `warning`, `skull`, `radiation`, `flag`, `crown`, `flask`, `star`, `diamond`, `tools`, `gear`, `home`, `heart`, `snowflake`, or `check`. Without the field, the connection uses the database icon |
| `folder` | Optional. The folder of the connection in the explorer, without spaces at the ends and without control characters. The order of `connections` is the order of the explorer |
| `schemas` | Optional. The schemas, or the Redis databases, that the catalog keeps. The current schema always stays. Without the field, or with an empty list, the catalog keeps all. Kafka and libSQL refuse the field |
| `sasl` | Optional, only for `kafka`. `plain`, `scram-sha-256`, or `scram-sha-512`. Without the field, a Kafka user uses `scram-sha-512` |
| `schemaRegistry` | Optional, only for `kafka`. `url` (`http://` or `https://`) and an optional `username`. The password stays in the system vault or in the session |
| `consumerGroup` | Optional, only for `kafka`. The `group.id` of the reads, without spaces or control characters. Without the field, the reads use `sqln-read`. SQLN never joins the group and never commits |
| `maxScan` | Optional, only for `kafka`. A number greater than 0: the `SCAN` that SQLN adds to a read without its own `SCAN`, from a console or an MCP agent. Without the field, the read gets `maxScan` of the preferences, 100000 by default |
| `warehouse` | Required for `databricks`, and refused for other kinds. The SQL warehouse id, with only ASCII letters and digits. `host` is the workspace host, `database` is the optional start catalog, and the token is the password |
| `srv` | Optional, only for `mongodb`. `true` for a `mongodb+srv` host, which has SRV records and no port |
| `mongodbOptions` | Optional, only for `mongodb`. The driver parameters `authSource`, `authMechanism`, `replicaSet`, `readPreference`, `retryWrites`, `retryReads`, `w`, `appName`, and `directConnection`, as an object of texts |
| `topics` | Optional, only for `kafka`. A list of topic patterns that the catalog shows: `*` matches any text, and `!` at the start removes topics. Without the field, or with an empty list, the catalog shows all topics. Reads of other topics still run |
| `preConnect` | Optional, only for network connections without a socket, and not for `kafka` or `mongodb`. One line: the command that runs before the connection. It must use `SQLN_LOCAL_PORT`, and an HTTP source needs a host name |
| `passwordCommand` | Optional, only for `postgres` and `mysql` network connections, and not with `preConnect`. One line: the command whose output is the password of each new session. SQLN keeps no other password for the connection |

The `globalPlainText` value exists only in the global scope.
The value `sqlTimeoutSeconds: null` runs without a deadline, and the absence of the field means 30 seconds.
`idleTimeoutSeconds` defaults to 300. The value `null` disables idle expiry. It does not close a reserved transaction session. A time limit of 0 invalidates the file.

Reading rules, according to the code:

- `version` is required and equals 1. An unknown field invalidates the file.
- All fields of `preferences` are optional, and `keymap` has the `conventional` and `vim` sections.
- `preferences.export` keeps the choices of the export modal: `format`, `header`, `delimiter`, `nullText`, `bom`, `grouped`, `batch`, and `folder`. The application writes that field when it confirms an export, and it is valid only in the global file.
- `preferences.import` keeps the choices of the import modal: `encoding`, `header`, `delimiter`, `nullText`, `batch`, `recordMib`, and `folder`. The default of `recordMib` (16) stays out of the file. It exists only in the global file, as `preferences.export` does.
- An absent `credential` means `none`. An absent `pool` means 5 connections.
- A repeated `id` or `name` in the same file invalidates the file. The name ignores case.
- A relative path (`file`, `caFile`, `clientCert`, `clientKey`) stays as the user wrote it in the file. The resolution happens at connection open.
- The form writes the full path of a typed SQLite file, from the current directory. A saved and unchanged `file` keeps its text.
- A network connection without `tls` uses TLS with verification, except on `localhost`, loopback, and Unix socket.
`apply_context` reapplies `readOnly` on each reservation, because the session cleaning removes it.

### Console metadata

Each console has `consoles/<id>.sql` and `consoles/<id>.json`:

```json
{
  "version": 1,
  "id": "9b2e7d44-3f6a-4c55-8e21-1d4f0a7c9e33",
  "name": "investigate-orders",
  "connectionId": "0f3726f5-16d2-46af-82f9-54736aaa81f8",
  "connectionScope": "project",
  "schema": "public"
}
```

### Local state

`workspace.json` never enters Git.
If the file is unreadable, SQLN uses the initial state and shows a non-blocking warning.

Example:

```json
{
  "version": 1,
  "consoles": {
    "9b2e7d44-3f6a-4c55-8e21-1d4f0a7c9e33": {
      "cursor": { "row": 3, "col": 5 },
      "scroll": { "row": 0, "col": 0 }
    }
  },
  "layout": { "navigatorCollapsed": false, "navigatorWidth": 24, "editorRatio": 0.5 },
  "openTabs": {
    "tabs": [
      { "kind": "console", "scope": "project", "id": "018f…" },
      { "kind": "table", "scope": "global", "connection": "g1", "schema": "public", "relation": "users", "view": false }
    ],
    "active": 0
  }
}
```

### File list

| File | Place | Git |
|---|---|---|
| `config.json` | Global and project | Versionable in the project |
| `consoles/<id>.sql` | Global and project | Versionable in the project |
| `consoles/<id>.json` | Global and project | Versionable in the project |
| `themes/<id>.json` | Global and project | Versionable in the project |
| `workspace.json` | Global and project | Ignored |
| `locks/<id>.lock` | Global and project | Ignored |
| `.gitignore` | Project | Versionable |
| `trust.json` | Global only | Outside the project |
| `credentials.json` | Global only | Outside the project |
| `history.jsonl` | Global only | Outside the project |
| `profiles.jsonl` | Global only | Outside the project |
| `audit.jsonl`, `audit.jsonl.1` to `.10` | Global only | Outside the project |

Content of `.sqln/.gitignore`:

```text
workspace.json
locks/
*.tmp
```

`history.jsonl` keeps one line per statement, with `at`, `connection`, `ok`, and `sql`.
`profiles.jsonl` keeps one line per statement that succeeded, with `at`, `connection`, `fingerprint`, `text` (normalized, without values), `ms`, and `plan` (the steps of a plan).
`audit.jsonl` keeps one line per statement of a production connection, with `at`, `connection`, `source`, `sql`, `truncated`, `status`, `rows`, and `elapsedMs`. The option `auditProduction` turns it on.
A connection receives `"production": true` to show the badge and confirm the changes. The field leaves the file when it equals `false`.

`trust.json` keeps the confirmed destinations and the known paths of the projects.
The implemented format has `version: 1`, `destinations`, `projects`, and the optional `commands`.
Each destination includes engine, TCP address or socket, user, and TLS configuration, without a password.
Each project records `connectionId` and a list of canonical `paths`.
The path does not take part in the vault account; a new path needs a separate confirmation.
Each entry of `commands` records `connectionId`, the canonical project folder when the connection is of a project, and the exact text of the command. A file without a confirmed command has no `commands` key.
`Trust::required` does not create files. An invalid or unreadable file returns an error, without authorizing the destination.
`Trust::confirm` takes `locks/trust.lock`, rereads the file, and writes with a hash check.
The file and its temporary file have permission `0600` on Unix.
No call writes trust into the project files.

`credentials.json` keeps the plain-text authorized passwords.
The file stays in the global folder and has permission `0600` on Unix, including the temporary file.
`PlainFile` refuses a link, a file with an open permission, and an invalid content, without overwriting.
Each entry uses the account of section 9 as key, for global and project connections.
Without a vault, the application reads that file by identity before it asks for the password.
Changing the destination, the user, or the TLS changes the key, so the previous password is not sent.

## 9. Credential reference

A DuckDB bucket uses a separate vault destination with the scheme, host, and access key. Its account is `{scope}/{connection_id}/duckdb/{scheme}/{host}/{access_key}`, with each destination part escaped. If the connection specifies an endpoint, append the escaped endpoint to the account. The existing network account format does not change.

In the vault, each entry uses the service `sqln` and an account with this format:

```text
<scope>/<connection-id>/<engine>/<escaped-JSON-address>/<escaped-user>/<escaped-JSON-TLS>
```

`Identity::account` implements that format with percent escaping per component.
The engine also takes part in the identity, to separate PostgreSQL from MySQL.
The address includes host and port, or the socket path.
The TLS includes mode and the configured paths of CA, client certificate, and key.
Use the paths as configured, without including the project root in relative paths.
The separate confirmation of the project path controls reuse after a folder move or copy.
The escaping prevents collisions among separators, percent signs, and components with arbitrary text.

Changing the destination, the user, or the TLS changes the account.
Thus, the application does not find the previous password and needs to ask for another one.
Renaming the connection does not change the account.
The folder path is not part of the account.

**Defined:** use `keyring-core` with a store specific to each platform.
Use Keychain on macOS and Secret Service on Linux.
The documentation of `keyring` 4 recommends that path for applications.
`SystemVault` already offers reading, writing, and deletion with its own store, without changing the global default of the process.
`Credentials` keeps session passwords per `Identity` and holds the password in memory after a write failure.
`save_verified` writes and checks the reading; it removes no plain-text source.
Vault errors use fixed messages, without the provider text or password bytes.
`app::auth` already uses those adapters. The automated tests inject `Options::vault`, without touching the real vault.

The table below describes the real responses, according to the [plan validation](INITIAL_PLAN.md#validation-of-the-real-vaults).

| Real response | System | Result | Action |
|---|---|---|---|
| `NoEntry` | macOS and Linux | No credential | Ask for the password |
| Missing bus socket | Linux | `Absent` | Apply the missing vault rules |
| D-Bus `ServiceUnknown` | Linux | `Absent` | Apply the missing vault rules |
| `secret_service::Error::Unavailable` | Linux | `Absent` | Apply the missing vault rules |
| `Locked`, `NoResult`, and `Prompt` | Linux | `NoAccess` | Offer retry and session password |
| `-25244` | macOS | `NoAccess` | Offer retry and session password |
| `-128`, `-25293`, `-25299`, `-25307`, and `-25308` | macOS | `Failed` | Offer retry and session password |
| Unknown failure | macOS and Linux | `Failed`, never `Absent` | Offer retry and session password |

`is_absent` accepts only the three `Absent` responses, by the error type.
On macOS, the Keychain is part of the system, so no failure means a missing vault.
`SystemVault` uses its own store, so `NoDefaultStore` does not happen on that path.
A locked Keychain returns `-25293` or `-128`, not `NoStorageAccess`, and the interface offers the same options.

On missing access or error, offer **Try again**, **Use password in this session**, and **Cancel**.
Ask for the password before the first use that needs it, including test and catalog read.
Start the prompt with session-only use; saving needs an explicit choice.
The trust confirmation shows destination, user, and TLS, with **Cancel** as initial focus.
The real tests confirm these criteria on Keychain and Secret Service in a container.
Repeat the Secret Service on a real Linux desktop before the release.

### Refused password

`ConnectError::password_refused` marks only the database refusal: `28P01` in PostgreSQL, `1045` and `1698` in MySQL.
An error message does not prove the refusal, and `28000` also covers a `pg_hba.conf` rule.
`ExecEvent::PasswordRefused` carries the pool number. An old pool does not speak about the current password.
Several sessions may fail with the same password, so only the first event counts.

| State | Behavior |
|---|---|
| First refusal | Open the prompt. The new password passes `test_connection` before the write |
| Second refusal | Suspend the definition and show the warning |
| During suspension | Catalog and columns do not open a session; each explicit action opens the prompt |
| Password accepted or connection edit | End the suspension. The pending action continues, because no SQL reached the database |

A network or TLS failure during the check shows the error and does not count as a refusal.
With sessions still open, the new password only enters after a disconnect.

## 10. Recovery flows

### File write

1. Write the temporary file in the same folder. For `config.json`, `trust.json`, and `credentials.json`, use an exclusive name and permission `0600` on Unix.
2. Sync the file to disk.
3. Compare the hash of the target file with the last known hash.
4. Rename the temporary file over the target.
5. On failure, remove the temporary file, keep the text, and show the alert.

### Unexpected shutdown

1. At startup, remove the old `.tmp` files.
2. The system releases the locks of the ended process.
3. The database ends the open sessions and transactions, according to its semantics.
4. The application does not try to recover transactions and runs no SQL.

The saving can lose up to 500 ms of typing.

### Password write failure

1. Keep the password in memory.
2. Report that the password was not saved.
3. Offer an explicit retry.

### Migration to the vault

1. Detect a global password with a vault available.
2. Ask for confirmation.
3. Write the password to the vault.
4. Read the password from the vault and compare.
5. Offer removal of the global password.
6. On any failure, keep the global password and report the incomplete migration.

### Attaching a script without connection

1. The user picks a connection.
2. If the scope changes, the interface shows the new location.
3. The user confirms.
4. Copy the `.sql` and the `.json` to the destination.
5. Verify both files.
6. Remove the originals.
7. Update `connectionId` and `connectionScope`.

The application runs no SQL in that flow.

### Project moved or copied

1. Compare the project root with the paths of `trust.json`.
2. If the path is new, ask for confirmation before reusing a credential.
3. Record the new path after the confirmation.

### Connection loss

1. Idle connection: remove from the pool, without a message.
2. Connection running: fail the statement and do not repeat the SQL.
3. Open transaction: mark the state as unknown.
4. Before the next execution in that console, require confirmation.
