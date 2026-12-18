---
name: add-text
description: Use when you add or change a text that sqln shows - a refusal, a failure, a status message, a label, a hint, or a help line - in the interface or on the command line.
---

# Add a text

## Exemplars

- A refusal with a reason and a next action: `CHART_NO_KIND` in `crates/core/src/text/chart.rs` ("No other chart type fits these columns. Press B to choose the columns.").
- A status message with a value: `chart_kind_shown` in the same file.
- A hint bar: the `HINT_*` lists of `crates/core/src/text/hints.rs`.

## Steps

1. Put each text in `crates/core/src/text/<area>.rs`. Never write it in `ui`, `app`, or a driver crate. The module keeps all text in one place for a later translation.
2. Use a `pub const NAME: &str` for a fixed text. Use a `pub fn name(value) -> String` with `format!` for a text with a value. Add a new area file to `crates/core/src/text/mod.rs` (`mod` and `pub use`).
3. Write a refusal or a failure as "what is wrong. What to do." Give the reason and a possible next action. Never fail without a text.
4. Keep the text short: the status line has 80 columns at `80×24`. Measure a text by display width (`fit` in `crates/ui/src/ui/kit/measure.rs`), never by bytes.
5. Never put SQL, values, or passwords in a text that goes to a log. Pass external text (a server error, a name from the database) through `printable` in `crates/core/src/grid/mod.rs` before you show it.
6. A fixed text names a key by its default label (`B`, `Ctrl+F`). When the key of an action must follow a custom shortcut, take it from `App::shown_key(action)` in `src/app/menus.rs` (it uses `key_label` of `crates/core/src/text/hints.rs`) and pass it to a `fn` text.
7. Show the text:
   - a refusal of a command in `src/app/`: return `Effect::refused(text::NAME)` (`src/app/effects.rs`), or set `self.status = Some(text::NAME.to_owned())`;
   - a refusal of a model in `ui` or `core`: return `Err(text::NAME)` and let `app` show it.

The other interface rules: `../add-screen/references/interface.md`.

## Tests

- Assert the constant, not a copy of the words: `assert!(screen.contains(text::CHART_ALL_SHOWN))` in `tests/analysis_ui.rs`, or `Err(sqln_core::text::CHART_NO_KIND)` in `crates/core/tests/sqln_core/chart.rs`.
- A refusal needs a test that does the refused action and finds the text.
- A help text of the command line: skill `add-cli-option`.

## Documents

- A new refusal of a key: the row of the key in `docs/KEYMAP.md` when the row lists refusals.
- A changed label on a screen: the sketch in `docs/ui/` (index `docs/UI.md`), and its image (skill `update-screenshots`).

Read nothing more unless a step fails or the code does not match the step. Then use skill `deliver` for checks.
