# 2. Crates and modules (part 2)

## Commands without the interface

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

## Local assistant operations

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
No assistant authorization, remembered access, or direct-edit setting enters saved files. See [MCP](../MCP.md) for the complete contract.

## Inline review

AI responses and agent proposals use the review in the editor. `editor/review` holds the model: one diff review of line changes (hunks), and a list of ghosts, each an insertion at its anchor. `editor/review/diff.rs` builds the hunks, and `editor/review/ghost.rs` holds the ghosts. It builds the rows of the view, applies an accepted change through the revision-checked edit path, and moves the later changes. A ghost stays until the user decides: an edit on another line moves the anchor, an edit of the anchor line closes only that ghost, and an undo takes them all. Several answers wait at once, bounded by a setting; their requests run in parallel and each shows an animated mark at its anchor. `ui/review` draws the rows, the gutter marks, the buttons of each ghost and of each pending change, and the bar of a diff. `app/review` routes the `Review` key region, the mouse, and paste, and reports each decision to its origin; the decide keys act on the line of the cursor. The editor is read only during a diff review, which ends the AI requests of its console. Diffs are built off the interface thread.

## AI SQL completion

The HTTP client uses `reqwest` 0.13 with the `ring` TLS provider.
It uses only system certificate roots through the shared `connector::tls::system_roots` cache.
It does not use the default platform verifier or additional bundled roots.

AI completion is separate from MCP. `app/ai` captures the editor interval and revisions, checks destination consent, and coordinates the request. The suggestion list holds two AI rows: the plain row starts a request at once, and the request row opens a one-line modal whose text travels as `request` in the body. `editor/ai` exposes immutable targets and applies a proposal through the existing single-undo edit path. Local `complete` suggestions remain independent of providers.

`exec/ai` reads complete structural metadata through the credential gate and an independent pool lease. A Kafka snapshot holds the topics and groups of the catalog, and the field paths of the recent focus topics only. `ai::instruction` writes the system message: the common rules, then the language of the dialect, which is the guide of `lang/src/kafka/guide.md` for Kafka, of `sqln_lang::mongodb::GUIDE` (`crates/lang/src/mongodb/guide.md`) for MongoDB, of `sqln_lang::elasticsearch::GUIDE` (`crates/lang/src/elasticsearch/guide.md`) for Elasticsearch, and of `sqln_sql::sql::cql::GUIDE` (`crates/sql/src/sql/cql/guide.md`) for Cassandra. `ai::focus_topic` finds the topic of the statement at the cursor through `complete::statement_topic`. Snapshots count against the shared budget and follow catalog refresh generations. Unknown session states close their leases. `ai` serializes OpenAI-compatible chat requests, reduces oversized context deterministically, and bounds HTTP responses. Credential files are read again for each request. Vault keys use a separate `sqln-ai` service. Calls, preparation, and diff construction stay off the interface thread.

`ui/ai` renders the request dialog, the waiting states, and scoped settings. A response shows ghost text at the cursor of its console, through the [inline review](#inline-review) model. A review changes the buffer only when the user accepts a change, with checked revisions and no execution. Pending responses never take another dialog's focus.

`preferences.aiCompletion` is optional. Enabled inherits independently; the provider block inherits as a unit. The global private `ai-trust.json` records consent, under its own lock. No SQL, metadata snapshots, responses, or key content enter those files. Scripts and workspace formats do not change. See [AI completion](../AI_COMPLETION.md) for the contract and limits.

## Local syntax diagnostics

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
See [local syntax warnings](../ui/02-console-view-2.md#local-sql-syntax-warnings) for coverage and limits.

## Files and saving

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

## Credential preparation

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

