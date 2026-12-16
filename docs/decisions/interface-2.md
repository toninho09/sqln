# Decisions — Interface (part 2)

<!-- Agents: older decisions of this area, newest first. List the headings with scripts/doc-section.sh --toc docs/decisions/interface-2.md, then read one: scripts/doc-section.sh docs/decisions/interface-2.md 'heading'. -->

Part of the [decision record](../DECISIONS.md). The rules at the top of that file apply here.
The decisions of this area are in 3 files, newest first: [part 1](interface.md) · part 2 · [part 3](interface-3.md).

## Schema compare and data compare — 2026-11-03

The user asked for two features of DataGrip: a schema compare between two databases, with a generated sync DDL, and a data compare between tables of different databases. The comparison with DataGrip of 2026-11-02 listed the schema compare as an open gap. The user chose points 1 to 9, and approved points 10 to 27 with the plan.

New fact: the sync script needs DDL that SQLN writes. The structure tab rejected a DDL text because "a text assembled by the tool could differ from the real one" (Structure tab — 2026-10-31, point 2). That rule of the structure tab stays.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. Pairs | Any pair of SQL sources. A schema compare between two dialects shows the differences, but only two sources of the same dialect get a DDL script. A data compare works between any SQL sources. Redis and Valkey refuse | Same dialect only; a data compare between dialects only | User choice |
| 2. Result | A **Compare** main tab lists the differences. A key opens the sync script in a new console of the target. Nothing runs by itself, and the run protection acts when the user runs the console | A console with the report as comments; a tab that runs the script | User choice |
| 3. Objects | Tables and columns (type, null, default), primary key, foreign keys, unique keys, indexes, and `CHECK` where the database shows it | Also views; also sequences, triggers, and functions | User choice |
| 4. Removals | `DROP` and `DELETE` go into the script as marked comments. A dialog option makes them statements | Always statements; never in the script | User choice |
| 5. Data key | The primary key of the source. The target needs the same key columns. A table without a primary key refuses with the reason | A choice of key columns; the whole row as the key | User choice |
| 6. Data size | The source rows stay in memory, and the memory budget counts them. The target rows arrive as a stream. Above the budget, the compare stops with no partial result | Both sides sorted by the key, with no limit | User choice. Two collations can give two orders |
| 7. SQLite | A change that `ALTER TABLE` cannot do rebuilds the table with the SQLite procedure. The triggers of that table are lost | A comment for a manual step | User choice |
| 8. Types between dialects | Type and default show side by side and do not count as a difference | Type families; exact text | User choice |
| 9. PostgreSQL 10 and older | Out of scope | Support | The ER diagram rule (`conparentid`) |
| 10. Column order | Ignored | A difference | PostgreSQL and MySQL cannot move a column without a rebuild |
| 11. Data column only in the source | Refuse, with "compare the structure first" | Compare the common columns | The script would not make the target equal. A column only in the target stays out of `INSERT` |
| 12. Identity of indexes and constraints | By name on PostgreSQL and MySQL. A SQLite foreign key by its definition, because it has no name. The same name with another definition is a removal and a creation | By definition on all databases | The DataGrip model, and the DDL uses the name |
| 13. Booleans and dates between dialects | They count as a change (known limit) | Normalize booleans | Without the column type, `t` and `1` have no safe rule |
| 14. Value equality | `NULL` equals only `NULL`. Two numbers compare by their decimal value in text (`10.50` equals `10.5`, no `f64`). Text and binary compare by bytes | Exact text | Large integers stay exact, and the scale of `NUMERIC` gives no false change |
| 15. Type change on PostgreSQL | `ALTER COLUMN ... TYPE t USING c::t` | No `USING` | Without `USING`, many changes always fail |
| 16. Key | `c` in the explorer | `C` | It opens the dialog on a connection, schema, or table row |
| 17. Discovery | The `Ctrl+W Tab` page, the palette, and `F1` (rule of 2026-11-02) | Also the hint row and the first `Ctrl+W` page | The hint row at 80 columns is full |
| 18. First kind in the dialog | A connection or schema row opens **Structure**. A table row opens **Data** | Always **Structure** | The likely use of each row |
| 19. Structure on a table row | Only that table, against the table with the same name in the target. The field can change | The whole schema | The DataGrip model |
| 20. Choice of items | No choice. The user edits the script in the console | `Space` marks items | Not asked. The console already edits |
| 21. Data view | Wide: a `Change` column and the columns of the table. An update takes two rows (source, then target), and `Change` names the changed columns | One row per changed value | A copy and an export give real rows. The grid has no color per cell |
| 22. Keys of the tab | `S` opens the script in a new console, `y` copies the script, `R` reads again, and `Ctrl+W x` stops | `Enter` opens the script | `Enter` opens a value in the grid. `S` and `y` are free in the grid region |
| 23. Transaction in the script | PostgreSQL and SQLite: `BEGIN` and `COMMIT` around the script. MySQL: no transaction for DDL, because DDL commits; `BEGIN` and `COMMIT` for data | No transaction | All or nothing where the database allows it |
| 24. Data script | One statement per row | Batches of `INSERT` | An error names the row |
| 25. Time limit of a data read | None, as in the export. `Ctrl+W x` stops | The SQL time limit, as in the diagram | A large table needs more than 30 s |
| 26. Restart | The tab does not come back | Save it in `OpenTabs` | The rule of the structure tab and the diagram |
| 27. Delivery | Two parts: **Structure** first, then **Data**. Each part has its tests, its documents, and `make check` | One delivery | The data part reuses the tab, the dialog, and the literals |

Implementation decisions of the structure part:

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Tab | `Tab::Compare` with its own `CompareTab` and one executor task per side | `TableTab` with a new scope | One task binds one connection, and a compare reads two |
| Read | The queries of `compare::sql` through `Manager::run`, in one execution per side, with no row cap and the schema in the context of the session | A new `Session` method in each connector | The diagram rule: no connector change, and the read keeps the time limit, the stop, the pool queue, the password, and the budget |
| Names on PostgreSQL | The read sets `search_path` to the schema, so the definitions name the objects of that schema without the schema. The script starts with `SET LOCAL search_path` to the target schema | Replace the schema text in each definition | The database writes the names |
| Defaults on MySQL | `QUOTE()` makes a literal of a text default. An expression keeps its parentheses, and `CURRENT_TIMESTAMP` stays as it is | The raw `COLUMN_DEFAULT` | Each side gives text that a DDL statement accepts |
| `serial` on PostgreSQL | A column with its own sequence and no identity is `serial`. Its default does not count, and a new table writes `serial`, `bigserial`, or `smallserial` | Compare the `nextval` text | The name of the sequence follows the table, and a new table needs a sequence |
| Unique key on MySQL | An index | A constraint | MySQL keeps a unique key as an index |
| Index of a foreign key on MySQL | The index with the name of a foreign key stays out | Compare it | MySQL makes it for the key |
| Primary key | Compares by its columns. The name does not count | By name | A rename of a key does not change the table |
| Between two dialects | Keys and indexes compare by their columns, a unique key matches a unique index, and the checks stay out | By name | Each database names a key by its own rules |
| Copy key | `Y` | `y` of point 22 | In the Vim mode, `y` copies a cell in the grid |
| Table focus | The source table takes the name of the target table, so the script acts on the target table | A map of names in the script | One rule for the grid and the script |
| SQLite rebuild without removals | The columns and the indexes of the target stay. A kept column without a default loses `NOT NULL`, and a note lists the keys of the target that the rebuild leaves out | Refuse the rebuild | The source text holds only the source columns |
| Script console | Always a new console of the target, with the schema of the target | `write_sql` | `write_sql` writes in the console of the connection, which can hold the work of the user |
| Dialog | One page with seven fields | A sidebar | The fields fit in 80 × 24 |
| PostgreSQL version | 12 or later | 11 | The read uses `attgenerated`. PostgreSQL 11 has had no support since 2023 |

Implementation decisions of the data part:

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Steps | Three executions in order: the columns of both tables, then each row of the source, then each row of the target | One execution for each side | The check of the key and the columns comes before the read of the rows, and the target meets a complete index |
| Column read | The column query of the structure compare, with a filter of the table | A new query | One reader of the key, the identities, and the generated columns |
| Gate | Each step passes the password gate (`Use::Compare`) | One gate for the compare | Each read can find a new password request |
| Time limit | `RunOptions::untimed` for the reads of rows | The flag of the export | Decision 25, without an export file |
| Match | A hash of the key cells in a map, and a check of each key cell | A sort by the key | Decision 6 |
| Form of a value | `NULL` has no form, a number has its decimal form, and another value has its bytes. Equality and the hash read the same form | Two rules for the hash and the equality | A key must find its row with the same rule that compares it. `5` as text equals the number `5` |
| Budget of the target | An equal row leaves the budget in its batch, and a changed row stays for the grid | Keep each target row | Two equal tables hold only the source rows |
| Columns the target makes | A generated column and, on PostgreSQL, a column with `GENERATED ALWAYS AS IDENTITY` outside the key stay out of the compare and of the script | Compare them | The target refuses their values |
| Identity key | `OVERRIDING SYSTEM VALUE` in each `INSERT` when a key column of PostgreSQL has `GENERATED ALWAYS AS IDENTITY` | Leave the key out | The key must keep the value of the source |
| Literals | `sql::literal`: the import form of text and bytes, and the export rule of numbers. The import and the export use the same functions | A third writer | One writer for each form, and the export keeps its own output |
| Script console | The paste path of the templates | A new editor | A paste of 100,000 lines takes 32 ms in a release build |
| Grid | Built at the end, in the budget, as a plan is | Rows as they arrive | The inserts are known only at the end |

### Known limitations of the data compare

- The source table must fit in the data budget, and the index of the keys stays out of the budget.
- The two tables are read at different times, so a change between the reads appears as a difference.
- Between two dialects, booleans (`t` and `1`), dates, and times of other formats count as changes. A literal of the source can also refuse its column in the target.
- A text `5.0` does not equal a number `5`, because only two numbers compare by value.
- A target column outside the source stays out of `INSERT`, so it takes its default.
- A large script makes a large console, and the script is outside the budget.

### Known limitations of the structure compare

- The compare leaves out views, sequences, triggers, functions, partitions, grants, comments, column order, and table options. On MySQL the DDL keeps the character set and the collation of a column, but they do not count as a difference.
- SQLite gives no check through a pragma, so a check does not count. A rebuild copies the checks of the source text.
- A rename appears as a removal and a creation.
- A SQLite rebuild loses the triggers of the table.
- On PostgreSQL, a change of an identity or of a generated column gets a note in the script, not a statement. A `USING` cast can fail at run time. A primary key that a foreign key of another table needs refuses its removal. `SET NOT NULL` fails on a column with `NULL` rows.
- On MySQL, DDL commits at once, so an error leaves the statements before it applied. `int(11)` and `int` of two versions count as a difference. A `bit` default such as `b'1'` gets a wrong literal.
- The two sides are read at different times, so a change between the reads appears as a difference.
- A foreign key of a table to itself, in a table focus with another target name, keeps the source name.

## Messages command history — 2026-11-03

The user requests a DataGrip-like command history, separate for each console.
This replaces the previous clearing of Messages on execution or connection change.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Lifetime | Accumulate in memory until the console closes | Persist the history; clear at each execution | User choice |
| Scope | User commands, transaction control, internal and shared commands | Only editor SQL | User choice |
| Imports | Exclude the entire import operation, including session setup and cleanup | Record generated inserts | User choice; preserves the import exclusion |
| Shared commands | Capture the active SQL console of the same connection at operation start; discard without a match | All consoles; last console of the connection | User choice |
| Text | The effective SQL and separate bound parameters; safe byte escapes for Redis | Original editor text; interpolated SQL | The record must describe the request that reaches the driver |
| Protocol commands | Technical operation names, without invented SQL | Exclude commands without SQL | User choice |
| Driver boundary | Application calls only; exclude authentication and hidden driver operations | Raw protocol capture | Keeps credentials outside the history and needs no driver changes |
| Budget | 10 MiB per console; remove oldest records as whole blocks | Unlimited memory; a fixed command count | User choice |
| Oversized record | Truncate with an explicit marker, without changing the database request | Exceed the budget; omit all text | User choice |
| System command visibility | Settings > Results > System commands, Off by default; hide Internal and Shared records without deleting them | Stop capture; show by default | User choice |
| Messages layout | Compact blocks with a separator heading, SQL syntax colors, and one result line with rows and time | Bordered boxes; a flat message list | User approval |
| Messages colors | Use the editor token styles and the recorded dialect; color the result, not all SQL, on an error | Parse status text from SQL; remove syntax colors after an error | Keeps SQL, notices, and results distinct |
| Command time | Measure each driver operation with a monotonic clock; show milliseconds on completion or interruption | Total script time only; include pool waiting | User request |
| Scroll | Follow only at the end; preserve the current record while reading older records | Always follow; never follow | User choice |
| Compatibility | Keep result selection and the warning count of the current execution | Let internal records select Messages or count as warnings | History does not change execution controls |

## Home screen — 2026-11-03

The user asked for a screen for the cases without a console. Before this change, a start without a connection opened a console that could not run, and the close of the last tab ended the application. This reopens two rules: "Closing the last tab ends the application" (`docs/UI.md`) and "End of the last table | End the application" (Implementation — 2026-10-31).

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. Start | The home screen only when no connection exists, no tab of the last session comes back, and the command line names no database. With a connection, the first console uses the first connection, as before | The home screen at each start without a reopened tab | User choice |
| 2. Focus | The explorer gets the focus. A hidden explorer keeps it hidden, and the focus does not move | No change of the focus | The explorer keys (`a`, `n`, `s`, `Enter`) act at once |
| 3. Contents | An ASCII logo, the version, one line of state, and the main keys | The name and the keys only; a list of connections and scripts with its own keys | User choice. The list needs a new key region |
| 4. `Ctrl+W c` on the home screen | No effect, and the `Ctrl+W` menu hides it. Only `Ctrl+W q` ends the application | End the application | No tab is open |
| 5. Close of the last tab | The home screen appears, also after the last table or diagram | End the application | Follows from the request |

Implementation decisions:

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| State | The hidden console of "Last console" (Implementation — 2026-10-31). `App::home` is true when that console is on screen | Zero consoles | The code assumes an active console |
| Allowed commands | `home_allows` keeps the explorer commands and the commands that need no tab. `perform` and `command_available` use it, so the palette and the `Ctrl+W` menu hide the others | One check in each command | One list. `switch_tab` divided by zero with no tab |
| Start option | `Options::start_home`, which only `main` sets | The home screen for each `App` without a connection | 88 tests create an `App` without a connection and type SQL |
| Drawing | `ui/welcome` draws both screens. `Welcome::logo` asks for the logo, and a short area shows the name instead | A second widget | One layout of keys |
| Explorer row | The keys show the full path, such as `Ctrl+W h a`, and the explorer row needs only `a` | Only the explorer key | The path acts from any panel |

## ER diagram in the hint row and the `Ctrl+W` menu — 2026-11-03

The user did not find the diagram in the hint row of the explorer or in the first page of the `Ctrl+W` menu. This request reopens, for this command only, the rule of 2026-11-02 that keeps only the main commands in the hint row of the explorer.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. Hint row of the explorer | `d diagram` on each row where the key acts: connection, schema, table, and column | Only in the `Ctrl+W Tab` page | The user did not find the command |
| 2. First page of `Ctrl+W` | `D ER diagram` in the **Connection** group, as `S Sessions`. With the focus in the explorer, the row decides. A table tab uses its table, and a console uses its current schema | Only in the `Ctrl+W Tab` page | The same model as the sessions |

Implementation decisions:

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Key | `Ctrl+W D` | `Ctrl+W d` | `Ctrl+W d` chooses the schema |
| One rule | `row_diagram` and `diagram_target` give the target or the reason of a refusal. The key, the hint row, the menu, and the explorer page read them | A check for each place | The places agree |
| Connection without its catalog | `d` reads the catalog, and the diagram of the current schema opens when it arrives (`pending_diagrams`). Each waiting connection opens its diagram | Hide the key until the catalog arrives; keep only the last request | The connection row is the first row of the tree. `pending_sql` already waits in this way. A second request does not cancel the first, because the user asked for both |
| Label | `ER diagram` | `Show the ER diagram` | The long label fills the 19 columns of a row and touches the next column |
| Palette | `Ctrl+W D` replaces the explorer entry | Both entries | One entry acts on the row in the explorer, as the sessions do |
| Structure tab | A structure of a table uses its table. Other structures and the sessions use the current schema | Refuse | Each tab of a source with tables has a target |
| Width | At 80 columns, the hint row of a connection keeps each command | Leave out `F1 help` | The row fits |

## ER diagram — 2026-11-03

The user asked for an ER diagram of the schema, as in DataGrip. The comparison with DataGrip of 2026-11-02 listed it as an open gap. The user chose points 1 to 8, and approved points 9 to 20 with the plan.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. Lines | Orthogonal lines with box characters, from the row of the key column to the row of the column that it reads, with an arrow at the table that the key reads. The selected table shows its lines in the focus color | Marks such as `→ table` without lines | The DataGrip model |
| 2. Origin | Schema: all its tables. Table: the table and the tables that its keys join, one step away. Connection: the current schema. Column: its table | Schema only; the whole connection | Each row has a useful picture, and a connection can have many schemas |
| 3. Box | Name, type, and key mark of each column. A key shows only the key columns | Always all columns; always keys only | More tables fit on the screen when the user asks |
| 4. Export | `y` copies the Mermaid `erDiagram` text | A file dialog; PlantUML and DOT; nothing | GitHub and GitLab show Mermaid text as a diagram, and a copy needs no dialog |
| 5. Navigation | The arrows, and `h`, `j`, `k`, `l` in the Vim mode, select the nearest table in a direction, and the view follows. `Shift`+arrows, `PageUp`, `PageDown`, the wheel, and a drag move the view | The arrows move the view and `Tab` selects | Selection is the main use, and `Shift`+arrows passed the iTerm keytest |
| 6. Objects | Tables only: PostgreSQL `r`, `p`, and `f`, MySQL `BASE TABLE`, SQLite `table` | Tables and views | A view has no keys, so it would take space with no line |
| 7. Key to another schema | A box with `schema.table` only, in a dim style | No line | The line keeps its meaning |
| 8. Key | `d` in the navigator, in the `Ctrl+W Tab` page, and in the palette | `E` | The key was free in both modes, and `D` disconnects |
| 9. Restart | The tab does not come back | Save it in `OpenTabs` | The structure tab rule: the cost of opening is one key |
| 10. Refresh | `R` reads again. DDL does not update the tab | An automatic read | The structure tab rule |
| 11. Redis and Valkey | Refuse with a reason in the status bar | An empty diagram | A key has no columns and no keys |
| 12. Actions on the selected table | `Enter` opens its data, and `i` opens its structure | No action | The keys keep their meaning of the navigator |
| 13. Size | No table limit. Only the memory budget limits the read, and a partial read shows `partial` | A table limit | The structure tab rule |
| 14. Search in the diagram | Out of this delivery | Search with `/` | Not asked |
| 15. Key of "keys only" | `K` | `t` | `k` is a Vim key, and `K` acts only in the diagram region |
| 16. PostgreSQL partitions | The partitions stay out, and the key of a partitioned table appears once | Each partition as a box | PostgreSQL copies the key to each partition |
| 17. Key from another schema | Also a box with the name only | No line | The same rule as point 7 |
| 18. Mermaid content | The boxes on screen: with "keys only", only the key columns | Always all columns | The copy is the picture on screen |
| 19. Click | A click on a box selects the table. No double click | A double click opens the data | `Enter` opens the data |
| 20. Symbols | Box characters for the lines in each set. The `plain` set uses `<`, `>`, `PK`, and `FK` | ASCII lines without color | The rule `─` already shows with `NO_COLOR` |

The first delivery kept `d` out of the hint row of the navigator, as the rule of 2026-11-02 says. The section above changed this on the same day.

Implementation decisions:

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Tab | `Tab::Diagram` with its own `DiagramTab` and executor task | `TableTab` with a new `Scope` | `table_active` means a grid in many places, and a picture is not a grid |
| Read | Two catalog queries through `Manager::run`, in one execution, with no row cap | A new `Session` method in each connector; one `load_columns` per table | No connector change, and the read keeps the time limit, the stop, the pool queue, the password, and the budget |
| Key identity | Pairs join by table and key name | By key name only, as `group_foreign_keys` | PostgreSQL and SQLite repeat a key name in other tables |
| SQLite key without target columns | It reads the primary key of the target | Leave it out, as the catalog read does | The structure tab shows that key |
| PostgreSQL partitions | `NOT relispartition` and `conparentid = 0` | Read the partitions and join them | One filter in each query |
| Layout | Layers from the left by the longest path, one row per crossed layer, four sweeps by the mean place of the neighbors, and tracks from the left with the rule of the shared rows | Free placement; a path search per line | The same model gives the same picture, and 500 tables with 597 keys take 12 ms in a release build |
| Line storage | One sorted list of pieces per row | One map entry per cell | The map took three times longer |
| Thread of the layout | The interface thread | A worker thread | 12 ms for 500 tables |
| Nearest box | A box that starts past the edge of the selected box | A center past the center | A wider box below looked like a box on the right |
| First selection | The selected table of a table focus, or the box at the top left | The first name | The view starts at the start of the picture |
| Styles | Existing styles of the theme | New fields in the three themes | The same look with fewer changes |
| View row | `d` refuses with a reason, and the explorer page hides it | Open the diagram of the schema | A view has no keys |
| Mermaid label | The names of the key columns | The name of the key | A generated key name says less, and SQLite gives a number |
| Mermaid cardinality | `\|o` when a key column accepts `NULL`, else `\|\|`. `--` when each key column is in the primary key of the child, else `..` | One fixed form | The text keeps the facts of the catalog |
| Mermaid names | `e<n>` ids with the name as alias. A type or a column name keeps only letters, digits, `-`, `_`, parentheses, and brackets, and a changed name keeps the original as a comment | The raw names | A database name can hold any character |

### Known limitations of the diagram

- The diagram exports only to SVG, and the zoom changes the columns of each box, not the scale.
- A stub has no columns, so its line meets its name row.
- Two keys that read the same column share the end of their lines. A key that leaves a column that another key reads can share a row with it in the same gutter.
- A cycle of track rules in a gutter would let two lines share cells. The layout counts it in `conflicts`, and the tests expect zero.
- The layout runs on the interface thread. A very large schema delays the key that reads it or that toggles **keys only**.
- Mermaid loses the spaces of a type, such as `character_varying(30)`. The documentation of Mermaid does not describe a key from a table to itself, and no Mermaid version was checked with it.
- A SQLite column without a type shows `any` in the Mermaid text.

## Consoles in the tree of the explorer — 2026-11-02

The user found that the tree did not show the consoles, and asked for a **Consoles** node in each connection. The `n` list stays as it is.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. List | Saved and open consoles, with the `(open)` mark | Only saved consoles | Each console tab of the connection has a row, also without text |
| 2. Node | Only with consoles, and closed at the start | Open at the start; always present | The tables stay near the top, and a connection without consoles has no new row |
| 3. `Delete` on a console row | Removes the script, with the question of the list. An open console refuses | No effect | The key already removes a script in the list, and on this row it must not ask to remove the connection |
| 4. `r` on a console row | Renames, as in the list. An open console renames its tab | Read the catalog | A console has no catalog. `r` keeps its meaning on the other rows |

Implementation decisions:

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Place of the rows | `Connection::consoles`, rebuilt by `refresh_tree_consoles` | A read of the disk in `Navigator::rows` | The tree reads its rows at each frame and at each key |
| When the rows change | After a change of a console, and when a connection opens | At each event | The list reads the disk. Only a connection open in the tree reads it |
| Changes from outside | `r` on another row reads the list again | A watch of the folder | A second program rarely changes this list, and `r` already means a new read |
| Tree filter | Lists only relations | Also lists consoles | `KEYMAP.md` defines the filter for tables and views |
| Cursor | Holds the console name, and a rename moves it | Holds the script id | An open console without a file has no script id |
| Order | Saved consoles first, the newest first, then open consoles without a file | Open consoles first | The list of `n` uses this order |

Known limit: at the default width of the panel, a long name cuts the `(open)` mark. The tab row still shows the console.

## `Ctrl+W` menu by panel — 2026-11-02

The user asked that the `Ctrl+W` menu lists only the commands that fit the context of the cursor. `KEYMAP.md` already had this rule for the prefix options, but the code did not apply it.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. Rule | A command stays when it has an effect now and belongs to the panel of the cursor | Only the state of the command | A run with the cursor in the navigator acts on the console, and not on the row |
| 2. Key of a hidden command | The key keeps its action | The key stops | The menu is a list, and no current command changes. The hint row uses the same rule |
| 3. Stop, commit, and rollback in the navigator | They stay while they act | Only with the cursor in the console | The session stays occupied until the user acts |

Implementation decisions:

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Place of the rule | `fits_cursor` adds the panel to `command_available` | Change `command_available` | The palette reads `command_available`, and this task does not change the palette |
| Run commands | The conditions of `editor_hint`: a connection or a file to run, and a text to plan, format, or comment | Own conditions | The menu and the hint row agree |
| Commit | `ending_commands` reads `fits_cursor`, so a failed transaction has no commit in both lists | Repeat the check | One point holds the rule |
| Empty group | `columns_of` leaves it out of the height | Remove it in `prefix_menu` | The explorer page uses the same code |

## Explorer commands in the `Ctrl+W` menu — 2026-11-02

The user found that `S` was not in the `Ctrl+W` menu, and asked for a shorter hint row in the explorer, with each command available in `Ctrl+W`. The user also asked that no current command changes. This request replaces the rule that the hint row lists each command that acts on a row of the explorer.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. Access | A second page of the menu, `Ctrl+W Tab`, with the keys of the explorer | New letters in the first page; the same letters in the first page with the focus in the explorer; a list that runs nothing | Seven keys of the explorer have another meaning after `Ctrl+W`. A page keeps one letter per command and changes no key. A list that runs nothing would show `n New console` while `n` opens the next tab |
| 2. Where the page works | In any panel, on the row of the explorer | Only with the focus in the explorer | The title names the row, so the target stays on screen |
| 3. Hint row | Each row of the explorer shows only the main commands | Only the connection row | The page lists each command, so one rule serves each row |
| Sessions | `Ctrl+W S` stays in the first page, with the connection of the tab | Only in the page | The user asked for it. The key was free |

Implementation decisions:

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Keys of the page | A key goes through the `Navigator` region of the key map | Own bindings for each command | A custom key works in the page with no more code, and a new command needs one row |
| What the page lists | `explorer_commands`, the commands that act on the row | Each command at all times | The row of the footer used this rule, and a key without effect spends space |
| Connection commands | Only on the connection row | On each row | On a table, `Del` would remove the whole connection |
| Second key text | `prefix_keys` uses `key_label` | Keep the first character | `tab` would show as `t` |

## Hint line — 2026-10-31

The user asked that the footer always show the most relevant commands for the moment.
An audit found useful commands outside the line and commands without effect inside it.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Rule | Each state lists the commands that act on it, in relevance order | Fixed list per panel | A key without effect spends space, and a useful key stays hidden |
| Space | A command that does not fit leaves whole, and a short command after it still enters | Cut the line at the border; require each state to fit in 80 columns | The order decides what a small screen shows, and no key stays cut. This replaces the rule of closing the navigator line at 80 columns |
| Stop | First command in every busy tab | Only in the editor | A long read holds a session, and the focus may be in the grid |
| Transaction | `commit` and `rollback` come first in the editor and the results | Only on the buttons | The transaction holds a session until the user decides |
| Navigator | The commands change with the cursor row. The connection commands stay on the connection line | Same list on every line | On a table, `Del` would remove the whole connection, and that hint does not help there. The keys keep acting, and `F1` lists all |
| Without connection | The editor swaps `run` and `script` for `connection` and `navigator` | Keep `run` | Without a connection, `F5` only shows a warning |
| Window order | The hint choice follows the `on_key` order | Keep its own order | The line needs to name the keys of the window that receives the keys |
| Navigator labels (2026-11-01) | Each command names its own object, such as `n new console` and `Del remove connection`. The console commands come before the connection commands | Group titles, such as `Console:` and `Connection:`; keep `new`, `add`, `edit`, and `drop` | The user could not see whether a command acted on the console or the connection. At 80 columns, a SQLite connection loses `a`, `Del`, `Right`, and `F1`. The keys keep acting |
