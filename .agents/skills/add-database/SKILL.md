---
name: add-database
description: Use when you add a new database, engine, or driver to sqln (a new Engine, Dialect, and connector), over HTTP or with its own driver crate.
---

# Add a database

The checklist of the code is "Add a database" in `docs/architecture/04-connector-contract-2.md`. Read only that section:

```sh
scripts/doc-section.sh docs/architecture/04-connector-contract-2.md 'Add a database'
```

## Exemplar

Copy the Loki driver, the latest driver over HTTP:

- Driver: `crates/http/src/loki.rs` and `crates/http/src/loki/` (a module and a feature of `sqln-http`).
- Language without a driver library: `crates/lang/src/loki.rs` and `crates/lang/src/loki/`, with its `SqlDialect` in `crates/lang/src/loki/dialect.rs`. A SQL dialect goes in `crates/sql/src/sql/dialect/` instead.
- Features: `crates/exec/src/dialect/loki.rs`.
- Tests: `crates/http/tests/sqln_http/loki.rs` and `crates/http/tests/sqln_http/loki/`.
- Guide: `docs/LOKI.md`.

A driver with its own library gets its own crate `crates/<driver>/`. Copy the layout of `crates/postgres/src/postgres/` (`connect.rs`, `error.rs`, `cells.rs`, `session.rs`).

## Steps

1. Do the 8 steps of the checklist above, in order. After step 3 (the `Dialect` variant), let the compiler list each `match` to fill.
2. Set the `Capabilities` of the connector. The interface offers a feature only when its capability is true (skill `dialect-feature`).
3. Give each new text in `crates/core/src/text/` (skill `add-text`).

## Tests

- The driver tests go in the driver crate. Each test that needs the server skips when the server is not available.
- Add `sqln_testkit::stop::refuse_stopped` for the stop of a run.
- Run `make test-integration DB="<group>"`, then `make test-integration DB="<group>" TLS=1` for a TLS service.

## Documents

- A guide `docs/<NAME>.md`. Copy the sections of `docs/LOKI.md` (setup and sign-in, query examples, explorer, limits, troubleshooting).
- Its line in `scripts/build-docs.sh`, in `book/src/SUMMARY.md`, and in the "Documentation" list of `README.md`.
- The feature list of `README.md` (the Cargo features and the line of the database).
- `docs/FEATURE-MAP.md` section "5. Database connectors"; the crate list in "Module map" of `docs/AGENT-REFERENCE.md` for a new crate.
- A language guide `guide.md` in the crate when the language is not SQL (the AI completion and the MCP agent read it).
- `crates/sql/tests/sqln_sql/languages.rs` fails when a text that lists the languages that are not SQL misses the new one.
- The connection form images: skill `update-screenshots`.

## Decisions

Read `scripts/doc-section.sh --toc docs/decisions/connectors.md 2` and only the headings of the database type you copy.

Read nothing more unless a step fails or the code does not match the step. Then use skill `deliver` for checks.
