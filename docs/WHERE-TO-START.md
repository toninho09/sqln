# Where to start

Read this file for a task that no skill of `.agents/skills/` covers; a task with a skill skips it. To find a feature, run `scripts/doc-section.sh docs/FEATURE-MAP.md '## Map'` (the list of features), then `scripts/doc-section.sh docs/FEATURE-MAP.md '<N>. <feature>'`: the "Files:" line of the section lists the main files. Do not read the whole file: it is above 20 KB. For an area, open the files of its row below.

| You are changing | Open first | Then read |
|---|---|---|
| A fix in a connector or its SQL | `crates/<driver>/src/`, `crates/sql/src/sql/dialect/<name>.rs`, `crates/exec/src/dialect/<name>.rs` | `docs/architecture/04-connector-contract.md`, then `docs/decisions/connectors.md` |
| Execution, the pool, a transaction, or a stop | `crates/runtime/src/exec/`, `crates/session/src/pool.rs`, `crates/<driver>/src/` (the cancel and the reset of each database) | `docs/architecture/03-concurrency.md`, `docs/architecture/05-script-execution.md`, `docs/architecture/06-own-pool.md`, then `docs/decisions/execution.md` |
| The chart view or the chart panel | `crates/ui/src/chart_view.rs`, `crates/ui/src/chart_panel.rs`, `crates/ui/src/ui/chart.rs`, `crates/core/src/chart/`, `src/app/chart.rs` | `scripts/decisions-for.sh chart`, then the sections it lists |
| The results grid or a result tab | `crates/ui/src/result.rs`, `crates/core/src/grid/` | `docs/decisions/results-and-grid.md` |
| The editor, find, or Vim mode | `crates/ui/src/editor/` | `docs/decisions/editor.md`, then "Editor" in `docs/KEYMAP.md` |
| Autocomplete, AI, MCP, or the agent | `crates/exec/src/complete/`, `crates/exec/src/ai/`, `crates/agent/src/`, `src/mcp.rs` | `docs/decisions/ai-mcp-agent.md`, then `docs/AI_COMPLETION.md` or `docs/MCP.md` |
| A saved file or a console file | `crates/store/src/store/config.rs`, `crates/store/src/store/file.rs`, `crates/store/src/script_file.rs` | `docs/architecture/08-files.md`, then `docs/decisions/files-and-persistence.md` |
| A password, the vault, or trust | `crates/vault/src/lib.rs`, `crates/store/src/creds.rs`, `crates/store/src/trust.rs`, `src/app/auth/` | `docs/architecture/09-credential-reference.md`, then `docs/decisions/credentials.md`, `docs/SECURITY.md` |
| A test | `tests/<name>.rs` or `tests/<name>/<area>.rs` (helpers in `tests/<name>.rs`), or `crates/<crate>/tests/sqln_<crate>/`; helpers in `crates/testkit/src/`, `tests/common/mod.rs` | Skill `deliver` (`references/tests.md`) |
| What a feature must do | Its section in `docs/FEATURE-MAP.md` | Its section in `docs/plan/` (index `docs/INITIAL_PLAN.md`), then its area in `docs/decisions/` |
