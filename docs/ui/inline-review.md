# Inline review

AI completion responses and agent edit proposals show in the editor, as in an IDE.

AI explanations use a text window instead. **Explain the last error with AI** (`Ctrl+W M`) and **Explain the plan with AI** (`Ctrl+W T`) also appear in the command palette. Each request asks for consent to send its statement, error or plan, and already loaded schema metadata. The response never changes the editor or runs SQL. A connection change keeps earlier errors visible but excludes them from AI explanations. The response waits during active searches, parameter input, and navigator filter input. `Esc` first closes the active input. `Esc` closes the response, arrows scroll it, and `Ctrl+C` copies it. See [AI explanations](../AI_COMPLETION.md#explain-an-error-or-a-plan).

An AI insertion shows ghost text at the requested place, in the hint style. The text of the console does not change before acceptance. A dedicated row after each ghost text holds its buttons; a ghost has no bar. Several answers can wait at once, each on its own line.
The suggestion list offers two AI rows: **Complete with AI…** and, above it, **Complete with AI with a request…**. The request row opens a modal of one line; `Enter` sends the request with the completion, `Esc` cancels, and an empty input sends a plain completion.
While an answer runs, the requested line shows an animated mark (`|`, `/`, `-`, `\`) in the first column of the gutter, so the user sees each anchor while editing other lines. The ghost replaces the mark when the answer shows.

```text
 1   SELECT 42
     [Tab Accept] [Esc Reject]
 2   FROM t
     [Tab Accept] [Esc Reject]
```

`Tab` decides the ghost at the line of the cursor, at its anchor. `Esc` ends the request of that line, or rejects its ghost. Each ghost stays until the user decides: keys, clicks, commands, cursor movement, tab changes, and schema refreshes keep it, and the editor stays editable. An edit of the anchor line closes only the ghost of that line, in silence; an edit on another line moves the anchor with the text. Any undo takes every ghost. A new request on a line replaces the answer of that line, and a request on a free line adds one, within the configured limit. `Run` executes the text without the ghosts, and the ghosts stay. The tab of the console shows `±N` with the count of the ghosts that wait.

An agent proposal shows an inline diff. During a diff, the AI requests of the console end and new requests refuse; the ghosts that wait stay hidden and return when the review closes. Removed lines have `-` and the error color. Added lines have `+` and the success color. Changed words are bold and underlined. The `-` and `+` marks stay in terminals without colors.

```text
 12   SELECT id, name
 13 - FROM users
 14 - WHERE active
    + FROM users u
    + WHERE u.active = true
      [a Accept] [r Reject]
 15   ORDER BY id;
 1/2 changes · MCP claude [A Accept all] [R Reject all] [Esc Later]
```

- Each pending change has its **Accept** and **Reject** buttons on the row after it, and they decide that change. The bar on the last row of the editor shows the place of the current change, the origin, and the buttons for all changes.
- A narrow row or bar drops the labels of the last buttons first, then shortens the text before the buttons. The keys stay.
- No button has the focus, and `Enter` decides nothing.
- An accepted change goes into the text at once, as one undo step. **Accept all** is one undo step. After a decision, the next pending change becomes current.
- The editor is read only during the review. A key that edits or runs the text shows the reason and the review keys in the status bar. Global keys, `Ctrl+W`, and the palette still work.
- `Esc` is **Later**: the review closes, and the proposal and its decisions stay pending.
- After the last decision, the editor stays. The card shows the next proposal.
- Left/Right and the horizontal wheel move the view sideways; PageUp/PageDown and the wheel move it up and down.
- A click on a change makes it current. A click on a button acts.
- The `Ctrl+W` panel menu, the palette, the hint row, and `F1` list the review commands.
- A change of the text from outside the review, such as a reload or a direct edit of an agent, closes the review with the reason.

The status bar shows `MCP n`, `MCP n all` with **Allow all**, or `MCP n full` with **Full access**. It goes before the transaction and execution state.
An agent tab opens when the user allows access, without a focus change, and stands at the right end of the tab row, before **Quit**.
When the row is full, it scrolls as usual, and agent tabs stay after the other tabs.
The close of the last agent tab of a session with access asks **Close the agent tab**, with **Cancel** (initial focus) and **Revoke and close**.

```text
 console-1 X  console-2 X                      MCP · claude [3f2a9c1e] X  [Quit]
```

Tab labels use `MCP ·` for agent consoles and analyses, `MCP off ·` without access, `Direct ·` for direct edits, and `SQL ·` for SQL that the agent placed and the user did not open yet.
Without placed SQL, an agent console has no editor: its Messages and result grids fill the console, with **Stop**, **Tasks N**, and **Access: level**.
With placed SQL, an editor appears above them. The bar holds **Run**, **New console**, **Clear**, **Stop**, **Commit** and **Rollback** for an open transaction, **Tasks N**, and **Access: level**. The title row adds `SQL from agent`. There is no mode button: the tab runs in Auto mode.
The console toolbar wraps complete buttons onto additional rows when the width is insufficient.
**Tasks** stays before **Access**. Both commands remain available through the palette.

```text
 [Run]  [New console]  [Clear]  [Stop]  [Tasks 1]  [Access: Allow]
 1   CREATE TABLE orders_archive (id INTEGER PRIMARY KEY);
─ #1 ─ Messages ─────────────────────────────────────────
```

- **Access: level** shows `Allow`, `Allow all`, `Full access`, or `off`. It opens the session dialog: **Keep access** has the initial focus, then the other levels and **Revoke**.
- **Tasks N** counts the active tasks of the session on all its connections. It is disabled at zero. It opens a list:

```text
 ╭ Agent tasks ─────────────────────────╮
 │ Query    3f2a9c1e  running  12s      │
 │ DDL read 9b01aa42  validating  4s    │
 ╰──────────────────────────────────────╯
```

- A selected task opens a dialog with the client, the task, and its state. **Keep running** has the initial focus. **Stop** cancels that task only; access stays.
- A task that ended before the selection shows a status message and opens no dialog.
- The Messages of the agent tab record the session's actions: runs and edits of user consoles, proposals and their decision, discarded proposals, opened tabs, access changes, and revocation.
See [MCP](../MCP.md) for the operation and persistence rules.

