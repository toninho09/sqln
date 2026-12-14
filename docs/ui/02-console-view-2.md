# 2. Console view (part 2)

## Local SQL syntax warnings

The active SQL console checks syntax after 400 ms without a text or dialect change.
The check runs locally, outside the interface thread. It executes no SQL and reads no parameter values.
PostgreSQL, MySQL, SQLite, libSQL, DuckDB, Databricks, and ClickHouse use the bundled `sqlparser` dialects. Redis, Valkey, and Kafka have no SQL check.
The existing lexer still serves highlighting, autocomplete, and incomplete editor text.

Located warnings underline tokens without moving the cursor or changing the selection.
A row below the editor shows the warning on the cursor line, or the first warning elsewhere.
The row uses a text label and also works without colors or Nerd Fonts.
The row disappears when the text changes. Old worker results cannot mark new text or another dialect.
Database execution errors keep their existing marks and take precedence over local warning styles.
Inline review keeps its own text renderer; the summary remains available during review.

Use **Show SQL syntax warnings** in the command palette to read and copy the full report.
The action id is `sqlDiagnostics`, with no default shortcut. Custom shortcuts use the shared command catalog.
The report uses the existing scrollable text window. Opening it does not execute SQL or change editor text.

These are parser warnings, not database validation. The parser can reject valid extensions and accept invalid SQL.
For example, some MySQL procedure bodies are unsupported. The absence of warnings does not prove database acceptance.
Checks do not validate catalog objects, types, permissions, or style. Warnings never block Run.

Input above 256 KiB skips analysis with a visible reason. Each check limits recursion to 64 levels.
Instructions above 1024 parser tokens skip analysis with a partial-check label. Whitespace and comments do not count.
Simplify those instructions to check their syntax. Other instructions still check.
Checks stop after 128 instructions or 32 warnings, with a partial-check label and a reason in the full report.
Each instruction produces at most one parser warning. Messages contain at most 512 characters.
Split a large script to check the remaining instructions. Worker failure asks for an edit to retry.
These limits do not limit editing or execution. No preference, script, or workspace format changes.


This example shows a finished execution, with two statements.
The second statement reached the row cap and ended the read.
The connection already returned to the pool, and the user walks the rows without a new query.
Do not show final success of a statement before its read ends.

Control rules:

- **Run selection** uses the selection. **Run statement** uses the statement under the cursor.
- The toolbar, palette, prefix menu, and hints identify the current Run scope. **Run script** always uses the whole script.
- **Run subquery**, in the command palette, runs the smallest complete parenthesized `SELECT` or `WITH` query at the cursor.
- The action has no default shortcut. Assign `runSubquery` to show its effective key in menus and hints.
- Its confirmation shows the source line and SQL prefix. It keeps the selection and does not add outer aliases or CTE dependencies.
- The action uses the normal execution checks and results. Without a subquery, it explains the refusal and runs nothing.
- A row above a nonempty, idle editor shows the executable one-based lines, such as `Selection: Lines 3–8 · Script: whole script`.
- A cursor outside SQL or a selection without statements shows the reason instead of another target.
- Preview and execution share statement resolution. The preview changes no text, cursor, selection, or execution state.
- Without a selection, the gutter highlights the numbers and padding of the statement under the cursor. The highlight follows cursor movement and scrolling.
- Blank gaps and comments outside statements show no target. The execution-mark column keeps its symbols and colors.
- The gutter highlight stays separate from SQL text, literal cell editors, and inline diff review. Pending AI text does not change the target.
- Themes use selection colors for the gutter target. Terminals without colors use bold text and reverse video.
- Console toolbar buttons wrap onto additional rows when needed. Each full button keeps its own mouse area.
- **Whole script:** runs the full text, stopping at the first error.
- **Stop script:** interrupts the sequence without closing the console, erasing the text, or resolving the transaction automatically.
- Do not send the next statements after accepting the stop; do not promise immediate interruption at the server.
- Stopping an active statement sends the cancellation and waits 5 seconds for the response.
- Without a response, close the connection; with an open transaction, ask for confirmation before closing.
- After closing, indicate that the result of the statement is unknown.
- The database or schema selector applies to each execution, even with another physical connection. In PostgreSQL, the chosen schema comes first in `search_path`, and the default path of the session stays after it.
- Each result tab carries the number of its statement in the editor text: `#3`, `#3.2` for the next grid of the same statement, `Plan #3` for a plan, and `Diff #3.2` for the differences of two results (a read-only snapshot with a `Change` column). Tabs stay in number order.
- A new run replaces only the tabs of the statements that it runs, when each statement makes its first grid or ends without one. A statement that did not run keeps its tab. Other tabs stay until `x` or `Delete`.
- Messages keep the messages of every run.
- A run is refused when the data budget is full, even counting the tabs that it would replace. The status line asks to close result tabs or to raise the limit.
- Each result reads rows up to the cap, without waiting for a user action.
- With **Limit in SQL** on (the default, in Settings > Results), a plain read without its own limit goes to the database with `LIMIT` with the cap and one row. **Messages** shows `Statement n: SQLN added LIMIT <rows> to this statement.` as information, and `Messages (n)` does not count it.
- A result without rows shows the columns and the zero-row indication.
- At the cap, report that the result may have more rows.
- To see more rows, raise the cap and run the command again.
- Block another execution, mode switch, and commit or rollback buttons while the execution is pending or active.
- Switch the mode through the bar selector or the shortcut.

The default SQL timeout is 30 seconds, configurable, with an option to run without a deadline.
It does not replace the connection deadline and does not limit the pool wait.
Count the deadline per statement, subtracting the pool wait and including the row read.

After the execution, an open transaction keeps its connection reserved.
In that state, the user can start another execution or resolve the transaction through the available controls.

