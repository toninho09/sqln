# 2. Console view

Editor and results appear together.
The user can drag the divider and collapse the connection navigator.
The result tab row keeps the selected result, Plan, or Messages tab visible after navigation and resizing.
`<` and `>` mark hidden tabs. A click selects the nearest hidden tab on that side.

```text
▎ ◐ 12.345s  console-1 ×   ✓  orders ×   ✗  users (table) ×
──────────────────────────────────────────────────────────────────────
 EXPLORER        │ app › public › console-1
 ▾ ● ⛁ app  pg   │ ▶ Run  ▶▶ Script  ■ Stop  ◐ Auto  ✓ Commit  ↩ Rollback  ◇ public
   ▾ ◇ public    │  1 ✓ SELECT id, name                               ▐
     ▸ ▦ users   │  2   FROM public.users;                            │
     ▸ ◫ v_sales │  3                                                 │
                 │─ #1 ─ #2 ─ Messages ─────────────────────────────────
                 │    │ id │ name   │ active
                 │  1 │  1 │ Ana    │ true                             ▐
                 │  2 │  2 │ Bruno  │ true                             │
                 │ 1,000 rows · row cap reached
 EDITOR  app  public  Auto · No transaction · Idle  Pool 0/5 · Data 1/256 MiB  3:14
 F5 run  Shift+F5 script  Ctrl+Space suggestions  Ctrl+F find  F1 help
```

With `"preferences": { "icons": "nerd" }` in `config.json`, the database logo comes before the name, and `pg` leaves the line.
That set changes all symbols of the interface and needs a Nerd Font.
In iTerm, install the Nerd Font Bundle at `Settings > Profiles > Text > Manage Special Exceptions`. The text keeps the profile font.

The line under the tabs and the panel title appear only with 30 lines or more.
At 80 x 24, the editor and the grid share 18 lines.

**Execution state in the tabs:** a colored badge stays at the start of the tab.

| Badge | State | Without color (`NO_COLOR`) |
|---|---|---|
| `◐ 12.345s` | Running, with the time. The mark spins | `\| 12.345s` |
| `✓` | Finished | `ok` |
| `✗` | Error, timeout, or connection loss | `ERR` |
| `■` | Stopped by the user | `stop` |

The badge of the result stays until the user leaves the tab where they saw it. A tab that ends off-screen keeps the badge until a visit.
The next execution changes the badge. Consoles and tables use the same badges.

**Time:** the status bar shows `Running 12.345s` during the execution and `Idle (last 2.440s)` after.
A continuous command, such as `SUBSCRIBE` on Redis, shows `Live 12.345s`, and its summary shows the rows received and dropped. After **Stop**, its grid stays on screen.
A Kafka read shows its counts in the summary while it runs: percent, scanned and matched messages, lag, speed, and size. See the [Kafka guide](../KAFKA.md#follow-the-progress-of-a-read).
The time has three decimal places, and the screen updates every 100 ms only during an execution. Long times use `1m 05.123s` and `1h 02m 05.123s`.
The time starts with the execution, so the wait for a password does not count.

**Parameters panel:** when the editor text holds `:name` parameters, a panel appears between the editor and the result tabs, up to five field rows plus a title and an error row.
Each row shows the name, the type (`Text`, `Number`, `Boolean`, `NULL`), the value input, and `Set` or `Unset`.
The title holds the collapse state, the count, and the effective `Ctrl+W P` shortcut; a click on the title collapses the panel to one row.
The wheel moves the selected field. A field without a value at a run shows the error style and takes the focus.
The panel needs no rows when the connection offers no parameters, as Redis and Valkey.

**Tabs:** each tab has `×` at the end. `NO_COLOR` shows `X`, and Nerd Font shows its symbol.
A click on `×` or on the column after it closes the tab, with the questions of `Ctrl+W c`.
Closing another tab does not change the tab on screen. Closing the last tab shows the home screen.
A tab cut by the line does not show `×`. A click on it opens the whole tab.
**Quit:** the right end of the tab row holds the `Quit` button, in the style of the console buttons (`[Quit]` without color). A click quits as `Ctrl+W q`: a running statement, an export of a table or compare tab, or an open transaction asks first. The button is also on the home screen, and the tabs stop one column before it.

**Menu:** the `Menu` button stands before `Quit`, in the same style (`[Menu]  [Quit]`). A click opens the command palette, as `Ctrl+P`, also on the home screen. The tabs stop one column before it.

**Loki range bar:** a LogQL result shows three fields above the grid:

```text
Range: 1h   Step: auto   Limit: 100
```

A REST or live result has no range bar.
A Loki live result shows `time` (UTC), `line`, and `labels`.
Press Enter on a `labels` cell to read its full value.

**Range bar:** a PromQL result of a Prometheus connection shows two fields above the grid:

```text
                 │─ #1 ─ Messages ──────────────────────────────────────
                 │    Range 1h    Step auto                          ▐
                 │    │ __name__            │ time                 │ value
                 │  1 │ http_requests_total │ 2026-12-01T00:05:00Z │ 1023
                 │ 1h · step 1m · 240 points
```

- **Range** empty means an instant at the current time. `1h` means the last hour. `A..B` means absolute times.
- **Step** is `auto` or a duration. `auto` gives at most 240 points.
- The bar shows on every PromQL result, also on an instant one. It does not show on a REST result.
- On a narrow screen, both fields stay visible. A long value shows its end when its field has focus.
- The focus keys are the keys of `WHERE` and `ORDER BY`. `Tab` changes the field. Click a field to move the focus to it. Press `Esc` or click the grid to move the focus back to the grid.
- `Enter` runs the expression again with the clause. The new result replaces the same tab. The editor text and marks do not change.
- Typing runs nothing. An invalid value shows the error in the field. The summary shows the window, such as `1h · step 1m · 240 points`.

**Hint line:** each key uses the style of the keys of the `Ctrl+W` menu, and the effect uses the hint color.
Two spaces separate the commands. Without color, the key is bold and the effect is dim.
The line lists only the commands that act on the screen state, from the most relevant to the least.
A command that does not fit leaves the line whole, so the screen never shows a cut key. `F1` lists all keys.
The normal hint row reserves the effective palette shortcut. It adds more commands as the terminal gets wider.
The line stays one row high. Its order does not depend on usage history.
`Ctrl+W Space` opens the bound commands of the current panel; `Ctrl+W Tab` opens the explorer page.

| State | First commands |
|---|---|
| Editor | End the transaction, run, script, results, find, suggestions, format, and history |
| Editor without connection | Choose the connection and go to the navigator |
| Editor running | Stop |
| Results | Stop, end the transaction, clear selection, copy, value, find, row, editor, and export |
| **Messages** | Return to the editor and switch tab |
| Grid of a table | Stop, clear selection, load, copy, value, find, `WHERE`, sort, row, follow, more, and pages |
| Connection line | Open console, new console, expand/collapse, refresh, edit, and filter |
| **Consoles** line | Expand or collapse, and new console |
| Console line | Open, rename, remove, and return to the **Consoles** line |
| Schema line | Expand, structure, new console, and refresh |
| Table or view line | Open data, structure, columns, refresh, filter, copy name, and SQL/DDL |
| Column line | Return to the table, structure, new console, and refresh |
| Group line | Expand or collapse |
| Object line | DDL, and return to the group |

- `commit` and `rollback` appear only with an open transaction. After an error in the transaction, only `rollback` appears.
- `disc` appears only with an open session. `pwd` appears only on a connection that uses a password.
- Copy, open the value, and search appear only with rows in the grid.
- `more` appears only with more rows to read. `page` appears only with more than one page.
- In the forms, the line changes with the field: text, option, path, or button.
- In the console list, `rename` and `remove` appear only on a script row.
- During an export, the line shows the stop key before the progress.
- During an import, the line shows the rows, the errors, the part of the file, and the stop key.

**Objects:** under a schema, the tree shows a group for each kind of object after the tables and views: `Routines (n)`, `Sequences (n)`, `Triggers (n)`, and `Types (n)`. An empty group does not appear, and each group starts closed.
A routine of PostgreSQL shows its arguments, such as `total(x integer)`, so two overloads have two lines. A trigger shows its table, such as `audit (orders)`.

```text
  ▾ public
    ▦ customers
    ▦ orders
    ▾ Routines (2)
      ƒ total(x integer)
      ƒ total(x text)
    ▸ Triggers (1)
```

**DDL:** the text goes to a new console of the connection, with the schema of the object, and nothing runs. The first line names the kind, the object, and the connection:

```text
-- Function public.total(x integer) · shop
CREATE OR REPLACE FUNCTION public.total(x integer)
...;
```

A text that SQLN writes from the catalog has a second line: `-- SQLN wrote this text from the catalog. The text of the server can differ.` An error of the read goes to the status line, and no console opens.

**Tree filter:** the field takes the first line of the navigator, and the status line shows `FILTER` during typing.
The filter also finds objects by name, under their schema and group. `Enter` on an object in the filtered tree opens its DDL.
Without a result, the tree shows `No match` and `Loaded catalogs only`.

**Database notices:** a PostgreSQL `NOTICE` or a MySQL warning enters **Messages** with the statement number. The tab shows `Messages (n)`, and the active tab does not change.

**Transaction age:** the status bar shows `Transaction open 3m` from 1 min. At 5 min or more, the text uses the error color.

**Bell:** an execution of `bellAfterSeconds` or more rings the terminal BEL at the end. A Stop does not ring.

**Messages:** one message takes the hint line for 8 s.
A key, a paste, or a click removes the message before that. The pointer and the wheel do not remove.
The credential wait stays on the line while the wait lasts, and ends with it.
A write that keeps failing repeats the alert on each new attempt.
The invalid configuration hint stays until `Ctrl+W r` loads a valid file.

**Focus:** the status bar label names the place of the keys: `EDITOR`, `RESULTS`, `EXPLORER`, `FILTER`, `PARAMETERS`, or `TABLE`.
In the Vim mode, the editor shows `NORMAL`, `INSERT`, or `VISUAL`.
The title of the focused panel uses the highlight color.
The current line of the editor and the grid appears only in the focused panel.

**Status bar:** the `PROD` badge, the transaction, and the execution never leave the bar.

**Run confirmation:** an `UPDATE` or `DELETE` statement without `WHERE` opens **Confirm the run**, with focus on **Cancel**.
A production connection opens the same dialog for any change. The window shows the count and the first risky statement.
A read-only connection does not ask, because the database refuses the write.

**Formatting:** `Ctrl+W f` formats the selection or the statement under the cursor, in one undo step.

**Comment:** `Ctrl+W /` or `Ctrl+/` comments the selection or the cursor line, in one undo step. The cursor and the selection stay on the same characters, so the same key undoes the change.

Without space, the bar removes in this order: position, data, pool, and schema. Then the connection name shortens.
An open transaction uses the warning color. A failed or unknown transaction uses the error color.

**Grid:** the row number counts the loaded rows.
Click a row number in a result or table grid to select the whole row, including hidden columns.
Copy uses the selected row. A cell click replaces the selection; `Esc` clears it.
The border of a header accepts the drag on the three columns between two grid columns.
A click on a header name sorts the grid: ascending, descending, and then the order of the read. The header shows `↑` or `↓`. A double click counts as one click.
With **Header sort** set to **Memory** (default), the loaded rows change their order and no SQL runs. The cursor and the search stay on their rows.
With **Database**, the console runs the query of the result again as `SELECT * FROM (<query>) sqln_sort ORDER BY <column>`, with the same parameters. Only one SQL statement that reads accepts this. A statement that needs a question is refused, with the reason. Two columns with the same name refuse the order, with the reason.
A plan, a compare of two results, a live result, pending edits, and a running console refuse the sort, with the reason. The grid of a transfer tab and of a structure always orders its loaded rows, with the same cycle. A data compare keeps the order of the compare, because its rows come in pairs: the row of the source and its row in the target. A click on its header explains this. When a limit or a stop cut the result, the memory order shows that it applies to the loaded rows.

**Scroll bars:** the editor and the grid reserve the last column for the vertical bar.
The editor shows a horizontal bar below the text when a line exceeds the visible width.
The grid shows a horizontal bar on its last row when columns are out of view. A grid with only one data row keeps that row for data.
The bar counts the windows of columns from the first to the last, so its thumb reaches the end also when the last window starts before the end that the count of the columns suggests.
Both editor bars and the grid horizontal bar accept clicks on the track and drags of the thumb.
A click on the track moves the view to that position. A drag keeps the cursor visible, and it goes on outside the grid until the release.
The console and the cell editor share these controls. Resizing cancels a scrollbar drag.
Use the horizontal wheel or touchpad to move the view. Arrow keys keep their usual editor behavior.
An editor with only one row keeps that row for text.
The navigator uses its last column only with excess rows.

The indicators stay in the free column, between the row number and the text:

| Symbol | State |
|---|---|
| `●` | Running |
| `✓` | Success |
| `⋯` | Cap or budget reached |
| `✗` | Error |
| `—` | Not run |
| `■` | Stopped |
| `◷` | Timeout |
| `?` | Unknown result |

When the database reports the position of an error, the editor underlines the token and keeps the cursor.
The mark leaves with the next edit, and an edit during the execution prevents the mark.

