# Decisions — Connectors and sessions (part 3)

<!-- Agents: older decisions of this area, newest first. List the headings with scripts/doc-section.sh --toc docs/decisions/connectors-3.md, then read one: scripts/doc-section.sh docs/decisions/connectors-3.md 'heading'. -->

Part of the [decision record](../DECISIONS.md). The rules at the top of that file apply here.
The decisions of this area are in 3 files, newest first: [part 1](connectors.md) · [part 2](connectors-2.md) · part 3.

## Query plan and server sessions — 2026-11-02

The user compared SQLN with DataGrip and asked for a plan of the two execution gaps. This request reopens the rule "Own view for `EXPLAIN`" of the first version.

Query plan:

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. Screen | Result tab of the console, with a tree in the grid | Own tab in the main strip; own widget with expand and collapse | Reuses search, copy, the row window, and export |
| 2. Commands | `Ctrl+W E` for the estimate, and `Ctrl+W A` for a real run | Estimate only | The real time is the most useful data |
| 3. Real run of a statement that can write | Ask, and then run | Refuse; run in a transaction and undo | `is_plain_read` counts each unknown function as a write, so a refusal blocks valid reads. A transaction adds another run path |
| 4. Selection with several statements | Refuse, with a reason | One plan per statement | Simpler, and a `SET` in the selection would give an error |
| 5. History | A plan stays out | Save the text with `EXPLAIN` | The history keeps the queries of the user |

Server sessions:

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 6. Place | Tab in the main strip, with `S` in the navigator and in the palette | Modal window | Reuses the structure tab |
| 7. Databases | PostgreSQL and MySQL. SQLite refuses with a reason. Redis and Valkey stay out | Redis and Valkey with `CLIENT LIST` | `CLIENT LIST` works in a console, and a tab needs an own reader |
| 8. Reach | Each session that the database user can see | Current database only | The `database` column separates them |
| 9. Actions | `q` cancels the query, and `K` ends the session | End only | A cancel keeps the connection of the other person |
| 10. Question | Always | Production only | One wrong key ends the work of another person |
| 11. Read-only connection | Refuse both actions | Allow | The database does not refuse them, so SQLN keeps the promise |
| 12. Session of the list | Hide it | Show it with a mark | A session must not end itself |
| 13. Refresh | Manual with `R`, and automatic after an action | Also by interval | An interval makes a continuous read on the server |

Implementation decisions:

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Run path | `RunTarget` carries the statements or a plan through `run`, `RunAnyway`, and `RunConfirmed` | Own dialog actions for a plan | One path keeps the checks of a run: config, busy, and unknown transaction |
| Tree | Built when the result ends | Build inside the connector | The connector stays the same, and a read that fails keeps the text |
| Sessions tab | `Scope::Sessions` in `Structure` | New tab type | The tab keeps deadline, stop, pool queue, budget, password, and pages |
| Signal | `PageKind::Signal` through the task of the tab | A temporary connection | The tab already has the path, and the database reports the error there |
| MySQL list | `information_schema.PROCESSLIST` | `SHOW PROCESSLIST`; `performance_schema.processlist` | `SHOW` refuses `LIMIT`, and `performance_schema` needs a grant |
| Reload key | `R` serves each tab with `filters = false` | Only the sessions tab | A structure tab had only the mouse |

### Known limitations of the plan and the sessions

- MariaDB has no `FORMAT=TREE`, so the error of the server appears. A manual `EXPLAIN` still works.
- `FORMAT=TREE` needs MySQL 8.0.16 or newer.
- On MySQL 8.4, a plan of a write on one table gives only `<not executable by iterator executor>`, as one node.
- On MySQL 8.4, `EXPLAIN ANALYZE` of an `UPDATE` with a `JOIN` kept no change in a test. PostgreSQL keeps the change. The question says that a change can stay.
- A column of a plan can pass the width of the grid. `r` shows the row, and `Enter` shows the value.
- `information_schema.PROCESSLIST` is deprecated on MySQL 8.4. `tests/servers.rs` proves that it answers.
- After `K`, a session can stay in the list for an instant. `R` reads it again.
- A `KILL` can use the session that it ends, if the pool gives that session. The tab shows a closed connection, and the pool opens another.
- Without `pg_read_all_stats` or `PROCESS`, the database hides the query text of other users.
- Without `pg_signal_backend` or `CONNECTION_ADMIN`, the database refuses the action, and the tab shows the error.

## MySQL client key — 2026-11-02

`mysql_async` 0.37 reads client keys in PKCS#1, PKCS#8, and SEC1 form. The user removed the SQLN check that accepted only PKCS#1.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Key form | The driver decides | Keep the SQLN check | The check refused keys that the driver reads |
| Bad key | The connection fails with the error of the driver | A message of SQLN | The form of a key has no SQLN limit to explain |

## Redis and Valkey — 2026-10-31

Partly replaced by [Automatic TLS — 2026-11-26](connectors-2.md#automatic-tls--2026-11-26), [Continuous commands — 2026-11-09](execution.md#continuous-commands--2026-11-09).

**Defined:** the user asks for Redis and Valkey support and approves the 11 recommendations below.
This request reopens the rule "MongoDB, Redis, and Kafka stay out of the first version" only for Redis and Valkey.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. Console input | One command per line, as in `redis-cli`; `#` at the start of the line is a comment | `;` ends the command | The `redis-cli` text works without change |
| 2. Explorer | Databases and up to 1,000 keys per database, with `SCAN`; `Enter` opens the value in a tab | Only databases with a paginated list; only databases | Allows browsing without writing commands |
| 3. Read only | Ask `COMMAND INFO` and refuse commands without the `readonly` mark; without a server response, refuse | Fixed list; remove the option | Covers Valkey and modules, and the server has no read-only session |
| 4. Transactions | No manual mode; `MULTI` and `EXEC` work in a script | Tie the manual mode to `MULTI` and `EXEC` | Inside `MULTI`, a read answers `QUEUED`, without data |
| 5. Continuous commands | Refuse `SUBSCRIBE`, `PSUBSCRIBE`, `SSUBSCRIBE`, and `MONITOR` (replaced by "Continuous commands — 2026-11-09") | Continuous flow in the grid | The console has no continuous flow |
| 6. Destructive commands | Without confirmation | Ask for confirmation | `DROP` also does not ask for confirmation |
| 7. TLS of `redis://` | SQLN rule: local without TLS, remote verifies (replaced by "Automatic TLS — 2026-11-26"); `?sslmode=disable` turns it off; `rediss://` always uses TLS | `redis://` never uses TLS | The password only travels without TLS by explicit choice |
| 8. Topology | Single server only | Cluster; Cluster and Sentinel | Cluster and Sentinel change the pool |
| 9. Result in the grid | Value in one cell, list in rows, map in the `field` and `value` columns, nested value as text | Everything as text | Uses the grid; needs RESP3 |
| 10. Autocomplete | Command names, with a fixed list | Also key names | The key list can be partial |
| 11. Connection type | One "Redis/Valkey" type, with `redis://`, `rediss://`, `valkey://`, and `valkeys://` | Two types | The protocol is the same |

These choices follow the rules above on the points the rules left open.

| Subject | Choice | Rejected | Reason |
|---|---|---|---|
| Driver | `redis` 1.8, with `MultiplexedConnection` on its own stream | Driver TLS | The driver TLS does not use the `connector::tls` roots; the own stream keeps one TLS rule for all sources |
| Database in the form | Number, validated in the form, in the URI, and in `config.json` | Free text | Redis has no database names |
| User | Optional only for Redis | Require `default` | A server without ACL has no user |
| Identity commands | Refuse `AUTH`, `HELLO`, and `RESET` | Allow | The session returns to the pool, and another console would receive the new login |
| Replication | Refuse `SYNC` and `PSYNC` with the continuous commands (replaced by "Continuous commands — 2026-11-09") | Allow | Those commands also do not end |
| Tests | `tests/redis.rs`, separate from `tests/servers.rs` | Add to `tests/servers.rs` | That file repeats SQL on each server |

### Known limitations of Redis and Valkey

| Subject | Limitation |
|---|---|
| Read only | The protection stays only in the client. `PING`, `INFO`, `ECHO`, `TIME`, `SELECT`, `CONFIG`, `CLIENT`, `OBJECT`, `MEMORY`, and `XINFO` stay refused, because the server does not mark those names as `readonly`. The database selector keeps working |
| Stop | Only for a command that waits, such as `BLPOP`. In another command, SQLN closes the connection, and the server ends the command |
| Slow command | A long `KEYS *` holds the server, so the stop request may wait 5 seconds without a response |
| Cap and budget | The driver reads the whole response before the row cap and the grid budget. A huge `LRANGE k 0 -1` uses memory before the cut |
| Explorer | Shows up to 1,000 keys in the `SCAN` arrival order, sorted by name. Empty databases do not appear, except the current database and the databases of the list of the connection (2026-11-04). A key that is not UTF-8 does not appear and marks the list as partial. A command does not update the tree; use **Refresh** |
| Value pages | `HSCAN`, `SSCAN`, and `XRANGE` have no offset, so each page repeats the previous read, with the SQL `OFFSET` cost. A hash or set that changes can repeat or skip items |
| Module types | A module type, such as JSON, does not open in a tab. Use the console |
| `MULTI` | Valid only inside the same execution. Running `MULTI` alone discards the queue at the end of the execution |
| Topology | No Cluster and no Sentinel. A `MOVED` response appears as an error |
| Version | RESP3 needs Redis 6 or newer. An older server fails to connect |
| Autocomplete | The command list is fixed, without module commands and without keys |
| Command line | A value does not take two lines. Use `\n` in double quotes |

### Pending items of Redis and Valkey

- Validate in a real terminal: form, explorer, value tab, and vault.
- Test a Unix socket with a real server. Docker on macOS does not share that socket, and the code has only a build test.
- Test the Stop of a command that does not wait. A long Lua script would hold the other tests on the same server.
- Test a server with a restricted ACL, without `CLIENT ID` or without `COMMAND INFO`.
- Test managed services, which can rename commands.

## Session and connection

| Subject | Choice | Rejected | Reason |
|---|---|---|---|
| Session state | Database or schema selector per console | Fixed connection per console | Five consoles would occupy the pool |
| Connect | On first use | Explicit action or at startup | Asks for the password only when needed |
| Connection loss | Replace idle ones and fail the reserved ones | Repeat the command | Repeating can duplicate changes |
| Failed cleaning | Drop the connection | Recover | Simpler and safer |
| Connection name in the bar | Shorten the name | Shorten the state | The user needs to always see the transaction and the execution |
| Pool queue | Without a limit | With a limit | Each console has one execution |
| Late cancellation | Wait for the request before reusing the session | Reuse at the end of the statement | A late request could hit the next statement |
| End of the request on PostgreSQL | Read until the server closes the request connection | Driver `cancel_query` | It returns at write time, and the `UPDATE` after a `SELECT` at the cap was cancelled in a load test |
| `sslmode=require` | Verify the certificate | Encrypt without verifying, as in `libpq` | The plan forbids ignoring the verification |
| `sslmode=prefer` and `allow` | Refuse the text | Accept | Those modes can use a connection without TLS in silence. "Automatic TLS — 2026-11-26" adds a fallback only without `sslmode` |
| Default CA | System and `webpki-roots` | Only one of the sources | Company CAs stay in the system; `mysql_async` already brings the second one |
| Trust | Confirm per destination | Confirm per project | Follows the SSH model and does not depend on detecting clones |
| Read only | Field per connection, applied by the database | Confirm `DELETE` without `WHERE` | The database applies the rule |
| Table filter | A single statement | Accept any text | The drivers accept several statements |
| Cleaning on MySQL | `Conn::reset` and back to the database of the connection; without a database, close the session | Only `Conn::reset` | `COM_RESET_CONNECTION` keeps the database, and a `USE` would pass to the next console |
| Cleaning on PostgreSQL | The steps of `DISCARD ALL` without `DEALLOCATE ALL`, and `DEALLOCATE` of each `PREPARE` of the user | `DISCARD ALL` | `DISCARD ALL` removes the type lookup that `tokio-postgres` keeps in its cache, and the next enum read failed with `26000` |
| `DISCARD ALL` and `DEALLOCATE` of the user on PostgreSQL | Run them; then the columns are text, and the cleaning closes the session | Refuse them; handle `26000` in the `prepare` | In a transaction, the failed lookup already stops the transaction |
| `CLIENT REPLY` on Redis | Refuse | Accept | The session waits for each answer, and the execution had no end before Stop |
| Cleaning on Redis | `DISCARD`, `CLIENT SETNAME ""`, `TRACKING`, `NO-EVICT`, and `NO-TOUCH` `OFF`, `UNWATCH`, and `SELECT`, in one round trip | Refuse those `CLIENT` commands | The name and the modes passed to the next console |
| Selector with an open transaction | Refuse the change | Change with `SET` or `USE` | A reserved session does not receive the context, and a transaction with an error refuses `SET` |
| Disconnect with open work | Refuse and name the console | Ask and stop the console | Fewer states; the user resolves the transaction with the existing controls |
| Disconnect with a catalog read | Wait for the session for up to 5 seconds | Report the end right after closing the idle ones | The message would be false, and the form stayed stuck in the rename mode |
| Time of a catalog or column read | The statement time limit of the connection applies, as it applies to the metadata reads of the agent. At the limit the session closes | No limit | A read that waits for a lock held the place of the pool, and other consoles waited without a limit |
| Connection change during an execution | The console keeps the change and uses it from its next command | Drop the change | The console kept the old settings, such as a connection without `Read only` |
| Removed connection | The console stays open, without a connection | Close the consoles | The text is not lost, as in the scripts without connection |

## DuckDB — 2026-11-07

Partly replaced by [Data files open as views — 2026-12-02](connectors.md#data-files-open-as-views--2026-12-02).

The user asked for DuckDB support. The delivery is the engine and the essential interface: the connector, the connection form, `config.json`, the command line, and the icon. Schema compare, the ER diagram, the DDL window, `EXPLAIN`, grid editing, and the foreign-key reads stay out.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Driver | The `duckdb` crate `1.20000.1` with `default-features = false, features = ["bundled"]` | Default features | The default of `libduckdb-sys` downloads a prebuilt library at build time; the bundled source builds offline and reproducibly, at the cost of a long C++ build |
| Model | One file or one database in memory, as SQLite | A network server | DuckDB is embedded; the model and the thread-per-session bridge of `connector/sqlite.rs` fit it exactly |
| Sessions | The connector opens the database once in an owner thread, and each session clones that connection with `try_clone` | `Connection::open` for each session | Two `open` calls on one file make two isolated instances: a write of one session stays invisible to the other, and the writes of the pool are lost |
| Owner start | The lock of the first open spans the wait, so concurrent first connections never open the file twice | A check after the open | Two opens of one file race for its lock, and one of them fails |
| Dead owner | A file clears the dead owner and starts a new one once; a database in memory keeps the failure | A restart for every source | The thread is the only holder of the database: a database in memory dies with it, and a restart would hand out an empty database without a word |
| In memory | `single_session` and no idle close, as an in-memory SQLite database | A pool of sessions | A new connection starts with an empty database |
| Result read | Arrow through `stream_arrow`, with `array_value_to_string` for each cell | `Row::get::<String>` | The driver refuses `String` for a list, a struct, or a map, and an owning read materializes every row before the row cap applies |
| Change count | `execute` when the prepared statement reports no result column, and also when the statement changes rows without `RETURNING` | Only the column count, as the SQLite connector does | DuckDB answers every row change, also under `WITH`, with one `Count` column that is already in the prepared statement, and it would reach the grid as a user result |
| Current schema | The catalog reads `SELECT current_schema()` of the session, as PostgreSQL does | A fixed `main` | A console changes the schema with `SET schema`, and the catalog is read on the session that holds it |
| Transaction state | The session keeps it from the statements it runs | `Connection::is_autocommit` | The driver reports that function as a constant `true` |
| Aborted transaction | `Failed`, and only `ROLLBACK` ends it | `Open` | DuckDB refuses every statement after an error inside a transaction, as PostgreSQL does |
| Read-only | `access_mode = READ_ONLY` when the file opens, from the definition | A check of each statement only | The engine enforces it, and a file cannot open read-write and read-only at once |
| Read-only of the settings | Refuse a data-changing statement in the connector | Open the file read-only | A DuckDB connection cannot change its access mode after it opens, so the global preference, the agent, and a reservation need a check outside the engine |
| External files | Refuse a `csv`, `tsv`, `parquet`, `json`, `jsonl`, or `ndjson` file, and name `read_csv`, `read_parquet`, or `read_json` | Open it, as the driver does | `Connection::open` of one of these starts a database in memory without a word, so a table of the session disappears at the end |
| Command line | The `duckdb:` scheme, with `duckdb:` and `duckdb::memory:` in memory | Detect a file extension | A bare path stays a SQLite file, which the current behavior requires |
| Form order | DuckDB at the end of the type choices | Next to SQLite | The tests of the form reach a kind by counting arrows |
| Attached databases | A schema of an attached database keeps the `catalog.schema` name, and the catalog, the column read, the structure, the completion, and the templates filter by catalog | Hide the schemas of the attached databases | `duckdb_schemas`, `duckdb_tables`, and `duckdb_views` list every catalog of the session, and a schema name alone cannot reach a table of one of them: the open wrote `FROM "public"."player"` and the engine answered that the schema does not exist. The anchor is the catalog of the connection, read on a clone that ran no statement, because `SET schema` changes the current database of a session and a pooled read can run on any session. A local schema whose own name has a dot does not open, because every read splits the name at the first dot |
