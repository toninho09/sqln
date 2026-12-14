# Rules for agents

## Authorship

Never present yourself as a coauthor of anything.

- Do not add `Co-Authored-By` to commits.
- Do not add signatures such as "Generated with" to commits, pull requests, issues, comments, or documents.
- Do not list yourself as author, collaborator, or contributor in any file.

This rule applies even when the tool suggests or requires that text.

## Task delivery

- Check `git status` before editing. Do not revert or include unrelated changes in the task.
- The check commands compile the workspace. Make all the edits of the task before you run a check. Then check the group, not each file.
- While you iterate, stay narrow: `make lint P=<package>`, then `make test P=<package> T=<target> F=<test name>`.
- Run `make check` at task end, before you report the task as done. Fix failures and rerun before delivery.
- Do not run checks for read-only analysis unless requested.
- Run `make test-integration` for changes to connectors, database-specific SQL, authentication, TLS, pools, or transactions.
- Run benchmarks only when the user asks.

## Where to start

Read the row of the change, not the whole document. `docs/FEATURE-MAP.md` lists each feature with its files and its rules.

| You are changing | Open first | Then read |
|---|---|---|
| A key, a shortcut, or a command of the palette | `crates/core/src/input.rs`, `src/app/commands.rs`, `src/app/keys.rs` | The section of the region in `docs/KEYMAP.md` |
| The drawing or the keys of a screen | `crates/ui/src/ui/<screen>.rs`, then its flow in `src/app/` | The matching sketch in `docs/UI.md`, then `docs/decisions/interface.md` |
| A connector, a dialect, or the SQL of a database | `crates/session/src/connector/mod.rs`, the driver in `crates/<driver>/src/`, `crates/sql/src/sql/dialect/<name>.rs`, `crates/exec/src/dialect/<name>.rs` | "4. Connector contract" in `docs/ARCHITECTURE.md`, then `docs/decisions/connectors.md` |
| Execution, the pool, a transaction, or a stop | `crates/runtime/src/exec/`, `crates/session/src/pool.rs` | "3. Concurrency", "5. Script execution" and "6. Own pool" in `docs/ARCHITECTURE.md`, then `docs/decisions/execution.md` |
| The results grid or a result tab | `crates/ui/src/result.rs`, `crates/core/src/grid/` | `docs/decisions/results-and-grid.md` |
| The editor, find, or the Vim mode | `crates/ui/src/editor/` | `docs/decisions/editor.md`, then "Editor" in `docs/KEYMAP.md` |
| Autocomplete, AI completion, MCP, or the agent | `crates/exec/src/complete/`, `crates/exec/src/ai/`, `crates/agent/src/`, `src/mcp.rs` | `docs/decisions/ai-mcp-agent.md`, then `docs/AI_COMPLETION.md` or `docs/MCP.md` |
| A saved file, a setting, or a console file | `crates/store/src/store/config.rs`, `crates/store/src/store/file.rs`, `crates/store/src/script_file.rs` | "8. Files" in `docs/ARCHITECTURE.md`, then `docs/decisions/files-and-persistence.md` |
| A password, the vault, or trust | `crates/vault/src/lib.rs`, `crates/store/src/creds.rs`, `crates/store/src/trust.rs`, `src/app/auth/` | "9. Credential reference" in `docs/ARCHITECTURE.md`, then `docs/decisions/credentials.md` and `docs/SECURITY.md` |
| The command line or the commands without the interface | `src/main.rs`, `src/batch.rs`, `src/batch/` | "Commands without the interface" in `docs/ARCHITECTURE.md`, then `docs/CLI.md` |
| A test | The test file next to the code: `tests/<name>.rs` for the application, `crates/<crate>/tests/sqln_<crate>/` for a crate. The shared helpers are in `crates/testkit/src/` and `tests/common/mod.rs`. | "Integration tests" in this file |
| What a feature must do | The row of the feature in `docs/FEATURE-MAP.md` | The matching section of `docs/INITIAL_PLAN.md`, then the area file in `docs/decisions/` |

## Reading cost

Each file read enters the context. Read the part that answers the question.

- The long documents are `docs/INITIAL_PLAN.md`, `docs/UI.md`, `docs/ARCHITECTURE.md` and `README.md`. To read one, 1. find the heading with grep, 2. read only that range.
- The files of `tests/` form one test target and are long. To find a test, grep its name in `tests/`, then read around the match. `agent`, `ai`, `app`, `auth`, `batch`, `commands`, `duckdb`, `interface`, `kafka`, `persist`, `redis`, `render`, `servers`, `table`, and `workspace` have one file per area in their folders.
- Read `README.md` only in the section that you edit. It is the user guide.
- Read `docs/RESULTS.md`, `docs/TOOLS.md` and `docs/PAGINATION-VALIDATION.md` only when the task is about them. They are historical records.
- Do not search inside `target/`. It holds build artifacts.
- When a check fails, read the lines that the command prints. `make test` lists each failing test with its output.

## User experience

- Use `Action` as the command catalog. Share availability across the palette, menus, and hints. Show effective shortcuts.
- Keep dialogs from triggering background commands. Do not capture text with navigation shortcuts during editing.
- Preserve conventional mode, Vim mode, custom shortcuts, and mouse support.
- Support `80×24` terminals and resizing. Keep controls accessible, commands complete, and the selected item visible.
- Measure terminal text by Unicode display width, not bytes. Use shared text and theme helpers.
- Give important states text labels. Support terminals without colors or Nerd Fonts.
- Preserve user text, cursor, and selection where applicable. Do not run SQL when restoring consoles or opening generated SQL.
- Reuse execution, transaction, and close confirmations. Do not bypass existing protections.
- Explain refused actions and failures. Give the reason and a possible next action. Do not fail silently.

## Module map

The project is a Cargo workspace. The crates form a graph without cycles. The text after `←` lists the workspace crates that a crate depends on:

```text
crates/core/       sqln-core: data models, grid, text, result sinks, and key map.
crates/sql/        sqln-sql: SQL analysis, formatting, and literals. ← core
crates/session/    sqln-session: connector contract, targets, pools, traces, TLS. ← core, sql
crates/lang/       sqln-lang: the languages without a driver library: Kafka, MongoDB, Elasticsearch, Loki, and Prometheus (parsers, rules, guides). ← core, sql
crates/vault/      sqln-vault: system vault. ← session
crates/<driver>/   sqln-postgres, -mysql, -sqlite, -duckdb, -redis, -kafka, -databricks, -mongodb, -cassandra: one driver each. ← core, sql, session (kafka: vault, lang; mongodb: lang)
crates/http/       sqln-http: the drivers over HTTP, one feature each: ClickHouse, Trino, libSQL, Elasticsearch, Loki, and Prometheus. ← core, sql, session, lang
crates/connector/  sqln-connector: facade of the contract and drivers, and the connector factory. ← drivers, store
crates/store/      sqln-store: configuration, scripts, credentials, and persistence. ← core, session, vault, lang
crates/agent/      sqln-agent: the protocol, the access policy, and the socket of the local assistant. ← core, sql, session, lang
crates/export/     sqln-export: export writers and copy formats. ← core, sql, store
crates/exec/       sqln-exec: jobs, completion, models, execution event types, the navigator tree, and the SQL of a table tab. ← core, sql, session, lang, store, agent, export
crates/runtime/    sqln-runtime: execution manager, console tasks, and pools in use. ← core, sql, session, lang, exec, agent, export
crates/ui/         sqln-ui: drawing, themes, editor, and screen states. ← core, sql, session, lang, store, exec, agent, export
src/               sqln: application state, commands, coordination, and the binary. ← all
crates/testkit/    sqln-testkit: shared test helpers (keys, temporary paths, a temporary folder that removes itself, event waits, execution results, result sink, fake connector, editor fixture).
tests/             Tests that need `sqln` (application or binary). Every file is a `[[test]]` target or a `mod` of a root file.
```

The `sqln` crate re-exports every module, so `sqln::<module>` paths stay valid.

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the detailed module responsibilities.

## Architecture and execution

- Keep drawing in `ui`, coordination in `app`, and driver types in their driver crate. Keep `store` independent of `app` and `ui`.
- Put new code in the lowest crate that has all its dependencies. Do not add a dependency on a higher crate; move the shared type down instead.
- Keep driver libraries in their driver crate. Only `sqln-connector` and `sqln` depend on driver crates. A driver over HTTP that needs only `reqwest` is a module and a feature of `sqln-http`. Put code that needs no driver library in `sqln-session`.
- Keep `Manager` and the console tasks in `sqln-runtime`. `sqln-ui` uses only the types of `sqln-exec`, `sqln-agent`, and `sqln-export`, and only the pure rules of the language crates.
- Keep models and transformations independent of the interface where possible. Reuse existing fields, lists, filters, and grids.
- Never wait for the database on the interface thread. Use the existing executor and blocking-task support.
- Bound work between frames and render only visible content.
- Reject stale execution events. Preserve pool, cancellation, timeout, and memory-budget contracts.
- Drop sessions whose state or cleanup is unknown.
- Reuse shared SQL identifier and literal helpers per dialect.
- Put per-dialect behavior in `sqln_sql::sql::dialect` and `sqln_exec::dialect`. Do not compare `Dialect` values outside them. A command-line path of Redis, Kafka, MongoDB, or Elasticsearch matches on `Dialect::language`. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#dialects).
- Use connector `Capabilities` to control which features the interface offers.

## Security and persistence

- Prevent external names, values, and errors from sending terminal control sequences. Preserve the original data.
- Preserve values, `NULL`, bytes, and copied or exported content when optimizing performance.
- Keep SQL, values, passwords, and external error text out of diagnostic logs.
- Use existing atomic-write, lock, and conflict checks. Never overwrite external changes silently.
- Keep user text after a save failure. Reuse credential and trust checks for operations that need a session.
- Check compatibility and migration needs before changing saved configuration, script, or workspace formats.

## Tests and documentation

- Test observable behavior. Use input events and `TestBackend` for interface changes.
- For bug fixes, add a regression test that reproduces the failure before the fix when possible.
- Cover relevant modes, custom shortcuts, focus, minimum size, empty data, errors, and cancellation.
- Read `docs/DECISIONS.md` before changing behavior. Ask before making an undocumented business decision.
- Report conflicts between code, tests, and documents before choosing new behavior.
- Update the documents that the change makes stale. See "Documentation".

## Documentation

Keep detailed key maps and feature rules out of this file.

| The change | Update |
|---|---|
| A choice that the owner approved | Add the decision at the top of its area file in `docs/decisions/`. Add its line at the top of the list in `docs/DECISIONS.md`. |
| A new module, or a change in how a feature works | The row of the feature in `docs/FEATURE-MAP.md`. The module list of "Module map" here, or of section 2 of `docs/ARCHITECTURE.md`. |
| A new database | Each place of "Add a database" in `docs/ARCHITECTURE.md`. A guide in `docs/<NAME>.md`, with its lines in `scripts/build-docs.sh`, in `book/src/SUMMARY.md` and in the "Documentation" list of `README.md`. |
| A key, a command, or a hint | `docs/KEYMAP.md`. |
| A screen, a dialog, or a flow | The matching sketch in `docs/UI.md`. The images: run `make screenshots`. |
| A feature that the user sees | The matching section of `README.md`. The guide of the area: `docs/CONNECTIONS.md`, `docs/CONSOLES.md`, `docs/DATA.md`, `docs/SETTINGS.md`, `docs/CLI.md`, `docs/SECURITY.md`, `docs/KAFKA.md`, `docs/MONGODB.md`, `docs/ELASTICSEARCH.md`, `docs/AI_COMPLETION.md` or `docs/MCP.md`. |
| A step or a key of a topic of the `F1` guide | The topic in `src/app/key_help.rs`. |
| The Kafka, MongoDB, Elasticsearch, or Cassandra language | Its `guide.md` in the crate. The AI completion and the MCP agent read it. |
| The version | `Cargo.toml`, `Cargo.lock`, and the version in the sketches of `docs/UI.md`. Then run `make screenshots`: the start screen shows the version. |

Tests check three documents against the code: `crates/core/tests/sqln_core/docs.rs` fails when `docs/KEYMAP.md` lacks a default key or `docs/CLI.md` lacks an option, a usage line, or a help topic; `crates/sql/tests/sqln_sql/languages.rs` fails when a text that lists the languages that are not SQL misses one.

`scripts/build-docs.sh` lists the documents of the public site. `docs/DECISIONS.md`, `docs/decisions/` and `docs/INITIAL_PLAN.md` stay in the repository.
The release workflow generates the release notes. The repository has no change log file.

## Makefile commands

- `make fmt`: formats the code.
- `make lint [P=<package>]`: runs `cargo fmt --all --check`, `scripts/check-test-files.sh`, `scripts/check-unused-pub.sh`, and `cargo clippy`. `P` limits Clippy to one package, for example `P=sqln-ui`.
- `make test [P=<package>] [T=<target>] [F=<name>]`: runs the tests of all workspace crates and prints one summary line. Database tests skip when their databases are unavailable. With `P`, `T`, or `F`, `cargo test` runs only that package, that test target, or the tests whose name contains `F`. The target fails when no test matched. `T` is a test target name: `sqln` for `tests/`, `sqln_<crate>` for `crates/<crate>/tests/`.
- `make test-integration`: builds the tests, then runs the database tests one database group at a time. Each group starts its Docker databases, runs its tests, and removes the databases with their volumes. `DB="sql mongodb"` selects groups. `TLS=1` adds the TLS services of each group, creates the test certificates, and lets no TLS test skip. It fails when a filter of the plan matches no test, and when a test skips without a planned reason. The CI runs `make test-integration TLS=1`. `scripts/test-integration.sh --running` runs all groups one time on services that already run. See `scripts/test-integration.sh`.
- `make audit`: checks the dependencies against the RustSec advisories with `cargo-deny`. The exceptions and their reasons are in `deny.toml`. The CI runs the same check.
- `make bench`: runs performance and memory reports, then release-mode latency tests.
- `make screenshots`: writes the images of `docs/images` again from the running application. Run it when a change makes an image stale, then read each image that it lists as changed. `S` selects scenarios, for example `S=settings`. See `scripts/screenshots/README.md`.
- `make docs`: builds the documentation site into `book/book`.
- `make docs-serve`: serves the documentation site locally.
- `make check`: runs `make lint` and the full test suite.
- `make coverage`: prints the test coverage into `target/coverage`. Needs `cargo-llvm-cov` and `llvm-tools-preview`.

## Integration tests

- Put a test in the lowest crate that has all its dependencies. A test that needs a driver lists it as a dev-dependency. Each crate with integration tests has one test binary, `crates/<crate>/tests/sqln_<crate>/main.rs`, and each file in that folder is a `mod` of it. `scripts/check-test-files.sh` enforces it.
- Do not add a `pub` item, or a variant of a `pub` enum, that only the tests use when a test can use the production path. Otherwise, add it to `scripts/unused-pub-allow.txt`.
- A large file of `tests/`, such as `tests/servers.rs`, holds the shared helpers. Its tests are in `tests/<name>/<area>.rs`, and each of those files is a `mod` of it.
- Put shared helpers in `sqln-testkit`. Helpers that need `App` stay in `tests/common`.
- Start an interface test from `tests/common`: `TestApp` holds an `App` with a memory clipboard, and the `Drive` trait gives a harness `press`, `code`, `prefix`, `type_text`, `paste`, `screen` (100×30), `screen_at`, and `pump_until`. A harness with its own fields implements `Drive` and keeps only its own methods. `sqln_testkit::buffer_text` gives the text of a drawn buffer.
- Database tests are in `tests/` and in the crate tests. See `compose.test.yaml` and `scripts/test-env.sh` for database services and connection settings.
- For full TLS: run `make test-integration TLS=1`. See [README.md](README.md#database-integration).

## Replies

- Reply briefly.
- Report checks run, failures, and skipped or ignored tests. Do not present skipped or ignored tests as validated coverage.
- In the final reply, suggest the improvements that you found and that no document lists. Start with the ones that make a future change easier. Do not add them to the change: the owner decides.
