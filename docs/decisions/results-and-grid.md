# Decisions — Results and grid

<!-- Agents: newest first. List the headings with scripts/doc-section.sh --toc docs/decisions/results-and-grid.md, then read one: scripts/doc-section.sh docs/decisions/results-and-grid.md 'heading'. -->

Part of the [decision record](../DECISIONS.md). The rules at the top of that file apply here.

## Selection statistics, column layout, cell time, JSON columns, and the key peek — 2026-12-18

The owner asked for grid tools that make a result faster to read: numbers of a selection, a view order of the columns, a readable time, the keys of a JSON column, and the referenced row of a key without a new tab. The owner approved the keys and the rules below with the plan.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Selection statistics | A selection of 2 or more cells shows `n`, `Σ`, `avg`, `min`, and `max` on the right side of the status line, for example `n 12 · Σ 1234.5 · avg 102.9 · min 1 · max 900`. Without a number, only `n` shows. | A window with the statistics | The status line shows them without a key. |
| Narrow status line | When the row is too narrow, the position, the data use, and the pool go first. The statistics and the other grid parts go after them, then the schema, the selected characters, and the agent. | The statistics go first | The owner approved it after the first delivery (2026-12-18): at 100 columns the statistics did not show. |
| Masked columns | A column of **Hide columns** counts in `n` only. Its values stay out of the statistics. | Statistics of the masked values | The rule hides the values. A sum shows them indirectly. |
| Copy with the query | **Copy as** has **Markdown with the query**: a ```` ```sql ```` block with the statement, an empty line, and the Markdown table. It is the last format, so the places of the other formats stay. It shows only when the result has a statement. The mask rules of **Copy as** apply. | A second copy key | One list keeps the formats together. |
| Column layout keys | `z` freezes the columns up to the cursor column; `z` on the last frozen column frees them. `H` hides the cursor column. `{` and `}` move it left and right. **Show all columns** is in the palette only. The keys are the same in both modes. | `Alt+←/→` to move a column | `Alt+←/→` are the global **Back** and **Forward**. |
| Layout scope | View only, for the session. A new run keeps the layout when the column names are the same; other names clear it. No file keeps it. The last visible column does not hide and does not freeze, and the refusal tells why. The status line shows `N columns not shown`. | Save the layout | The owner chose the session only. |
| Copy and export of a layout | `Ctrl+C` and **Copy as** follow the view order and skip the hidden columns. **Export** writes all the columns in the database order. | Export of the view | An export file is the full result. |
| Cell time | The grid keeps the text of the database. The status line shows the relative time of the cursor cell (`3 min ago`, `in 2 h`). The row window `r` adds `(local 2026-12-18 11:30:00 · 3 min ago)` after a time value with a zone. | Convert the grid text | The database text stays the truth. |
| Time without a zone | No conversion. The relative time uses the zone of the machine, and the mark `no zone` shows: `(3 min ago · no zone)`. | Read it as UTC | The value has no zone; a conversion would be a guess. |
| JSON columns | `J` on a column with JSON objects opens a new result tab in memory with the columns of the result and one `<column>.<key>` column for each first-level key, in the order of first arrival, at most 64. A string shows without quotes, a number keeps its digits, an object or array stays JSON, and a missing key or `null` is NULL. A cell over 1 MiB or with invalid JSON gives NULL keys. Nothing runs. | Change the current tab | The source result stays as the database gave it. |
| Next level | `J` on an object column of a JSON tab adds the keys of that column as `<column>.<key>`, in a new tab. A key that is already a column stays out, so the source column of the first `J` refuses with "No loaded value of the column is a JSON object with a key that is not a column yet." | All levels at once | The owner approved it after the first delivery (2026-12-18). One level at a time keeps each tab small. |
| JSON limits | Console results only: a table tab refuses with "A table tab does not expand JSON. Run the query in a console to expand it." A masked column refuses. The new columns use the memory limit of the results. | All levels at once | The first level keeps the tab small. |
| Key peek | `P` in a table tab, where `F` can follow a key, reads the referenced row with `LIMIT 2` in a pool task and shows it in the row window. More than one key opens the choice of `F`. Zero rows shows "No referenced row." `Enter` opens the table tab of the row, as `F`. The run guard and the mask rules of the connection apply. | Open a tab, as `F` | A look at the row does not need a tab. |

## Conditional formats of a column — 2026-12-17

The owner asked for formats that show the values to look at in a grid: a color scale, negative values, and values equal to a cell. The formats stay for the session only, and they must work without colors.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Key | `M` in each grid, in both modes, and the palette command **Format column**. It opens a list for the column of the cursor: Color scale, Negative values, Values equal to this cell, Clear the format. | A form with thresholds | Four choices cover the request with one key and one list. |
| Rule key | The column name. A new run of the same statement keeps the format of each column that stays, and drops the others. | The column place | A changed `SELECT` moves the places, and a format on the wrong column misleads. |
| Storage | Session only. No file keeps a format. | Save in the console file | The owner chose the session only. |
| Scale | Minimum and maximum of the loaded numbers, 5 steps. A step mark `▁▂▃▅▇` comes before each value, and the column is one cell wider for it, so the mark does not cut the value. Low steps use the hint style and the top step uses the key style. The range is calculated again only when the table generation changes. | A color per value only | The marks show the step without colors, and in the no-color theme. |
| Negative values | Error style and bold. | Color only | Bold shows without colors. |
| Equal values | Good-mark style and underline. The value is the full text of the cell, and NULL matches NULL. | Partial match | An exact value has one meaning. |
| Priority | The cursor, the search, and the selection come before a format. A changed cell keeps its `*` mark before a scale mark. | A format over the cursor | The user must always see the cursor and the selection. |
| Refusal | A scale or negative values on a column with values that are not numbers shows "The column has values that are not numbers. Use "Values equal to this cell"." | A silent skip of the text cells | The user must know why nothing changed. |

## Chart grid lines by chart type — 2026-12-17

The decision "Chart appearance and configuration" approved a dotted grid on the tick rows for all charts. The terminal draws it only on line and volume charts, and the SVG draws grid lines for lines and bars. The owner approved the text that follows the code.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Terminal lines and volume | A dotted grid (`·`) on the empty cells of each Y tick row | No grid | The ticks of the Y axis are rows; the dots help to read a value |
| Terminal bars | No grid. Each row shows its label, its bar, and its full value | Dotted columns at value ticks | The horizontal bars have no value axis; a grid needs a new axis and crosses the labels and the zero column |
| SVG | Light grid lines (`#eeeeee`) at the Y ticks of line, volume, and bar charts | The terminal rules in the SVG | The SVG bars are vertical and have a Y axis with ticks |

## Hidden series: keys, count, and new run — 2026-12-17

The owner chose three more improvements of the hidden series.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Keys of grouped bars | `gridUp` and `gridDown` select a series of grouped bars, and the legend marks it as it marks a series of lines. `gridOpenValue` hides or shows the selected series. The cursor stays on its bar; `gridLeft` and `gridRight` still move it | `Enter` on the bar under the cursor | The same keys as the lines; the mouse is not necessary |
| Count | While the chart has no cursor, the footer shows the count of the series that the user hid, as `1 hidden`, for lines and bars | No count | A hidden series is easy to forget |
| New run | A new run of the same statement place with the same columns hides the series with the same names again. A new series shows; a name that the data does not have changes nothing. In memory only, as the chosen columns | By place in the data | A name stays when the rows change the order of the series |
| Grid view | `gridView` (`V`) keeps the names of the hidden series, and the next chart of the tab hides them again. `chartKind` (`t`) and the panel `B` make a new chart that shows all the series | Keep them also through `t` and `B` | The user goes back to the same chart; other columns give other series |
| Show all | `chartShowAll` (`a`, both modes, palette and menu) shows all the hidden series. It is available only while the chart has a hidden series and the panel is closed. The cursor of the bars stays on its bar, and the status line shows `All series shown` | Only one series at a time | One key restores the full chart |
| SVG note | The export writes the count of the hidden series under the legend, as `1 hidden`, after the interval of a volume | No note | The picture tells that it is not complete |

## Bar legend, type status, and first interval — 2026-12-17

Partly replaced by [Hidden series: keys, count, and new run — 2026-12-17](#hidden-series-keys-count-and-new-run--2026-12-17).

The owner chose three improvements of the chart view from the list of the review.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Bar legend | A click on an item of the legend of grouped bars selects and hides or shows its series. The legend marks a hidden series with `·`; the bars, the value range, the cursor, and the SVG leave it out. The export of a chart with all its series hidden is refused | No click on a bar legend | The user compares fewer series |
| Type status | `t` shows the new type in the status line, as `Chart type: Bars` | No message | The user sees which type the key chose |
| First interval | Under **Interval**, the panel shows the label of the first interval of the chart, with the weekday for a day or a week, as `2026-12-07 (Mon)` | No example | The user sees where an interval starts before applying it |

The click on the legend of the lines still selects the series.

## Chart appearance and configuration — 2026-12-17

Partly replaced by [Bar legend, type status, and first interval — 2026-12-17](#bar-legend-type-status-and-first-interval--2026-12-17), [Chart grid lines by chart type — 2026-12-17](#chart-grid-lines-by-chart-type--2026-12-17).

The chart view showed the data poorly: full blocks only, no negative bars, three Y labels without round numbers, no axis names, and four lists in a row for `B` without a preview. The owner approved these changes in a review of the view. The text chart `b` does not change.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Bars | Blocks of 1/8 (`▏▎▍▌▋▊▉█`); a negative bar goes left of a zero axis | Full blocks only | Small differences and negative values stay visible |
| Grouped bars | Two value columns or a series column give one line for each series under each label. The label shows on the first line only; each line has the color and the number of its series; a legend shows when there is more than one series | Stacked bars | A line for each series keeps each value readable in text |
| Axes | Round ticks (1, 2, 5 × 10ⁿ, and round times), their count from the height and the width, a dotted grid on the tick rows, the column names as axis titles, and a title line | Minimum, middle, and maximum | Round numbers read faster |
| Cursor | A `●` marker on the point; the footer shows the X and the value of each visible series at it. `Ctrl+C` copies the selected point without digit separators | The selected series only | One look compares the series |
| Numbers | Setting **Chart numbers** (`chartNumbers`): thin space (default), comma, dot (decimal comma), or no separator. The axes keep the `k` and `M` suffixes; the bar values, the footer, and the SVG use the full number. Charts only | One fixed format | User choice |
| Panel | `B` opens a panel at the right of the chart (36 columns): Type, X, Values, Series, Aggregate, Interval, Order. Each change redraws the chart. A results area under 72 columns shows the panel over the chart | A window in the middle; a strip under the chart | The chart stays in view while the user changes it |
| Close the panel | `Enter` or **Apply** applies; `Esc` or **Cancel** restores the chart of before. A choice that makes no chart shows its reason in the panel, and `Enter` does not apply it | Apply on each change | The user can try a change and go back |
| Column types | Each column shows its type from the first rows: time, number, or text with its count of distinct values. A column that does not fit has a `✗`, and the panel gives the reason | Names only | The user sees why a choice fails before trying it |
| Change the type | `t` (`chartKind`, both modes, palette and menu): Line, Bars, Volume, in a loop. It skips a type that does not fit and explains when no other type fits | Only through `B` | One key tries the next view |
| New run | A new run of the same statement place (number, plan, part) with the same columns opens in the same view (chart or grid) with the same chosen columns. It overrides **Time charts**. In memory only | Save in the console file; always keep | Other columns make the choices wrong; the file keeps SQL only |
| Aggregate | Line and Bars: None (default), Sum, Count, Mean, Min, Max, by X and series, over the loaded rows. Count needs no value column | Aggregate in SQL only | A quick look needs no new query |
| Interval | Only with a time X and an aggregate: Auto (default, at most 120 intervals, as the volume), Minute, Hour, Day, Week (from Monday), Month. UTC, as the axes | Local time | The axes are in UTC |
| Bar order | Row order (default), Value (largest first; a group by its sum), Label | Row order only | A ranking needs no `ORDER BY` |
| Volume | Does not change (Loki). The aggregate and the interval do not apply to it | One model for all types | The volume already counts per interval |

The panel model is in `sqln-ui` (`chart_panel`), its drawing in `ui/chart_panel.rs`, and the key window in `src/app/modal/chart_panel.rs`.

## Sort by a click on a header — 2026-12-16

The owner asked for a sort by a click on a header in the console grid, with a global setting. Before this change, only the table tab sorted, with `ORDER BY` on the database.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. Setting | **Header sort** in the Results section of Settings, `headerSort` in `config.json`: **Memory** or **Database** | A key or a command for each mode | The owner asked for a global choice |
| 2. Default | **Memory**: the grid orders the loaded rows and runs no SQL | **Database** as default | The owner asked for the order in memory by default |
| 3. Place | The console grid and the table tab. In the table tab, **Database** keeps the old `ORDER BY` read. The grid of a compare, a transfer, a structure, a Kafka topic, a MongoDB collection, and an Elasticsearch index always orders its loaded rows | Only the console | One setting gives the same behavior in both grids. A new read cannot make the rows of a compare or a transfer again, and a structure has no `ORDER BY` |
| 4. Cycle | Ascending, descending, then the order of the read | Ascending and descending only | The third click gives back the order of the query |
| 5. Console in **Database** | The query runs again inside `SELECT * FROM (<query>) sqln_sort ORDER BY <column> ASC|DESC`, with the same parameters, in the tab of the same number | Edit the `ORDER BY` of the query text | A wrap works for each query that reads, and the editor text does not change |

Implementation decisions:

- The memory order puts numbers by value first, then text, then binary values, then `NULL`. Descending reverses this, so `NULL` comes first. Equal values keep the order of the read.
- The cursor and the search stay on their rows. The selection clears.
- The rows of **Load more** take their place in the memory order. With pending edits, the new rows keep their place and the order stops, because edits name rows by their place.
- A plan, a compare of two results, a live result, pending edits, and a running console refuse the sort, with the reason.
- In **Database**, only one SQL statement that reads (`is_plain_read`) accepts the wrap. A statement that needs a question is refused, because a click does not ask.
- The header shows `↑` or `↓`. The sorted column is 2 cells wider, so the arrow does not cut the name. A width that the user sets stays, and then the arrow stays and the name is cut.
- In the table tab, a memory order with more pages to load shows that the order applies to the loaded rows. In the console, a memory order of a result that a limit or a stop cut shows the same note.
- The structure grid of a table tab has no `ORDER BY`, so it always orders its loaded rows, as a compare does. A Kafka topic, a MongoDB collection, and an Elasticsearch index do the same, because a click cannot give their order (`TableTab::sorts_in_database`). Before, the click on MongoDB and Elasticsearch explained **Order**, and on Kafka it did nothing.
- A double click on a header counts as one click, as on a cell: the second press of a double click does not skip the descending order.
- A data compare keeps the order of the compare. Its rows come in pairs (the row of the source and its row in the target), and an order separates them. A click on its header explains this.
- In **Database**, two columns with the same name refuse the order, because the database cannot order by one name. The status line names **Memory**.
- In **Database**, the order belongs to one run. The end of the run, also a refusal, clears it, so a result that comes later never takes the order of an old click.
- A memory order reads each number once. The general compare reads the number as `decimal_form` and borrows a plain text, without an allocation. A table with only numbers uses an exact integer key, scaled by the largest fraction length, and a stable radix order; the reader reads the decimal text directly without a copy. Any other table uses the general compare, which compares the two parts of each number without a search for the point. The `grid/order` steps of `benches/hot_paths.rs` order random numbers of up to 9 whole digits and 5 fraction digits. A bench build (thin LTO) orders 1,000 rows, the default row cap, in 0.05 ms, 100,000 rows in 5.2 ms, and 1,000,000 rows in 62 ms, over the target of 50 ms. The tab writes each row directly to its new place, without a sort of the places; the sort of the places took 30 ms of the 87 ms of the step before. The same steps before the radix order and the direct write, in the same build: 0.60 ms, 52 ms, and 731 ms.

## Horizontal scroll bar of the grid — 2026-12-16

The owner reported that a result with many columns shows no horizontal scroll bar. Before this change, the grid had only the vertical bar.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. Display | The bar takes the last row of the grid only while columns are out of view | A row for the bar at all times | The same rule as the editor bar |
| 2. Mouse | A click on the track moves the view to that place. A drag of the thumb moves the view. A cursor out of the new view moves to its nearest visible column | A bar that only shows the position | The same controls as the editor bars |
| 3. Place | Each grid: the console, the table tab, a compare, and a transfer | Only the console | All grids use one drawing, and the horizontal wheel already works on them |
| 4. Unit | Windows of columns: the bar counts the positions from the first column to the start of the last window, which is where the view stops | Columns of all the columns. Display width of all the columns | With columns of different widths, the last window starts before the end that the count of the columns suggests, so a bar by count leaves its thumb short of its end. The display width has no limit |

Implementation decisions:

- A grid with only one data row keeps that row for data and shows no bar, as the editor does.
- A cursor that moves clears the selection, as the wheel does. A cursor that stays in the view keeps the selection.
- The view stops at the window that ends at the last column, so the right side of the grid shows no empty space.
- A new size of the grid ends a drag of the thumb. The bar does not run SQL and does not change a saved file.

## Mouse on the chart — 2026-12-15

Partly replaced by [Chart appearance and configuration — 2026-12-17](#chart-appearance-and-configuration--2026-12-17) and [Bar legend, type status, and first interval — 2026-12-17](#bar-legend-type-status-and-first-interval--2026-12-17).

The owner approved mouse gestures on the chart view of a result, and that the mouse leaves the grid under a chart.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Hidden grid | With a chart on screen, a click, a drag, and the wheel do not reach the grid under it: no cursor move, selection, or column width change | Acting on the hidden cells | The user cannot see what the gesture changes |
| Legend | A click on a legend item selects its series, as `Up` and `Down` | Hiding the series on a click | Hiding stays on `Enter`, so a click never removes data from view |
| Bars and plot | A click on a bar puts the cursor on it; a click on the plot of a line chart puts it on the point of the selected series nearest to that column | No click on the plot | The cursor shows the value of the point in text |
| Wheel | Down and right move the cursor one point forward, up and left one point back | The vertical wheel changes the series | It works on a terminal without a horizontal wheel, and the legend click chooses the series |
| Geometry | The drawing and the hit test share the areas, the legend items, and the first bar. The plot of the lines repeats the layout of the ratatui `Chart`, and a test clicks the drawn cursor column | A second copy of the layout | A change of the drawing or of ratatui fails a test instead of moving the clicks |

## Revert a cell and paste a TSV block — 2026-12-15

The owner approved two grid editing commands: revert one changed cell, and paste a TSV block as pending changes.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Revert cell | `gridRevertCell` (`u`) restores the cell of the cursor to its original value; on a pending insert row it clears that column back to the table default | Removing a whole insert row or discarding all changes | The existing `d` and `Ctrl+D` already cover whole-row and whole-table actions |
| Revert refusals | A cell without a pending change and a row marked for delete refuse with a reason | Silent no-op | The user needs to know why the key changed nothing |
| Paste source | `gridPaste` (`Ctrl+V`) and bracketed paste read TSV in the dialect of `grid::tsv::encode` | CSV detection or a separate dialog | The grid already copies this TSV, and spreadsheets paste TSV |
| Paste target | The top left of the selection, or the cursor cell; the block must fit the loaded rows and columns | Extending the table with new pending rows | Keep the first version small and predictable |
| Paste atomicity | All cells validate and reserve memory before the grid changes; unchanged cells are skipped; a changed protected cell, a deleted row, or a missing budget refuses the whole block | Partial paste or silent skipping | A silent loss of part of a spreadsheet block is worse than a clear refusal |
| Paste values | Empty text stays empty text; `NULL` remains only by `Ctrl+N`; a number follows the column when the cell is `NULL` or the row is an insert, and the shape of the cell otherwise | Reading the text `NULL` as `NULL` | Keeps the existing distinction of `NULL`, empty text, and the text `NULL` |
| Paste focus | With the search or a filter field focused, a paste stays text in that field | Always treating paste as a block | The focused text field keeps its meaning |

## COPY TO STDOUT refuses hidden columns — 2026-12-14

The `COPY ... TO STDOUT` result has one column, `data`, so the mask cannot tell which values it carries. The owner approved refusing it on a connection with **Hide columns**.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Rule | A connection with **Hide columns** refuses `COPY ... TO STDOUT` before the statement runs | Masking the one `data` column, or parsing the table columns | `data` is not the hidden column, and the COPY can read any table or query |
| Where | `prepare_statement` of the runner, before the session, with `text::COPY_MASKED` | A check in the PostgreSQL driver | The runner sees the connection settings and the SQL of every output |
| `FROM STDIN` | Stays allowed, because it sends rows and returns only the count | Refusing every COPY | The mask does not hide an input |
| Bytes | A line that is not UTF-8 stays binary and shows its hexadecimal bytes | `from_utf8_lossy` | Replacing bytes changes the data of `SQL_ASCII` and other non-UTF-8 databases |

## The grid says how many columns are hidden — 2026-12-14

The owner approved two aids around the hidden columns.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Summary | The summary of a result of a console ends with `N columns hidden` when the connection hid any. The event of the columns carries the count (`masked`) | A mark in the header of each column | A derived column has no name rule to show. The header text feeds copy and sort |
| Save | After saving a connection, if the loaded catalog has columns and a pattern of Hide columns matches none of them, the status line names the pattern | A refusal of the save. A warning with no loaded column | Columns load while the user opens tables, so a pattern can match later. The warning only helps a typo |

## Hidden columns follow aliases and expressions — 2026-12-14

The owner approved closing the alias gap of the hidden columns. This replaces the "Alias" row of the decision below.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Rule | A result column is hidden when its name matches, or when its select item reads a hidden column or an alias that carries one: `email AS contact`, `upper(email)`, `SELECT e FROM (SELECT email AS e ...)`, a `WITH` alias, and each branch of a `UNION` | Name only | An alias or a function showed the value |
| Where | `sqln_sql::sql::derived_columns` reads the tokens of the statement, and the runner gives its `Derived` to the sink with `mask_derived`. The sink combines it with the name flags when the columns arrive | A rule in each screen | The sink is the one place that every output passes |
| Position | By item position when the list has no `*`. With `*` or `t.*`, by the alias names only | Guessing the columns of a wildcard | The server decides them |
| Cost | A computed item that only reads a hidden column, such as `count(email)`, is hidden too | An exception for aggregates | One simple rule is easy to explain |
| Limit | Best effort: a view, a function of the server, and a `SELECT *` over a renamed table column still show the value. SQL languages only (SQL and CQL) | A full SQL parser | The mask guards against a slip. The text still says to use database permissions |

## Hidden columns of a connection — 2026-12-14

Partly replaced by [Hidden columns follow aliases and expressions — 2026-12-14](#hidden-columns-follow-aliases-and-expressions--2026-12-14).

The owner approves a list of column names for each connection whose values SQLN replaces with `********`, so a screen share, a copy, an export, or the agent of the connection never receives them.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Setting | `maskColumns` of the connection (field **Hide columns**): up to 32 names of up to 128 characters. A name matches the name of a result column, ignoring case, and `*` matches any text | A rule for each table, or a regex | A short list is easy to read and to review in a shared file |
| Where | `ResultSink` of every statement, before the memory budget, the grid, a capture, or an export read the row. One place covers the grid, the copy, the export, the agent, and the batch | A mask in each screen | A new screen could skip it |
| Value | `NULL` stays `NULL`. Any other value, text or binary, becomes `********` | Keeping a part of the value | A part of a card or an email still identifies it |
| Alias | The mask names the column of the result. `SELECT email AS contact` shows the value | Parsing the SQL for the source column | It is a display rule, not a permission. The text says to use database permissions for real protection |
| Edit | A table tab with a hidden column refuses every cell edit, new row, and delete mark, and says why | Editing the other columns | A key or an old value in the `WHERE` would be `********` |
| Diff and compare | Both sides use the masked values | Reading the real values | The same rule must hold in every output |

## Compare a result with the same statement on another connection — 2026-12-14

The owner approves comparing the same read on two connections, for example a staging and a production database, with the diff that `D` already gives.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Command | `gridCompareConnection` (`X`) in the result of a console. A list of the other connections with the same dialect, then the run, then the key picker of `D` | A new dialog with two connection fields | The result already holds the statement, the schema, and the parameters |
| What runs | Only a complete result of one plain read that ran alone (`is_plain_read`). The refusal says the reason | Any statement | A write would run on a second database |
| Run | A temporary task of the pool of the chosen connection, like the read of a DDL, with its credential, trust, audit, row cap, and timeout | A shared console of the connection | The run must not touch a console or a transaction of the user |
| Output | A new tab named after the connection, after the grids of the statement. The selected tab stays. A new run of the statement removes it | Keeping the rows only inside the diff | The user can read, search, and export the other side |
| Different columns, or rows cut by the cap | The tab opens with a message, and no comparison starts | A partial diff | `D` already requires complete tabs with the same columns |

## Result differences as a grid tab — 2026-12-12

The owner asks for the differences of two results in a grid, with no fixed baseline. The comparison of `D` keeps its choice of the other tab and of the key columns.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Output | The comparison opens a read-only result tab `Diff #N.P`, after the grids of its statement, with a `Change` column and the columns of the result | The text overlay of the report | The grid gives the cursor, the search, the copy, the export, and the column widths that the user already knows |
| Rows | `+ added` and `- removed` rows, and a pair `~ before` and `~ after` for a changed row. The summary row reads `A -> B: N added, N removed, N changed` | A cell by cell text list | A pair of rows shows both values next to each other |
| Changed cells | In a `~ before` and `~ after` pair, a cell that differs between the two rows shows the mark `*` and the underlined hint style, like a pending cell edit. `changed_cell` reads the pair at draw time | A stored list of columns; color only | The rows stay plain values, and the mark reads without colors |
| Memory | The rows reserve their bytes in the data budget while the job runs. A row that does not fit cancels the job with the memory reason, and nothing stays | A partial grid | The rule of the analysis jobs holds: no partial report |
| Life | The tab is a snapshot. A new run of its statement number removes it, and closing it frees its bytes | Keep it linked to the two source tabs | No second path of invalidation |
| Limits | A diff tab is no source of profile, chart, comparison, or edit | Analyze a diff | A difference of a difference has no use |

[Analysis of loaded results](#analysis-of-loaded-results) keeps the keys and the failure rules. Only its output changes.

## Count of Loki lines on the server — 2026-12-07

The count chart of a Loki log result reads the loaded lines only, so `LIMIT` caps it. The owner asks for an optional count of all lines, without a change to the default.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Default | The count chart still reads the loaded lines only | Always ask the server | The default sends no new query |
| Command | `chartServerCount` (no default key, palette and menus) runs `sum (count_over_time(...))` of the log expression, with its range and step, by the series label of the chart | Change the original query | The user text and the loaded lines stay |
| Place | The answer opens in a new result tab, as a chart, whatever the setting **Time charts** says | Replace the log tab | The two counts can be compared |
| Without a range | The count reads the last hour | A refusal | A log query without `OVER` reads the last hour too |

The statement is built by `sqln_lang::loki::volume_statement`. The editor text does not change.

## Charts of results — 2026-12-07

Partly replaced by [Chart appearance and configuration — 2026-12-17](#chart-appearance-and-configuration--2026-12-17).

The Prometheus and Loki connectors return time series and logs. A grid of samples hides the shape of a series, so the owner asks for a chart of the result, for these connectors first and for SQL results too.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Place | `V` (`gridView`) switches the console result between the grid and the chart, in the same tab | A new tab or a window | One result keeps one tab; the switch keeps the rows |
| Auto open | A Prometheus or Loki range result opens as a chart. The setting **Time charts** (`chartAutoOpen`, On) turns it off | Always the grid | A range query asks for a series over time |
| Hint | The connector sends a chart hint with the columns: time, value, and labels, or the time of log events | Guess from the column names | The connector knows the shape of its answer |
| Loki logs | A count of the loaded lines per time bucket, by level when a level column exists | A new metric query | No new query: the chart uses the loaded rows, and the limit of the query applies |
| SQL | The chart guesses the columns: a time column gives a line, a text and a number give bars, two numbers give a line. `B` (`chartColumns`) chooses the type and the columns | Prometheus and Loki only | The same view serves every result |
| Drawing | Braille lines of ratatui, a legend line with a number for each series, and a footer with the point under the cursor | Colors only | A terminal without colors still tells the series apart |
| Series name | A result without `__name__` names each series by its labels alone, `status="paid"`, joined with ", ". A result with `__name__` keeps `up{job="api"}` | Braces around an empty metric name | `{status="paid"}` shows a metric name the result does not have |
| Limits | At most 12 series, the ones with the largest values; the points take memory of the grid budget, and the build reads rows in slices between frames | Unbounded series and points | A large result stays responsive and bounded |
| Keys | In the chart, left and right move the cursor, up and down select a series, `Enter` hides it, and `Ctrl+C` copies the point | New chart keys | The grid keys keep their meaning |
| Text chart | `b` (`gridChart`) stays | Replace it | It shows exact values in order and works in a table tab |

The model is in `sqln-core` (`chart`), the view state in `sqln-ui` (`chart_view`), and the drawing in `ui/chart.rs`. The view is for console results only.

## Copy as, and filter by value — 2026-12-02

The user asks for two actions of daily work on a grid, after a comparison with other clients.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Copy as | `C` opens a list: CSV, JSON, Markdown table, SQL `INSERT`, and `IN (...)` list. It copies the selected cells | One key for each format | One key and one list keep the keys free |
| Header | CSV and Markdown have a header | Cells only | The names make the text readable alone |
| `IN` list | `(1, 2, 3)` of one column. `NULL` values stay out, and the status line gives their count | Write `NULL` | `IN` never matches `NULL` |
| `INSERT` on a console result | The table name `table_name`, with a note on the status line. A table tab uses its real name | Ask for the name | User choice |
| Sources | Redis, Kafka, MongoDB, and Elasticsearch offer neither `INSERT` nor the list | Offer SQL there | Those languages take no SQL |
| Filter by value | `+` keeps and `-` leaves out the value of the cell in a table of a SQL source. A `NULL` cell gives `IS NULL` or `IS NOT NULL` | Redis, Kafka, MongoDB, Elasticsearch | They have no `WHERE` field; the action gives the reason |
| Exclude | `column <> value`, so rows with `NULL` leave too | `column <> value OR column IS NULL` | User choice: the SQL rule |
| Current filter | `(current) AND new`, and the table reads at once. A current filter with a line comment, or a value with control characters, refuses the action with the reason | Replace the filter; wait for `Enter` | User choice. The field is one line, so it would change those texts |

Implementation notes: `sqln_exec::export::copy_text` writes the formats with the `Encoder` of the export files. A Markdown `NULL` is an empty cell, as in CSV.
## Removed key name gridKeepPrevious — 2026-11-30

A review of the legacy code finds the exception that loads the removed action `gridKeepPrevious`. The user asks to remove it.
This entry replaces point 11 of "Result tabs by statement number — 2026-11-20".

| Point | Approved rule | Rejected | Reason |
|---|---|---|---|
| Old key maps | A saved `gridKeepPrevious` key is refused as an unknown action, like any other unknown name. The user removes it from `config.json` | Load it without effect | User choice. Only the releases 0.4.0 to 0.5.1 had the action |

## Result tabs by statement number — 2026-11-20

Partly replaced by [Removed key name gridKeepPrevious — 2026-11-30](#removed-key-name-gridkeepprevious--2026-11-30).

The user asks for result tabs like DataGrip: each statement of the console has a number, its result opens a tab with that number, and a new run of the same statement replaces only that tab.
This entry replaces the rule "clear the previous result tabs when accepting a new execution" of the [initial plan](../INITIAL_PLAN.md) and the retention of the [analysis of loaded results](#analysis-of-loaded-results).

| # | Point | Approved rule | Rejected | Reason |
|---|---|---|---|---|
| 1 | Identity | The place of the statement in the whole editor text when it runs. A selection or a subquery takes the number of the statement around it | Follow the edits of the editor; the text of the statement | Simple and predictable. Inserting a statement above renumbers the statements below |
| 2 | Name | `#3`; more grids of the same statement are `#3.2`, `#3.3`; a plan is `Plan #3` | `Result 3`; the start of the SQL | Short, so many tabs fit at 80 columns |
| 3 | Replacement | The first grid of `#n` in a run removes every tab of `#n`. A plan replaces only `Plan #n` | Keep the old grids | A tab must describe the last run of its statement |
| 4 | Without a grid | A statement that ran and gave no grid (a change, DDL, an error, a timeout, a stop, an unknown end) removes the old tabs of its number. A statement that did not run keeps them | Keep the old tab; mark it as old | The old grid no longer describes the statement |
| 5 | Other numbers | A run touches only the numbers of its statements; the other tabs stay until `x` or `Delete` | **Run all** clears the rest | Nothing leaves without a request |
| 6 | Order | By number; the grids of a statement in order; the plan after them | By recency | A replaced tab keeps its place |
| 7 | Tab on screen | The first grid of a run comes on screen. At the end, the rule "Tab after the execution" of [Execution](execution.md) applies to the results of this run | The first result | The recorded rule keeps a stop visible |
| 8 | Messages | Keeps the messages of every run, under the existing byte limit. `Messages (n)` counts the warnings of the last run | Only the last run | The user chose a log |
| 9 | Full budget | A run is refused when the free budget, plus the bytes of the tabs that it replaces, is under 1% of the limit. The status line asks to close result tabs or to raise the limit. A budget that fills during the read stops the result as before | Close old tabs automatically; truncate only | The user decides which results leave |
| 10 | Comparison | `gridComparePrevious` (`D`) compares the active tab with another complete tab of the console with the same columns: a list of tabs, then the key columns. `gridKeepPrevious` (`B`) is removed | Keep the retained previous result | Two open tabs already hold both sides |
| 11 | Old key maps | A saved `gridKeepPrevious` key loads without effect and without an error | Refuse the key map | Old configurations keep loading |

- Each tab keeps the statement, schema, bound parameters, and the one-statement flag of its run. A full export reread uses them, so it never reads the current editor text.
- Events of an old execution make no tab, and a replaced tab releases its budget once.
- No saved format changes: results are not saved.

## Table statistics and AI explanations

The user requested table statistics and AI explanations of errors and plans. The user chose SQL transmission with consent, Redis support, already loaded schema metadata, and both palette commands and fixed shortcuts.

| Point | Implementation |
|---|---|
| Statistics | The structure tab adds Statistics on PostgreSQL and MySQL. Each row names one metric. Counts are estimates; the read starts no `COUNT(*)` or maintenance operation |
| Error | Explain the newest failed user command since the current connection association, with its effective statement and error text. A connection change keeps earlier history visible but excludes its errors from AI explanations, even after a return to that connection |
| Plan | Explain the plan on screen with its original executed statement, not later editor changes. Never run `EXPLAIN` or `EXPLAIN ANALYZE` to answer this request |
| Metadata | Include an AI schema snapshot only when already loaded. Apply the context limit and mark reduced metadata |
| Consent | Each explanation asks for approval. Existing completion approval does not cover error text or plan predicates |
| Provider | Reuse the configured provider, credentials, and limits. Keep MCP authorization separate |
| Output | Show bounded text in the existing text window. Wait while another window or input prompt is open, including active editor and grid searches, parameter fields, and the navigator filter. Esc first closes the active input. Reserve text and worst-case display caches before showing the answer. Never apply or execute generated SQL |
| Commands | `aiExplainError`: `Ctrl+W M`; `aiExplainPlan`: `Ctrl+W T`. Both appear in the palette and support custom bindings |
| Cancellation | Esc, Stop, tab changes, console closure, and a new execution cancel the explanation and reject late responses |

## Visible result tabs

The user approves keeping the selected result tab visible when the row is too narrow.

- The result row follows the selected result, Plan, or Messages tab, including after resize or result closure.
- `<` and `>` mark hidden tabs. A click selects the nearest hidden tab on that side.
- Existing result navigation, custom shortcuts, conventional mode, and Vim mode stay unchanged.
- Drawing and mouse hit testing share the same positions and original result indices.
- Layout work stays bounded by the row width, not the number of results.
- Navigation preserves editor text, cursor, and selection. It runs no SQL and changes no saved format.

## Cell inspection and editor controls

The user approves interactive scrollbars, cell search, JSON validation and formatting, and selected character counts.
The user does not request independent scrolling without cursor movement.

- Console and cell-editor scrollbars accept track clicks and thumb drags. Resize ends the drag.
- Scrollbar input uses the existing cursor-in-view rule. It does not edit text, replace a selection, or run SQL.
- Read-only text windows support literal, case-insensitive search with `Ctrl+F` and the effective editor Find key.
- Enter/Down and Shift+Enter/Up walk matches. Escape closes the search before the window.
- Search preserves the copy selection, uses bounded work, and reads hexadecimal digits without expanding the entire value.
- Search stops at one million matches and labels the partial count. This matches the existing grid-search ceiling.
- Cell JSON checks show validity or the error line, character column, and reason, within the existing 1 MiB input limit.
- Checks do not add a save restriction. The existing column validation and save guards still apply.
- The cell `formatSql` binding and the **Format JSON** button format JSON explicitly as one undo step.
- Formatting preserves key order and digits, keeps text after refusal, and never keeps or saves the value automatically.
- Value footers, cell-editor hints, and the console status show selected Unicode character counts, including line breaks.
- Critical console status labels take priority over the selection count in a narrow terminal.

## JSON colors in cell windows

The user requests JSON colors in the read-only value window and the cell editor.

- Both places share JSON token detection and the existing theme styles.
- Keys use the identifier style. Strings use the string style. Numbers use the number style.
- `true`, `false`, and `null` use the keyword style.
- Only valid objects and arrays activate JSON colors. The editor checks each changed revision within the 1 MiB input limit.
- The value window uses its validated original and formatted shapes, within the existing display limits.
- Colors do not change text, key order, number digits, selection, copy, or save behavior.
- The SQL console keeps its SQL colors. No new preference or saved format is needed.

## Text selection in the cell window

The user requests text selection with the mouse and approves `Shift+arrows` and selection-aware copy.

- Drag selects text. A click sets a new selection start. `Shift+arrows` extends the selection.
- `Ctrl+C` copies the selection. Without a selection, it copies the complete text in the current shape.
- Copy preserves source characters and line breaks. Display wrapping adds no line breaks.
- Scrolling and resizing keep the selection. A JSON shape change or a row change clears it.
- Shared read-only text windows use the same selection and copy behavior. Existing scroll and row keys stay unchanged.

## Analysis of loaded results

Partly replaced by [Result tabs by statement number — 2026-11-20](#result-tabs-by-statement-number--2026-11-20).

The user approves column profiles, ordered text charts, and differences between consecutive console executions.
[Result tabs by statement number](#result-tabs-by-statement-number--2026-11-20) replaces the retention and the comparison of consecutive executions with a comparison of two open tabs.
The existing EXPLAIN ANALYZE implementation remains; no second execution path is needed.

| Point | Approved rule |
|---|---|
| Profile | Current column: loaded row count, NULL count and percentage, distinct values, and numeric-only min/max and histogram |
| Data | No new query. A partial result or current table page carries a loaded-rows scope label |
| Charts | Bar or line from two numeric columns. Preserve result order and keep every repeated X occurrence separate, without aggregation |
| Retention | Optional per console; one previous complete result in memory, under the shared data budget |
| Matching | The user selects key columns. Reordering rows does not create differences |
| First comparison | Exactly one complete data result per execution; no query plans or partial results |
| Failure | Explain the failure or memory limit and cancel. No partial report, automatic retry, or additional query |

Implementation notes:

- `Action` registers `gridProfile` (`p`), `gridChart` (`b`), `gridKeepPrevious` (`B`), and `gridComparePrevious` (`D`).
- Existing menus, palette, hints, custom shortcuts, conventional mode, and Vim mode share availability.
- Distinct counts exclude NULL and reuse the equality of `compare::data`; numeric min/max keep decimal precision.
- Histograms use ten equal-width approximate ranges, or one range for a constant column. Unsupported numeric values carry an exclusion count.
- Charts use occurrence positions, not numeric X distances. Line sections keep every point without sampling; point text preserves the values.
- Comparison requires identical ordered column names and unique selected keys on both sides. It produces a report, not synchronization SQL.
- Retention moves the old rows without cloning or releasing their budget charge. An execution failure or incomplete result cancels comparison and releases the snapshot.
- Work advances in bounded steps and rejects changed generations. Scratch indexes, points, and report text use the shared budget.
- Reports use the existing scrollable, copyable text window. Cancel releases the job and its reservations. No saved format changes.

## Grid inserts and deletes — 2026-11-06

The user asks for pending inserts and deletes in the grid editing of table tabs, beside the pending updates.
This entry extends "Grid editing — 2026-11-04"; every rule of that entry stays.

| # | Point | Approved rule | Rejected | Reason |
|---|---|---|---|---|
| 1 | New row | `n` appends one pending insert row of empty cells at the end of the loaded rows; `F2` edits each cell with the existing modal | A whole-row dialog | One flow with the updates; the modal already edits values |
| 2 | Empty cell | An empty cell in a pending row means "not provided": the column stays out of the `INSERT` and the database default applies. NULL stays explicit | Store a distinct unset value | The default case needs no typed input |
| 3 | Delete mark | `d` toggles the delete mark of the row of the cursor. A row with cell changes returns to its original values, because the delete wins. A second `d` on a pending insert row removes it, and no statement runs for it | Refuse the mark while cells changed | The user decides; the review shows the final SQL |
| 4 | Keys of a marked row | A row marked for delete refuses cell edits until the mark leaves | Edit and delete at once | Two pending states of one row can disagree |
| 5 | Insert columns | Keys, identities, generated, and binary columns stay protected. A natural key without an identity stays editable in a pending row | Protect every key column | Natural keys need a value |
| 6 | Insert validation | A `NOT NULL` column without a default and without a provided value refuses the review and the apply with the column name | Send NULL | The database default and an explicit value stay distinct |
| 7 | All-defaults insert | With no provided column, SQLite and PostgreSQL write `DEFAULT VALUES` and MySQL writes `() VALUES ()` | Refuse | Every column can have a default |
| 8 | Apply order | One short transaction applies the updates, then the deletes, then the inserts. Deletes lock and verify the original row exactly as updates | One statement per apply; deletes first | Foreign keys can need the user's order, and the review shows it |
| 9 | Insert identity | No lock can hold a row that does not exist. A constraint failure rolls the whole apply back and keeps the pending values | Check after the insert | Nothing to compare before the write |
| 10 | Marks on screen | The row numbers of the grid carry `+` for a pending insert and `-` for a pending delete, with a color. The summary counts updates, deletes, and inserts, and only the non-zero parts show | Colors only | A text mark works without colors |
| 11 | Guards | The existing pending-edit guards count inserts and deletes, so copy, export, import, filters, sort, reload, navigation, pages, and close stay blocked while any change is pending | New guards per change type | One source of truth |
| 12 | After the apply | The first page reloads as today; cursor restoration by primary key ignores a pending row that the reload does not find | Restore by insert position | The position of a new row is not a key |

## Grid row selection — 2026-11-04

The user requests whole-row selection by a click on the row number, as in Excel.
Result and table grids use the existing cell selection and copy paths.
The selection includes every column of the loaded row, including hidden columns.
The behavior applies in conventional and Vim modes. It does not execute SQL.

## Grid editing — 2026-11-04

The user approves the grid editing plan and requests implementation.
This replaces the initial plan's read-only table grid and cell-editing exclusion.
It also replaces unconditional close for table tabs with pending edits or an active edit operation.

| Point | Approved rule |
|---|---|
| Scope | Updates in SQLite, PostgreSQL, and transactional MySQL table tabs; no views or console results |
| Identity | Require the complete original primary key, without NULL values |
| Protected columns | Keys, identities, generated columns, and binary values remain non-editable |
| Values | Preserve database text and precision; distinguish NULL, empty text, and the text NULL |
| Local work | Keep pending values in memory; no database write before explicit Apply |
| Review | Show original values, proposed values, and the generated SQL before execution |
| Apply | Use one short transaction per tab; no manual transaction between edits |
| Conflict | Reject changed or missing original rows; never overwrite them silently |
| Failure | Preserve local values; roll back on a known failure; never retry writes automatically |
| Unknown commit | Mark the result unknown and block another Apply until verification and local discard |
| Navigation | Keep edits across tab switches; require resolution before page changes, reload, filter, sort, copy, export, and import |
| Close | Apply, Discard, or Cancel; no immediate close during an edit operation |
| Persistence | No configuration or workspace format change; pending values do not survive shutdown |

Implementation notes:

- MySQL currently accepts InnoDB only. It refuses storage whose row-locking and rollback contracts are not verified.
- The table column reader of compare supplies key order, type, nullability, identity, and generated-column metadata.
- PostgreSQL and MySQL use locking reads; SQLite uses `BEGIN IMMEDIATE`.
- The executor validates every row before writes and checks each row again immediately before its update.
- The second check detects changes from an earlier trigger on the same session.
- A fresh metadata read after row locks detects schema changes.
- MySQL may report zero changed rows for equivalent values; the locked original row proves identity.
- The result grid holds the local row. Budgeted, reference-counted snapshots hold the original and the submitted row.
- Review formatting runs on a blocking task, without database access.
- Successful apply reloads the first page using applied filters and order, not drafts.
- Cursor and selection restoration uses primary keys, not old visual row positions.
- Ordinary execution limits, cancellation, credentials, trust, production, pool cleanup, and stale-event checks still apply.
- Generated review text stays outside the row budget, as generated console SQL does. Pending row snapshots use the data budget.
- Database rollback does not reverse external effects or writes to nontransactional storage from triggers.

## Horizontal wheel on the grid — 2026-11-03

Partly replaced by [Horizontal scrollbar in the console editor](editor.md#horizontal-scrollbar-in-the-console-editor).

The user asked for a horizontal scroll of the grid with the touchpad. Before this change, only the ER diagram read the horizontal wheel.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. Step | One column for each event, and the cursor moves with it, as the vertical wheel moves the cursor by rows | Several columns for each event | One gesture of a touchpad sends many events |

Implementation decisions:

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Place | Only the grid of a console or of a table tab. The navigator and the editor ignore the horizontal wheel | Each panel | These panels have no columns to move |
| `Shift` and the vertical wheel | No own code | Read `Shift` | macOS already sends that gesture as a horizontal wheel |

Known limitation: a terminal that does not send horizontal wheel events gives no horizontal scroll. iTerm2 has no check yet.

## Tree filter, database notices, bell, transaction age, SQL generation, and `JOIN` — 2026-11-01

The user approved seven items of the project analysis.
The production confirmation on Redis reopens decision 6 of "Redis and Valkey" only for a `PROD` connection. The new fact is the `PROD` mark, which came after that decision.

| Item | Point | Decision | Rejected | Reason |
|---|---|---|---|---|
| Filter | Shape | Inside the navigator tree | Search window | User choice |
| Filter | Scope | Compares the relation name and the schema name, only in the in-memory catalogs. Never connects | Compare columns | "Connect on first use" rule. Columns come on demand |
| Filter | Keys | `/` and `Ctrl+F` open. `Up` and `Down` move among relations. `Enter` opens the table. `Tab` goes to the filtered tree. `Esc` in the field cancels and returns the cursor. `Esc` in the tree clears and keeps the cursor, with the parents open | `Enter` only leaves the field | `Enter` opens the first table with one key |
| Filter | After opening | The filter stays, and the filtered tree accepts `i`, `y`, and `g`. `Left` and `Right` do not act on it | Clear on open | Allows opening several tables of the same filter |
| Notices | Moment | At the end of the statement | Live | Less code |
| Notices | MySQL | `SHOW WARNINGS LIMIT 100` automatic when the count goes above 0 | Show only the count | The session cleaning erases the notices between executions, so the user cannot read them later |
| Notices | Limit | 100 notices per statement, and one line with the rest | No limit | A `RAISE NOTICE` in a loop would fill the memory |
| Notices | Visibility | New `Warning` level, `Messages (n)` tab, and the active tab does not change | Open **Messages** | Keeps the "last result" rule |
| Redis | Class | Fixed read list. A name outside the list asks | `COMMAND INFO` before running | The question runs on the interface thread, without network. A false alert only costs one key |
| Redis | Without question | Reads, `SELECT`, `MULTI`, `EXEC`, `DISCARD`, `WATCH`, and `UNWATCH` | Ask on everything | Same role as `BEGIN` and `USE`. Each command of a `MULTI` counts on its own |
| Bell | Shape | BEL, in any situation | Only without focus; OSC 9; off by default | User choice. BEL works in every terminal |
| Bell | When it rings | Normal end or with failure, in console and export. Stop and table page do not ring | Ring always | Whoever used Stop is at the keyboard |
| Bell | Option | `bellAfterSeconds` in `config.json` and in Settings > General. 0 turns off, default 10 | Separate on and off | One field resolves both |
| Transaction | Shape | Whole minutes: `Transaction open 3m`, `Transaction open 1h 05m`. Below 1 min, no age | Seconds | Avoids drawing the screen without need |
| Transaction | Alert | Error color from 5 min, without an option | Option in Settings | YAGNI |
| Transaction | Source | Client clock, since SQLN sees the transaction open. Also applies in `Transaction failed` | Ask the database | No new query |
| Generation | Templates | `SELECT *`, `SELECT` with columns, `INSERT`, `UPDATE`, and `DELETE` | Without `UPDATE` and `DELETE`; clipboard only | User choice |
| Generation | Keys | `g` opens the list. `y` and `Ctrl+C` copy the name without quotes. On a column, `g` uses its table, and `y` copies the column | One key per template | Spends only one key |
| Generation | Text | `SELECT` with `LIMIT 100`. `INSERT` with `VALUES (<a>, <b>)`. `UPDATE` with `SET a = <a>, b = <b>` and `WHERE ;`. `DELETE` with `WHERE ;`. The schema leaves when it is the current one of the console | `?` in the values; `NULL` in the values | `<column>` and an empty `WHERE` are syntax errors in the three databases, so an incomplete text writes nothing. The plan approved `?`, but a test showed that SQLite writes `NULL` into a `?` without a value, and the user chose `<column>` in all dialects |
| Generation | Views | The list shows only the two `SELECT` | All templates | A view rarely accepts writes |
| Generation | Redis | `g` does not act. `y` works | Generate `GET` | The type of the key changes the command |
| Generation | Target | Cursor of the active console, if it belongs to the connection. Otherwise, the first open console of it. Otherwise, a new console. Does not run | Always a new console | It is the history rule |
| `JOIN` | Scope | Only right after `ON` | After `JOIN`; after `AND` | The two tables are already in the text. A reverse read would cost one query per table |
| `JOIN` | Read | The keys come together with the columns, with one extra query. A key failure does not fail the columns | Own method and event | No new authorization path |
| `JOIN` | Composite key | `a = b AND c = d` in one suggestion | One suggestion per column | The condition stays complete |
| `JOIN` | SQLite | A key without a target column stays out | Read the primary key of the target table | Rare case, and the list only stays without that suggestion |

Implementation decisions:

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Module of the generation | `src/generate.rs` | `src/sql/generate.rs`, as the plan said | The text uses `quote_name` from the autocomplete, and `sql` does not depend on `complete` |
| `unnest` | `unnest(k.conkey, k.confkey)` without schema | `pg_catalog.unnest` | PostgreSQL only reads two arrays in parallel in the schemaless form |
| Notices on MySQL | A user `SHOW` does not trigger the read | Always read | The count stays in the response, and the read would repeat the notices |

### Known limitations

- The filter does not find a table of a connection with the catalog out of memory. Open the connection first.
- In Redis, the filter reads only the up to 1,000 keys of the tree.
- A progress `RAISE NOTICE` appears only at the end of the statement, and a session closed for lack of response loses the notices.
- After a notice on MySQL, `ROW_COUNT()` in the next statement returns -1.
- In `CALL` on MySQL, only the notices of the last result appear.
- Table tabs and exports ignore the database notices.
- The bell depends on the terminal. A profile with the bell off does not ring.
- The transaction age counts since SQLN sees the transaction, not since the `BEGIN` at the server. In a long script, it starts at the end of the statement that opened the transaction.
- The age appears only in the console tab on screen.
- An `INSERT` or `UPDATE` template on a table without known columns does not open and shows a note.
- A module command that only reads asks in `PROD`, because it is outside the list.

## Vertical row, JSON, comment, and row count — 2026-11-01

The user approved four items of the project analysis.
The row count does not reopen the pagination rule: a page keeps asking for one extra row, without counting the total. The count is a separate action.

| Item | Point | Decision | Rejected | Reason |
|---|---|---|---|---|
| Row | Place | Window over the grid, with the `r` key | Vertical mode inside the grid | The window already has scroll, copy, and close. The mode would need new design, mouse, search, and selection |
| Row | Navigation | `Left`, `Right`, `h`, and `l`. Stops at the last loaded row, and the grid cursor follows | Read the next page | The window makes no query |
| Row | Long value | Up to 4,096 columns, with `…` | Whole value | A huge value would delay the key, and `Enter` shows the whole value |
| JSON | Shape | Automatic, with `f` to switch. **Format JSON** in Settings defines the initial shape, on by default | Automatic only | User request |
| JSON | Copy | `Ctrl+C` copies the visible shape | Always the original | The user picks the shape with `f`, and the grid copies the original |
| JSON | Engine | Rewrites only the spaces and validates with `IgnoredAny` | `serde_json::Value` | `Value` reorders the keys and loses digits, and the rule forbids changing values |
| JSON | Limits | Input up to 1 MiB, output up to 8 MiB. Above that, the value stays as text | No limit | Each line of a deep JSON repeats the indent, and 200 KB of `[` would generate tens of GB |
| Comment | Keys | `Ctrl+W /`, `Ctrl+/`, and `Ctrl+7` | Only `Ctrl+W /` | User request. It is an exception to criterion 1 of `KEYMAP.md`, and `Ctrl+W /` meets criterion 2. Without enhancement, the terminal sends `Ctrl+/` as `Ctrl+7` |
| Comment | Rule | Without a selection, the cursor line. Blank lines stay the same. All commented lose the comment; in the other cases, the comment enters at the smallest indent | Comment each line at its own indent | It is the IDE habit, and the text keeps its shape |
| Count | Shape | `c` key, with exact `COUNT(*)` and the applied filter | Automatic estimate; automatic `COUNT(*)` | `COUNT(*)` on a big table holds a connection, the estimate errs with a filter, and it does not exist on SQLite |
| Count | Path | The same as a page | New method in the manager | Deadline, Stop, pool, password, and budget apply without new code |
| Count | Validity | **Apply filters** and **Clear filters** clear the total, and sorting keeps it | Clear always | The order does not change the count |
| Count | Available | Only with more rows to load, in a table or view tab | Every tab | Without more rows, the grid already has the total. Redis key and structure have no count SQL |

### Known limitations

- The comment reads lines, not tokens. A line inside a string or a block comment receives the prefix.
- `--x` on MySQL is not a comment, but the removal treats it as a comment.
- The count gets old when another session changes the table, until the next **Apply filters**.
- A JSON column without an object or array shape, such as a number or a string, does not switch shape.

## Structure tab — 2026-10-31

The user asked for a way to see the schema of a table and of a database, and reopened the rule that excluded the structure tab from the first version.
The navigator showed only the column names.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. Place | Own tab in the main strip, with a read-only grid | Switch inside the table tab; generated console; types in the navigator | Reuses search, copy, export, stop, and pool. Does not mix filter and pagination with the structure |
| 2. Table content | Columns (type, null, default, primary key), indexes, and foreign keys | Columns only; include the DDL | PostgreSQL has no `SHOW CREATE TABLE`, and a text assembled by the tool could differ from the real one |
| 3. Schema or database | All the columns, one row per column | Only the relations; nothing | The grid search finds a column in any table |
| 4. Redis and Valkey | Refuse with a warning in the status bar | Show type, TTL, and memory of the key | A key has no columns |
| 5. Keys | `i` opens the structure. `[` and `]` switch the section | Own key for the section | `[` and `]` already switch results in the console |
| 6. Restart | The structure tab does not come back in the next session | Save into `OpenTabs` | The cost of opening is one key |
| 7. Refresh | **Reload** and the section switch reread the grid. DDL does not update the tab on its own | Keep the three sections | The read is short, and without keeping anything the grid never gets old without a warning |
| 8. Many rows | The grid uses the pagination and the budget of the table | Read everything at once | A big database can have many columns |
| 9. Export | Selection, loaded rows, and **All rows** work, without a target table | Block the export | The grid is not a table, so SQL INSERT asks for the name, as in the console |
| 10. Connection row | `i` shows all the schemas the navigator shows | Only the current schema | Meets the request to see the whole database |
| 11. Column row | `i` opens the structure of the table of that column | Do nothing | The column belongs to a table |

Implementation decisions:

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Tab | `TableTab` with `structure` and `filters = false` | New tab type | The table tab already has deadline, stop, pool queue, budget, password, and pages |
| Read | SQL through `Session::run`, like a page | New method in `Session` | No connector changes, and the read accepts stop and deadline |
| Name in literal | PostgreSQL uses `E'...'` | `quote_literal` on the three databases | With `standard_conforming_strings = off`, a hostile catalog name could close a common literal |
| Hint line | User request: `i struct` appears in the navigator and in the grid of a table | Leave `i` only in `F1` and the palette | The user did not find the key. See the **Hint line** section |

### Known limitations of the structure

- An expression index shows `expression` on MySQL and SQLite. PostgreSQL shows the expression.
- A SQLite foreign key has no name, so the `name` column shows the key number.
- With `NO_BACKSLASH_ESCAPES` on MySQL, a name with a backslash does not find the table and the grid stays empty. The name stays inside the literal.

## Table view

These choices are approved on 2026-10-31.
Current state: tabs follow opening order. Closing the last console selects a remaining tab without creating a replacement console.

| Subject | Choice | Rejected | Reason |
|---|---|---|---|
| Open a table | `Enter` and double click; `Right` opens the columns | `Enter` opens the columns | `docs/KEYMAP.md` already planned the `Enter` change |
| Tab order | Consoles and tables together in the opening order | Separate by type, as in the current code | Keeps the user opening sequence |
| Tab label | `name (table)` or `name (view)` | Name only | The plan asks for a label that identifies the view |
| Header click | Ascending, descending, and no order | Ascending only | One more click undoes the order, without using the field |
| Unstable order warning | One fixed line while no order exists | Only with more than one page | The plan asks for the warning whenever no order is applied |
| Query in progress | Refuse apply, clear, sort, and load more | Stop and restart | Fewer states; the old response does not find the tab in another state |
| Close the last console | Select an open table, without creating a console | Create an empty console, as in the current code | A table tab does not need a visible console |
| Filter fields | One line, with breaks converted to space | Multi-line editor | The filter is a short condition |
