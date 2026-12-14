# Decisions — Connectors and sessions

<!-- Agents: newest first. List the headings with scripts/doc-section.sh --toc docs/decisions/connectors.md, then read one: scripts/doc-section.sh docs/decisions/connectors.md 'heading'. -->

Part of the [decision record](../DECISIONS.md). The rules at the top of that file apply here.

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

## MongoDB connector — 2026-11-27

**Defined:** the user asked for a MongoDB connector with the least effort that is still complete, and approved the points below.
This request reopens the rule "MongoDB, Redis, and Kafka stay out of the first version" for MongoDB. This entry adds `sqln-mongodb` to the driver list of "Driver crates, connector contract, and runtime".

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Console input | A subset of the `mongosh` syntax: `db.<collection>.<method>(...)`, `db.getCollection("name")`, `db.getSiblingDB("name")`, `db.runCommand`, `db.adminCommand`, `show dbs`, and `show collections` | Only the JSON of `runCommand` | The text of `mongosh` and Compass works without change |
| Grid | One column, `document`, with each document as relaxed Extended JSON. A count or a list of values uses the column `value` | One column for each top-level field; flat paths such as `address.city` | User choice. Least effort; no field is lost |
| JSON form | Relaxed Extended JSON 2.0, such as `{"$oid": "…"}` and `{"$date": "…"}`. The console reads it back | The `mongosh` form `ObjectId('…')` | User choice. Valid JSON for the export, `jq`, and JSON viewers |
| Writes | The console runs the write methods. No grid edit and no transactions | Grid edit by `_id`; read only | User choice. A grid edit must keep the BSON type of each value |
| Collection tab | **Filter** takes a filter document and **Order** takes a sort document. The count uses `countDocuments`. A click on a header does not sort and explains the sort document | Pages only | User choice. Reuses the fields of the table tab |
| Client certificate | The certificate and the key must be one PEM file, given as both paths | SQLN writes the two files in a temporary file | User choice. The private key is never copied |
| SRV | `mongodb+srv://` works, with the `dns-resolver` feature of the driver | One host with a port only | User choice. The connection text of Atlas works |
| Read only | A fixed list of reads in the client: the read methods, an `aggregate` without `$out` or `$merge`, and the read commands of `runCommand`. The agents and the auto-refresh use the same list | Hide the option, as in Kafka | User choice. MongoDB does not mark its commands as reads |
| AI and MCP | The AI completion and the MCP agents get a short guide (`syntax.MongoDB`). Without full access, an agent runs only the reads of the list. `watch()` and `$changeStream` are refused | MongoDB stays out, as Redis | User choice |
| `use <db>` | Refused: "Use the database selector of the console." | Change the selector | User choice. The session goes back to the pool, as with `AUTH` in Redis |
| Start database | `test`, as in `mongosh`, when the connection names none. `authSource` and `replicaSet` are parameters of the connection text and of `config.json` | `admin`, and a field in the form | User choice |
| Destructive commands | Without confirmation | Ask for confirmation | Same rule as `DROP` and Redis |

Implementation decisions:

| Point | Decision | Reason |
|---|---|---|
| Driver | `mongodb` 3.10 with `compat-3-3-0`, `bson-3`, `rustls-tls`, and `dns-resolver`. The crate uses `mongodb::bson` (bson 3) and adds no `bson` dependency | bson 2 turns on the `preserve_order` feature of `serde_json`, and Cargo would give that feature to the whole build, so the `KEYS` of Kafka would lose its alphabetical order. rustls 0.23 and ring are already in the lock |
| Reader | `sqln_lang::mongodb` reads the statements into a value tree that keeps the order of the fields. No `serde_json::Value` and no json5 | MongoDB reads the command name from the first field and a sort from the field order. `serde_json` of the workspace sorts keys, and its `preserve_order` feature would change Kafka |
| Statement end | A `;` outside brackets, or a line end outside brackets when the next line does not start with `.`. Comments are `//` and `/* */` | A method chain can continue on the next line |
| Numbers | A whole number in the 32-bit range is an `Int32`, and other numbers are doubles. `NumberLong` gives an `Int64` | The rule of `mongosh` |
| Client | One driver client for each connector, checked with `ping` at each connect. A session holds the database of a console and its read rule. The cleanup returns to the database of the connection and gives `Clean` | The driver keeps the connections. A session has no server state |
| Direct connection | One host without `replicaSet`, without `+srv`, and without `directConnection` uses `directConnection=true` | The rule of `mongosh`. A member of a replica set in Docker works with its local address |
| Host list | Refused: "Write one host. For a replica set, add replicaSet=<name>, or use mongodb+srv://." | `Address` holds one host. One seed finds the other members |
| Parameters | `authSource`, `authMechanism`, `replicaSet`, `readPreference`, `retryWrites`, `retryReads`, `w`, `appName`, and `directConnection` go to the driver. `tls=true` or `tls=false` is the same as `sslmode=verify-full` or `sslmode=disable`. Other names are refused | The connection text of Atlas has `retryWrites`, `w`, and `appName` |
| TLS roots | Without a CA file, the system roots verify the server. SQLN writes them to a new private folder while the client starts, then removes the folder | The driver reads roots only from a file, and it uses only its bundled roots without a file. Same roots as Kafka |
| Automatic TLS | The first attempt only, as in Kafka and Databricks. `mongodb+srv` uses TLS without a choice | The driver gives no clear signal of a server without TLS |
| Cancel | Each command gets the comment `sqln-<uuid>`. A comment of the user follows the key: `sqln-<uuid> <text>` (2026-12-03). Stop finds the operation whose comment starts with the key, with `$currentOp`, and runs `killOp`. A user can kill an own operation without a special role | The drop of a request leaves the operation on the server |
| Error kinds | From the server code: 18 Auth, 13 Permission, 11601, 11600, 175, and 237 Canceled, 50 Timeout, 2, 9, 14, 59, and 40415 Syntax | The contract reads codes, never texts |
| Writes | `insert` and `delete` show `n`; `update` shows `nModified` plus the upserted documents. A `writeErrors` or `writeConcernError` answer is an error | A write answers `ok: 1` also when a document fails |
| Explorer | The databases of `listDatabases` with `authorizedDatabases`, then the collections and views of `listCollections` with `authorizedCollections`. The database of the session is always on the list. The `system.` collections stay hidden. The columns of a collection are `document` | An empty database is not on the server list. A command can still read the `system.` collections |
| Dialect | `Dialect::Mongodb` is a command-line dialect. Formatting, parameters, subqueries, `INSERT` export, diagram, compare, and import are off | These features need SQL |
| Form | The type **MongoDB** after Redis/Valkey, with the **SRV record** flag, which hides the port. The parameters of the connection text stay through an edit | One new field |
| `config.json` | New kind `mongodb`, with the optional keys `srv` and `mongodbOptions`. `version` stays 1 | Same rule as Databricks and Kafka. Older SQLN binaries refuse the new keys |
| Tests | `mongo:8.0` with authentication, and `mongodb-tls` in the `tls` profile, in `compose.test.yaml` and the CI | The driver runs against a real server |

### Known limitations of MongoDB

- No transactions, grid edit, parameters, plan, diagram, compare, or import.
- `readPreference` applies to the reads of the consoles and the collection tabs, because the driver does not apply it to a command. `retryReads`, `retryWrites`, and `w` do not apply to these commands.
- A missing field and `null` differ only inside the JSON text.
- `skip` reads the skipped documents, so a late page is slow, as `OFFSET` in SQL.
- The AI completion gets the names of the collections, without their fields.
- Without a CA file, only the system roots verify the server, without the bundled roots.
- One host for each connection. Use `replicaSet=` or `mongodb+srv://` for a replica set.
- A wrong password and an unknown user give the same error.
- The JavaScript of `mongosh` (variables, functions, loops) does not run.

## ClickHouse and libSQL connectors — 2026-11-27

The user asked for ClickHouse and libSQL (Turso) connectors, and approved the plan below. This entry adds `sqln-clickhouse` and `sqln-libsql` to the driver list of "Driver crates, connector contract, and runtime".

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Protocol | `reqwest` for both: the HTTP interface of ClickHouse, and Hrana 3 (`POST /v3/pipeline`) for libSQL. `sqln_session::connector::http` holds the client that Databricks, ClickHouse, and libSQL share | The `clickhouse` and `libsql` crates | User choice. The `libsql` crate brings a second HTTP and TLS stack (hyper 0.14, rustls 0.22) and does not accept the TLS files of a connection. SQLN would use only the raw bytes of the `clickhouse` crate |
| ClickHouse scope | Read and run: catalog, consoles, table filters, cancel, read only. No transactions, grid edit, parameters, plan, diagram, or compare | Grid edit with `ALTER TABLE … UPDATE` | User choice. A mutation runs later and has no rollback |
| libSQL scope | The SQLite rules: `Dialect::Sqlite` and its family, with transactions, grid edit, parameters, plan, diagram, and compare | Read and run only | User choice. A Hrana stream keeps a transaction between requests |
| Tests | `clickhouse/clickhouse-server` and `ghcr.io/tursodatabase/libsql-server` in `compose.test.yaml` and in the CI, and the fake HTTP server of `sqln-testkit` | Only the fake server | User choice |
| Connection text | `clickhouse://user:password@host:8123/database` and `libsql://:token@host`. ClickHouse uses port 8123 by default, libSQL uses 443 | Port 8443 for ClickHouse; a `turso://` alias | ClickHouse Cloud users copy a text with the port. No aliases, as in "Compatible servers" |
| Credentials | ClickHouse needs a user and sends it and the password in headers. libSQL has no user, and the token in the password field is optional, because a local `sqld` has no authentication | A token that is always required | `sqld` in the tests and in local work has no token |
| Database | ClickHouse: the start database, and the databases are the schemas of the explorer (`Namespace::Database`). libSQL refuses a database and a schema list, because each database has its own URL | A libSQL database name | One URL, one database |
| Form | **Type**: PostgreSQL, MySQL, Databricks, ClickHouse, SQLite, libSQL/Turso, Redis/Valkey, DuckDB, Kafka. libSQL shows **Token** and no **User** or **Database** | Last in the choice | The SQL servers stay together, and libSQL stays next to SQLite. `Right` needs four steps to SQLite, and `Left` needs five |
| `config.json` | New kinds `clickhouse` and `libsql`. `version` stays 1 | A new version | Same rule as Databricks |

Implementation decisions:

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| ClickHouse session | A random `session_id` for each session, so `SET` and temporary tables stay between statements. The cleanup takes a new id, which is a new server session without state | A connection check at each reservation | One request less, with the same clean state |
| ClickHouse results | `default_format=TabSeparatedWithNamesAndTypes`, read line by line inside the memory limit. A statement with its own `FORMAT` clause shows each line in one `result` column. An error in the middle of the answer ends the statement | JSON formats | The text format keeps the bytes and `NULL` and reads in a stream |
| ClickHouse cancel | `KILL QUERY WHERE query_id = '<id>' ASYNC` in a request without the session, because ClickHouse runs one request of a session at a time | Close the HTTP connection | The kill also stops a statement that writes |
| ClickHouse read only | `readonly=2` in each request | The shared check of the connector | The server checks each statement. `2` keeps `SET` |
| libSQL cleanup | `close` of the Hrana stream, and `Clean`. A failed close gives `Discard` | `Discard` each time | A new stream is a new connection on the server |
| libSQL cancel | Hrana cannot stop a statement. The cancel ends the wait, and the session closes, because its stream state is unknown | No cancel | The user gets the console back |
| libSQL read only | The shared check of the connector refuses a write, as Databricks does | `PRAGMA query_only` | `sqld` refuses `PRAGMA query_only` and temporary tables |
| libSQL closed stream | A refusal on an open stream ends the session with a reason, and the transaction state is `Unknown` | Open a new stream in silence | A transaction would end without a word |
| SQLite catalog | The catalog queries move to `sqln_session::connector::sqlite`, and both SQLite drivers use them | A copy in each driver | One place |

Known limits:

- A libSQL result arrives in one answer. It must fit in the memory limit.
- ClickHouse ends an idle session after its `session_timeout`, so a temporary table can go away between two statements of a console.
- A ClickHouse statement without a result shows no count of changed rows.
- Turso has no service in the tests; the tests use `sqld`.

## Compatible servers — 2026-11-27

The user asked for support of servers that speak the PostgreSQL or MySQL protocol, and approved the recommendations below. A check with real servers found the faults: YugabyteDB 2026.1 answers every query of SQLN; CockroachDB 26.4 and TiDB 8.5 need the fixes below.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Servers | CockroachDB and YugabyteDB with the PostgreSQL type, and TiDB with the MySQL type, as best effort, like MariaDB. The README names Neon, Supabase, AlloyDB, and TimescaleDB as PostgreSQL | Full support; a list of servers without a check, such as PlanetScale and SingleStore | User choice. Full support needs server detection and other queries |
| Connection text | No new scheme. The servers use `postgresql://` and `mysql://` | `cockroachdb://`, `yugabyte://`, and `tidb://` | User choice. Their own documents give these texts |
| Transaction probe | `COALESCE(current_setting('transaction_status', true) <> 'NoTxn', transaction_timestamp() <> statement_timestamp())` | A probe for each server after a detection | CockroachDB gives two different clocks in each statement, so the old probe showed an open transaction after each statement. PostgreSQL has no `transaction_status` setting, and a name without a dot cannot be a custom setting, so the value is `NULL` there |
| Pool cleanup | `DISCARD PLANS` runs alone after the other steps. A refusal with `0A000` counts as clean | `DISCARD PLANS` in the same batch | CockroachDB refuses it, so the pool closed each session after each use |
| System schemas | The navigator and the column reads hide `crdb_internal` on PostgreSQL. On MySQL, the filter compares the lowercase name and also hides `metrics_schema` | A filter for each server | TiDB gives the system schemas in capital letters and compares them by case. A user schema with these names is rare |
| Missing features | The error of the server appears, and the README lists the limit: the plan of CockroachDB and TiDB, lock waits on both, and the cancel and end commands of CockroachDB sessions | A refusal of SQLN after a server detection | User choice |
| Tests | `compose.test.yaml` starts CockroachDB and TiDB. `sqln-postgres` and `sqln-mysql` have one test binary each, and CI runs them with the database stack | YugabyteDB in the stack; no service | User choice. YugabyteDB passed the check, and its image is about 2 GB |

## Configuration hints — 2026-11-27

The user asked that a failure caused by a configuration tells how to correct it. This entry is the later step that the entry "Error kinds of the connector contract" names.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Source | `ConnectError` and `ExecError` get `fix: Option<Fix>`. A driver reads it from a code, an error type, or a setting: SQLSTATE, MySQL error number, SQLite result code, Redis error kind, librdkafka error code, `io::ErrorKind`, and `rustls::CertificateError` | Matching the message text | The rule of `ErrorKind` applies: text changes with the server version and the language |
| Presentation | One line `Hint: …` after the error: the next line in **Messages** and in batch stderr, the rows below the error in the connection form, and the end of the line in the status bar | A command that opens the connection form | User choice |
| Scope | Connection failures and execution failures: TLS mode, certificate, host, port, socket, file, database, pool limit, connect limit, `Read only`, statement time limit, and SQLite lock limit | Connection failures only | User choice |
| Server rules | A rule of the server also gets a hint: `pg_hba.conf` (`28000`), a host that MySQL refuses (`1130`), a missing privilege, a read-only server or replica, and a certificate date | Hints only for settings of SQLN | User choice. The hint names the administrator when SQLN cannot correct it |
| Read only | The runner keeps `ReadOnly` only when the `Read only` setting of the connection is on. Without the setting, the hint names the server, the file, or the transaction. The read policy of an agent gives no hint | One hint for each refusal | The user changes only the setting of the connection |
| Explicit TLS | A refusal of an explicit TLS mode asks for the other mode. A fix of the driver stays, such as `ServerRule` for `28000` | Always the TLS hint | `28000` is also a rule of the user or of the host |
| Host names | After a connection failure without a fix, `AutoTls` resolves a host name once. A failed resolution gives `Host` | A text match of the DNS error | `io::ErrorKind` has no stable kind for a DNS failure |
| Refused port | After a refusal, `AutoTls` tries each address of the host. `Port` stays only when each address refuses. A refused Unix socket has no port, so it gets no hint | Trust the refusal of the driver | A driver reports the error of one address only, such as `::1` of `localhost`, and hides the error of another address |
| MCP | `statements[].fix` and the `fix` of a task hold the hint text. The IPC version stays 3 | A new IPC version | IPC 3 is not released, and the field is optional in the reply |
| Place | `Fix` and `Failure` are in `sqln-core`, with the hint texts. `sqln-session` exports them in `connector` | `sqln-session` | They need no other crate |
| Databricks | No hint. Its texts already name the action | A hint for each code | The texts already give the next action |

## Automatic TLS — 2026-11-26

The user asked that a first connection does not fail with a TLS error, in the interface and in the command line. This entry replaces the rule "local without TLS, remote verifies" of the connection text, the form, and `config.json`.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| When | Only without a TLS choice: no `sslmode` and no TLS files in the text, **Automatic** in the form, or no `tls` object in `config.json` | Each connection | An explicit `verify-full` or `disable` keeps its meaning |
| Cause of the fallback | Only an answer of the server that it has no TLS: `N` on PostgreSQL, no TLS flag on MySQL, a RESP answer to the probe on Redis | Any TLS error | A certificate or name error would give a connection without TLS to an attacker |
| Directions | A remote address tries with TLS, then without TLS. A local address tries without TLS, then with TLS when the server refuses: SQLSTATE `28000` on PostgreSQL, error `3159` on MySQL, no RESP answer to the probe on Redis | One order for all addresses | A local server with its own certificate keeps working without TLS |
| Notice | A fallback to no TLS writes "The server does not support TLS. SQLN connected without TLS." with the first statement, in **Messages** and on stderr | Silent fallback; ask the user | The user sees the state and needs no extra step. The upgrade to TLS writes no notice |
| Memory | The connector keeps the mode that connected until the disconnect | Try again for each session; save the mode | The pool opens sessions without delay, and the file keeps the choice of the user |
| Redis probe | `PING` without TLS and without a password on its own connection, before each attempt of the automatic mode | TLS request first | A plain server can wait for the line end of a TLS request, so the attempt would end at the time limit |
| Kafka and Databricks | The first attempt only | Retry | librdkafka and the HTTP client give no clear signal of a server without TLS |
| `config.json` | Automatic is an entry without `tls`; the format does not change | A new `"auto"` mode | Older versions read the file. Saved connections keep their `verify` or `disabled` |
| Vault and trust | The identity of the automatic mode uses the mode of its first attempt | The text `auto` | Hand-written entries without `tls` keep their password and their trust |
| `sslmode=prefer` and `allow` | Still refused | Map to the automatic mode | Those modes of `libpq` fall back after any TLS error |
| TLS files without `sslmode` | Verify | Automatic | The files are a TLS choice |

## Lock waits — 2026-11-20

The user asked for a panel that shows which session blocks which, and chose an own tab.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Place | `Scope::Locks` in a structure tab, with `L` in the navigator and `Ctrl+W L` in any panel | Columns in the sessions tab | The tab shows the lock and the object, and keeps pages, search, copy, and export |
| Row | One row for each pair of a waiting session and a blocking session | One row for each session | A session can wait for several others |
| Columns | The blocking session, its user, and its query take the places of the sessions tab | Waiting session first | The signals of `q` and `K` read those places, so one path serves both tabs, and the useful action frees the wait |
| PostgreSQL | `pg_blocking_pids` with the lock of `pg_locks` that is not granted | Only `pg_locks` joins | The function follows the lock queue and the parallel workers |
| MySQL and MariaDB | `sys.innodb_lock_waits` | `performance_schema.data_lock_waits`; `information_schema.INNODB_LOCK_WAITS` | One view answers on MySQL 5.7, MySQL 8, and MariaDB 10.6 or newer; each table exists only in some of them |
| Reader | The session that reads the list is not a blocker | Show it with a mark | A session must not end itself, as in the sessions tab |
| Refresh | Manual with `R`, and automatic after an action | By interval | Same rule as the sessions tab |

## Error kinds of the connector contract — 2026-11-19

The user approved a plan of internal improvements. This entry covers the typed errors of the connector contract.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Kind | `ExecError` and `ConnectError` get `kind: ErrorKind`. `ExecError::new` keeps `Other`, so a site without a known kind needs no change | A typed error per driver | The layers above the drivers need one shared vocabulary |
| Source | Each driver reads the kind from codes: SQLSTATE class, MySQL error number, SQLite and DuckDB result code, Redis error kind, Databricks error code or HTTP status | Matching the message text | Text changes with the server version and the language |
| Runtime | A `Connection` error closes the session after the statement, as a closed connection does | Rely on `reset` alone | The session state is unknown, and a driver may not detect the closed socket |
| Password | `ConnectError::password_refused` stays a separate field | Derive it from `Auth` | `pg_hba.conf` and similar rules are `Auth`, but a new password does not change them |
| Interface | No visible change yet. A later step may use the kind for the next action of an error message, after a decision of the user | Change the messages now | Visible behavior needs a decision of the user |
| `async-trait` | Keep it | Native `async fn` in traits | The contract is used as `dyn Connector`, `dyn Session`, and `dyn Canceller`. Native async traits are not object safe, so the change would need a boxed future per call anyway |
| Canceller | `Canceller::cancel` keeps `Result<(), String>` | `ExecError` | The runner only waits for the request to end. No caller reads the error |

## Databricks SQL connector — 2026-11-15

The user asked for SQL queries on Databricks. The user chose the scope below. This entry adds `sqln-databricks` to the driver list of "Driver crates, connector contract, and runtime".

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Protocol | The SQL Statement Execution API 2.0 over HTTPS, with `reqwest` | ODBC (needs the Simba driver), Thrift | No Rust driver exists. The workspace already uses `reqwest` |
| Authentication | A personal access token only. It is the password of the connection, in the vault or in the session | OAuth | User choice |
| Warehouse | The `warehouse` field (`warehouse=<id>` in the connection text) is required. The id has only ASCII letters and digits, because it goes into a request path | A full HTTP path | One value, and no path text from the user |
| Catalogs | The explorer shows the schemas of all catalogs. Each schema name is `catalog.schema`, also for the start catalog. The **Catalog** field is the catalog of a session without a schema | Plain names for the start catalog, as DuckDB | User choice to navigate between catalogs. The structure queries need the catalog of each schema |
| Metastore | Catalog reads use `system.information_schema` (Unity Catalog). `hive_metastore` does not show in the explorer, but its tables still run in a console | `SHOW` commands for each catalog and schema | User choice. One query for each read |
| Scope | Read and run only: no transactions, no grid edit, no parameters, no plan, no diagram, no compare | Full feature set | User choice |
| Session state | The API keeps no session. Each request carries the catalog and the schema of the session. `SET` and `USE` in a console do not reach the next statement | A session of the warehouse | The API has no session |
| Results | `EXTERNAL_LINKS` with `ARROW_STREAM`, one part in memory at a time, inside the memory limit. The download of a link never sends the token. An expired link gets a new link one time | `INLINE` with its 25 MiB limit | User choice |
| Cancel | `POST /statements/{id}/cancel`. A cancel that arrives before the id waits for it. The first request waits 5 seconds at most | `wait_timeout: 0s` | Fewer requests for a short statement |
| Read only | The connector refuses a write with the shared check, as DuckDB does | Nothing | The API has no read-only session |
| Tests | A fake HTTP server in `sqln-testkit` (`http` feature). The AI tests use it too | A real workspace | User choice. No container exists for Databricks |
| Form | **Databricks** comes after MySQL in the **Type** choice. It has **Catalog**, **Warehouse**, and **Token**, and no **User** | Last in the choice | The SQL servers stay together. `Left` from PostgreSQL still reaches Kafka, DuckDB, Redis, and SQLite; `Right` needs one more step to SQLite |

## SQLite in memory — 2026-11-06

The user asks for `:memory:` SQLite databases. The initial plan rejected them in the first version; the explicit request is the new fact, and this entry replaces that rejection.

| # | Point | Approved rule | Rejected | Reason |
|---|---|---|---|---|
| 1 | Entry | The file field of the form and the command line accept exactly `:memory:`, without case. `file:` URIs and `mode=memory` stay refused | Any URI form | One text form keeps the validation simple |
| 2 | Pool | The pool holds exactly one place, and no idle timeout closes it, because a new session starts empty | A shared cache between sessions | The shared cache has locking rules of its own |
| 3 | Session | The session returns clean instead of discarded, so temporary tables persist for the session. A disconnect and the end of the application lose the database, which the form and the README say | Refuse the disconnect | The user asked for a scratch database, not a file |
| 4 | Source type | `SqliteTarget` holds an enum of the file and the memory source, and `:memory:` never reaches the driver as a path | A magic path value | The type carries the rule |
| 5 | Configuration | `config.json` stores `":memory:"` as the file of the connection. No saved file can hold it today, so no migration is needed | A new field | The text round-trips through the form |
| 6 | Queue | Compare, structure, and console reads of the connection share the one session in arrival order | A second session | Data consistency wins over parallel reads |

## Search path of a console schema in PostgreSQL — 2026-11-04

The user reported `type geography does not exist (42704)` on a query that works in DataGrip. A console with a chosen schema sent `SET search_path TO "<schema>"`, so `public` left the path, and with it the types and functions of PostGIS. A console gets a schema from the selector, from a saved script, or from the compare.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Console path | The chosen schema first, then the default path of the session (`"$user", public`, or the path of the role and the database) | `"<schema>", public`; only the schema | User choice. Extensions in `public` or in another schema of the default path stay visible. A name without a schema still looks in the chosen schema first, and `CREATE` without a schema still uses it |

Implementation decisions:

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Statement | `set_config('search_path', concat_ws(', ', <schema>, NULLIF(current_setting('search_path'), '')), false)` | A fixed text of the default path | The default path can change by role or database. An empty default path gives only the schema |
| Compare | `RunOptions::only_schema` keeps `SET search_path TO "<schema>"` for the reads of a compare | The same path as the console | The compare needs the names of other schemas with their schema, such as `public.geography`, for its sync script |
| Repeats | The cleanup of the session restores the default path, and a reserved session does not receive the context again | Remove the schema from the default path first | The path does not grow. A repeated name in the path does no harm |

## Visible schemas of a connection — 2026-11-04

The user asked to mark, in the configuration of a connection, the schemas of PostgreSQL or the databases of Redis that the explorer shows. The user chose points 1 to 4 and approved points 5 to 13 with the plan.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. Form | A field with a list that SQLN reads from the server, with a search and a mark on each row. The field keeps the names, and the user can also write them. An empty field shows all | A text field only | User choice |
| 2. Effect | The whole connection: tree, tree filter, schema selector of the console, compare dialog, and completion see only the marked schemas. A statement can still use any schema | Only the tree | User choice. Redis also skips the `SCAN` of a hidden database |
| 3. Current schema | Always visible: `current_schema()` of PostgreSQL, `DATABASE()` of MySQL, the database of a Redis connection | Visible only when marked | User choice. The console runs there, and completion reads it |
| 4. Open connection | The field stays in the form of a connected connection. **Save** reads the catalog again and keeps the sessions | Change only after a disconnect | User choice |
| 5. Databases | PostgreSQL, MySQL, and Redis. SQLite has no field | Only PostgreSQL and Redis | In MySQL a database is the schema |
| 6. Marked empty Redis database | It appears. Without a list, the old rule stays: an empty database appears only when it is the current one | Only a database with keys | The user marked it |
| 7. Redis list | The databases with keys, the current database, and the marked databases. Another number is written in the field | `0` to `N - 1` from `CONFIG GET databases` | A managed service often refuses `CONFIG` |
| 8. Patterns | Exact names only, with case | `tenant_*` | Not necessary now |
| 9. Tree note | `(filtered)` after the name of a connection with a list | No note | The user sees why a schema is not there. `Loading` and `Failed` come first |
| 10. Place | First field of **Options**. The label is **Schemas** for PostgreSQL and **Databases** for MySQL and Redis. The `...` button and `Ctrl+O` open the list | Own section | The form of an open connection keeps two sections |
| 11. List keys | Write to filter, `Up` and `Down`, `Space` marks, `Enter` writes the field, `Esc` cancels. A click marks a row | Other keys | Same keys as the other lists of marks. A list with one choice, such as the name list of the compare dialog, keeps `Space` as text of the filter |
| 12. Field text | Names with commas between them, such as `public, sales`. Spaces, empty names, and repeats go away. A Redis name must be a number | A list of lines | One line, as the other fields |
| 13. `config.json` | `"schemas": ["public", "sales"]`. A missing or empty list shows all. `version` stays 1 | A new version | Same rule as `idleTimeoutSeconds` |

Implementation decisions:

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Read of the names | The path of **Test**: one short session with the definition of the form, also with the connection open. `ExecEvent::ConnectionTested` carries the names | The pool when the connection is open | One path. The password requests of **Test** stay as they are, and the list reads the server of the form |
| Filter | `Session::read_catalog_of` reads the catalog and calls `Catalog::keep_schemas`. Redis replaces it and reads only the databases of the list | A `WHERE` in each catalog query | One rule for each database. The catalog of PostgreSQL and MySQL is one query |
| Names | `Session::read_schema_names` reads the catalog. Redis reads only `INFO keyspace` | One query for each database | Only Redis has a cost in the full read: one `SCAN` for each database |
| Window | `draw_list_window` of the palette, over the form | A list below the field | The list can hold many names |

Known limits:

- A name with a comma does not fit in the field.
- PostgreSQL and MySQL still read the relations of each schema. The filter reduces the memory and the screen, not the query.
- A new schema does not appear until the user marks it.
- The list opens one more session, outside the pool limit, also with the connection open.
- The list needs a valid form. A Redis field with a name that is not a number stops it.
- An older SQLN refuses a file with `schemas`.

## Idle limit and connection form with a sidebar — 2026-11-03

The user asked for an idle limit in the connection form, with 300 seconds as the default. Before this change, SQLN never closed a session for inactivity. Only the server or the network closed it.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. What closes | Only the sessions that wait in the pool. A console with an open transaction keeps its session | Also the session of a transaction, with a rollback by the server | A close would lose work without a commit and without a question |
| 2. Start of the count | Each session counts from its return to the pool | The connection counts from its last use, and all sessions close together | The pool keeps the session in use and closes the others |
| 3. Value 0 | No limit, as in the SQL limit | Refuse 0 | The same rule as the SQL limit |
| 4. Saved connections without the field | 300 seconds | No limit | It is the default of the request |
| 5. Sources | All, also SQLite and Redis | Only the network sources | One rule |
| 6. Message | None. The explorer mark changes, and the next use opens a session | A message in the status line | The close needs no action of the user |

The new field did not fit: the largest form (a network source with the choice of a scope) had 21 fields and filled 80 x 24 exactly. The user then reopened the row "Connection form" of "nvim-style interface" (four arrangements, no scroll), and approved a sidebar with sections, as in Settings, the import, and the export.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| 1. Sections | The five groups: General, Address, Credentials, Security, and Options | Split Options into Limits and Appearance | The groups already exist, and Options fits |
| 2. Section without fields | Out of the sidebar | Shown as disabled | SQLite has no Credentials and no Security |
| 3. Error in another section | The form opens the section of the field and puts the focus on it | Only the note, as in Settings | The required fields, such as Host and User, live in other sections |
| 4. Buttons | Fixed at the bottom of each section | In one section | As in Settings |
| 5. Form of a connected connection | Also the sidebar: General and Options | One page | User choice |
| 6. Keys and mouse | As in Settings: `Tab` walks the sidebar, the fields, and the buttons; `Up` and `Down` on the sidebar change the section; a click opens a section | Own keys | One model for the dialogs |
| 7. First section | General, with the focus on Type, or on Name in an edit | The last section used | The focus of before stays |

Implementation decisions:

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Timer | One task of `Manager` for each pool, with a `WeakPool`. It sleeps until the next idle session reaches the limit | A check at the next use | A check at the next use does not free the server |
| Event | `ExecEvent::IdleClosed`, which redraws the explorer and opens a display-only form for changes, as `Disconnected` does without its message | `Disconnected` | That event writes "Disconnected." |
| Error field | `ConnectionForm::definition` returns `Invalid { field, message }` | A second check that finds the field | One check |
| Height | All sections keep the height of the largest section of the form | The height of each section | The window does not move between sections |
| Width | 76 columns: the sidebar, the label, and the longest choice | 72 | The value needs 26 columns |
| Sidebar code | The form uses the functions of `ui/settings.rs` | Own copies | One drawing for the dialogs |

### Known limitations of the idle limit

- The cleanup of SQLite already closes the connection at each return to the pool, so SQLite never has an idle session, and the limit has no effect there.
- A change of the limit needs a disconnection, as each change of the definition does, because the pool keeps its limit.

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
