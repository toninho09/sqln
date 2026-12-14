# 8. Complementary sketches (part 2)

## Settings

Open with `Ctrl+W ,`.
The window has 72 columns and grows to 140 on a larger screen, with 8 free columns.
The command list in **Shortcuts** grows to 30 rows. Other sections keep a fixed height.
The lists, the conflicts, **Rename console**, the password, and the questions grow to 100 columns. The lists and the conflicts also grow to 30 rows. The cell detail and the help grow to 140 columns.
The project writes only the values it declares.
Offer the global or project scope and the fields below.
Show the values inherited from global and allow removing a project definition to use the global one.
**Save** writes the changes of all sections. **Cancel** changes nothing.
The sidebar groups fields in **General**, **Editor**, **Results**, **Appearance**, **MCP**, **Autocomplete**, and **Shortcuts**. The panel shows one section at a time.
The scope and the buttons stay outside the sections, and appear in all of them.
An error note appears above the buttons, even when the field is in another section.
A new section needs a row in the `SECTIONS` table, and the window grows with the largest section.
Use **Shortcuts** to record, remove, or restore command bindings per keyboard mode and scope.
Settings checks conflicts before saving. Hand edits of `preferences.keymap` remain supported.
When the keyboard mode changes, keep text, cursor, and scroll.
The switch happens in the editor itself, so the selection and the history continue, including on reload.

```text
╭─ Settings ─────┬─────────────────────────────────────────────────────╮
│                │                                                     │
│ ▌ General      │   Scope         < Project >                         │
│   Editor       │                                                     │
│   Results      │   GENERAL                                           │
│   Appearance   │   Keyboard      < from global: Vim >                │
│                │   Reopen tabs   < Default: On >                     │
│                │                                                     │
│                │                                                     │
│                │                                                     │
│                │                                                     │
│                │   [Save]  [Cancel]                                  │
│                │                                                     │
╰────────────────┴─────────────────────────────────────────────────────╯
```

The **Editor** section includes **Autocomplete** and **Undo limit**, with 64 MiB per console as the conventional undo default.
The **Results** section includes **Limit in SQL**, on by default, **Kafka max scan**, 100000 by default, **Batch messages** and **Batch bytes**, 256 and 1048576 by default, which bound the batches of a Kafka read, and **System commands**, off by default. **Kafka max scan** is the `SCAN` that a Kafka read without its own `SCAN` gets; the **Max scan** field of a Kafka connection replaces it. See [Kafka](../KAFKA.md#read-a-finite-number-of-messages).
**System commands** only filters the Messages view.

The **MCP** section has the MCP fields. See [MCP settings](../MCP.md#mcp-settings).
Below the fields, a help text shows the Claude Code command and a reference to `docs/MCP.md`. SQLN never changes the files of an MCP client.

The **Appearance** section has the **Default theme** field.
The choice changes the colors at once, before saving. `Esc` and **Cancel** bring back the saved theme.
In the global scope, a theme defined in the project keeps priority.

The **Explorer side** field puts the explorer on the **Left** (default) or on the **Right** of the screen. The save moves it at once.
The focus keys follow the screen: with the explorer on the right, `Ctrl+W l` goes to the explorer, `Ctrl+W h` leaves it, and the home screen shows paths such as `Ctrl+W l a`.

The same section has the **Custom themes** list, with the buttons **New theme**, **Edit**, and **Delete**:

- **New theme** opens the editor on a copy of the theme that the scope chooses. The **Base** row swaps the whole palette for another theme.
- The editor edits the display **Name** and one hex value (`#RRGGBB`) per color of the palette, with a swatch beside each value. The screen previews each color while it parses, including the Settings window itself.
- **Done** keeps the draft in the dialog, and the dialog **Save** writes the file. Nothing reaches the disk before that save: `Esc` in the editor discards the draft, and **Cancel** in the dialog discards everything.
- The name gives the id of the file: lowercase letters, numbers, and dashes. The list shows the name, the id, and the origin (`Global` or `Project`).
- **Delete** refuses a theme that the default theme or a connection still uses, with the reason. The removal writes at the dialog save, and **Cancel** brings the theme back.
- The editor warns about colors of low contrast, with the count of places, but it never blocks the save.

A custom theme needs a truecolor terminal, as the built-in RGB themes do.

The connection form has the **Theme** field, which defines a theme only for that connection.
The **Default** value uses the default theme. The open tab decides the colors of the whole screen: the screen uses the theme of the connection of the tab, and a tab without its own theme uses the default theme.
That field also changes the colors before saving. It works with the active connection and does not close the session or the transaction.
While Settings is open, the screen shows the chosen default theme, even in a tab with its own theme.

The **Icon** field changes the icon of the connection in the navigator. The **Default** value uses the database icon.
The icons are `⚠ ☠ ☢ ⚑ ♛ ⚗ ★ ◆ ⚒ ⚙ ⌂ ♥ ❄ ✔`, and the name in the file is the English name in lowercase, such as `skull`.
The chosen icon stays before the name, and the database mark (`pg`, or the logo with the Nerd Font) stays after it:

```text
 ▸ ● ☠ prod  pg
```

That field also works with the active connection and appears in all icon sets, including with `NO_COLOR`.

| Theme | Value in `theme` | Use |
|---|---|---|
| Auto | `auto` | Astrodark with truecolor; terminal colors in the other cases |
| Astrodark | `astrodark` | Neutral dark |
| Terminal colors | `ansi` | Colors of the terminal profile, without truecolor |
| Tokyo Night | `tokyo-night` | Bluish dark |
| Catppuccin Mocha | `catppuccin-mocha` | Violet dark |
| Catppuccin Latte | `catppuccin-latte` | Light |
| Gruvbox | `gruvbox` | Warm dark |
| Nord | `nord` | Bluish gray |
| Dracula | `dracula` | Violet dark |
| One Dark | `one-dark` | Neutral dark |
| Monokai | `monokai` | Warm dark |
| Solarized Dark | `solarized-dark` | Teal dark |
| Solarized Light | `solarized-light` | Cream light |
| GitHub Dark | `github-dark` | Neutral dark |
| Rose Pine | `rose-pine` | Muted violet dark |
| High Contrast | `high-contrast` | Black base with bright marks |
| High Contrast Light | `high-contrast-light` | White base with dark marks |
| Everforest | `everforest` | Green-tinted dark |
| Kanagawa | `kanagawa` | Ink-blue dark |
| Night Owl | `night-owl` | Deep navy dark |
| Rose Pine Dawn | `rose-pine-dawn` | Warm light |
| Everforest Light | `everforest-light` | Green-tinted light |
| Ember | `ember` | Red-tinted dark, for production |
| Custom | `{"custom": "<id>"}` | The theme file `themes/<id>.json`; a missing file falls back to `auto` |

A custom theme of the project wins over a global theme with the same id, as the other preferences do.

`NO_COLOR` has priority over any theme.

## Close with an open transaction

The initial focus stays on **Cancel close**, the option with no effect on the database.
There is no commit as a default answer.

```text
┌─ Close console-1 ────────────────────────────────────────┐
│ This console has an open transaction.                    │
│                                                          │
│ [Commit and close]  [Rollback and close]                 │
│ [Cancel close]                                           │
└──────────────────────────────────────────────────────────┘
```

## Detail window

`Enter` in the grid opens the full value. The window is read-only.

```text
┌─ users.bio · row 2 ──────────────────────────────────────┐
│ Full text of the selected value, with automatic          │
│ line wrap and scroll.                                    │
│                                                          │
│ 1,240 characters · text                                  │
│ [Copy]  [Close]                                          │
└──────────────────────────────────────────────────────────┘
```

A valid JSON object or array of up to 1 MiB opens formatted, and `f` switches between the formatted text and the original.
The formatting only changes spaces: the keys keep the order, and the numbers keep the digits.
Both JSON shapes use the theme colors for keys, strings, numbers, booleans, and `null`.
Selection stays visible over these colors. Terminals without colors keep the plain theme styles.
Drag the mouse or use `Shift+arrows` to select text. A click starts a new selection.
Drag above or below the window to scroll while selecting.
`Ctrl+C` copies the selected text, or the complete visible shape without a selection.
Copy keeps original characters and line breaks. Automatic line wrap adds no line breaks to copied text.
Selection stays after scrolling or resizing. Switching the JSON shape clears the selection.
The footer shows the selected character count, including original line breaks.
`Ctrl+F` opens a literal search without case. The configured editor Find key also opens it.
`Enter` or `Down` goes to the next match. `Shift+Enter` or `Up` goes to the previous match.
`Esc` closes the search before it closes the window. Search never changes text or the copy selection.
The search reads in bounded steps and supports hexadecimal values without expanding the whole value.
The search labels work in progress and the one-million-match limit. A `+` means the count is partial.
The grid `Ctrl+C` copies the original value.
The **Format JSON** option of the Settings dialog chooses the initial shape. The default is on.

## Row window

`r` in the grid opens the row of the cursor vertically. The window is read-only.

```text
╭─ row 3 of 100 loaded ───────────╮
│ id         : 3                  │
│ name       : Ana Souza          │
│ bio        : long text that     │
│              wraps aligned      │
│ deleted_at : NULL               │
╰─────────────────── 12 columns ──╯
```

`Left` and `Right` change row, without reading another page, and the grid cursor follows the row.
The window keeps the scroll, so the same columns stay in view when comparing two rows.
Mouse selection and `Shift+arrows` work as in the detail window. Changing rows clears the selection.
Each value shows up to 4,096 columns and ends with `…` at the cut. `Enter` in the grid shows the whole value.
The JSON stays compact in this window. `f` toggles formatting only in the cell value window.

## Help screen

`F1` opens a window with a sidebar. The sidebar lists the pages in groups: the ten guide topics, **All keys**, then each key group.
A heading in uppercase, in the hint style, starts each group: **GETTING STARTED**, **FEATURES**, **AI**, and **KEYS**. A heading is not a page: `Tab`, a click, and the palette skip it.
`F1` always opens on the first topic. The sidebar scrolls the smallest number of rows that keeps the open page in view. When it scrolls up to the first page of a group, the heading of the group shows too.
The palette (`Ctrl+P`) lists each page as **Help: <page>**, after the commands. Its filter reads the full text of the page, so `emit changes` finds **Help: Kafka**. A help row opens this window on its page.

The guide topics are, in their groups:

- **Getting started**: **Connect**, **Run SQL**, **Tables**, and **Scripts**.
- **Features**: **Query** (parameters, plans, and history), **Data** (export, import, and edits), **Schema** (structure, diagram, compare, and server sessions), and **Kafka**.
- **AI**: **AI** (completion and explanations) and **MCP**.

The **MCP** topic explains the client setup, the access levels, the agent commands, and the fields of **Settings > MCP**, with their `config.json` keys.
Each topic has a title, a short text, steps, and examples. Each step shows the effective key of the active mode and the custom shortcuts.
A step of the explorer starts with the focus key, such as `Ctrl+W h a`. A command without a key shows the palette path, such as `Ctrl+P → Export the result to a file`.
The **Kafka** topic shows SELECT examples: `TOPICS`, `PARTITIONS`, `LIMIT`, `SCAN`, `PARTITION`, `START AT`, `WHERE` on the value, the key, the headers, and the metadata, `IS MISSING`, and `EMIT CHANGES`.

**All keys** and the groups show the effective shortcuts of the active mode and the focused panel.
The reference groups the panel keys, execution, transactions, connections, tabs, panels, and application commands.
Empty groups do not appear. The key column has a separate style. Long keys and descriptions wrap without cuts.

Type words to filter the open page. Each word must match, without case sensitivity.
On a topic, the filter keeps the steps and examples that match. The title and the text of the topic always show.
On a key page, the filter matches group, command, or shortcut. A key page never shows the guide text.
`Tab` and `Shift+Tab` open the next or the previous page. A click on a sidebar row opens its page. The filter stays when the page changes.
`Up` and `Down` scroll one row. `PageUp` and `PageDown` scroll one page. The mouse wheel also scrolls.
`Ctrl+Home` and `Ctrl+End` go to the start and end. `Home` and `End` move the search cursor.
`Ctrl+U` clears the filter. `Ctrl+C` copies the open page. `Esc`, `Enter`, and `F1` close it without running commands.
The footer shows the count of matching items or commands and the visible row range. A scrollbar shows the position.

```text
╭ Help · Conventional · Editor ───────────────────────────────────────────────╮
│                │ >  Type a word to filter the guide                          │
│ GETTING STARTED│                                                             │
│   Connect      │ 8. Read Kafka with SELECT                                   │
│   Run SQL      │ A Kafka connection uses kafka://host:9092, or kafkas://     │
│   Tables       │ with TLS. SQLN reads the messages in the client with a ...  │
│   Scripts      │                                                             │
│ FEATURES       │ Enter                     Open the last 500 messages of the │
│   Query        │                           selected topic                    │
│   Data         │ F5                        Run the statement at the cursor   │
│   Schema       │                                                             │
│ > Kafka        │ List the topics                                             │
│ AI             │   TOPICS                                                    │
│   AI           │                                                             │
│   MCP          │ Watch the new messages until you stop the read              │
│ KEYS           │   SELECT * FROM orders EMIT CHANGES;                        │
╰────────────────┴──────────────────────────────────────── 17 items · 1–16/52 ─╯
```

## Prefix menu

`Ctrl+W` opens this window above the status bar. The window shows the effective keys of the `keymap`.
The rows change with the panel of the cursor, and a group without rows leaves the window. `docs/KEYMAP.md` has the rule.
`Space` opens the functional commands of the current panel, with its effective shortcuts.
The title names the panel and, when applicable, the console or table. `Tab` keeps the explicit explorer page.
An unmatched key or `Esc` closes the page without editing text. Unassigned commands remain available in the palette.

```text
╭─ Ctrl+W ─────────────────────────────────────────────────────────╮
│ Panels                Run                    Connection          │
│ hjkl Move the focus   e    Run the statement d    Schema or da…  │
│ b    Toggle the expl… s    Run the script    a    Change conn…   │
╰──────────────────────────────────────────────────────────────────╯
```

## Query history

`Ctrl+W H` opens the **Query history** window, with the statements of the console connection, the newest first.
Each row shows success or failure, the age, and the start of the SQL. The typed words filter the list.
`Enter` inserts the statement at the cursor and does not run it. The **Query history** option of the Settings dialog turns the history off.

