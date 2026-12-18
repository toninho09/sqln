# Decisions — Connectors and sessions

<!-- Agents: newest first. List the headings with scripts/doc-section.sh --toc docs/decisions/connectors.md, then read one: scripts/doc-section.sh docs/decisions/connectors.md 'heading'. -->

Part of the [decision record](../DECISIONS.md). The rules at the top of that file apply here.
The decisions of this area are in 3 files, newest first: part 1 · [part 2](connectors-2.md) · [part 3](connectors-3.md).

## Comments and the primary key in the catalog — 2026-12-18

The owner asked to see the comments of tables and columns where the user works. PostgreSQL, MySQL, and MariaDB read them with the columns of a table.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Read | PostgreSQL: `col_description` and `obj_description`. MySQL and MariaDB: `COLUMN_COMMENT` and `TABLE_COMMENT`. The read of the columns brings the comments, the type, and the primary key mark. Other databases give no comment. | A read of all the comments with the catalog | The columns read stays lazy, as before. |
| Places | The autocomplete detail shows `type · comment`. The Structure tab has a `comment` column. The status line of a table tab shows the comment of the cursor column. The explorer row of a table or a column shows the comment. | The autocomplete only | The owner chose the four places. |
| Table comment | It shows after the columns of the table are read. | A new catalog query | The columns read is lazy. |
| Text | Only the first line of a comment shows, and it goes through `printable`. | The full text | A comment with control sequences must not change the terminal. |
| SQLite and libSQL | The read of the columns brings the declared type and the primary key mark from `pragma_table_info`. They have no comment. | No note | The owner approved it after the first delivery (2026-12-18): the column window and the autocomplete show the type and `PK` there too. |

## A connection without TLS to a remote server — 2026-12-15

The owner changed the answer to a remote server without TLS: SQLN asks before the connection instead of connecting with a notice.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Automatic TLS on a remote address | When the server answers that it has no TLS, the attempt fails with `Fix::PlainFallback` and nothing travels without TLS. The interface asks with **Connection without TLS**; **Connect without TLS** accepts it until the disconnect and reads the catalog again. `--yes` with `--execute`, `describe`, or `watch` accepts it; without it the connection fails with the hint. A command before the connection or a password command passes the acceptance to each driver it opens, at its connect | Connect with the notice; refuse always | User choice. A machine on the way can forge the answer of the server, and the password would then travel without encryption |
| Duration of the acceptance | Until the disconnect: `Connector::release` calls `AutoTls::forget`, which also forgets the acceptance, so the next connect asks again. Nothing is saved | Saved with the connection | User choice. "Ask before the first connection" |
| A local address | Keeps the rule of "Automatic TLS — 2026-11-26": it tries without TLS first, without a question | Ask too | A local address does not leave the machine |

Implementation notes: `AutoTls::allow_plain` sets the acceptance, and `Connector::allow_plain_tls` reaches it through `Pool::allow_plain_tls` and `Manager::allow_plain_tls`. `Binding::refusal` turns the error into `ExecEvent::PlainTlsOffered`; `src/app/connections/plain_tls.rs` asks once for each pool.

## Missing PostgreSQL functions on compatible servers — 2026-12-14

The owner approved a clear message for the commands that CockroachDB cannot run, with no detection of the server.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| When | A PostgreSQL error `42883` on a statement that names `pg_blocking_pids`, `pg_cancel_backend`, or `pg_terminate_backend` | A flavor read from `version()` at each connection | The error already proves the server lacks the function, and the connection needs no extra round trip |
| Text | The error of the server, then a line that says the server is not PostgreSQL and names `CANCEL QUERY` and `CANCEL SESSION` | Replacing the error of the server | The original text stays visible |
| Tests | One unit test of the rule, and one test against the CockroachDB service of `compose.test.yaml` | Only a unit test | The real error code is the proof |
| Later | A stored flavor (CockroachDB, YugabyteDB, Redshift) can come when a feature needs to branch on it, such as a CockroachDB lock query | A flavor now | No feature uses it yet |

## Trino connector — 2026-12-14

The owner approved Trino as a source over the client REST protocol, as a feature of `sqln-http`.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Protocol | `POST /v1/statement`, then a `GET` of each `nextUri`; a stop is a `DELETE` of the last `nextUri` | A JDBC or native driver | The protocol is plain HTTP and needs no library beyond `reqwest` |
| Session | None: each request carries `X-Trino-User`, the catalog, and the schema | A `SET SESSION` chain | The server keeps no state that SQLN must clean up, so the pool cleanup is `ResetOutcome::Clean` |
| Catalog | The **Catalog** of the connection (`database`) gives the tree: the schemas and relations of its `information_schema`. Without it, the tree explains why it is empty | The `catalog.schema` names of all catalogs, as in Databricks | A federated Trino has many catalogs, and reading all of them is slow and can fail |
| Password | Only over TLS, with Basic authentication. The next page is followed only when it is on the host of the connection | Plain HTTP with a password | Trino refuses it, and a link to another host could take the password |
| Capabilities | Read and run only: no transactions, data edit, `EXPLAIN` tab, or compare | A guess for each connector behind Trino | Trino accepts the statements of its catalogs, and the result has no key to edit |
| Password command | `accepts_password_command` is true, as for the other HTTP sources | Only a static password | A token of an OAuth or JWT setup often comes from a command |
| Guide | No `docs/TRINO.md`: the section of the README and `docs/CONNECTIONS.md` are enough for a SQL source with no own language | One more guide | The language is Trino SQL |

## Bucket patterns in a DuckDB data URL — 2026-12-14

The owner approved reading many files of a bucket as one table, such as `s3://bucket/events/**/*.parquet`.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Where | The path of an `s3`, `gs`, or `azure` URL takes `*` and `**`. `http`, `https`, `hf`, and a local path still refuse `*` | A pattern in every scheme | A web server cannot list files, and a local pattern could read a file that the user did not name |
| Other pattern characters | `?` and `[` stay refused, and `*` in the host is refused | Full glob syntax | One simple rule is easy to review before DuckDB reads the files |
| Columns | The view reads with `union_by_name = true`: a column that a file lacks is `NULL` | The columns of the first file only | Files of a bucket drift over time |
| Name | A pattern has no file name, so the folder before the first `*`, or the bucket, names the view and the connection | A fixed `data` name | The navigator shows what the connection reads |
| Credentials | The same storage keys and consent of the extension as a single URL | A new credential mode | Nothing changes for the secret |

## Lock chain — 2026-12-14

The owner approved the list of the lock waits as a line of waits, not as a flat list of pairs.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Order | A recursive query walks the waits from the sessions that wait for no one, and the rows follow the line | A tree widget in the grid | The grid keeps its pages, search, copy, and export |
| Column | A `chain` column after the two users of the blocker and the two of the waiter, as `5 > 7 > 9` | An indent in the name of a column | The text copies and exports as it shows |
| Signal | The first column is still the session that blocks the row, and the question names the line when it holds more than two sessions | A signal to the root of the line | The user chooses the session; the question says what ending it frees |
| Cycle | A cycle that no session outside it reaches starts at its lowest session, and its last row names the session that closes it, as `5 > 7 > 5`. A walk from a session that waits for no one stops at a session that it already shows | Only the sessions that wait for no one start a line | A deadlock that waits for its detector (`deadlock_timeout` of PostgreSQL) would show no row |
| Versions | MySQL 8.0 and MariaDB 10.6 or newer. MySQL 5.7 shows the error of the server | A flat list for MySQL 5.7 | MySQL 5.7 has no recursive query, and its support has ended |

## Slowest statements — 2026-12-14

The owner approved a list of the statements that cost the most, as one more scope of the structure tab.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Place | `Scope::Statements` with `Ctrl+W W`, `W` in the explorer, and a palette command each | A tab of its own | The monitor scopes already give pages, search, copy, export, and refresh |
| Sources | PostgreSQL: `pg_stat_statements`. MySQL: `performance_schema.events_statements_summary_by_digest` | The slow query log | The two views need no file access on the server |
| Order and bound | Total time, largest first, with a unique tie-breaker and `LIMIT 200` inside the query | Paging the whole view | The grid sorts the loaded rows, and 200 rows hold the cost head of the list |
| PostgreSQL version | 13 or newer (`total_exec_time`, `mean_exec_time`) | A version input of `structure_sql` | Older servers show the error of the server with the steps; PostgreSQL 12 is out of support |
| Missing extension | The tab adds the steps to the error: the text comes from `SqlDialect::statements_setup` | A new `Fix` or a SQLSTATE check | The text stays in the interface and needs no new error plumbing |
| Signals | None | `q` and `K` on a digest | A row is a digest, not a session |

## Server monitor lists — 2026-12-12

The owner approved three lists that read the server, as new scopes of the structure tab, not as a new kind of tab.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Place | `Scope::Queries`, `Scope::TableSizes`, and `Scope::UnusedIndexes` in a structure tab, with `Ctrl+W Q`, `Ctrl+W Z`, and `Ctrl+W U` in any panel and a palette command each | A new kind of tab with its own refresh | The scopes of sessions and lock waits already give pages, stop, search, copy, export, and the refresh after an action |
| Sources | PostgreSQL and MySQL. Other sources refuse with a reason | A list for each source | The sessions and the lock waits have the same two sources; the catalog views of the other sources differ too much |
| Running queries | The sessions with a statement in progress, the oldest first, in the columns of the sessions tab | A filter of the sessions tab | The first column is the session, so `q` and `K` act on it. `Scope::takes_signals` is true for this scope only |
| Table sizes | The tables of the user, the largest first, with the size in bytes and the estimate of the rows. PostgreSQL adds a readable total | Only readable sizes | A grid sorts a number by value and a text by letters, so the bytes stay |
| Unused indexes | PostgreSQL: `pg_stat_user_indexes` with no scan, without a unique index or a primary key. MySQL: `sys.schema_unused_indexes` | Every index without a scan | A unique index enforces a rule that no query reads |
| Explorer keys | `Q`, `Z`, and `U` on a row of the explorer open the list of its server, as `S` and `L` do (`NavigatorQueries`, `NavigatorTableSizes`, `NavigatorUnusedIndexes`) | Only the chords | `Ctrl+W Q` with the focus in the explorer already used the row, but the explorer showed no key or hint for it |
| Signals | None on the sizes and the unused indexes | A drop of the index | SQLN does not change the schema from a monitor list |
| Limits | The README lists them: the counters start again with a restart or a reset of the statistics, and MySQL needs grants on `sys` and `performance_schema` | A warning in the tab | The same note serves the lock waits |

## Grafana Loki live grid — 2026-12-06

Show fixed columns `time` (UTC), `line`, and `labels` for `TAIL`.
Each row keeps all labels Loki sends for that line, in name order, with quoted values.
The grid can shorten the display. The value view shows the full text.
Non-live results keep one column per label.

## Grafana Loki connector — 2026-12-06

| Area | Decision |
| --- | --- |
| Console | LogQL and REST. **Range**, **Step**, and **Limit** run the query again with Enter. |
| Log query grid | One column per label, then `time` and `line`. A missing label is `NULL`. |
| Query window | Loki refuses instant log queries. For logs without `OVER`, read the last hour or the hour before `AT`. Metrics retain instant queries. |
| Explorer | Show streams, labels, rules, and alerts. Use the Prometheus-compatible ruler endpoints for the lists. No rows tab. |
| Completion | Read names from labels and values from streams. Send no request for a completion. |
| Tail | End the query with `TAIL`. Optional `LIMIT` sets the backlog. **Stop** closes the WebSocket. |
| Default limit | Use the server default when there is no `LIMIT`. |
| Shared code | Loki and Prometheus share the HTTP API client, budgeted decoder, sample grids, window parser, and statement splitter. |

## Prometheus connector — 2026-12-06

**Defined:** the user asked for a Prometheus connector. The plan of 2026-12-06 defined the behavior, and the owner approved it.

| Point | Approved decision |
|---|---|
| Console | PromQL and REST. A line with a method and one path is a REST request, with the grammar of the Elasticsearch console. The rest is PromQL. |
| Grid | One row per sample. Columns: `__name__`, the labels, `time`, and `value`. A scalar or a string gives one row `time` + `value`. |
| Range bar | Every PromQL result shows two fields: **Range** and **Step**. `Enter` runs the expression again with the `OVER`/`AT` clause. |
| Explorer | Four lists: `metrics`, `targets`, `rules`, and `alerts`. A hidden `labels` list feeds the autocomplete. No rows tab. |
| Read only | PromQL always passes. REST passes only on the fixed read list of `sqln_lang::prometheus`. A production connection asks before a REST request outside the list. |
| Auth | Basic, Bearer token (`auth=bearer`), or one free header (`header=Name: value`). With Bearer or a header, the password field holds the token or the value. The secret stays in the vault. |
| Versions | Prometheus 3 in the test stack. Prometheus 2.x, Mimir, Thanos, and VictoriaMetrics are best effort, without tests. |
| Auto step | `auto` uses at most 240 points, and rounds the step up to a whole unit. |
| Out of scope | No import, no parameters, no transactions, no click sort, and no rows tab. |

### Known limitations of Prometheus

- Backtick strings have no color, and they can confuse the splitter.
- `AT` works only in the clause and in REST. The range bar does not choose the instant.
- SQLN does not complete label values.
- A target without `job` or `instance` uses an empty part in its name.

## Open data files from URLs — 2026-12-05

Use `duckdb:<url>` to open a view of an HTTP, HTTPS, S3, Google Cloud Storage, Azure, or public Hugging Face file in memory. Keep the current DuckDB build. Ask only when the required extension is not installed. DuckDB SQL in a console keeps automatic installation.

Offer a temporary copy for HTTP and HTTPS. Ask again if the size is unknown or above 1 GiB. Let **Stop** cancel the copy. In batch mode, `--yes` authorizes the download and the copy.

Store bucket secret keys separately from the URL and the configuration. Use the vault for persistent secrets. Accept HTTP and HTTPS user information in `file`. Support one `.gz` or `.zst` suffix on local and remote text data files. DuckDB does not support outer compression on Parquet.

## Answers of the branch review — 2026-12-04

A review of the branch found five behaviors that no decision covered. The owner chose each answer.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| The MySQL mode `ANSI_QUOTES` | The session reads it from `@@SESSION.sql_mode` with `NO_BACKSLASH_ESCAPES`. With the mode, `"…"` is a name without backslash escapes, for the split, the colors, and the checks | Refuse a MySQL text with a backslash inside double quotes; keep the rules | User choice. On a server with the mode, `SELECT 1 AS "\"; DELETE …` was one read to the old rules |
| A MongoDB write of each document | `updateMany` or `deleteMany` with the empty filter `{}`, also in `runCommand`, gets the question of a statement without `WHERE` | Keep the question only for SQL | User choice. The write changes each document, as a SQL `DELETE` without `WHERE` |
| Automatic TLS through a command before the connection | The connection counts as remote: it tries verified TLS first, and the fallback without TLS shows the notice | Keep the rule of the host, so `localhost` tries without TLS | User choice. The command forwards the port to another machine, so the traffic after it can leave the machine |
| A write in a `DO` block or a prepared statement | SQLN reads the body of a `DO` block and asks for an `UPDATE` or a `DELETE` without `WHERE` in it. `PREPARE … AS`, or the MySQL `PREPARE … FROM '…'`, with such a write asks at the `PREPARE`. `PREPARE … FROM` with a variable or an expression does not ask, because SQLN does not read its text. `EXECUTE` does not ask | `DO` and `EXECUTE` always ask on a connection with writes; keep no question | User choice. The body of a `DO` block is a string, so the check did not see its write |
| OpenSearch account without the `monitor` privilege | After a refused `GET /`, SQLN sends `SELECT 1` to `/_plugins/_sql`. A success chooses the OpenSearch endpoint. Another answer keeps the Elasticsearch endpoint. The note tells which one | Always the Elasticsearch endpoint | User choice. Each SQL statement of such an OpenSearch account failed |

Implementation notes: `Dialect::mysql_with_modes` gives the dialect of the two modes. `sqln_lang::mongodb::lacks_filter` finds the write of each document. `NetworkTarget::first_tls` gives the first TLS mode. `probe_opensearch` of `sqln_http::elasticsearch` sends the probe. `lacks_where` also reads the statement after `EXPLAIN` with `ANALYZE` or `ANALYSE`, and after the `ANALYZE` of MariaDB. `sql/no_where.rs` holds the check: it also reads a part in parentheses, such as `WITH d AS (DELETE …)`, and the text of a MySQL executable comment.

## The MySQL mode before the first check — 2026-12-04

This decision replaces the rule "The text before the first session uses the MySQL rules with backslash escapes" of "Driver answers of the second project review".

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| The checks before the first session of a MySQL connection | Before the first split and check of a text, SQLN opens a session of the connection, which reads `@@SESSION.sql_mode`. The run then splits and checks the text with that mode. The session stays idle for the run. The console shows the wait, and **Stop** ends it. A failed connection or a failed read of the mode runs nothing and gives the reason. An agent request in that state starts the read and gets `server_mode_pending`, so the agent submits it again | Check the text with both MySQL rules and refuse it when the results differ; keep the rules with backslash escapes until the first session | User choice. On a server with `NO_BACKSLASH_ESCAPES`, a text such as `SELECT 'a\'; DELETE …` was one read to the old rules, so the production question and the agent policy did not see the `DELETE` |

Implementation notes: `Connector::dialect_known` is false until a session reads the mode, and a failed read fails the session. `TunnelConnector` reports the dialect of the driver that opened its last session. The command line `--execute` reads the mode after the password, then splits and checks the text again with it. A change of the text, the cursor, or the selection during the wait cancels the run with its reason. After a failed read, the next agent request gets `server_mode_pending` with the reason, and the request after it reads the mode again. The internal reads of the agent, such as a definition, also wait for the mode, because their literals use it.

## Driver answers of the second project review — 2026-12-04

Partly replaced by [The MySQL mode before the first check — 2026-12-04](#the-mysql-mode-before-the-first-check--2026-12-04) and [A connection without TLS to a remote server — 2026-12-15](#a-connection-without-tls-to-a-remote-server--2026-12-15).

A second review of the project found driver behavior that no decision covered. The owner chose each answer.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Large Redis replies | `HGETALL` and `SMEMBERS` read with `HSCAN` and `SSCAN`, and `LRANGE` and `ZRANGE` by index read parts of 1,000 items. The read stops when the grid takes no more rows. A hash or a set that changes during the read can show an item twice, as `SCAN` does | Read the whole reply; refuse a large reply | User choice. A collection with millions of items no longer fills the memory before the data budget stops it |
| The MySQL mode `NO_BACKSLASH_ESCAPES` | A session reads `@@SESSION.sql_mode` when it opens. With the mode, the connection takes the dialect `MySqlNoBackslash`, so the split, the colors, and the checks before a run read a backslash as a plain character. The text before the first session uses the MySQL rules with backslash escapes. A `SET sql_mode` in a console does not change the dialect | Ask the production confirmation for each MySQL text with a backslash inside quotes while the mode is unknown | User choice (suggestion 3). The fallback waits for a decision of the owner |
| Automatic TLS on a remote address | Stays: an answer of the server that it has no TLS gives a connection without TLS, with the notice (confirmed) | Refuse a password without TLS; ask before the first connection | User choice. The rule of "Automatic TLS — 2026-11-26" stays |
| MongoDB update document | `updateOne` and `updateMany` take a document that starts with a `$` operator, or a pipeline. `replaceOne` refuses `$` operators. SQLN refuses the other form before the run | Send the document as the server takes it | Same rule as `mongosh`. The server replaces the whole document, so the user loses fields without a warning |

Implementation notes: `RedisSession::read_paged` selects the commands. `read_range` resolves a negative index with `LLEN` or `ZCARD`. A stop before the first item gives an empty range, as the server does. It each part keeps the other words of the command, so `WITHSCORES` keeps its shape. `collection_command` of `sql::mongodb` refuses the update document. `Connector::release` calls `AutoTls::forget` after a disconnect. The next connect tries the first mode again, so a server without TLS gives the fallback notice again in **Messages**.

## Driver answers of the project review — 2026-12-03

A review of the project found driver behavior that no decision covered. The owner chose each answer.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| MongoDB stop key | The comment of a command is `sqln-<uuid>`, or `sqln-<uuid> <text>` when the user writes a `comment`. A comment that is not text becomes its JSON text after the key (confirmed 2026-12-04). **Stop** kills the operation whose comment starts with the key | Always `sqln-<uuid>`; refuse the stop on the server; the comment of the user as the key | User choice. Two consoles with one comment cannot stop each other, and the text of the user stays on the server |
| libSQL `base_url` | The session follows a `base_url` only on the host of the connection. The answer that names another host still shows its results, with the reason as a notice. Then the session closes, and the token does not go to that host (2026-12-04) | Follow any `https` host; drop the results of that answer | User choice. The token goes only to the host that the user configured. The statement already ran on the server, so its results stay |
| Cassandra negative scale | Up to `grid::MAX_EXPONENT` (4096) zeros, the text writes the zeros (`5` with scale -2 is `500`). Above it, the text uses the exponent form (`5E+4097`) | Always the exponent form | User choice. The usual values keep their text, and a large scale cannot fill the memory |
| ClickHouse 25.10 and older | A row whose text looks like `Code: … DB::Exception` still reads as an error | `wait_end_of_query=1`; no text check | User choice. Without the check, an error in the middle of a result could pass as data. 25.11 and newer use the exception tag |
| Redis `XREADGROUP` with an id | Only `>` for each stream is continuous. Another id runs one time and shows the entries that wait for an acknowledgement, as `redis-cli` does | Refuse; a pause between the reads | User choice. The server answers an id at once, so a loop asked it without a wait |
| Redis entries at a stop | The entries of an answer that comes with **Stop** still show | Drop them | User choice. A group already counts them as delivered |
| Redis bytes in a list | A value that is not UTF-8 inside a list or a map shows in the hexadecimal form of a binary cell (`0xFF00`) | U+FFFD; a notice | User choice. The bytes stay visible |
| DuckDB parameter above 38 digits | A decimal parameter with up to 38 digits binds as `DECIMAL`. A longer number binds as text, and DuckDB converts it or reports the error | A `DOUBLE`; a refusal, as MySQL does | User choice. No digit is lost in silence |

Implementation notes: `MongoCanceller` keeps the key, and `$currentOp` matches `^sqln-<uuid>( |$)`. `hrana::same_host` compares the hosts; the port can differ. `Stream::other_host` marks the session as broken after the answer, so the next request fails with `LIBSQL_OTHER_HOST` and the reset discards the session. `sql::is_continuous` holds the Redis rule, so the runner, the auto-refresh, and the driver agree. `ResultSink::push_received` keeps a row of a live result after the stop.

## Cassandra and ScyllaDB connector — 2026-12-03

The user asks for Cassandra and ScyllaDB. The two speak the same protocol, so one type, **Cassandra/ScyllaDB**, serves both, as **Redis/Valkey** does.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Scope | Read and run, with named parameters. No transactions, grid edit, plan, diagram, compare, or import | Read only; the full set | User choice |
| Pages of a table tab | CQL has no `OFFSET`. Page N runs the read again and drops the rows of the earlier pages, as the value pages of Redis | The paging state of the driver; one page only | User choice. A page keeps its place after a sort or a filter |
| Topology | The whole cluster: the driver finds and uses each node. The command before the connection is refused, as for Kafka and MongoDB | One node only | User choice. The nodes give their own addresses |
| Schemes | `cassandra://` and `scylladb://`, port 9042 | One scheme | User choice |
| Keyspace case | The keyspace of a connection keeps the text of the user. The server refuses a name that it does not store | Fold the name to lowercase, as `cqlsh` does for a name without quotes | User choice. The field cannot tell a quoted name from a name that `cqlsh` folds |

Implementation choices, without a new business rule:

| Point | Decision | Reason |
|---|---|---|
| Driver | `scylla` 1.x, which serves Cassandra and ScyllaDB, with its `rustls-023` feature | The driver of ScyllaDB is the maintained driver for Rust. See "aws-lc-rs in the build for ScyllaDB" in the build decisions |
| Sessions | One driver session for each SQLN session, with one connection for each node and without the schema data of the driver | `USE` and the keyspace selector of the console stay in the session, as in SQL |
| Cleanup | The session returns to the keyspace of the connection. Without one, a session after a `USE` closes | As MySQL. CQL cannot leave a keyspace |
| Language | `Language::Cql`: a command-line dialect. Each statement completes as SQL. `BEGIN … APPLY BATCH` is one statement, and `//` starts a comment | Formatting, subqueries, `INSERT` export, diagram, compare, and import stay off |
| Read only | A fixed list of reads on the client: `SELECT`, `DESCRIBE`, `DESC`, and `LIST`. `USE` changes the session only. The agents use the same list | The server has no read-only session |
| Stop | The stop ends the wait of the statement, and the session stays clean | CQL has no cancel request |
| TLS | Automatic TLS tries one mode only. The driver checks the certificate against the address of each node. SQLN also accepts the host name of the connection for that check | Certificates name hosts, and the driver knows only addresses |
| Socket | Refused | The protocol has no socket |

Known limits:

- A write that a stop ends can still happen on the server.
- The count of a table tab is `SELECT count(*)`, which reads the table. A large table can reach the timeout of the server; the error shows.
- The structure of the connection includes the system keyspaces, because CQL has no condition that leaves them out.
- The commands of `cqlsh`, such as `CONSISTENCY`, `COPY`, and `SOURCE`, are not CQL and the server refuses them.
- The driver opens its pool at the address that each node gives. Behind a NAT or a port forward, that address must be reachable from SQLN.

Implementation notes: the crate is `sqln-cassandra`. The text of a table page is `SQLN.PAGE <offset> <count>`, then the `SELECT` on the next line (`sqln_sql::sql::cql`). Only the connector reads it. A parameter becomes `?`, and the connector converts each text to the type of its marker in the prepared statement. The errors take their kind from the code of the server.

## A command before the connection — 2026-12-02

The user asks for access through `ssh`, `kubectl`, or a cloud proxy. This entry reopens the SSH tunnel that the [initial plan](../INITIAL_PLAN.md) left out.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Form of the tunnel | One command of the user, with a free local port in `SQLN_LOCAL_PORT`, and the address of the connection in `SQLN_HOST` and `SQLN_PORT`. The command must use `SQLN_LOCAL_PORT` and stay in the foreground | An own SSH client; SSH fields | One field covers `ssh`, `kubectl`, and proxies, with the configuration of the user |
| Names | TLS, trust, and the password use the host of the connection. Only the TCP traffic goes to `127.0.0.1` | Write `127.0.0.1` as the host | User choice. The certificate check stays complete |
| Sources | PostgreSQL, MySQL, Redis, ClickHouse, libSQL, Elasticsearch, and Databricks. Kafka and MongoDB refuse the command | All network sources | User choice. Their brokers and members give their own addresses |
| Refused | A socket, an HTTP source with an IP address as host, a text of several lines, and a text without `SQLN_LOCAL_PORT` | Try anyway | The traffic would not reach the local port |
| Life | The command starts at the first session. One command serves a connection. A command that ended starts again at the next session. It stops on **Disconnect**, on a change of the connection, and at the end of SQLN | Start with the application | Nothing starts before a use |
| Process | `sh -c`, in its own session without a terminal. A pipe on its standard input stops each process of the command, also after a kill of SQLN | A process group only | A password question of `ssh` cannot draw on the screen, and no process stays |
| Command line | No flag for a URI target | `--pre-connect` | User choice |

Implementation notes: `sqln_session::connector::tunnel` wraps the connector of the driver. `NetworkTarget::local_port` exists only at run time. The HTTP sources keep the name in the URL and in the `Host` header, and they use HTTP/1.1. libSQL ignores the `base_url` of an answer, because the command forwards one address. The tail of the standard error (2 KiB) goes to the failure message, never to a log. One `unsafe` block calls `setsid` in the child.

## Data files open as views — 2026-12-02

This entry replaces the refusal of a `CSV`, `Parquet`, or `JSON` file by DuckDB. It also changes one rule of the early DuckDB record: a bare path of a data file is now a DuckDB target, not a SQLite file.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Open | `sqln sales.csv`, `duckdb:sales.csv`, or a saved DuckDB connection opens a database in memory with a view of the file. CSV, TSV, JSON, JSONL, NDJSON, and Parquet | Refuse with the reader | User choice |
| Features | The `parquet` and `json` features of DuckDB are in the build | CSV only | User choice |
| View name | The file name without its suffix. Another character becomes `_`, and a leading digit gets `t_` | A fixed name | The name tells the source |
| Pattern characters | A path with `*`, `?`, or `[` is refused with the reason | Pass it to DuckDB | DuckDB would read other files |
| Read only | The sessions refuse a change | The access mode of the database | A database in memory cannot open read only |

## Stop before the start of a statement — 2026-11-28

A stop could get lost between the request of the user and the start of the statement. The user approved one rule for all the drivers.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Stop before the start | Each driver checks the stop just before it sends the statement, and refuses it | A check in some drivers only | User choice |

Implementation notes: `check_stop` in `sqln_session::connector` reads the stop token of the sink. It replaces the flag of PostgreSQL and the check of SQLite. A MySQL statement with parameters has its preparation as its own step. Each driver has a test with `sqln_testkit::stop`.

## Existing ids in an Elasticsearch import — 2026-11-28

A review found that an import with an `_id` column replaced the documents with the same id. The rule of the import is "The import only adds rows".

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| An `_id` that exists | The `create` action of `_bulk`. The server refuses the document, as a database refuses a repeated key. **Log errors** writes it to the log, and **By batch** stops | Replace the document with `index` | User choice. No import removes data |

## Failed requests of an Elasticsearch import — 2026-11-28

A review found that the log mode sent each row again after a failed `_bulk` request. This entry completes the **Import** row of "Elasticsearch and OpenSearch connector".

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| A whole `_bulk` request fails, such as HTTP 504 or 429 | The import ends in each mode. The report gives the reason and the lines that the server can have saved | Write the lines to the log and continue | User choice. The server does not tell which documents it saved. The log never holds a saved line |

## Large Int64 values of MongoDB — 2026-11-28

A review found that a copied `Int64` beyond 2^53 lost digits when the console read it back. This entry completes the **JSON form** row of "MongoDB connector".

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| `Int64` in a document | `{"$numberLong": "…"}` only outside ±(2^53 − 1). Other `Int64` values stay plain numbers | `$numberLong` for each `Int64`; the console reads large whole numbers as `Int64`; no change | User choice. The value never changes, and common values stay easy to read. The BSON type of a smaller value can become `Int32` or double |

## Elasticsearch and OpenSearch connector — 2026-11-28

**Defined:** the user asked for an Elasticsearch and OpenSearch connector and approved the points below in a review of the plan.

| Point | Approved decision |
|---|---|
| Console input | REST requests of the Kibana console and SQL. A line with a method and exactly one path starts a request; other text is SQL. `DELETE FROM` is SQL |
| Type | One type, Elasticsearch/OpenSearch, after MongoDB. `GET /` chooses the SQL endpoint (`_sql` or `_plugins/_sql`) |
| Grid | A search shows `_index`, `_id`, and `_source`; aggregations take one more row. SQL, ES|QL, PPL, and flat lists are tables; other answers are one `response` row |
| Sign in | User and password, API key (`auth=apikey`, `elasticAuth`), and Elastic Cloud ID (`cloud_id`, `cloudId`). No AWS SigV4 |
| Explorer | One schema, `indices`: indices (tables), aliases and data streams (views). Names with a `.` first stay hidden |
| Index tab | Lucene query string in **Filter**, `field:dir` list in **Order**, pages with `from` and `size` |
| Reads | A fixed list of methods and endpoints. Read only, production, agents, and auto-refresh use it |
| Stop | `X-Opaque-Id` finds the task, and `_tasks/<id>/_cancel` stops it. Without the privilege, SQLN closes the connection |
| Import | `_bulk` without a transaction: only By batch and Log errors. The `_id` column gives the id. `Session::take_rejected` gives the refused documents, so the log mode does not send the batch again |
| Versions | Elasticsearch 8 and newer, OpenSearch 2 and newer; an older version shows a note |

### Known limitations of Elasticsearch

- No transactions, grid edit, plan, diagram, compare, or export of all rows.
- A structure tab has one page. A comment cannot stand on the line of a method.
- A request body goes as written; values of an import go as text, and the mapping converts them.
