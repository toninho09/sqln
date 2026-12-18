# Decisions — Connectors and sessions (part 2)

<!-- Agents: older decisions of this area, newest first. List the headings with scripts/doc-section.sh --toc docs/decisions/connectors-2.md, then read one: scripts/doc-section.sh docs/decisions/connectors-2.md 'heading'. -->

Part of the [decision record](../DECISIONS.md). The rules at the top of that file apply here.
The decisions of this area are in 3 files, newest first: [part 1](connectors.md) · part 2 · [part 3](connectors-3.md).

## MongoDB connector — 2026-11-27

**Defined:** the user asked for a MongoDB connector with the least effort that is still complete, and approved the points below.
This request reopens the rule "MongoDB, Redis, and Kafka stay out of the first version" for MongoDB. This entry adds `sqln-mongodb` to the driver list of "Driver crates, connector contract, and runtime".

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Console input | A subset of the `mongosh` syntax: `db.<collection>.<method>(...)`, `db.getCollection("name")`, `db.getSiblingDB("name")`, `db.runCommand`, `db.adminCommand`, `show dbs`, and `show collections` | Only the JSON of `runCommand` | The text of `mongosh` and Compass works without change |
| Grid | One column, `document`, with each document as relaxed Extended JSON. A count or a list of values uses the column `value` | One column for each top-level field; flat paths such as `address.city` | User choice. Least effort; no field is lost |
| JSON form | Relaxed Extended JSON 2.0, such as `{"$oid": "…"}` and `{"$date": "…"}`. The console reads it back | The `mongosh` form `ObjectId('…')` | User choice. Valid JSON for the export, `jq`, and JSON viewers |
| Writes | The console runs the write methods. No grid edit and no transactions | Grid edit by `_id`; read only | User choice. A grid edit must keep the BSON type of each value |
| Collection tab | **Filter** takes a filter document and **Order** takes a sort document. The count uses `countDocuments`. A click on a header orders the loaded rows (see "Sort by a click on a header" in `results-and-grid.md`) | Pages only | User choice. Reuses the fields of the table tab |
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

Partly replaced by [A connection without TLS to a remote server — 2026-12-15](connectors.md#a-connection-without-tls-to-a-remote-server--2026-12-15).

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
