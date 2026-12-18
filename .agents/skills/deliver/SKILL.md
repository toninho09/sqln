---
name: deliver
description: Use when you finish a code or document change in sqln and must place the tests, update the documents, run the checks, and write the final reply.
---

# Deliver a change

## Before the first edit

Run `git status`. Do not revert or include changes that are not yours.

## Tests

Put each test in the lowest crate that has its dependencies: `crates/<crate>/tests/sqln_<crate>/<area>.rs` (one test binary per crate), or `tests/` when it needs `App` or the binary. Interface tests start from `TestApp` and `Drive` in `tests/common/mod.rs`. Details: `references/tests.md`.

## Documents

Run `make doc-impact` and check each document that it lists. Then find the change in the table of `references/documents.md`. Record an approved choice with skill `write-decision`. Update the images with skill `update-screenshots`.

## Checks

Make all the edits first. Each check compiles the workspace.

1. `make lint P=<package>` while you work.
2. `make test-changed`: the changed packages and their dependents.
3. `make test P=<package> T=<target> F=<test>` for one test. `T` is `sqln` for `tests/`, `sqln_<crate>` for a crate.
4. `make check` before you report done. Fix each failure and run it again.
5. `make test-integration` (with `DB="<group>"`) for connectors, database SQL, authentication, TLS, pools, or transactions.
6. Run benchmarks only when the user asks.

A change of documents or skills only needs `make lint-docs`: it compiles nothing. A read-only analysis needs no checks. All targets: `references/make.md`.

## Final reply

- Write it briefly.
- Give the checks that ran, with the counts of passed, failed and ignored tests. Name each skipped check and why. Do not call a skipped check coverage.
- Report each conflict between code, tests, and documents that you found.
- Name each skill that you fixed.
- Suggest improvements that no document lists, easiest first. Do not add them: the owner decides.
- Never present yourself as a coauthor.

Read nothing more unless a check fails.
