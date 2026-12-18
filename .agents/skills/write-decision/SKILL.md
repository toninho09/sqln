---
name: write-decision
description: Use when the owner of sqln approves a choice (a business rule, a behavior, a key, a default) and you must record it in docs/decisions/, or when a change replaces an older decision.
---

# Record a decision

## Area files

`docs/decisions/` has one file per area: `ai-mcp-agent.md`, `build-and-workspace.md`, `connectors.md`, `credentials.md`, `editor.md`, `execution.md`, `files-and-persistence.md`, `interface.md`, `kafka.md`, `product.md`, `results-and-grid.md`. A large area continues in `<area>-2.md`, `<area>-3.md` with older decisions. `docs/decisions/archive/` holds the decisions replaced completely.

## Steps

1. Run `scripts/decisions-for.sh <setting, key, or word>` to find the older decisions of the subject. Choose the area. Run `scripts/new-decision.sh <area> "<Short title>"`. It adds the section with the date of today at the top of `docs/decisions/<area>.md`, writes `docs/DECISIONS.md` again, and prints the line of the new heading. A wrong area prints the list of areas.
2. When the decision replaces part of an older one, add `--partly "<older heading with its date>"`. The script adds or extends the line `Partly replaced by [<new>](<anchor>).` under the older heading, in any file of `docs/decisions/`.
3. Replace each TODO of the new section: the why (the problem and what the owner asked, 1–3 sentences), then one table row per point: `| <point> | <what sqln does> | <the other option> | <why> |`. `scripts/decisions-index.sh --check` fails while a TODO line stays.
4. When it replaces an older decision completely: move the older section to `docs/decisions/archive/<area>.md` (newest first) and link it from the new decision. Never delete a decision.
5. When the area file passes 40 KB: move its oldest decisions to the top of `<area>-2.md` (and so on). Keep the line that lists the parts at the top of each file.
6. Run `scripts/decisions-index.sh` again when you change a heading.
7. Run `scripts/check-doc-links.sh` and fix each link that it reports.

## Rules

- Record only what the owner approved. Ask before an undocumented business decision.
- Write the date of today. Write exact values: keys, defaults, texts, names of settings.
- A decision keeps the paths of its date: `scripts/check-doc-paths.sh` does not read `docs/decisions/`.

Read nothing more unless a step fails.
