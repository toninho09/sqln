---
name: add-key
description: Use when you add or change a key, a shortcut, a palette command, or a hint of sqln (an Action of the key map), in any region such as the grid, the editor, or the explorer.
---

# Add a key or a command

## Exemplar

Copy `Action::ChartShowAll` (name `chartShowAll`, key `a`, grid of a console only). Run `git grep -n --untracked ChartShowAll src crates tests` to see every place.

## Steps

1. `crates/core/src/input/action.rs`: add the variant to `Action`, next to the actions of the same feature.
2. `crates/core/src/input/catalog.rs`: add `both(Action::X, Region::Y, "camelName", &["key"], &[])` next to its neighbors. The last list holds the Vim keys. Add `.only(Grids::CONSOLE)` (or another `Grids`) for an action of some grids only. Check that the key is free in the region: search the region for the key text.
3. `crates/ui/src/ui/text/commands.rs`: add the arms of `action_text` (palette text), `panel_command_text` (short text) and `command_aliases` (search words).
4. `src/app/commands.rs`: add the action to the availability function of its area (for the grid: `grid_command_available`), to `command_priority` and to `command_group`.
5. `src/app/keys.rs`: add the action to the list of its screen in `perform_before_screen` when the key must act before the screen takes it.
6. Do the work in the flow of the feature in `src/app/` (exemplar: `chart_available` and `perform_chart` in `src/app/chart.rs`). When the action cannot run, give the reason in the status line. Put each new text in `crates/core/src/text/` (skill `add-text`).
7. `src/app/hints.rs`: add a hint item when the key belongs in the hint line of the screen (exemplar: `results_hint`).

## Rules to keep

Read `../add-screen/references/interface.md` (shortcuts, modes, refusals).

## Tests

- Grid limits: add a row to `LIMITED` in `crates/core/tests/sqln_core/grids.rs` for an action of some grids only.
- Behavior: press the key in a test with `TestApp` and `Drive` from `tests/common/mod.rs`. Test conventional and Vim mode, and a refusal. Exemplar: `tests/commands/palette.rs`, `tests/analysis_ui.rs`.
- `crates/core/tests/sqln_core/docs.rs` fails when `docs/KEYMAP.md` does not list a default key.

## Documents

- `docs/KEYMAP.md`: the region of the key. Find it with `scripts/doc-section.sh --toc docs/KEYMAP.md 2`.
- The guide of the area when the user sees the feature (`docs/DATA.md`, `docs/CONSOLES.md`, …), and `README.md` when it lists the keys of the feature.
- A topic of the `F1` guide in `src/app/key_help.rs` when the topic lists the keys.

## Decisions

Read "Key map" headings only: `scripts/doc-section.sh --find '<feature word>' docs/decisions`.

Read nothing more unless a step fails or the code does not match the step. Then use skill `deliver` for checks.
