# 12. Console scope and saving

## Defined

**The console always follows the scope of the connection.**

| Connection | Console place |
|---|---|
| Global | Global storage |
| Of the project | Storage of the same project |

Opening a global connection inside a project does not move its consoles to that project.

Different projects can access the same consoles of a global connection.

Connections with equal names in different scopes keep distinct console sets.

## Console names

**Defined:** generate an automatic name for new consoles, such as `console-1`.
Do not require filling a name before opening the new console.
Allow renaming later.

The rename does not change the console identity, its files, its attached connection, or its scope.
**Defined:** use `Ctrl+W N` to rename the current console and offer the action in the console list.
Refuse empty or repeated names in the same connection.
The uppercase `N` is not the `Ctrl+W n` shortcut of the next tab.

## Connection change

**Defined:** allow changing the connection of a console without an active execution and without an open transaction.
Use `Ctrl+W a` to open the selector, including in a console without a connection.
Show the current connection, the new connection, and the destination folder before the confirmation.
If the scope changes, report the new file location before finishing.
Keep text, name, cursor, and scroll.
Clear result grids and database or schema selection. Keep the Messages command history with its recorded connection labels.
Save the text before the change. Cancel the change if that save fails.
Do not run or convert the SQL automatically because of that change.

## Automatic saving

Save the content of the open consoles automatically.
That includes new consoles and changes to existing consoles.

**Defined interval:** save after **500 ms without new changes**.
Restart that count when the user edits again.
Do not write on each individual change.

Write pending changes before closing the console or exiting the application.

**Defined write failure:** keep the text in memory and allow continuing to work with a visible alert.
Do not block new executions only because of that save failure.
The commit and rollback controls stay available to resolve existing transactions, according to the allowed execution state.

Before closing without writing the pending changes, require explicit confirmation.
Do not discard the text just because a save attempt failed.
A confirmation to close without saving does not undo previous writes already finished by the automatic saving.

Closing a console does not remove its saved script.
The user can reopen it later.

**Defined:** write scripts in UTF-8 and preserve the line ending.
Write scripts and settings atomically.

## External changes to the script

**Defined:** on detecting that another program changed the script, warn and ask the user:

- **Reload the file:** use the changed content on disk.
- **Overwrite:** write the current editor text over the file.

Do not reload automatically, even when no local changes exist.
Do not overwrite the file or discard the text in memory without the corresponding choice.
Pause the automatic saving of that document while the conflict waits for a decision.
Reloading the text does not run SQL automatically and does not change the text of an execution already started.

**Defined for a removed script:** ask the user and keep the text in memory.
Do not recreate the file without the corresponding choice.

**Defined for batch changes:** present a single dialog, with a choice per file.

**Defined for detection:** poll file size and modification time each second, then compare the hash. Check the hash before writing.

## Opening and reopening

Present a list to reopen existing consoles.
Show only the consoles of the selected connection.
Do not include consoles of other connections in that list.
Reopen at startup the consoles of the last session, with the `reopenTabs` option (default on). The user changed this rule on 2026-10-31.

When asking for a new console, offer the reuse of an existing console.
Keep an explicit option to create another console.

If the chosen console is already open, only select its existing tab.
Do not create a second tab for the same console.
That rule does not prevent creating several different consoles on the same connection.

**Defined flow:**

```text
Request console
       │
       ▼
List of existing consoles
       │
       ├── Reopen a console
       └── Create a new console
```

Reopening a console does not run its queries automatically.
Do not try to recover transactions or physical connections of the previous run of the application.

## Multiple instances

**Defined:** block the opening of the same console in a second instance while it is in use.
Do not allow concurrent editing or opening a read-only copy as a replacement of that rule.
Release the exclusivity when the console closes.

That lock protects the file and the console identity.
Each instance keeps its own pools; do not create a pool service shared between processes.

**Defined:** use the system file lock, released at process end.

## Deletion of consoles and connections

**Defined:** ask for confirmation before removing a saved console or a connection definition.
Tell closing the tab apart from deleting the saved script.
Say in the confirmation which entries or files will be removed.
Cancelling the confirmation does not remove those items.
Do not use the deletion to bypass the execution finalization rules or the open transaction resolution.

**Defined:** removing a connection keeps its attached scripts on disk.
The confirmation to remove the definition does not authorize deleting those scripts in cascade.
Do not attach automatically the kept scripts to another connection by a name coincidence.

## Scripts without connection

**Defined:** show a **Scripts without connection** list for the kept scripts whose connection definition was removed.
Allow opening and editing those scripts without running SQL.
Require an explicit connection choice before allowing execution.
Confirm the attach and respect the scope of the chosen connection.
If the scope changes, report the new file location before finishing the attach.
Do not attach by name or run SQL automatically as a consequence of the attach.
Keep the saving and exclusivity rules of the console during the edit of those scripts.

## Editor state on reopen

**Defined:** recover the cursor position and the scroll when reopening a console.
Do not limit the recovery to the text with the cursor at the start.
Do not restore results or run SQL because of that recovery.
Keep that state as local interface information, separate from the versionable script text.

## Console list

**Defined:**

- Show connection, scope, and last change in the console list.
- Separate stable configuration from state updated during the edit.

### Approved design of the files and the lists

**Defined:** the user approves this design on 2026-10-31.
The code implements the points below, including the discard label and the unreadable local state warning.

- The console creates its files at the first edit. An empty console creates no file.
- The automatic name is the smallest `console-N` that no console of the connection uses, open or saved.
- The saving writes the text 500 ms after the last edit. The main loop checks the clock at each step.
- A write that fails shows the alert in the hint bar and marks the tab with `!`. The text stays in the editor, and a new attempt happens after 5 s.
- A write refused because the file changed or disappeared pauses the saving of that console. The user decision resumes the saving.
- The **Save now** action (`Ctrl+S`) works in the editor, in both modes. In a console with a pending decision, `Ctrl+S` opens the question again.
- The question about scripts changed outside SQLN lists all the scripts, one per line. `Left` and `Right` choose the action, **Apply** requires a choice per line, and **Decide later** (or `Esc`) closes the question and keeps the saving paused.
- The **Recreate** action, for a removed script, writes the editor text and the identity file. The **Close and discard the text** action closes the console and discards the text.
- Closing a console, or exiting, writes the text first. If the write fails, or the file is in conflict, or the console has text and no connection, the **Unsaved text** question offers **Cancel** and **Close without saving**.
- A console without a connection and without a file (the case of the initial console without a database) saves nothing.
- `n` in the navigator opens a list with **+ New console** and the saved consoles of the connection, the newest first. Without saved consoles, `n` creates a console without a list.
- The console list shows the connection scope in the title and marks an open console with `(open)`. Picking an open console selects its tab. `Delete` removes the script of the row, after a question that cites the folder.
- A console that another instance uses does not open, and a message reports the reason.
- `s` in the navigator opens the **Scripts without a connection** list, with the scripts whose `connectionId` does not exist in the files. The search covers both scopes.
- A script without a connection opens and saves normally. Running it opens the connection list. **Associate** asks for the confirmation with the destination folder, and only then attaches the console. The attach runs no SQL.
- Attaching to a connection of another scope copies the files, checks the copy, and removes the originals, in the order of `docs/ARCHITECTURE.md`. The attach writes the pending text first. If that text does not write, the attach stops.
- Removing a connection removes only its entry in `config.json`. Its open consoles stay without a connection, and the scripts stay on disk.
- An invalid configuration shows a dialog with the message and the file. The dialog offers **Close** and **Reload**. While the error lasts, SQLN does not run, does not open a table, does not read the catalog, does not test a connection, and does not register a connection. The hint bar reminds `Ctrl+W r`.
- `Ctrl+W r` reads the files again. A connection with a session or an open transaction keeps its definition. A connection that left the files leaves the application only when it is idle.
- The application checks the hashes of the `config.json` files each second. A change opens the **Configuration changed** question, with **Ignore** (the initial focus) and **Reload**.
- A project created by the question is valid only for the session that created it. The folder of a `--project` option that has no `.sqln/` yet receives the same question.
- The connection form shows **Scope** only when a project exists, with the project as the initial value. The scope of a saved connection does not change.
- The connection name is unique in each scope. The two scopes can repeat a name, and the navigator adds `(local)` or `(global)`.
- The SQL limit of each connection appears in the form, in seconds. The value `0` runs without a deadline.
- The layout (collapsed navigator, width, and editor ratio) goes to the `workspace.json` of the project, or of the global scope without a project. The cursor and the scroll of each console go to the `workspace.json` of the console scope.
- The tab list of the last session goes to the same `workspace.json` of the layout. The execution badge and the time do not enter that file.
- A startup with an unreadable `workspace.json` uses the initial state and shows a non-blocking warning.

## Pending validation

- Validation of the console lock on a network disk.

The keyboard mode change rule is defined in section 11.

