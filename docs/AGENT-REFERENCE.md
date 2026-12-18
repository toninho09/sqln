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
- The rules of dialects and `Capabilities`: skill `dialect-feature`.

### User experience

The interface rules: `.agents/skills/add-screen/references/interface.md`.

### Security and persistence

- Prevent external names, values, and errors from sending terminal control sequences. Preserve the original data.
- Preserve values, `NULL`, bytes, and copied or exported content when optimizing performance.
- Keep SQL, values, passwords, and external error text out of diagnostic logs.
- Use existing atomic-write, lock, and conflict checks. Never overwrite external changes silently.
- Keep user text after a save failure. Reuse credential and trust checks for operations that need a session.
- Check compatibility and migration needs before changing saved configuration, script, or workspace formats.

### Tests

The test rules: `.agents/skills/deliver/references/tests.md`.

### Decision records

How to record a decision: skill `write-decision` (`.agents/skills/write-decision/SKILL.md`).

## Documentation

The documents to update for each change: `.agents/skills/deliver/references/documents.md` (skill `deliver`).

## Makefile commands

All targets of the `Makefile`: `.agents/skills/deliver/references/make.md` (skill `deliver`).

## Integration tests

Where to put a test, the test binaries, and the shared helpers: `.agents/skills/deliver/references/tests.md` (skill `deliver`).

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
