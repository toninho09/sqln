# Interface rules

These rules apply to each change that the user sees: a screen, a key, a text, or a flow.

- Use `Action` as the command catalog. Share availability across the palette, menus, and hints. Show effective shortcuts.
- Keep dialogs from triggering background commands. Do not capture text with navigation shortcuts during editing.
- Preserve conventional mode, Vim mode, custom shortcuts, and mouse support.
- Support `80×24` terminals and resizing: drop the less important lines first, then scroll. Keep controls accessible, commands complete, and the selected item visible.
- Measure terminal text by Unicode display width (`fit` in `crates/ui/src/ui/kit/measure.rs`). Never cut a string by bytes. Use shared text and theme helpers.
- Give each state a text mark, not only a color: test with `Theme::plain()`. A Nerd Font icon needs a `Unicode` mark too (`IconName`).
- Pass database text through `printable` (`crates/core/src/grid/mod.rs`) before you draw it.
- Preserve user text, cursor, and selection where applicable. Do not run SQL when restoring consoles or opening generated SQL.
- Reuse execution, transaction, and close confirmations. Do not bypass existing protections.
- Explain refused actions and failures with the reason and a possible next action, in the window or in the status line. Do not fail silently.
