# SQLN — Navigation and shortcuts

<!-- Agents: this file is long. Find a heading with scripts/doc-section.sh --toc docs/KEYMAP.md 2 (or --find 'text'), then read one section: scripts/doc-section.sh [--top] docs/KEYMAP.md 'heading'. -->

## State of this document

**Defined:** this document is approved.
It details the navigation and the shortcuts of the [plan](INITIAL_PLAN.md).
The plan remains the reference for the functional rules.

## Assistant commands

The palette includes `agentSessions`, `agentReview`, `agentDirect`, `agentStop`, `agentSqlToConsole`, `agentSqlClear`, `agentSession`, and `agentTasks`. They have no default shortcut.
`agentSqlToConsole` and `agentSqlClear` are available in an agent tab with placed SQL; its bar shows them as **New console** and **Clear**.
`agentSession` and `agentTasks` are available in an agent tab of a connected session; its bar shows them as **Access: level** and **Tasks N**. `agentTasks` needs an active task.
The MCP row shows the effective key of `agentSessions` or `agentReview`, and its **Stop** button runs `agentStop`.
Assign custom shortcuts through the existing key map. Availability and labels use the shared command catalog.
An edit proposal opens as an inline review in the editor. See [Review](#review).

## Choice criteria

1. Use keys that iTerm delivered in the `keytest` test.
2. Offer another path for each essential action.
3. Not depend only on `Ctrl`+arrows, `Home`, `End`, `PageUp`, or `PageDown`.
4. Keep the same execution actions in the conventional and Vim modes.

The `input` module applies the `keymap` field, and the application reads it from `config.json`.
**Defined:** the bar, the `F1` help, and the prefix options show the effective keys of the `keymap`.
Do not show removed shortcuts or actions unavailable in the current panel.
Double click on a table and click on a header were not tested in a real terminal.
`Shift+F5` and `Ctrl+Enter` were tested with simulated sequences in a PTY, not in iTerm.
The letters after `Ctrl+W` and `F1` were also not tested in iTerm.
Terminal.app and Linux terminals were also not tested.

## Focus regions

| Region | Role |
|---|---|
| Explorer | Connections, objects, and Scripts without connection |
| Main tabs | Open consoles, tables, diagrams, and compares |
| Editor | SQL text of the console |
| Filter bar | `WHERE` and `ORDER BY` fields of the table view |
| Grid | Rows of the result or of the table |
| Diagram | Boxes and lines of an ER diagram |
| Review | Changes of an inline review in the editor |
| Result tabs | Results and **Messages** of the console |
| Dialog | Question that blocks the other regions |

## Key priority

The application tests each key in this order and stops at the first match:

1. Open dialog.
2. Open suggestion list.
3. Active `Ctrl+W` prefix.
4. Text field in focus, such as editor, filter, or search.
5. Shortcuts of the focused panel.
6. Global shortcuts.

During text input, a character always becomes text.
A key without an action produces no effect and no message.

## `Ctrl+W` prefix

The prefix works in both modes, without terminal features.
After `Ctrl+W`, press one key. `Esc` cancels the prefix.
A window shows the options, in groups, while the prefix is active.
The window uses the effective keys of the `keymap`, and the hint bar shows `Ctrl+W …  Esc cancel`.

The window lists a command only when the command has an effect now and belongs to the panel of the cursor. A group without commands leaves the window.
The key of a command outside the window keeps its action, so the table below lists each key.

| Panel of the cursor | Commands of that panel only |
|---|---|
| Editor | Run, whole script, plan, format, comment, history, and the commands of the next row |
| Results | Rename, mode, database or schema, and connection change |
| Table and filter bar | None |
| Diagram | None |
| Review | The review commands |
| Explorer | None |

Each panel also lists these commands:

- The keys that move the focus from that panel.
- Next tab and previous tab, with a second tab.
- Close the tab, toggle the explorer, the explorer page, sessions of a source with sessions, the ER diagram and the compare of a source with tables, palette, help, Settings, reload, and quit.
- `x` during a run, `C` and `R` during a transaction, and only `R` in a failed transaction. These stay in the explorer, because the session stays occupied until the user acts.

Table and diagram tabs have no script or manual transaction, so `C` and `R` do not appear there.
Grid Apply controls its own short transaction.

| Key | Action |
|---|---|
| `h`, `j`, `k`, `l`, or arrows | Change panel |
| `n` and `p` | Next tab and previous tab |
| `o` and `i` | Go back and go forward through the tabs on screen, as `Alt+Left` and `Alt+Right` outside a text field |
| `N` | Rename the current console |
| `a` | Change or attach the console connection |
| `,` | Open Settings |
| `c` | Close the tab |
| `q` | Quit the application |
| `b` | Collapse or show the explorer |
| `Tab` | Open the page with the commands of the explorer |
| `Space` | Open the page with the commands of the current panel |
| `S` | Show the sessions of the connection of the tab |
| `L` | Show the lock waits of the connection of the tab |
| `D` | Show the ER diagram of the tab or of the row |
| `v` | Compare the tab or the row with another source |
| `F` | Follow a key of the row of a table tab |
| `u` | Show where the table or the column under the cursor is used |
| `K` | Show the columns of the table under the cursor in a window |
| `e` | Run |
| `s` | Whole script |
| `E` | Show the plan of the statement |
| `A` | Run the statement and show its plan |
| `M` | Explain the last error with AI, when available |
| `T` | Explain the plan on screen with AI, when available |
| `x` | Stop the script, table query, or file copy of the focused connection |
| `f` | Format the SQL |
| `/` | Comment or uncomment the lines |
| `m` | Switch between autocommit and manual |
| `C` | Commit |
| `R` | Rollback |
| `d` | Choose database or schema |
| `P` | Focus the parameters panel |
| `r` | Read the configuration again |
| `?` | Open help |
| `:` | Open the command palette |

`Ctrl+W C` and `Ctrl+W R` do not ask for confirmation, like the commit and rollback buttons.
`Ctrl+W N` uses uppercase `N` and does not replace `Ctrl+W n`.
`Alt+Left` and `Alt+Right` go back and forward through the tabs that were on screen, also after `F` follows a key. Each tab keeps its cursor. A closed tab is skipped. In the editor and in a text field, `Alt+Left` and `Alt+Right` move by word, so use `Ctrl+W o` and `Ctrl+W i` there.
`Ctrl+W H` uses uppercase `H` and does not replace `Ctrl+W h`.
`Ctrl+W h` and `Ctrl+W l` follow the screen. With **Explorer side** set to **Right** in `Settings > Appearance`, `Ctrl+W l` goes to the explorer and `Ctrl+W h` leaves it.
`Ctrl+W E` and `Ctrl+W A` use uppercase keys and do not replace `Ctrl+W e` and `Ctrl+W a`.
`Ctrl+W S` uses uppercase `S` and does not replace `Ctrl+W s`. With the focus in the explorer, it uses the connection of the row.
`Ctrl+W L` uses uppercase `L` and does not replace `Ctrl+W l`. It chooses the connection as `Ctrl+W S` does.
`Ctrl+W Q` opens the running queries of the connection, `Ctrl+W Z` its table sizes, `Ctrl+W U` its unused indexes, and `Ctrl+W W` its slowest statements. They choose the connection as `Ctrl+W S` does, and they work on PostgreSQL and MySQL only. In the running queries, `q` and `K` act on the session, as in the sessions tab.
`Ctrl+W D` uses uppercase `D` and does not replace `Ctrl+W d`. With the focus in the explorer, it uses the row, as `d` does. A table tab shows the diagram of its table, and a console shows its current schema.
`Ctrl+W P` uses uppercase `P` and does not replace `Ctrl+W p`. It focuses the parameters panel when the editor text has parameters.
`Ctrl+W F` uses uppercase `F`. It acts as `F` in the grid of a table tab, and it gives the reason in another tab.
`Ctrl+W u` and `Ctrl+W K` read the name under the cursor of the editor, or the table, view, or column row of the explorer. `Ctrl+W K` uses uppercase `K`.
`Ctrl+W v` opens the dialog of a compare. With the focus in the explorer, it uses the row, as `c` does. A table tab gives its table (**Data**), a console gives its current schema (**Structure**), a diagram gives its focus, and a compare tab opens the dialog with its own sides.

`Ctrl+W Tab` opens a second page of the menu. The page lists the commands of the explorer that act on the current row, with the keys of the explorer, so `Ctrl+W Tab n` is the `n` of the explorer.
The page works from any panel, and its title names the row that the commands act on. `Esc` closes it, and a key without a command closes it too.
The keys of the page do not change `Ctrl+W n` or any other key of the prefix.

`Ctrl+W Space` opens the commands of the current panel: editor, results, table, diagram, compare, or explorer.
The page uses the effective panel shortcuts. For example, `Ctrl+W Space Ctrl+C` copies the current grid cell in conventional mode.
In Vim mode, use `Ctrl+W Space y` for that action. A configured sequence works on the page too.
`Esc` or an unmatched key closes the page without sending that key to the editor.
The editor page includes save, find, suggestions, undo, redo, selection, and clipboard commands.
The grid page includes filter, sort, load more, pages, column widths, selection, export, and import when available.
A command without an assigned shortcut stays in the palette, but has no row on the panel page.
The pages do not change the meaning of existing prefix keys, such as `Ctrl+W f` for format.
The console list offers the rename action with `r`.
The connection change asks for confirmation and does not run SQL. The rules are in section 12 of the plan.
The main tabs follow the opening order, without groups by type.
Closing the last console with an open table does not create another console tab.
Closing the last tab shows the home screen. Only `Ctrl+W q` ends the application.
On the home screen, the commands of a tab have no effect, and the `Ctrl+W` menu and the palette hide them.

In the conventional mode, `Ctrl+W` does not close the tab, unlike many IDEs.
The prefix is the common path to both modes, and the terminal delivers that key.

## Global actions

Run labels follow the editor state: **Run selection** with a selection, otherwise **Run statement**.
**Run script** ignores the selection. Buttons, the palette, the prefix menu, and hints use these scopes.
The preview row shows executable line numbers before execution. Existing shortcuts and confirmations stay unchanged.
The home screen shows task shortcuts from the key map, including custom SQL-file shortcuts.
For an unbound task, `→` after the palette shortcut means to choose the named command there.

| Action | Shortcut | Alternative |
|---|---|---|
| Run | `Ctrl+Enter` | `F5` or `Ctrl+W e` |
| Whole script | `Shift+F5` | `Ctrl+W s` |
| Smallest subquery at the cursor | Command palette: **Run subquery** | Configurable shortcut |
| Show the plan of the statement | `Ctrl+W E` | Command palette |
| Run the statement and show its plan | `Ctrl+W A` | Command palette |
| Explain the last error with AI | `Ctrl+W M` | Command palette |
| Explain the plan on screen with AI | `Ctrl+W T` | Command palette |
| Stop script | `Ctrl+W x` | **Stop script** button |
| Format the SQL | `Ctrl+W f` | Command palette |
| Comment or uncomment the lines | `Ctrl+W /` | `Ctrl+/` or command palette |
| Query history | `Ctrl+W H` | Command palette |
| Open the table or object under the cursor | `Ctrl+W O` | Command palette |
| Where the table or the column is used | `Ctrl+W u` | Command palette |
| Columns of the table under the cursor | `Ctrl+W K` | Command palette |
| Help | `F1` | `Ctrl+W ?` |
| Command palette | `Ctrl+P` | `Ctrl+W :` |
| Search every connection | `Ctrl+W G` | Command palette |
| Quit | `Ctrl+W q` | Command palette |

**Run subquery** ignores the selection and asks before it runs the smallest complete parenthesized `SELECT` or `WITH` query.
It keeps the original text without the outer parentheses. It does not add outer aliases or CTE dependencies.
Missing dependencies produce the normal database error. No matching subquery runs nothing.
Use `runSubquery` to assign its shortcut in settings. It has no default shortcut.

`Ctrl+Enter` needs keyboard enhancement in the terminal.
At startup, the application detects that feature and shows the available path in the hint bar.

The palette lists the functional actions available in the current state, including editor and grid commands.
It also lists the relations of the catalogs in memory, such as `Table: public.users — prod`, and the saved consoles. A choice opens or selects the tab, and the palette connects nothing.
Basic cursor and view movements stay in `F1` help. The list has no duplicate local and global versions of an action.
Stop and transaction commands come first when needed. Panel commands come before other application commands.
Type to filter by words in the name, shortcut, action name, or technical aliases such as `EXPLAIN`, `DDL`, and `Mermaid`.
`Up` and `Down` move the line, `Enter` runs, `Esc` closes, and a click runs the line.
An action without a key stays in the list. A panel key appears only where it works.
Explorer row commands appear only with focus in the explorer, and name their target.

**Search every connection** (`Ctrl+W G`) opens the palette window with other rows: the tables, views, columns, and objects of the catalogs in memory, the saved consoles of all connections by name and text, and the history of all connections. The first rows come from memory. A background task reads the console files and the history, and the title says so until it ends.
The words `@table`, `@column`, `@object`, `@console`, `@history`, and `@snippet` narrow the list to one kind of row. `Enter` on a snippet inserts its text at the cursor and runs nothing; the palette commands **Insert a snippet at the cursor** and **Save the selection as a snippet** have no key. A console file above 256 KiB matches by name only, and the history reads its last 2000 statements.
`Enter` opens a table or a column's table, a saved console, or an object's DDL in a new console. A history row opens a new console with the statement on its connection, and nothing runs. A row of a connection without a loaded catalog does not exist: connect the source to see its tables.
Add connection and scripts without a connection remain global. `Ctrl+W Tab` remains the explicit cross-panel explorer path.
Apply filters and Clear filters also appear in the palette, without default shortcuts.
`Ctrl+P` has priority over the `MoveUp` of EdTUI during input in the Vim mode.

The comment action acts on the selection or on the cursor line, with `-- ` in SQL and `# ` in Redis and Kafka.
A selection that ends at column 0 leaves that line out. If all lines have the comment, the action removes it.
A terminal without keyboard enhancement sends `Ctrl+/` as the byte of `Ctrl+7`, so both keys do the same action.
`Ctrl+/` is not in the `keytest` record. Use `Ctrl+W /` if the terminal does not deliver that key.

`Ctrl+C` does not end the application and does not stop the script.
In the editor, it copies a selection and does nothing without one.
In a grid, it copies the selection or the current cell.

## Hint row

The hint row keeps one line and uses the current terminal width.
It reserves the palette shortcut before fitting other whole commands. Wider screens show more available commands.
The order is fixed by context, not by a usage history. Custom shortcuts use their actual display width.

| Context | First commands, after Stop or transaction actions |
|---|---|
| Editor | Run, script, results, find, suggestions, format, history, plan, comment |
| Results | Clear selection, copy, value, find, row, editor, export, result tabs |
| Table | Clear selection, copy, value, find, filter, sort, row, follow key, more, pages, export, structure |
| Connection | Open console, new console, expand/collapse, refresh, edit, filter |
| Table in explorer | Open data, structure, columns, refresh, filter, copy name, SQL/DDL, diagram, compare |
| Sessions | Reload, copy, value, find, row; cancel query and end session come later |
| Compare | Open script, copy script, row, find, copy, value, reload |
| Diagram | Data, structure, key columns, Mermaid, reload |
| Review | Accept, reject, next, accept all, reject all, later or reject |

Dialogs, forms, searches, and suggestion lists keep their own instructions.
Status and progress messages can temporarily replace the hint row.

## Editor

| Action | Conventional | Vim |
|---|---|---|
| Insert mode | Always active | `i`, `a`, and `o` |
| Leave insert | No effect | `Esc` |
| Undo | `Ctrl+Z` | `u` |
| Redo | `Ctrl+Y` or `Ctrl+Shift+Z` | `Ctrl+R` |
| Select | `Shift`+arrows | `v` |
| Select all | `Ctrl+A` | `ggVG` |
| Copy, cut, and paste | `Ctrl+C`, `Ctrl+X`, and `Ctrl+V` | `y`, `d`, and `p` |
| Move by word | `Alt`+arrows | `w` and `b` |
| Search | `Ctrl+F` | `/` |
| Replace | `Ctrl+F`, then `Tab` | `Ctrl+F`, then `Tab` |
| Suggestions | `Ctrl+Space` | `Ctrl+Space` |
| Complete with AI | Select the AI row with `Up`, then use the suggestion acceptance key | Same; explicit opening also works in normal and visual modes when enabled |
| Complete with AI with a request | Select the request row with `Up`, `Up`, then use the suggestion acceptance key | Same; `Enter` sends the dialog, `Esc` cancels |
| Save now | `Ctrl+S` | `Ctrl+S` |

AI completion has no separate default shortcut. Configure `editorAiComplete`, `editorAiCompleteRequest`, `editorAiAccept`, `editorAiReject`, and `editorAiCancel` as needed.
An AI response opens an inline review. See [Review](#review). During a request, `Esc` or Cancel stops only AI work.
See [AI completion](AI_COMPLETION.md).

The list opens when you type a name or a dot, and `Ctrl+Space` opens the list without a prefix.
In the Vim mode, the list works only during insert.
With suggestions open, `Tab` accepts, `Enter` breaks the line, and `Esc` closes the list.
The **Autocomplete** option of the Settings dialog (`suggestionKeys`) changes the key that accepts: `tab` (default), `enter`, or `both`. The key that does not accept keeps its effect.
The arrows walk the list while it is open.

In the search bar:

| Action | Key |
|---|---|
| Change field | `Tab` and `Shift+Tab` |
| Next match | `Enter` in the search field, or `Down` |
| Previous match | `Up` |
| Replace the current match | `Enter` in the replace field |
| Replace all | `Ctrl+A` in the replace field |
| Close the bar | `Esc` |

On macOS, the terminal handles `Cmd+C` and `Cmd+V`.
`Cmd+V` reaches the application as a paste.
`Cmd+C` copies the terminal selection, not the editor selection.

## Parameters panel

The panel appears under the editor when the SQL holds `:name` parameters.

| Action | Key |
|---|---|
| Focus the panel | `Ctrl+W P` |
| Next and previous field | `Down` and `Up` |
| Next and previous column | `Tab` and `Shift+Tab` |
| Change the type | `Enter` or `Space` on the type |
| Mark empty text as set | `Enter` on the value |
| Toggle Set and Unset | `Enter` or `Space` on the state |
| Edit the value | Type on the value column |
| Return to the editor | `Esc` |
| Collapse and expand | Click on the title, or `Ctrl+W P` again after collapse |

A run asks for the fields without a value: the focus moves to the first one.
The type chooses Text, Number, Boolean, or NULL. Values stay in the panel and never change the editor text.

## Explorer

| Action | Conventional | Vim |
|---|---|---|
| Move | Arrows | `j` and `k` |
| Collapse and expand | `Left` and `Right` | `h` and `l` |
| Open | `Enter` | `Enter` |
| New console | `n` | `n` |
| Refresh catalog | `r` | `r` |
| Disconnect | `D` | `D` |
| Add connection | `a` | `a` |
| Edit connection | `e` | `e` |
| Delete the saved password | `p` | `p` |
| Delete, with confirmation | `Delete` | `x` |
| Scripts without connection | `s` | `s` |
| Show the structure | `i` | `i` |
| Show the ER diagram | `d` | `d` |
| Compare the structure or the data with another source | `c` | `c` |
| Open the table form: change the table, or make a new table in the schema | `T` | `T` |
| Show the sessions of the server | `S` | `S` |
| Show the lock waits of the server | `L` | `L` |
| Show the running queries of the server | `Q` | `Q` |
| Show the table sizes of the server | `Z` | `Z` |
| Show the unused indexes of the server | `U` | `U` |
| Show the statements that cost the most on the server | `W` | `W` |
| Generate SQL or the DDL | `g` | `g` |
| Import a file to the table of the row | `I` | `I` |
| Copy the row name | `y` or `Ctrl+C` | `y` or `Ctrl+C` |
| Move the connection or folder up or down | `Alt+Up` and `Alt+Down` | `Alt+Up` and `Alt+Down`, or `K` and `J` |
| Move the connection to a folder | `m` | `m` |
| Filter tables, views, and other objects | `/` or `Ctrl+F` | `/` or `Ctrl+F` |
| Clear the filter | `Esc` | `Esc` |

`Enter` on a connection selects the first open console of it or creates a console.
A list of more than 50 relations, metrics, or objects shows the first 50 and the row `… 70 more`. `Enter`, `Right`, or a click on that row shows the next 50. The filter still finds every item.
A name that does not fit ends with `…`. On that row, the status line shows the full name.
Under a schema, the groups **Routines**, **Sequences**, **Triggers**, and **Types** follow the tables and views. `Right` or `Enter` opens a group.
`Enter` on an object, or a double click, reads its DDL and opens it in a new console. `g` on an object lists only **DDL**, and `g` on a table or a view lists **DDL** after the templates.
`y` on an object copies its name without the arguments of a routine or the table of a trigger. `i`, `d`, `c`, and `I` do not act on an object.
`n` opens the console list of the connection, with **+ New console** on the first line. Without saved consoles, `n` creates a console.
In the list, `Enter` picks the row, `Delete` (or `x` in the Vim mode) removes the script of the row, and `Esc` cancels.
`s` opens the list of scripts without connection, with the same keys.
A connection with consoles shows a **Consoles** node above its schemas. The node starts closed, and `Right` opens it.
The node lists the saved consoles, the newest first, and then the open consoles without a file. A console with a tab shows the `(open)` mark.
On a console row, `Enter` opens the console or selects its tab, and a double click does the same.
On a console row, `r` renames the console. An open console renames its tab.
On a console row, `Delete` (or `x` in the Vim mode) removes the script, after a question. An open console refuses, and the connection stays.
The **Consoles** node needs no session, so a failed catalog does not hide it. `r` on another row also reads the list of consoles again.
On a schema, `Enter` opens or closes the row.
On a table or a view, `Enter` opens the table view, or selects its tab when it already exists.
`Right` and `Left` open and close the columns of a table.
`i` opens the structure of the row: table, view, column, schema, or connection.
In the grid of a table, `i` opens the structure of that table.
In the structure tab of a table, `[` and `]` switch the section. In the other table tabs, those keys change the page.
`S` opens the sessions of the server of the row. SQLite, Redis, and Valkey refuse it with a reason.
`L` opens the lock waits of the server of the row, with the same sources and refusals as `S`. `Q`, `Z`, `U`, and `W` open its running queries, table sizes, unused indexes, and slowest statements, on PostgreSQL and MySQL only.
`d` opens the ER diagram of the row. A schema shows all its tables. A table shows the table and the tables that its foreign keys join, one step away. A column shows the diagram of its table. A connection shows its current schema: before its catalog, `d` reads the catalog, and the diagram opens when it arrives. A view, and Redis or Valkey, refuse it with a reason.
`c` opens the dialog of a compare, with the row as the source: a connection gives its current schema, and a table or a column gives its table. A table starts a data compare, and a connection or a schema starts a structure compare. A view, a console row, and Redis or Valkey refuse it with a reason. The hint line can show `c compare` where the command is available, if the terminal has enough width. The key is also in the `Ctrl+W Tab` page, and `Ctrl+W v` acts from any panel.
The hint line changes with the cursor row and terminal width. It reserves the palette shortcut and fits whole commands in priority order.
`Ctrl+W Tab` lists the bound explorer commands, and `F1` shows the guide and the key reference. The connection commands appear on the connection line, but the keys act on any line of it, except `r` and `Delete` on a console row.
The labels say the object of the command, such as `n new console` and `a add connection`.
A command that does not fit leaves the line, and the key keeps acting.

`Alt+Up` and `Alt+Down` swap the connection or folder with its neighbor at the same level: in its folder, or at the top level of its scope. A folder moves with its connections. The global connections stay above the project connections, so a move never crosses that edge. The order goes to `config.json` at once.
`m` opens a list: **+ New folder**, **No folder** for a connection in a folder, and the other folders of the scope. A connection that enters a folder goes to its end, and **No folder** puts it after its folder.
On a folder row, `Enter`, `Right`, and `Left` open and close the folder, `e` renames it, and `Delete` removes the folder after a question. Its connections stay. A new name that another folder uses joins the two folders. The folders that you close stay closed at the next start.
The filtered tree shows no folders, and a move asks you to clear the filter first.

`p` erases the saved password of the connection, with a confirmation. The hint appears only when a password is saved.
`g` opens the list of SQL templates of a table, a view, or the table of a column. The text goes to the cursor of the console of the connection and does not run. Redis has no templates.
`y` copies the row name, without quotes.

### Tree filter

The filter lists tables, views, and other objects that match each word, by their label or schema name. It leaves out consoles and columns. It reads only the in-memory catalogs and does not open connections.

| Action | Key in the field |
|---|---|
| Open the table or the DDL of the object under the cursor | `Enter` |
| Move between relations and other objects | `Up` and `Down` |
| Go to the filtered tree | `Tab` |
| Cancel and return the cursor | `Esc` |

The filter stays after you open a table or object. In the filtered tree, the explorer keys act, except `Left` and `Right`. `/` returns to the field, and `Esc` clears the filter with the cursor on the same row.
`Enter` or `Tab` with an empty field close the filter.

## Connection form

The form has a sidebar with the sections General, Address, Credentials, Security, and Options. A section without fields stays out of the sidebar. `Tab` walks the sidebar, the fields of the open section, and the buttons. Each section shows the buttons.

| Action | Key |
|---|---|
| Change section, in the sidebar | `Up` and `Down`; in the Vim mode, also `j` and `k`; or a click on the section |
| Next field | `Tab`, or `Enter` in a field; outside the sidebar, also `Down` |
| Previous field | `Shift+Tab`; outside the sidebar, also `Up` |
| Change an option | `Left` and `Right`; in the Vim mode, also `h` and `l` |
| Toggle **Read only** | `Space`, `Left`, or `Right` |
| Press a button | `Enter` |
| Cancel | `Esc` |

A save or a test with a bad value opens the section of that field and puts the focus on it.

In a text field, every letter becomes text.
In the Vim mode, `j` and `k` change field only outside text fields.

## Settings

Focus starts on the sidebar. `Tab` walks the sidebar, the scope, the fields of the open section, and the buttons.

| Action | Key |
|---|---|
| Change section, in the sidebar | `Up` and `Down`; in the Vim mode, also `j` and `k` |
| Next field | `Tab`, or `Enter` in a field; outside the sidebar, also `Down` |
| Previous field | `Shift+Tab`; outside the sidebar, also `Up` |
| Change an option | `Left` and `Right`; in the Vim mode, also `h` and `l` |
| Press a button | `Enter` |
| Save, from each field | `Ctrl+S`, or `Enter` on **Save**. During the edit of a theme, press **Done** or **Back** first |
| Cancel | `Esc` |

## Password prompt

The password stays masked, including during paste. Save starts unchecked.

| Action | Key |
|---|---|
| Enter password | Type or paste in the field |
| Next field | `Tab` or `Down` |
| Previous field | `Shift+Tab` or `Up` |
| Toggle save in the vault | `Space` or `Enter` on the option |
| Connect | `Enter` in the password field or on the **Connect** button |
| Cancel without starting the operation | `Esc` or **Cancel** button |

Outside the password field, the horizontal arrows change focus.
In the Vim mode, `h/k` and `j/l` also change focus outside the field.
Inside the field, those letters always become text.
The mouse selects the field, toggles the option, or presses a button.
If the vault fails, the session option does not offer global storage in plain text.

## Grid

| Action | Conventional | Vim |
|---|---|---|
| Move | Arrows | `h`, `j`, `k`, and `l` |
| First and last row | `Alt+Up` and `Alt+Down` | `gg` and `G` |
| First and last column | `Home` and `End` | `0` and `$` |
| Select | `Shift`+arrows | `v` |
| Select all | `Ctrl+A` | `ggVG` |
| Copy as TSV | `Ctrl+C` | `y` |
| Copy as another format | `C` | `C` |
| Export to a file | `e` | `e` |
| Import a file, in a table tab | `I` | `I` |
| Edit a table cell | `F2` | `F2` |
| Set a table cell to NULL | `Ctrl+N` | `Ctrl+N` |
| Add a row for insert | `n` | `n` |
| Mark the row for delete, or remove a pending row | `d` | `d` |
| Review pending changes | `Ctrl+R` | `Ctrl+R` |
| Review and apply pending changes | `Ctrl+S` | `Ctrl+S` |
| Discard pending changes, with confirmation | `Ctrl+D` | `Ctrl+D` |
| Clear the selection | `Esc` | `Esc` |
| Open value | `Enter` | `Enter` |
| Open the row vertically | `r` | `r` |
| Profile the current column | `p` | `p` |
| Draw a bar or line chart | `b` | `b` |
| Format the column: color scale, negative values, or values equal to the cell | `M` | `M` |
| Compare with another result tab, console only | `D` | `D` |
| Run the statement on another connection and compare, console only | `X` | `X` |
| Search in the loaded rows | `Ctrl+F` | `/` |
| Shrink and grow the column | `<` and `>` | `<` and `>` |
| Automatic column width | `=` | `=` |
| Freeze the columns up to the cursor, console only | `z` | `z` |
| Hide the column, console only | `H` | `H` |
| Show all the columns, console only | Command palette: **Show all columns** | Command palette |
| Move the column left and right, console only | `{` and `}` | `{` and `}` |
| Expand the JSON objects of the column into columns, console only | `J` | `J` |
| Close the result | `x` or `Delete` | `x` or `Delete` |
| Previous and next result | `[` and `]` | `[` and `]` |
| Read a tab without a filter again | `R` | `R` |
| Cancel the query, in a sessions tab | `q` | `q` |
| End the session, in a sessions tab | `K` | `K` |

`q` and `K` act on the session under the cursor, and they ask first. A read-only connection refuses them.
`R` serves a structure, a key, and a sessions tab. A table tab uses **Apply filters**.
Without a selection, `Ctrl+C` copies the current cell.
In a Loki range bar, Tab goes from **Range** to **Step** to **Limit**. Shift+Tab goes back. Enter runs the query, and Esc goes back to the grid.

In a Loki live grid, Enter on a `labels` cell opens its full value.

`C` opens **Copy as** with the same cells: CSV, JSON, Markdown table, SQL `INSERT`, and `IN (...)` list. Redis, Kafka, MongoDB, Elasticsearch, Prometheus, Loki, and Cassandra/ScyllaDB offer no `INSERT` and no list. A console result writes `INSERT INTO table_name`.
`z`, `H`, `{`, and `}` change only the view of the result: the order and the visible columns. The rows, the export, and the statement stay. `Ctrl+C` and **Copy as** follow the view and skip a hidden column; **Export** writes all the columns in the order of the database. `z` freezes the columns up to the cursor, so they stay at the left during a horizontal scroll; `z` again on the last frozen column unfreezes them. The last visible column does not hide and does not freeze. A new run of the statement keeps the view when the column names stay the same. The status line shows "N columns not shown" while a column is hidden.
`J` reads the first level of the JSON objects of the column in the loaded rows and opens a new result tab with one column for each key, `<column>.<key>`, in the order of their first appearance, up to 64 keys. A value that is not an object gives `NULL`. The new tab does not run again. `J` on an object column of the new tab adds the keys of the next level, and leaves out a key that is already a column.
With two or more cells selected, the status line shows their count, and for the numbers their sum, average, minimum, and maximum. A hidden value counts only as a cell. On a cell with a date and time, the status line shows the relative time, and `r` adds the local time; a time without a zone shows `no zone`.
`M` formats the column of the cursor for this session: **Color scale** puts a step mark `▁▂▃▅▇` before each number, **Negative values** marks the values under zero, **Values equal to this cell** marks the same values, and **Clear the format** removes it. A new run of the statement keeps the format of each column that stays. A scale and negative values need a column of numbers.
The result that still receives rows does not close, and the **Messages** tab does not either.
On a PromQL result, `f` goes to **Range** and `o` goes to **Step**. `Tab` changes the field. Press `Esc` or click the grid to move the focus back to the grid. Press `Enter` to run the query again with the clause. `F1` opens the key guide from either field.

The analysis actions are `gridProfile`, `gridChart`, `gridComparePrevious`, and `gridCompareConnection`.
The palette, panel menu, and hints use the effective shortcuts and the same availability checks.
Profiles and charts read loaded rows only. Pending edits block them. `gridComparePrevious` opens its differences in a read-only `Diff` result tab. `gridCompareConnection` first runs the statement of the result on another connection of the same kind, in a new tab named after that connection, then asks for the key columns.
Charts ask for Bar or Line, then X and Y columns. They preserve order and show repeated X occurrences separately.

In a console result, `gridView` (`V`) switches between the grid and the chart view, `chartKind` (`t`) shows the next chart type that fits the columns and names it in the status line, `chartShowAll` (`a`) shows all the hidden series of the chart and confirms it in the status line, and `chartColumns` (`B`) opens the panel of the chart columns at the right of the chart.
In the panel, the keys are the same in both maps, and `j`, `k`, `h`, `l` also work in Vim mode:

| Action | Key |
|---|---|
| Move between the rows and the buttons | `Up` and `Down`, or the mouse wheel |
| Change the choice of a row; move the pointer of **Values** or **Series** | `Left` and `Right`, or a click on the row |
| Mark or clear the column under the pointer of **Values** or **Series** | `Space`, or a click on the row |
| Apply the chart | `Enter`, or a click on **Apply** |
| Restore the chart from before the panel | `Esc`, or a click on **Cancel** |

Each change redraws the chart under the panel. A choice that makes no chart keeps the panel open with its reason. A click out of the panel does nothing while it is open.
On the count chart of a Loki log result, `chartServerCount` (no default key) runs a count of all the lines on the server and opens it as a chart in a new tab.
In the chart view, `gridLeft` and `gridRight` move the cursor over the points, `gridFirstColumn` and `gridLastColumn` go to the ends, `gridUp` and `gridDown` select a series of lines or of grouped bars, `gridOpenValue` hides or shows it, `gridClearSelection` removes the cursor, `gridCopy` copies the point under the cursor, and `gridFocusFilter` (`f`) and `gridFocusOrder` (`o`) focus the fields of the range bar.
Comparison asks for another complete result tab with the same columns, then for key columns: Enter toggles a column, and the first row starts the comparison.
Esc cancels any choice. Mouse clicks select choices. Retention is optional and keeps one previous complete result in memory.
Only one complete data result per execution can be compared; duplicate keys cancel the report.
Failures and memory limits show a reason and cancel without partial output or another query.

In analysis reports, the value window, and the row window, the keys are the same in both maps:

| Action | Key |
|---|---|
| Scroll | `Up` and `Down`, `j` and `k`, PageUp/PageDown, or the mouse wheel |
| Toggle JSON formatting, or Hex/Text of a binary value, in the value window | `f` |
| Edit the cell of a table value or row window | `F2` |
| Change row, in the row window | `Left` and `Right`, or `h` and `l` |
| Select text | `Shift` + arrows or a mouse drag |
| Find text in a value, row, or report window | `Ctrl+F` or the configured editor Find key |
| Next or previous match while finding | `Enter` / `Shift+Enter`, or `Down` / `Up` |
| Close the search first | `Esc` |
| Copy selected text, or all text without a selection | `Ctrl+C` |
| Close | `Esc` or `Enter` |

Grid editing requires a writable table with a primary key. Key, identity, generated, and bit columns remain protected. Binary columns edit as hex text, and a table value or row window edits its cell with `F2`.
The action names are `gridEditCell`, `gridSetNull`, `gridNewRow`, `gridDeleteRow`, `gridRevertCell`, `gridPaste`, `gridReviewEdits`, `gridSaveEdits`, and `gridDiscardEdits`.
`u` restores the cell of the cursor to its original value, or clears one column of a pending insert row.
`Ctrl+V` and a terminal paste read a TSV block and apply it as pending changes at the cursor or the top left of the selection, without writing to the database.
The palette and panel menu show their effective shortcuts.
Pending changes disable copy, export, import, filters, sorting, reload, key navigation, and page changes.
A new pending row shows `+` beside its number, a row marked for delete shows `-`, and an empty cell of a pending row uses the table default.
The `autoRefresh` action, with no default shortcut, opens the interval dialog of the tab on screen: a console repeats its last run, and a table reads its page again. Reads only, and a failed repetition turns it off.

In the cell editor, `F2` or `Ctrl+S` keeps the value locally, without a database write.
`Tab` selects the editor or buttons; the mouse selects and activates buttons.
Conventional `Esc` cancels. In Vim insert mode, `Esc` first selects normal mode.
The editor respects configured editor commands. Global application commands do not leave the modal.
**Format JSON** uses the `formatSql` binding (`Ctrl+W f` by default) or its button, without keeping or saving the value.
The JSON status names the error line and column. The check does not add a save restriction.
`Esc` closes a search before it cancels editing. Selection counts use Unicode characters, not bytes.
In the review, arrows and PageUp/PageDown scroll; `F2` or `Ctrl+S` applies; `Esc` cancels.
Production asks for confirmation after review.

In the **Messages** tab, the arrows walk the text.

`e` opens the export. The palette offers the same action, also with focus in the editor.
Without a result, in the **Messages** tab, or with a busy tab, the key does nothing.

In the export:

| Action | Key |
|---|---|
| Next field | `Tab` or `Enter` |
| Change the format, in the sidebar | `Up` and `Down` |
| Change a choice | `Left` and `Right` |
| Open the file browser, in the **File** field | `Ctrl+O` |
| Press **Export** or **Cancel** | `Enter` on the button |
| Cancel | `Esc` |

Only the **Export** button exports.

`I` opens the import of the table. In the explorer, it first opens the table of the row.
A view, a read-only connection, Redis, a structure tab, or a busy tab has no import, and the key does nothing.

In the import:

| Action | Key |
|---|---|
| Next field | `Tab` or `Enter` |
| Open another section, in the sidebar | `Up` and `Down` |
| Change a choice | `Left` and `Right` |
| Open the file explorer, in the **File** and **Log file** fields | `Ctrl+O` |
| Select a table column, in **Columns** | `Up` and `Down` |
| Change its file column, in **Columns** | `Left` and `Right` |
| Mark a column of the key, in **Columns** | `Space` |
| Change the type of a column, in **Columns** with **A new table** | `Left` and `Right` |
| Scroll the rows and the columns, in **Preview** | Arrows |
| Press **Import** or **Cancel** | `Enter` on the button |
| Cancel | `Esc` |

The file field reads the file when the focus leaves it.
Only the **Import** button imports.

`Ctrl+O` also opens the explorer in the path fields of the connection form.

In the **Key** field of the transfer window, `Ctrl+O` lists the columns of the target table: `Space` marks a column and `Enter` writes the marked names in the field.

In the **Startup SQL** field of the connection form, `Ctrl+O` opens a window of several lines: `Ctrl+S` keeps the text and `Esc` closes without a change.
The **Schemas** or **Databases** field opens a server list instead, as described below.

In the file explorer, the keys are the same in both maps:

| Action | Key |
|---|---|
| Filter the names | Type the text |
| Show hidden names | Filter that starts with `.` |
| Move the cursor | `Up`, `Down`, `PageUp`, and `PageDown` |
| Open the row | `Enter` |
| Enter the folder, with an empty filter | `Right` |
| Go up one folder, with an empty filter | `Left` or `Backspace` |
| Go to the home folder, with an empty filter | `~` |
| Close without changing the field | `Esc` |

With the mouse, a click moves the cursor, and a double click opens the row.

In the **Schemas** field of the connection form (**Databases** in MySQL and Redis), `Ctrl+O` or the `...` button opens the list of the server:

| Action | Key |
|---|---|
| Filter the names | Type the text |
| Move the cursor | `Up` and `Down` |
| Add or remove the mark | `Space`, or a click |
| Write the marked names in the field | `Enter` |
| Close without changing the field | `Esc` |

In the grid search:

| Action | Key |
|---|---|
| Next match | `Enter` or `Down` |
| Previous match | `Up` |
| Close the bar | `Esc` |

In the table view, the grid also offers:

| Action | Key |
|---|---|
| Focus `WHERE` | `f` |
| Focus `ORDER BY` | `o` |
| Sort by the current column, as a click on its header | `s` |
| Load more | `m` |
| Count the rows of the applied filter | `c` |
| Follow a key of the current row | `F` |
| Show the row that a key of the current row reaches | `P` |
| Keep the rows with the value of the cell | `+` |
| Leave out the rows with the value of the cell | `-` |
| Previous and next page | `[` and `]` |

`F` lists the keys of the row: `→` for a key that leaves the table, and `←` for a key of another table that reads the row. The keys of the column of the cursor come first.
With one key, `F` goes there at once. A key with `NULL` in the row stays out. A view, a structure, and a sessions tab have no key to follow.
`P` chooses a key as `F` does, but it reads the row that the key reaches and shows it in a window. The table tab stays. In the window, `Enter` opens the rows of the other table, as `F` does, and `Esc` closes it.

`+` and `-` add a condition on the cell to the `WHERE` field with `AND`, and they read the table. A `NULL` cell gives `IS NULL` or `IS NOT NULL`. `-` writes `<>`, so it also leaves out the rows with `NULL`. Both serve the tables of SQL sources.

## Filter bar

| Action | Key |
|---|---|
| Accept suggestion | `Tab`, or the key of the **Autocomplete** option |
| Apply the fields | `Enter` |
| Change field | `Shift+Tab`, or `Tab` without suggestions |
| Open the suggestions | `Ctrl+Space`, or when you type a name |
| Close the suggestions | `Esc` |
| Return to the grid | `Esc`, with the suggestions closed |

`Ctrl+W k` goes to the `WHERE` field, and `Ctrl+W j` returns to the grid.
In table tabs, script and manual transaction actions have no effect. Grid Apply owns its short transaction.
Those actions are `F5`, `Shift+F5`, `Ctrl+W e`, `Ctrl+W s`, `Ctrl+W E`, `Ctrl+W A`, `Ctrl+W m`, `Ctrl+W C`, `Ctrl+W R`, and `Ctrl+W d`.
In the table grid, `x` and `Delete` also have no effect.
`Ctrl+W c` closes the table tab and frees its data.

## Diagram

| Action | Conventional | Vim |
|---|---|---|
| Select the nearest table in a direction | Arrows | `h`, `j`, `k`, and `l` |
| Move the view | `Shift`+arrows | `Shift`+arrows |
| Move the view by one page | `PageUp` and `PageDown` | `PageUp` and `PageDown` |
| Open the data of the selected table | `Enter` | `Enter` |
| Show the structure of the selected table | `i` | `i` |
| Show only the key columns, or all the columns | `K` | `K` |
| Show more or fewer columns in the boxes | `+` and `-` | `+` and `-` |
| Search the tables and columns by name | `/` | `/` |
| Go to the next or the previous match | `n` and `N` | `n` and `N` |
| Save the diagram as an SVG file | `e` | `e` |
| Copy the diagram as Mermaid text | `y` | `y` |
| Read the diagram again | `R` | `R` |

An arrow selects the nearest box that starts past the edge of the selected box in that direction. The view follows the selection.
A key column is a column of the primary key, of a foreign key, or that a foreign key reads.
`y` copies the `erDiagram` text of the boxes on screen, so with **keys only** the text has only the key columns.
`+` and `-` step through three levels: names only, key columns, and all columns. `K` toggles between the key columns and all columns.
`/` opens a search line. It matches the names of the tables and of their columns, without case. While you type, the keys are text: `Enter` keeps the matches and gives the keys back to the diagram, `Enter` without text closes the search, and `Esc` closes it. A box that matches shows its name in `[brackets]`, and `n` and `N` select the next and the previous match. Without a search, they show the reason in the status bar.
`e` asks for the name of a new SVG file. A file that exists is never overwritten: the prompt stays open with the reason. The picture has the level of detail on screen.
`Ctrl+W x` stops a read. `Ctrl+W c` closes the diagram tab. The script and transaction actions have no effect.

## Review

An inline review of an AI response or an agent proposal uses these keys while the editor has the focus. They are the same in both modes.

| Action | Name | Key |
|---|---|---|
| Accept the current change | `reviewAccept` | `a` or `Tab` |
| Reject the current change | `reviewReject` | `r` |
| Accept all changes | `reviewAcceptAll` | `A` |
| Reject all changes | `reviewRejectAll` | `R` |
| Next change | `reviewNext` | `Down`, `j`, or `]` |
| Previous change | `reviewPrevious` | `Up`, `k`, or `[` |
| Close: **Later** for an agent proposal | `reviewClose` | `Esc` |
| Move the view | — | `PageUp`, `PageDown`, `Left`, and `Right` |

Ghost text takes only the keys of `reviewAccept` that are not characters, such as `Tab`, and `reviewClose`. Every other key goes to the editor and keeps the ghost text, so the editor stays editable around it. A character never decides: it is text, and an edit of the anchor line closes the ghost of that line.
With several ghosts, the decide keys act on the ghost at the line of the cursor. `reviewClose` (`Esc`) ends the request of that line, or rejects its ghost; with several requests, the bar button **Cancel** ends them all.
In a diff of an agent proposal, the editor is read only: the AI requests of the console end, and new requests refuse until the review closes.
`editorAiAccept` and `editorAiReject` decide the ghost at the line of the cursor.

## Compare

The compare tab uses the keys of the grid, except the keys of a table view, of the import, and of the list of results.

| Action | Conventional | Vim |
|---|---|---|
| Open the sync script in a new console | `S` | `S` |
| Copy the sync script | `Y` | `Y` |
| Read both sides again | `R` | `R` |

`S` and `Y` act only when the compare has differences. A structure compare also needs the same dialect on both sides. `Y` is uppercase, because `y` copies a cell in the grid of the Vim mode.
`Ctrl+W x` stops the reads. `Ctrl+W c` closes the compare tab. The script and transaction actions have no effect.

In the dialog, `Tab` and the arrows move between the fields, `Left`, `Right`, and `Space` change a choice, and `Enter` on **Compare** opens the tab. `Esc` cancels.

A connection, a schema, and a table field open a list of names with the focus. Text filters the list, also `Space` and the Vim keys. `Up` and `Down` move the mark, and `Enter` or `Tab` choose the marked name and move to the next field. `Left` and `Right` still change a connection or a schema. `Esc` closes the list and keeps the value, and a second `Esc` cancels. A field without a name to show uses the keys of a plain field.

## Table form

`T` on a table or a column row opens the form of its table; on a schema or a connection row it opens the form of a new table. The keys are the same in both maps:

| Action | Key |
|---|---|
| Move between the rows and the sections | `Up` and `Down`; also `j` and `k` |
| Move between the cells of a row | `Left` and `Right`; also `h` and `l` |
| Go to the next or the previous section | `Tab` and `Shift+Tab` |
| Edit a text cell | `Enter` or `F2`; `Enter` keeps the text, `Esc` restores it |
| Change a flag (NULL, key, unique) or the rule on delete | `Space` or `Enter` |
| Add a row to the section | `a` or `Insert` |
| Remove the row | `d` or `Delete` |
| Move a column of a new table | `Alt+Up` and `Alt+Down` |
| Write the DDL in a new console | `Ctrl+S`, or `Enter` on **Write DDL** |
| Close | `Esc`; with changes, a second `Esc` discards them |

A click on a cell moves the focus to it. A second click on that cell, or a click on a button, works as `Enter`. The form runs nothing.

## Question about changed scripts

| Action | Key |
|---|---|
| Change row or button | `Up`, `Down`, `Tab`, and `Shift+Tab`; in the Vim mode, also `j` and `k` |
| Change the action of a row | `Left`, `Right`, and `Space`; in the Vim mode, also `h` and `l` |
| Choose the action and go to the next line | `Enter` |
| Apply, with focus on **Apply** | `Enter` |
| Decide later | `Esc`, or `Enter` on **Decide later** |

**Apply** needs an action on each line.

## Dialogs

| Action | Key |
|---|---|
| Change option | `Tab` and `Shift+Tab`; in the Vim mode, also `h` and `l` |
| Confirm the focused option | `Enter` |
| Cancel | `Esc` |

The initial focus always stays on the option with no effect on the database or the disk.
`Enter` never triggers commit, rollback, or delete without explicit focus on that option.

## Mouse

| Gesture | Effect |
|---|---|
| Click | Select an item and change focus |
| Click on a tab | Switch tab |
| Click on `<` or `>` in the result tab row | Select the nearest hidden tab on that side |
| Click on the `×` of a tab | Close the tab, with the questions of `Ctrl+W c` |
| Click on **Quit** | Quit, with the questions of `Ctrl+W q` |
| Click on **Menu** | Open the command palette, as `Ctrl+P`. The button is also on the home screen |
| Right click on a panel | Place the cursor as a click (tree row, grid cell, editor, diagram box), then open the commands of the panel in a menu at the pointer, also those without a key. In the editor, a right click inside the selection keeps it. A command that no longer applies when chosen is refused with a message |
| Right click on the buttons of a console, or on the fields, buttons, or pager of a table | Open the commands of the editor or of the table, and keep the cursor. A running task puts Stop first |
| Click on the name of a query parameter | Select its row and keep the field in focus |
| Right click on the query parameters | Select the row under the pointer and open the commands of the panel: Stop while running, Run statement, Run script, Collapse or expand |
| Right click outside a panel | Open the command palette: tab row, explorer filter, and a panel without commands |
| Click outside a command menu, a list of choices, the palette, the history, the statement runs, or the help | Close it, as `Esc` |
| Double click on a connection | Open its console, as `Enter` |
| Double click on a grid cell | Open the value window, as `Enter`. The header and the row number keep their single click |
| Click on the filter of the palette, history, statement runs, file browser, or help | Put the cursor under the pointer |
| Wheel on the list of themes in the settings | Move the selected theme, as `Up` and `Down` |
| Click on the `EXPLORER` title | Give focus to the explorer |
| Click on a header of the console or table grid | Sort: ascending, descending, and the order of the read. **Header sort** in Settings chooses the loaded rows (default) or a new read with `ORDER BY`. A double click counts as one click |
| Click on a header of a compare, transfer, or structure grid | Sort the loaded rows: ascending, descending, and the order of the read. A data compare keeps the order of the compare, because its rows come in pairs |
| Click on a row number in a result or table grid | Select all columns of that loaded row, including hidden columns |
| Double click on a table | Open the table view, with two clicks on the same cell within 400 ms |
| Drag a connection or a folder in the explorer | Move it. A folder row takes a connection at its end. The row of its own folder takes a connection out, at the place of the folder. The empty area below the tree shows `> End of global` or `> End of project` and takes the item to the end of its scope, out of its folder. Another row gives the item its place. The target row shows `>`, and the status line says what the release does |
| Double click on a console row | Open the console, or select its tab |
| Click on a bar field or button | Give focus to the field, or press the button |
| Click on the text of a form field (connection, export, import, transfer, compare, settings, password, table filter) | Give focus to the field and put the cursor under the pointer. A path that shows its end without the focus (the URI of a connection, the file of an export, the file and log of an import) gets the focus only; the next click puts the cursor |
| Click on **Previous** or **Next** | Change page in the table grid |
| Click on a row of the script question | Change the action of the row, or press the button |
| Wheel | Scroll lists, including the list of a compare and the window of file conflicts, the editor, and the grid. The editor scrolls under the pointer without the focus, and the focus stays |
| Horizontal wheel or touchpad on the grid | Move the cursor one column for each event. The terminal must send horizontal wheel events |
| Horizontal wheel or touchpad on the editor | Move the view one character for each event. Keep the cursor inside the view |
| Click on an editor scrollbar track | Move the editor view to that position |
| Drag an editor scrollbar thumb | Move the editor view, including outside the editor until release |
| Click on the track of the grid horizontal bar | Move the columns of the grid to the window at that position |
| Drag the thumb of the grid horizontal bar | Move the columns of the grid, including outside the grid until release |
| Drag on a divider | Resize the panels |
| Drag on a header border | Resize the column width |
| Drag on the grid | Select cells |
| Click on a diagram box | Select the table |
| Drag on a diagram | Move the view |
| Wheel on a diagram | Move the view up and down, or to the side with a horizontal wheel |
| Click on a chart legend item | Select its series. On grouped bars, select it and hide or show it |
| Click on a chart bar, or on the plot of a line chart | Put the chart cursor on that bar, or on the point of the selected series nearest to that column |
| Wheel on a chart | Move the chart cursor one point: down and right go forward, up and left go back. The hidden grid does not move |
| Click on the input of a text prompt | Move the cursor there: rename, the file of a picture, and the AI request |
| Wheel on the prompt of a picture file | Change the scale, as `Up` and `Down` |

A click also answers a dialog and presses the console bar buttons.
A click anywhere also removes the hint line message.
The result tab line acts as a divider between the editor and the results.
The `keytest` test did not record a drag.
With mouse capture active, the native terminal selection needs `Option` in iTerm.

## Terminal

1. Request only keyboard disambiguation, not the report of all keys.
2. Ignore events of lone modifier keys.
3. Treat `Event::Paste` as a paste.
4. Restore the terminal at exit, including after a panic.

## Configuration

### Edit shortcuts in Settings

1. Open Settings with `Ctrl+W ,`.
2. Select **Shortcuts**.
3. Select the **Global** or **Project** scope.
4. Select the keyboard mode.
5. Select a command from the list with `Up`/`Down` and `Enter`, or click its row.
6. Select an existing shortcut or **+ Add shortcut** with the side keys.
7. Select **Finish with: Enter** or **Mouse OK**.
8. Select **Record**.
9. Press the keys in order.
10. Press `Enter` or click **OK** to confirm the recording.
11. Select **Save** to write the selected scope and apply its shortcuts.

The list shows every configurable command and its shortcuts, including commands without assigned keys.
Use `Tab` to focus the list. Use the mouse wheel, `PageUp`/`PageDown`, or `Home`/`End` to move through it.
The note below the list shows the selected command's panel and full description.
**Back to commands** or `Esc` returns from the command editor without discarding its changes.

With **Mouse OK**, the recording includes `Enter`. Click **OK** to finish.
`Esc` or **Cancel recording** discards the recording and keeps Settings open.
**Cancel** closes Settings without a write.
The recorder accepts only key press events. It ignores key repeats and key releases.

**Remove shortcut** removes the selected application shortcut. The palette keeps the action when it is available.
Native Vim movements and operators keep their internal keys.
**Restore action** removes the action's override from the selected scope.
A project then uses the global keys. The global scope then uses the default keys.
Neither command changes the other scope or keyboard mode.

Settings shows conflicts and blocks **Save** until you correct them.
The message names the key and both actions.
The check includes sequence prefixes, both keyboard modes, and the combined global and project keys.
A panel can use a global key, because panel shortcuts have priority.
The editor region includes its application commands. Other internal Vim movements and operators stay in EdTUI.
Plain Vim keys retain their native editing behavior. Panel pages and the palette provide explicit functional actions.

### File format

The `preferences.keymap` field of `config.json` maps an action to a list of keys, per mode.

```json
{
  "version": 1,
  "preferences": {
    "keymap": {
      "conventional": { "run": ["ctrl+enter", "f5", "ctrl+w e"], "stop": [] },
      "vim": { "run": ["ctrl+enter", "f5", "f8 r s q"] }
    }
  }
}
```

A list replaces the default keys of the action, and an empty list removes the shortcut.
A sequence can have any number of keys separated by spaces, such as `ctrl+w e` and `f8 a b c`.
The application waits for the complete sequence. `Esc` or an unmatched key cancels it.
A plain character stays text when a text field has focus.
Two actions with the same key, in the same region, invalidate the configuration.
A key and a sequence that starts with it also invalidate the configuration.
An unknown action or key name also invalidates the configuration.
In that case, the invalid configuration rules of the plan apply.
