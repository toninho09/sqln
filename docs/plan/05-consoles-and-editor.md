# 5. Consoles and editor

## Defined

- Allow several open consoles.
- Allow only one pending or active execution per console.
- Do not start or queue another execution in the same console while the previous one stays pending or active.
- Allow parallel execution on different consoles, according to the pool availability.
- Use an integrated text editor.
- Allow work in one console while another runs or waits for a connection.
- Keep the results attached to the corresponding console.
- Show editor and results together in the console view, without requiring a switch between full screens.
- Support the mouse on capable terminals.
- Offer conventional IDE shortcuts and Vim modes.
- Allow configuring the shortcuts and the editing mode.
- Offer autocomplete of schemas, tables, views, and columns from the first version.

## Execution in the editor

**Defined:** the default **Run** action uses the selected snippet.
Without a selection, it runs the statement under the cursor.
Offer a separate action to run the whole script.

Apply the same reservation, row cap, and stop at the first error rules to those executions.
The SQL segmentation and the mapping between statements and editor positions still need technical validation.

**Defined:** if the cursor is outside a statement, do not run and report the reason.

**Defined:** allow editing the console text during its own execution.
The execution uses a copy of the text taken when the request was accepted.

## Editor features

**Defined for the first version:**

- Offer search and replace.
- Require SQL syntax highlight.
- With suggestions open, `Tab` accepts the suggestion and `Enter` breaks the line. The `suggestionKeys` option changes the key that accepts: `tab` (default), `enter`, or `both`. The user defined this option on 2026-10-31.
- The search compares the literal text, case-insensitive.
- `Tab` without suggestions inserts four spaces. With a selection, it has no effect.

**Defined for conventional undo:** keep replaced text in `editor::undo`, with `undoLimitBytes` per console, 64 MiB by default.
There is no step-count limit. The newest undo and redo steps stay even above the byte limit.
Vim uses official EdTUI stacks, with up to 100 full-text entries each and no memory cap.
Section 1 records the Vim memory debt. Neither mode limits the editor text size.

## Technical points to validate

- Selection, undo, redo, copy, and paste.
- Shortcut compatibility with Terminal.app and Linux terminals.
- Separation between editor shortcuts and application shortcuts.
- Autocomplete behavior in the conventional and Vim modes.
- Limits of the chosen widget to integrate suggestions and execution indicators.

The Emacs mode of a library does not automatically equal the conventional shortcuts of an IDE.

## Mouse and panel sizes

Every command is reachable with the mouse: the **Menu** button opens the palette, and the right button opens the commands of the panel under the pointer (decision "Command entries by mouse" in `docs/decisions/interface.md`).
Crossterm captures the needed events; the application needs to map them to the interface actions.

**Defined:** allow dragging dividers to resize the panels and collapsing the side navigator.
The editor and the results stay visible together in the console view.
Collapsing the navigator does not replace that division with a full-screen editor or result.

**Defined:** offer these mouse interactions:

- Click to select items and change focus.
- Click on tabs to switch console or result.
- Use the wheel to scroll lists and grids.

The double click on a table belongs to the table view described in section 10.
**Defined:** allow selecting cells by drag in the grid.
**Defined:** allow selecting text by drag in the editor, in both keyboard modes.

## Vim navigation

**Defined:** offer Vim navigation in the whole interface, not only in the editor.

That support covers the navigator of connections and objects, lists, tabs, grids, and dialogs.
The mouse stays available in both keyboard modes.

Treat the shortcuts according to the context and the focus.
During text input, keys such as `j` and `k` write characters, without navigating to another item.

**Defined mappings:**

- `j/k` to walk items and rows outside fields in text input.
- `h/l` for horizontal navigation, according to the panel.
- Focus commands separate from the editing actions.

**Default mode:** conventional.
Allow enabling the Vim mode through configuration.

The shortcuts of each context and their priorities are defined in [docs/KEYMAP.md](../KEYMAP.md).

**Defined:** no essential action depends only on `Ctrl`+arrows, `Home`, `End`, `PageUp`, or `PageDown`.
On macOS, part of those combinations does not work, and many keyboards lack those keys.

## Appearance, language, and help

**Defined:**

- Use English in the interface, with the texts isolated for future translation.
- Use the `astrodark` theme, in RGB, when `COLORTERM` declares `truecolor` or `24bit`.
- In the other cases, use the ANSI colors of the terminal.
- Respect `NO_COLOR`, with priority over the environment and the configuration.
- Choose `theme`: `auto`, `astrodark`, `ansi`, `tokyo-night`, `catppuccin-mocha`, `catppuccin-latte`, `gruvbox`, or `nord`.
- Choose the symbols through the `icons` field: `unicode` (default) or `nerd`.
- Show a hint bar and a help screen.
- Show the effective keys of the `keymap` in the bar, the `F1` help, and the `Ctrl+W` prefix options.
- Do not show a shortcut whose mapping the user removed.
- Show only the actions available in the current panel.
- Offer optional logs, enabled by `--log <file>`, without SQL or values.

## Terminal behavior

**Defined:**

- On a small terminal, show a message, without losing the state.
- In the editor, `Ctrl+C` copies a selection. In a grid, it copies a selection or the current cell.
- On a panic, restore the terminal, write the pending texts, and generate a report.
- Do not include SQL, values, or passwords in that report.
- On a shutdown signal, write the pending texts and exit.
- Do not interpret external data, names, and errors as terminal control sequences.

