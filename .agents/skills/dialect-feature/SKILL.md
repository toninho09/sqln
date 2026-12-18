---
name: dialect-feature
description: Use when a sqln behavior must differ by database or language (SQL rules, completion words, catalog SQL, explorer rules, a feature that some connectors do not have), or when you offer a feature only to some connectors.
---

# Add a behavior that differs by database

Never compare `Dialect` values outside the dialect modules. Put the difference in one of these three places.

| The difference is | Put it in | Chooser |
|---|---|---|
| Text rules: comments, quotes, literals, parameter markers, read or secret commands | `SqlDialect` / `Syntax` in `crates/sql/src/sql/dialect/<name>.rs`, or in `crates/lang/src/<language>/dialect.rs` for MongoDB, Elasticsearch, Loki, Prometheus | `Dialect::sql()` |
| Completion words, catalog SQL, plan, time range, explorer rules, import, AI language | `Features` in `crates/exec/src/dialect/<name>.rs` | `features(dialect)` in `crates/exec/src/dialect/mod.rs` |
| The connector can or cannot do it (transactions, data edit, parameters, filters) | `Capabilities` in `crates/session/src/connector/mod.rs`, set by each connector | `connection.capabilities.<field>` |

## Exemplars

- `Features` method: `Features::prefix_folders` in `crates/exec/src/dialect/mod.rs` has a default `None`. `crates/exec/src/dialect/prometheus.rs` and `crates/exec/src/dialect/kafka.rs` give a value. `crates/exec/src/navigator/row.rs` reads it with `features(dialect).prefix_folders()`.
- Capability: `src/app/data_edit/mod.rs` checks `connection.capabilities.data_edit && connection.capabilities.transactions` before it offers the edit.

## Steps

1. Choose the place with the table above.
2. Add the trait method. Give a default only when most dialects share the value. Otherwise add no default, so the compiler lists each dialect file.
3. Implement it in each dialect file that differs.
4. Read it at the one call site with `features(dialect)`, `Dialect::sql()`, or the capability. A command-line language path matches on `Dialect::language` or `Dialect::is_command_line`.
5. When the feature is not available, hide it or refuse it with a reason from `crates/core/src/text/`.
6. Quote identifiers and literals with the shared helpers of the dialect, never by hand. The deep rules: "Dialects" in `docs/architecture/04-connector-contract-2.md`.

## Tests

- `crates/exec/tests/sqln_exec/<dialect>.rs`: assert the value for the dialect that has it and for one that does not. Exemplar: the `prefix_folders` asserts in `crates/exec/tests/sqln_exec/prometheus.rs`.
- SQL rules: `crates/sql/tests/sqln_sql/`. Language rules: `crates/lang/tests/sqln_lang/`.
- A test that reads language rules without an `App` calls `sqln_testkit::install_languages` first.

## Documents

- The guide of each database that gets the feature (`docs/<NAME>.md`), and its limits section when a database does not get it.
- `docs/architecture/04-connector-contract-2.md` section "Dialects" when you add a trait or a new kind of rule.

## Decisions

`scripts/doc-section.sh --find '<feature word>' docs/decisions`, then read only the matching heading of `docs/decisions/connectors.md` or of the database area.

Read nothing more unless a step fails or the code does not match the step. Then use skill `deliver` for checks.
