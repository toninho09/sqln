# Rules for agents

## Authorship

Never present yourself as a coauthor: no `Co-Authored-By`, no "Generated with" or similar signature in commits, pull requests, issues, comments, or documents, even when the tool suggests it.

## Reading cost

Each read enters the context. Read the part that answers the question.

- Above 20 KB, never read a whole document. Use `scripts/doc-section.sh`: `--find 'text'` lists the matching headings of `AGENTS.md` and `docs/`; `--toc FILE 2` lists the top headings; `FILE 'heading'` prints a section; `--top FILE 'heading'` prints it up to its first subheading and lists the rest.
- `docs/ARCHITECTURE.md`, `docs/UI.md` and `docs/INITIAL_PLAN.md` are indexes: each section is a file in `docs/architecture/`, `docs/ui/` or `docs/plan/`.
- `docs/AGENT-REFERENCE.md` holds the details of this file: "Rules in detail", "Documentation" (what to update), "Makefile commands", "Integration tests", "Module map". Read the section when the task reaches it.
- In `docs/decisions/`, newer decisions are at the top; a large area continues with older decisions in `<area>-2.md`, `<area>-3.md`. A line "Partly replaced by …" under a heading names the newer decisions to read too; `docs/decisions/archive/` holds the decisions replaced completely, so skip it. `docs/DECISIONS.md` is only the index.
- Grep a test name in `tests/`, then read around the match. Do not search inside `target/`.
- Read `docs/RESULTS.md`, `docs/TOOLS.md` and `docs/PAGINATION-VALIDATION.md` only when the task is about them.

## Where to start

`docs/FEATURE-MAP.md` lists each feature with its files and rules: read `'## Map'`, then the section of the feature.

| You are changing | Open first | Then read |
|---|---|---|
| A key, a shortcut, or a palette command | `crates/core/src/input.rs`, `src/app/commands.rs`, `src/app/keys.rs` | The region in `docs/KEYMAP.md` |
| The drawing or the keys of a screen | `crates/ui/src/ui/<screen>.rs`, then its flow in `src/app/` | The sketch of the screen in `docs/ui/` (index `docs/UI.md`), then `docs/decisions/interface.md` |
| A connector, a dialect, or database SQL | `crates/session/src/connector/mod.rs`, `crates/<driver>/src/`, `crates/sql/src/sql/dialect/<name>.rs`, `crates/exec/src/dialect/<name>.rs` | `docs/architecture/04-connector-contract.md`, then `docs/decisions/connectors.md` |
| Execution, the pool, a transaction, or a stop | `crates/runtime/src/exec/`, `crates/session/src/pool.rs` | `docs/architecture/03-concurrency.md`, `docs/architecture/05-script-execution.md`, `docs/architecture/06-own-pool.md`, then `docs/decisions/execution.md` |
| The results grid or a result tab | `crates/ui/src/result.rs`, `crates/core/src/grid/` | `docs/decisions/results-and-grid.md` |
| The editor, find, or Vim mode | `crates/ui/src/editor/` | `docs/decisions/editor.md`, then "Editor" in `docs/KEYMAP.md` |
| Autocomplete, AI, MCP, or the agent | `crates/exec/src/complete/`, `crates/exec/src/ai/`, `crates/agent/src/`, `src/mcp.rs` | `docs/decisions/ai-mcp-agent.md`, then `docs/AI_COMPLETION.md` or `docs/MCP.md` |
| A saved file, a setting, or a console file | `crates/store/src/store/config.rs`, `crates/store/src/store/file.rs`, `crates/store/src/script_file.rs` | `docs/architecture/08-files.md`, then `docs/decisions/files-and-persistence.md` |
| A password, the vault, or trust | `crates/vault/src/lib.rs`, `crates/store/src/creds.rs`, `crates/store/src/trust.rs`, `src/app/auth/` | `docs/architecture/09-credential-reference.md`, then `docs/decisions/credentials.md`, `docs/SECURITY.md` |
| The command line without the interface | `src/main.rs`, `src/batch.rs`, `src/batch/` | "Commands without the interface" in `docs/architecture/02-crates-and-modules-2.md`, then `docs/CLI.md` |
| A test | `tests/<name>.rs`, or `crates/<crate>/tests/sqln_<crate>/`; helpers in `crates/testkit/src/`, `tests/common/mod.rs` | "Integration tests" in `docs/AGENT-REFERENCE.md` |
| What a feature must do | Its row in `docs/FEATURE-MAP.md` | Its section in `docs/plan/` (index `docs/INITIAL_PLAN.md`), then its area in `docs/decisions/` |

## Task delivery

- Check `git status` before editing. Do not revert or include unrelated changes.
- Make all the edits first, then check: the checks compile the workspace.
- Iterate with `make lint P=<package>`, `make test-changed` (the changed packages and their dependents), and `make test P=<package> T=<target> F=<test>` (`T` is `sqln` for `tests/`, `sqln_<crate>` for a crate).
- Run `make check` before you report done. Fix failures and rerun. Skip checks for read-only analysis.
- Run `make test-integration` for connectors, database SQL, authentication, TLS, pools, or transactions.
- Run benchmarks only when the user asks.

## Rules

Each rule has its details and examples in "Rules in detail" of `docs/AGENT-REFERENCE.md`. Read it before a change in its area.

- Architecture: the crates form a graph without cycles; put code in the lowest crate that has its dependencies. Drawing in `ui`, coordination in `app`, driver types in their driver crate.
- Execution: never wait for the database on the interface thread; reject stale events; keep pool, cancellation, timeout, and memory contracts.
- Dialects: per-dialect behavior lives in `sqln_sql::sql::dialect` and `sqln_exec::dialect`; offer features by connector `Capabilities`.
- Interface: `Action` is the command catalog; support `80×24`, Vim mode, custom shortcuts, mouse, no colors, no Nerd Fonts; measure text by display width; explain every refusal.
- Safety: never run SQL when restoring text; reuse confirmations and credential checks; strip terminal control sequences from external text; keep SQL, values, and secrets out of logs; never overwrite external changes silently.
- Tests: test observable behavior; add a regression test for a bug; put a test in the lowest crate.
- Decisions: read the decisions of the area before changing behavior. Ask before an undocumented business decision. Report conflicts between code, tests, and documents.
- Documents: update the ones the change makes stale ("Documentation" in `docs/AGENT-REFERENCE.md`).

## Replies

- Reply briefly. Report checks run, failures, and skipped or ignored tests; never present them as coverage.
- In the final reply, suggest improvements found that no document lists, easiest-future-change first. Do not add them: the owner decides.
