# Decisions — Editor

Part of the [decision record](../DECISIONS.md). The rules at the top of that file apply here.

## Snippet fields — 2026-12-18

The owner asked for snippets with fields to fill, so a template does not need edits by hand. The plan approved the field syntax and the keys.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Syntax | `${N}` and `${N:text}` on one line, N with at most 4 digits. `$1`, `$$`, and `$tag$` stay as text. | `$1` as a field | PostgreSQL uses `$1` and dollar quotes. |
| Order | The fields go in the order of N, then of place. `${0}` is the last field. | The place only | The writer of the snippet chooses the order. |
| Keys | After the insert, the first field is selected. `Tab` goes to the next field, and `Shift+Tab` to the previous one. Typed text replaces the selected field. In the Vim mode the field is a Visual selection; a text key replaces it and enters Insert. | New keys | `Tab` is the usual key of a template. |
| End | `Tab` on the last field, `Esc`, a command, or a cursor outside all the fields end the fields. An open suggestion list keeps `Tab` first. | A field mark that stays | The fields must not change the later keys of the editor. |
| Status | "Snippet inserted: {name}. Tab: next field · Shift+Tab: previous · Esc: stop". The insert stays one undo step, and nothing runs. | Silent fields | The user must know the keys. |

## Open object under the cursor — 2026-12-15

The owner approved `openObject` (`Ctrl+W O`) in the editor of a SQL console.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Resolution | The identifier under the cursor resolves in the loaded catalog: relation, column, or object | Running a catalog query when the name is missing | The command never waits for the database to look up a name |
| Opening | A relation or a column opens its table tab with `open_relation`; an object opens its DDL in a new console without executing SQL | Any execution of the editor SQL | Keeps the run keys separate from navigation |
| Refusals | Cursor outside a name, unknown or ambiguous name, non-SQL console, and no connection each give a reason | Silent no-op | The user needs to know why nothing opened |
| Catalog | A catalog still loading stores the request in `pending.open_object` and resolves it on `CatalogLoaded` | Refusing while the catalog loads | The first key commonly starts the catalog read |

## Join candidates and user functions in autocomplete — 2026-12-12

The owner asked for smarter completion. This amends the `JOIN` row of "Tree filter, database notices, bell, transaction age, SQL generation, and `JOIN`" of 2026-11-01 in [results-and-grid.md](results-and-grid.md) (scope "Only right after `ON`"), and the line of `docs/UI.md` that left user functions out of scope.

| Item | Point | Decision | Rejected | Reason |
|---|---|---|---|---|
| `JOIN` | Scope | The conditions after `ON` stay. After `JOIN`, a candidate also offers a relation that a foreign key joins to a relation of the statement | Only after `ON` | `foreign_keys` and `referencing` already arrive with the columns, so no query is added |
| `JOIN` | Insert | `relation alias ON a.x = alias.y`, with the same quoting as the conditions after `ON`, and one item for a composite key. `SuggestionKind::Join` leads the list, and the plain relations follow | A new kind; the relation name only | The kind exists and the interface needs no new arm |
| `JOIN` | Relations already read | A relation that the statement already reads stays a candidate, behind the plain relations. A self-reference or a second key to one table needs it | Drop it; keep it first | A second join to a relation is rarer, but not wrong |
| `JOIN` | Alias | The first letter of the relation, then more letters, until no alias or name of the statement and no reserved word is the same. Digits after the last letter | The full name; a counter | Short, readable, and the text stays valid |
| `JOIN` | Data | A relation of the statement without its columns gives no candidate and asks for the columns, like the other lists | Read the keys at once | "Connect on first use" and no new authorization path |
| `JOIN` | Case | `ON` follows the case of the typed text, like the other keywords | Always upper case | Same rule as the keywords |
| Functions | Scope | The functions of the catalog (`ObjectKind::Function`) in an expression, in every schema. A function out of the current schema inserts `schema.name()`. Procedures, sequences, triggers, and types stay out | Procedures after `CALL` | No `CALL` position exists |
| Functions | Overload | One item. The detail is the signature of the first and `(+N)` for the others | One item for each overload | The insert is the same, so the list would collapse them |
| Functions | Data | Only PostgreSQL and MySQL fill the objects today. The other dialects offer the built-in functions only | Read the routines of every dialect | No new query |

## Horizontal scrollbar in the console editor

The user requests a horizontal scrollbar with the same appearance rules as the vertical scrollbar.

- A line wider than the text area shows a horizontal bar below the editor text.
- Both bars use the existing theme styles. The horizontal bar shares the editor renderer with the cell editor.
- The bar uses Unicode display width and the editor tab width. Text width is cached for each revision.
- The existing horizontal wheel moves the view one character per event and keeps the cursor inside it.
- Keyboard movement, selection, copy, editing, and execution keep their existing behavior.
- An editor with only one row keeps its text row. Inline reviews keep their existing controls and layout.

The editor already handles horizontal wheel events before this change.
This entry replaces the editor exclusion in **Horizontal wheel on the grid — 2026-11-03**.

## Local SQL syntax warnings

The user approves a local syntax checker that reuses the existing `sqlparser` dependency.
This extends the SQL analysis tools. It does not replace the lexer selected in the Libraries decision.

| Point | Approved rule |
|---|---|
| Scope | Syntax warnings for PostgreSQL, MySQL, SQLite, and DuckDB; no style or catalog validation |
| Execution | Local background analysis after a short pause; no SQL execution or database access |
| Editing | Preserve text, cursor, selection, conventional mode, and Vim mode |
| Display | Located underlines and messages; explain parser coverage limits |
| Protection | No corrections or execution blocking; existing execution checks remain unchanged |

Implementation notes: the pause is 400 ms. Reports match revision and dialect.
The checker normalizes ASCII named parameters without reading their values or changing source offsets.
The active console uses the existing blocking executor, with at most one pending job per editor.
Limits are 256 KiB, 128 instructions, 32 warnings, 512 message characters, and recursion depth 64.
Each instruction has a limit of 1024 parser tokens, excluding whitespace and comments.
The checker skips larger instructions before AST construction to bound recursive destruction. Other instructions still check.
Skipped or partial checks carry a reason. A worker failure asks for an edit to retry.
The palette action `sqlDiagnostics` opens the existing scrollable report, with no default shortcut.
No configuration or saved-format changes. The parser has both false positives and false negatives.
In particular, some MySQL routine syntax is unsupported. The database remains the final syntax validator.

## Undo history of the conventional mode — 2026-11-02

The user approved an own history for the conventional mode.
This decision reopens the row "Undo limit" of "Official version of EdTUI", and the rows "Undo" and "Redo" of "Execution and results", only for the conventional mode.
The new fact is the measure: 1.7 GiB in 100 entries of a 50,000-line script. The Vim mode keeps the stack of EdTUI, and its cap stays as technical debt.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| History | One step keeps the replaced text, in `editor::undo`, only in the conventional mode | Fork of EdTUI; keep the debt | The fork blocks publishing. The conventional mode is the default, and SQLN makes all its edits |
| Limit | `undoLimitBytes` per console, 64 MiB by default. Settings > Editor shows it in MiB, and a saved value acts at once | Fixed value | User choice |
| Limit of steps | None. Only the size limits the history | Keep 100 steps | With 100 steps, a larger size gives no more steps of typing |
| Step above the limit | The newest step stays, without a warning. The oldest steps leave | Remove it and warn | An undo of a large deletion stays possible, and that step takes less memory than the same text in the editor |
| Change of keyboard | The history stays. The Vim mode receives the 100 newest steps, as full copies | Clear the history and warn | The behavior of the history stays. A warning needs a new window |
| Redo at a change to Vim | The steps that wait for a redo end | Keep them | It needs a new order between two stacks for a rare case |
