# Documents to update

Run `make doc-impact` first. `BASE=<ref>` compares with a branch or a commit, `PATHS="<path> ..."` keeps the changed files of your step, and `USER_DOCS=1` leaves out the documents for agents. It lists the documents that name or describe the changed files: skills, guides, `docs/KEYMAP.md`, `docs/SETTINGS.md`, `docs/CLI.md`, the sections of `docs/FEATURE-MAP.md`, the sketches and images, a language guide, and the Skills table for a new skill. Then check the rows below: they depend on what the change does, not on its files.

Keep detailed key maps and feature rules out of `AGENTS.md`.

| The change | Update |
|---|---|
| A choice that the owner approved | Skill `write-decision`: run `scripts/new-decision.sh`, then fill each TODO. |
| A new module, or a change in how a feature works | The "Files:" line and the text of the feature section in `docs/FEATURE-MAP.md`, with paths from the repository root; `scripts/check-doc-paths.sh` fails on a path that does not exist. A new or renamed feature: the row of `'## Map'` and the section heading, with the same number and name. The module list of `docs/architecture/02-crates-and-modules.md` and its parts, and the crate list of "Module map" of `docs/AGENT-REFERENCE.md`. |
| A new database | Each place of "Add a database" in `docs/architecture/04-connector-contract-2.md`. A guide in `docs/<NAME>.md`, with its lines in `scripts/build-docs.sh`, in `book/src/SUMMARY.md` and in the "Documentation" list of `README.md`. |
| A new section of a screen sketch | Its row in the index `docs/UI.md`. |
| A feature that the user sees | The matching section of `README.md`. The guide of the area: `docs/CONNECTIONS.md`, `docs/CONSOLES.md`, `docs/DATA.md`, `docs/SETTINGS.md`, `docs/CLI.md`, `docs/SECURITY.md`, `docs/KAFKA.md`, `docs/MONGODB.md`, `docs/ELASTICSEARCH.md`, `docs/AI_COMPLETION.md` or `docs/MCP.md`. |
| A step or a key of a topic of the `F1` guide | The topic in `src/app/key_help.rs`. |
| A function or a step that a skill names | The skill in `.agents/skills/`. Run `make lint-docs`. |
| A new or removed database, theme, or main feature, or a changed limit | The text of the landing page in `site/index.html`. A new theme also needs its button there. Then run `make tapes`. |
| A new skill | Remove the row of `docs/WHERE-TO-START.md` that the skill replaces. |
| The rules or the routing for agents | `AGENTS.md`, `docs/AGENT-REFERENCE.md`, and the skills in `.agents/skills/`. |

Tests check three documents against the code: `crates/core/tests/sqln_core/docs.rs` fails when `docs/KEYMAP.md` lacks a default key or `docs/CLI.md` lacks an option, a usage line, or a help topic; `crates/sql/tests/sqln_sql/languages.rs` fails when a text that lists the languages that are not SQL misses one.

`scripts/build-docs.sh` lists the documents of the public site. `AGENTS.md`, `docs/AGENT-REFERENCE.md`, `.agents/skills/`, `docs/DECISIONS.md`, `docs/decisions/`, `docs/INITIAL_PLAN.md` and `docs/plan/` stay in the repository.
The release workflow generates the release notes. The repository has no change log file.
