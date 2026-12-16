# Agent reference

The details that `AGENTS.md` points to. Read one section at a time:
`scripts/doc-section.sh docs/AGENT-REFERENCE.md '<heading>'`.

## Rules in detail

### Architecture and execution

The crate of each module and its dependencies: "Module map" below.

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
- Put per-dialect behavior in `sqln_sql::sql::dialect` and `sqln_exec::dialect`. Do not compare `Dialect` values outside them. A command-line path of Redis, Kafka, MongoDB, or Elasticsearch matches on `Dialect::language`. See "Dialects" in `docs/ARCHITECTURE.md`.
- Use connector `Capabilities` to control which features the interface offers.

### User experience

- Use `Action` as the command catalog. Share availability across the palette, menus, and hints. Show effective shortcuts.
- Keep dialogs from triggering background commands. Do not capture text with navigation shortcuts during editing.
- Preserve conventional mode, Vim mode, custom shortcuts, and mouse support.
- Support `80×24` terminals and resizing. Keep controls accessible, commands complete, and the selected item visible.
- Measure terminal text by Unicode display width, not bytes. Use shared text and theme helpers.
- Give important states text labels. Support terminals without colors or Nerd Fonts.
- Preserve user text, cursor, and selection where applicable. Do not run SQL when restoring consoles or opening generated SQL.
- Reuse execution, transaction, and close confirmations. Do not bypass existing protections.
- Explain refused actions and failures with the reason and a possible next action. Do not fail silently.

### Security and persistence

- Prevent external names, values, and errors from sending terminal control sequences. Preserve the original data.
- Preserve values, `NULL`, bytes, and copied or exported content when optimizing performance.
- Keep SQL, values, passwords, and external error text out of diagnostic logs.
- Use existing atomic-write, lock, and conflict checks. Never overwrite external changes silently.
- Keep user text after a save failure. Reuse credential and trust checks for operations that need a session.
- Check compatibility and migration needs before changing saved configuration, script, or workspace formats.

### Tests

- Test observable behavior. Use input events and `TestBackend` for interface changes.
- For bug fixes, add a regression test that reproduces the failure before the fix when possible.
- Cover relevant modes, custom shortcuts, focus, minimum size, empty data, errors, and cancellation.
- Put a test in the lowest crate that has its dependencies. Do not add a `pub` item only for tests when the production path works; otherwise list it in `scripts/unused-pub-allow.txt`.

### Decision records

- A new decision goes at the top of its area file in `docs/decisions/`. When the area file passes 40 KB, move its oldest decisions to the top of `<area>-2.md` (and so on), keep the line that lists the parts at the top of each file, fix the links that `scripts/check-doc-links.sh` reports, and run `scripts/decisions-index.sh`. When it replaces part of an older decision, add a line "Partly replaced by" under the older heading, with a link to the newer heading. When it replaces an older decision completely, move the older section to `docs/decisions/archive/<area>.md`, newest first, and link it from the newer decision. Never delete a decision.

## Documentation

Keep detailed key maps and feature rules out of `AGENTS.md`.

| The change | Update |
|---|---|
| A choice that the owner approved | Add the decision at the top of its area file in `docs/decisions/`. Run `scripts/decisions-index.sh` to rewrite the table "All decisions" in `docs/DECISIONS.md`. |
| A new module, or a change in how a feature works | The row of the feature in `docs/FEATURE-MAP.md`, with paths from the repository root; `scripts/check-doc-paths.sh` fails on a path that does not exist. The module list of `docs/architecture/02-crates-and-modules.md` and its parts, and the crate list of "Module map" below. |
| A new database | Each place of "Add a database" in `docs/architecture/04-connector-contract-2.md`. A guide in `docs/<NAME>.md`, with its lines in `scripts/build-docs.sh`, in `book/src/SUMMARY.md` and in the "Documentation" list of `README.md`. |
| A key, a command, or a hint | `docs/KEYMAP.md`. |
| A screen, a dialog, or a flow | The matching sketch in `docs/ui/`; a new section also gets its row in the index `docs/UI.md`. The images: run `make screenshots`. |
| A feature that the user sees | The matching section of `README.md`. The guide of the area: `docs/CONNECTIONS.md`, `docs/CONSOLES.md`, `docs/DATA.md`, `docs/SETTINGS.md`, `docs/CLI.md`, `docs/SECURITY.md`, `docs/KAFKA.md`, `docs/MONGODB.md`, `docs/ELASTICSEARCH.md`, `docs/AI_COMPLETION.md` or `docs/MCP.md`. |
| A step or a key of a topic of the `F1` guide | The topic in `src/app/key_help.rs`. |
| The Kafka, MongoDB, Elasticsearch, or Cassandra language | Its `guide.md` in the crate. The AI completion and the MCP agent read it. |
| The version | `Cargo.toml`, `Cargo.lock`, and the version in the sketches of `docs/ui/`. Then run `make screenshots`: the start screen shows the version. |
| The rules or the routing for agents | `AGENTS.md`, and this file for the details. |

Tests check three documents against the code: `crates/core/tests/sqln_core/docs.rs` fails when `docs/KEYMAP.md` lacks a default key or `docs/CLI.md` lacks an option, a usage line, or a help topic; `crates/sql/tests/sqln_sql/languages.rs` fails when a text that lists the languages that are not SQL misses one.

`scripts/build-docs.sh` lists the documents of the public site. `AGENTS.md`, this file, `docs/DECISIONS.md`, `docs/decisions/`, `docs/INITIAL_PLAN.md` and `docs/plan/` stay in the repository.
The release workflow generates the release notes. The repository has no change log file.

## Makefile commands

- `make fmt`: formats the code.
- `make lint [P=<package>]`: runs `cargo fmt --all --check`, `scripts/check-test-files.sh`, `scripts/check-doc-paths.sh`, `scripts/check-doc-links.sh`, `scripts/decisions-index.sh --check`, `scripts/check-unused-pub.sh`, and `cargo clippy`. `scripts/check-doc-paths.sh` fails when `AGENTS.md`, a document of `docs/`, or a section of `docs/architecture/`, `docs/ui/`, or `docs/plan/` names a path of `src/`, `crates/`, `tests/`, `benches/`, `scripts/`, or `docs/` that does not exist. `P` limits Clippy to one package, for example `P=sqln-ui`.
- `make test [P=<package>] [T=<target>] [F=<name>]`: runs the tests of all workspace crates and prints one summary line. Database tests skip when their databases are unavailable. With `P`, `T`, or `F`, `cargo test` runs only that package, that test target, or the tests whose name contains `F`. The target fails when no test matched. `T` is a test target name: `sqln` for `tests/`, `sqln_<crate>` for `crates/<crate>/tests/`.
- `make test-changed [BASE=<ref>]`: runs the suite of `make test` for the packages that differ from `HEAD` (or from `BASE`, such as `main`) and the workspace packages that depend on them, from `scripts/changed-packages.sh`. A change of `Cargo.toml` or `Cargo.lock` runs the workspace; a change of documents or scripts only prints "no package changed". `make check` still runs everything before delivery.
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
- A large file of `tests/`, such as `tests/servers.rs`, holds the shared helpers. Its tests are in `tests/<name>/<area>.rs`, and each of those files is a `mod` of it. `agent`, `ai`, `app`, `auth`, `batch`, `commands`, `duckdb`, `interface`, `kafka`, `persist`, `redis`, `render`, `servers`, `table`, and `workspace` have one file per area in their folders.
- Put shared helpers in `sqln-testkit` (keys, temporary paths, a temporary folder that removes itself, event waits, execution results, result sink, fake connector, editor fixture). Helpers that need `App` stay in `tests/common`.
- Start an interface test from `tests/common`: `TestApp` holds an `App` with a memory clipboard, and the `Drive` trait gives a harness `press`, `code`, `prefix`, `type_text`, `paste`, `screen` (100×30), `screen_at`, and `pump_until`. A harness with its own fields implements `Drive` and keeps only its own methods. `sqln_testkit::buffer_text` gives the text of a drawn buffer.
- Database tests are in `tests/` and in the crate tests. See `compose.test.yaml` and `scripts/test-env.sh` for database services and connection settings.
- For full TLS: run `make test-integration TLS=1`. See [README.md](../README.md#database-integration).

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
crates/testkit/    sqln-testkit: shared test helpers.
tests/             Tests that need `sqln` (application or binary). Every file is a `[[test]]` target or a `mod` of a root file.
```

The `sqln` crate re-exports every module, so `sqln::<module>` paths stay valid.
[Crates and modules](architecture/02-crates-and-modules.md) of the architecture gives the detailed module responsibilities.
