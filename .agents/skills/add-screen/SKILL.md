---
name: add-screen
description: Use when you add or change a screen, a dialog, a panel, or a window over the screen of sqln (drawing, layout, keys, mouse, hint), or the drawing of an existing screen.
---

# Add a screen, a dialog, or a panel

## Exemplars

- A window with its own state: `src/app/modal/rename.rs` (prompt), drawn by `crates/ui/src/ui/prompt.rs`.
- A panel next to a view: the chart panel. Model `crates/ui/src/chart_panel.rs` (`ChartPanel`, `PanelKey`, `PanelStep`), drawing `crates/ui/src/ui/chart_panel.rs` (`panel_areas`, `draw_chart_panel`, `row_at`), window `src/app/modal/chart_panel.rs`.

## Steps

1. Put the state and its key rules in `crates/ui/src/<name>.rs`. It takes plain keys (an enum such as `PanelKey`) and returns a step (such as `PanelStep`). It has no `App` and no terminal.
2. Put the drawing in `crates/ui/src/ui/<name>.rs`. Return a layout with the `Rect` of each clickable part, so the mouse uses the same places. Use the kit in `crates/ui/src/ui/kit/` (`modal.rs` `open_modal`, `form.rs` rows, `buttons.rs`, `list.rs`, `measure.rs` `fit`). Register the modules in `crates/ui/src/lib.rs` and `crates/ui/src/ui/mod.rs`.
3. Add the window in `src/app/modal/<name>.rs` as a `ModalView` (`is_open`, `key`, `mouse`, `paste`, `draw`, `hint`), then add one line to `Modal::ALL` in `src/app/modal.rs`. The order of `Modal::ALL` decides which window gets the keys.
4. Map the keys in the `key` function: arrows, and `h` `j` `k` `l` when `app.vim()` is true, `Enter` applies, `Esc` closes. A key that the window does not use does nothing.
5. Put each text, label and hint in `crates/core/src/text/` (hint: `crates/core/src/text/hints.rs`; skill `add-text`).
6. Open the window from an `Action` (skill `add-key`).

## Rules to keep

Read `references/interface.md`: `80×24`, display width, marks without colors, refusals, and the other interface rules.

## Tests

- State and drawing: `crates/ui/tests/sqln_ui/<area>.rs` with `TestBackend`. Copy `the_chart_panel_covers_a_narrow_chart_and_fits_80_by_24_without_colors` in `crates/ui/tests/sqln_ui/chart.rs`.
- Flow with keys and mouse: a test with `TestApp` and `Drive` from `tests/common/mod.rs` (screen 100×30; `screen_at` for other sizes). Exemplar: `tests/analysis_ui.rs`.

## Documents

- The sketch in `docs/ui/` (find it with `scripts/doc-section.sh --find '<screen word>' docs/ui`). A new section gets a row in `docs/UI.md`. Kit rules: `docs/ui/ui-kit.md`.
- The images: skill `update-screenshots`.

## Decisions

`scripts/doc-section.sh --toc docs/decisions/interface.md 2`, then read only the heading of the screen.

Read nothing more unless a step fails or the code does not match the step. Then use skill `deliver` for checks.
