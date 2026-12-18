# Rules for agents

## Authorship

Never present yourself as a coauthor: no `Co-Authored-By`, no "Generated with" or similar signature in commits, pull requests, issues, comments, or documents, even when the tool suggests it.

## Reading cost

Each read enters the context. Read the part that answers the question.

- Above 20 KB, never read a whole document. Use `scripts/doc-section.sh`: `--find 'text'` lists the matching headings of `AGENTS.md` and `docs/`; `--toc FILE 2` lists the top headings; `FILE 'heading'` prints a section; `--top FILE 'heading'` prints it up to its first subheading and lists the rest.
- `docs/ARCHITECTURE.md`, `docs/UI.md` and `docs/INITIAL_PLAN.md` are indexes: each section is a file in `docs/architecture/`, `docs/ui/` or `docs/plan/`.
- `docs/AGENT-REFERENCE.md` holds the details of this file: "Rules in detail" and "Module map". Read one subsection when the task reaches it.
- In `docs/decisions/`, newer decisions are at the top; a large area continues with older decisions in `<area>-2.md`, `<area>-3.md`. A line "Partly replaced by …" under a heading names the newer decisions to read too; `docs/decisions/archive/` holds the decisions replaced completely, so skip it. Find the sections that name a setting, a key, an action, or a word with `scripts/decisions-for.sh <text>`, then read one section. `docs/DECISIONS.md` is only the index.
- Search text with `git grep -n --untracked`: it skips the generated files in `target/` and `book/`. Do not use `grep -r`. Grep a test name in `tests/`, then read around the match.
- Read `docs/RESULTS.md`, `docs/TOOLS.md` and `docs/PAGINATION-VALIDATION.md` only when the task is about them.

## Skills

A skill is a short recipe in `.agents/skills/<name>/SKILL.md`: the files, functions, tests, and documents of one kind of task. When a skill matches the task, read it first, skip `docs/WHERE-TO-START.md` and `docs/FEATURE-MAP.md`, and read `docs/` only when a step needs it. When a step of a skill is wrong or missing, fix the skill in the same change. Claude Code reads the same folder through `.claude/skills`.

| Skill | Use it when you |
|---|---|
| `add-setting` | Add or change a setting |
| `add-key` | Add or change a key, a command, or a hint |
| `add-screen` | Add or change a screen, a dialog, or a panel |
| `add-database` | Add a database |
| `add-cli-option` | Add or change an option, a command, or a help topic of the command line |
| `add-export-format` | Add or change an export file format |
| `add-text` | Add or change a refusal, a status message, a label, or a hint |
| `dialect-feature` | Make a behavior differ by database, or offer it by capability |
| `fix-bug` | Fix a bug or a flaky test |
| `write-decision` | Record an approved decision |
| `update-screenshots` | Update or add an image of `docs/images` |
| `deliver` | Place the tests, update the documents, run the checks, and reply |

## Where to start

For a task without a skill, read `docs/WHERE-TO-START.md`: the first files and documents of each area.

Search the code, also with codegraph, with the exact symbol and file names that the skill or the section gives (`draw_chart`, `crates/ui/src/ui/chart.rs`). Do not search with a description of the task or common words such as `grid` or `console`: they return many files that do not apply. Prefer the driver type or the exact function to a shared type with many callers, such as `SessionSignal`. Give codegraph `maxFiles` 3 or 4, and one question per call.

## Task delivery

The steps, the checks, and the documents to update are in skill `deliver`. The rules that always apply:

- Check `git status` before editing. Do not revert or include unrelated changes.
- Make all the edits first, then check: the checks compile the workspace.
- Run `make check` before you report done. Fix failures and rerun. Skip checks for read-only analysis.
- Run `make test-integration` for connectors, database SQL, authentication, TLS, pools, or transactions.
- Run benchmarks only when the user asks.

## Rules

Before a change, read the details of its area only: Architecture, Execution, and Safety in "Rules in detail" of `docs/AGENT-REFERENCE.md`; Dialects in skill `dialect-feature`; Interface in `.agents/skills/add-screen/references/interface.md`; Tests in `.agents/skills/deliver/references/tests.md`.

- Architecture: the crates form a graph without cycles; put code in the lowest crate that has its dependencies. Drawing in `ui`, coordination in `app`, driver types in their driver crate.
- Execution: never wait for the database on the interface thread; reject stale events; keep pool, cancellation, timeout, and memory contracts.
- Dialects: per-dialect behavior lives in `sqln_sql::sql::dialect` and `sqln_exec::dialect`; offer features by connector `Capabilities`.
- Interface: `Action` is the command catalog; support `80×24`, Vim mode, custom shortcuts, mouse, no colors, no Nerd Fonts; measure text by display width; explain every refusal.
- Safety: never run SQL when restoring text; reuse confirmations and credential checks; strip terminal control sequences from external text; keep SQL, values, and secrets out of logs; never overwrite external changes silently.
- Tests: test observable behavior; add a regression test for a bug; put a test in the lowest crate.
- Decisions: read the decisions of the area before changing behavior. Ask before an undocumented business decision. Report conflicts between code, tests, and documents.
- Documents: update the ones the change makes stale (skill `deliver`, `references/documents.md`).

## Replies

- Reply briefly. Report checks run, failures, and skipped or ignored tests; never present them as coverage.
- In the final reply, suggest improvements found that no document lists, easiest-future-change first. Do not add them: the owner decides.
