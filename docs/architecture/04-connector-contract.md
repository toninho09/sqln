# 4. Connector contract

```rust
trait Connector: Send + Sync {
    fn dialect(&self) -> Dialect;
    fn capabilities(&self) -> Capabilities;
    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError>;
    async fn release(&self) {}
}

trait Session: CatalogRead {
    fn canceller(&self) -> Arc<dyn Canceller>;
    async fn apply_context(&mut self, context: &SessionContext) -> Result<(), ExecError>;
    async fn run_setup(&mut self, sql: &str) -> Result<(), ExecError>; // default: text::STARTUP_SQL_UNSUPPORTED
    async fn run(&mut self, sql: &str, sink: ResultSink) -> Result<StatementEnd, ExecError>;
    async fn run_parameters(&mut self, sql: &str, parameters: &[Parameter], sink: ResultSink) -> Result<StatementEnd, ExecError>;
    async fn transaction_state(&mut self) -> TransactionState; // default: None
    async fn control(&mut self, command: TransactionCommand) -> Result<(), ExecError>; // default: text::NO_TRANSACTIONS
    async fn reset(&mut self) -> ResetOutcome;
    async fn is_alive(&mut self) -> bool;
}

/// The reads of the catalog. Each session implements it in its own `impl` block.
trait CatalogRead: Send {
    async fn read_catalog(&mut self) -> Result<Catalog, ExecError>;
    async fn read_catalog_of(&mut self, schemas: &[String]) -> Result<Catalog, ExecError>;
    async fn read_schema_names(&mut self) -> Result<Vec<String>, ExecError>;
    async fn read_columns(&mut self, schema: &str, relation: &str) -> Result<Vec<String>, ExecError>;
    async fn read_noted_columns(&mut self, schema: &str, relation: &str) -> Result<(Vec<String>, Vec<ColumnNote>), ExecError>;
    async fn read_foreign_keys(&mut self, schema: &str, relation: &str) -> Result<Vec<ForeignKey>, ExecError>;
    async fn read_referencing_keys(&mut self, schema: &str, relation: &str) -> Result<Vec<ForeignKey>, ExecError>;
}
```

The `async-trait` crate makes `Box<dyn Session>` possible. A `Box<dyn Session>` also gives the methods of `CatalogRead`, its supertrait.
`release` stops what the connector keeps for its sessions. **Disconnect** and the removal of a connection call it through `Pool::release`. Only `connector::tunnel::TunnelConnector` uses it.
`ExecError` and `ConnectError` carry an `ErrorKind`: `Syntax`, `Permission`, `Auth`, `Connection`, `Timeout`, `Canceled`, `Resource`, `Unsupported`, or `Other`. Each driver reads it from the code of its library or server (SQLSTATE, MySQL error number, SQLite and DuckDB result code, Redis error kind, Databricks error code or HTTP status), never from the message text. A `Connection` error closes the session in the runner, because its state is unknown. `ConnectError::password_refused` stays separate from `Auth`: a rule such as `pg_hba.conf` is `Auth`, but a new password does not change it.
`ExecError` and `ConnectError` also carry `fix: Option<Fix>`, the configuration that can correct the failure. `Fix` and `Failure` (a message and its fix) live in `sqln_core::failure`, with the hint texts, and `sqln_session::connector` exports them. A driver reads the fix from a code; `connector::fix::network_fix` reads it from an `io::Error` or a `rustls` certificate error, and `AutoTls` adds the fix of an explicit TLS mode and of a host name that does not resolve, and keeps `Port` only when each address of the host refuses it. The runner adds `SqlTimeout` and decides the source of a read-only refusal. `StatementFinished` and `ExecutionFinished` carry the fix to **Messages**, the agent replies, and batch stderr. The catalog and column reads put the hint at the end of their one-line message.
`read_foreign_keys` and `read_referencing_keys` have an empty default, so a source without keys does not write them. `Manager::load_columns` reads both lists together with the columns, and a key failure does not fail the columns. A key that reaches a relation has the shape of a key that leaves it: `columns` are the columns of the relation, and `target` is the other table.
`read_catalog` also reads the supported routines, sequences, triggers, and types into `Schema::objects`.
`read_catalog_of` keeps the configured schemas and the current schema. Redis skips reads of hidden databases.
`read_schema_names` supplies the connection form list. Redis uses `INFO keyspace` without scanning keys. `catalog::add_objects` gives each row to its schema and puts the objects in the order of the tree.
The DDL of an object runs in a task of the pool that only that read uses (`app/definition`). The task closes at the end of the read, and the text goes to a new console.
`Capabilities` declares whether the source has transactions, whether the console chooses a schema or a database, whether the table tab accepts filter and order in SQL, whether the table tab submits pending changes (`data_edit`), whether consoles accept named scalar parameters (`parameters`), and whether the pool keeps one session only (`single_session`).
Cancellation and pagination enter that declaration when a source needs them, because the connectors use the same contract on those points.
Each console has a Tokio task, which keeps the session between executions while the transaction stays open.
The task keeps the future of `run` alive after a cancellation, to read the database response.
Each driver calls `check_stop` just before it sends the statement, without an `await` between the two. A stop that came first ends the statement with `STOPPED_BEFORE_SEND`, and nothing reaches the database. SQLite and DuckDB run in their own threads, so a short time stays between the check and the start. A server can also miss a cancel that arrives before it starts the statement.
Closing the connection is the only case that abandons that future.

| Database | Cancellation | Cleaning | Transaction state |
|---|---|---|---|
| PostgreSQL | `CancelToken` | The steps of `DISCARD ALL` without `DEALLOCATE ALL`, and `DEALLOCATE` of each `PREPARE`; after a `DISCARD ALL` or `DEALLOCATE` of the user, close the session | Clock probe, through the simple protocol |
| MySQL | `KILL QUERY` on a temporary connection | `Conn::reset` and back to the database of the connection | `SERVER_STATUS_IN_TRANS` of the last response; `DO 0` after an error |
| SQLite | `InterruptHandle` | Drop the connection | `is_autocommit` |
| DuckDB | `InterruptHandle` | Drop the connection, because a temporary table only goes away with a new connection | The session keeps it: the driver reports `is_autocommit` as a constant |
| Redis/Valkey | `CLIENT UNBLOCK` on a temporary connection; no effect, close the session | `DISCARD`, the `CLIENT` name and modes, `UNWATCH`, and back to the database of the connection, in one round trip | Always `None`: the source has no manual transaction |
| Kafka | Nothing: the read watches the stop token of the sink | Nothing: each read owns its consumer | Always `None`: each command only reads |
| Databricks | `POST /statements/{id}/cancel`; `run` polls the status to the final state | Back to the catalog of the connection, without a schema | Always `None`: the API has no session |
| ClickHouse | `KILL QUERY WHERE query_id = …` in a request without the session | A new `session_id`, and back to the database of the connection | Always `None`: the source has no transactions |
| Trino | `DELETE` of the `nextUri` of the last page | Back to the catalog of the connection, without a schema | Always `None`: the source has no transactions |
| MongoDB | `$currentOp` finds the operation by the `sqln-<uuid>` key at the start of its comment, then `killOp` | Back to the database of the connection; the driver client keeps the connections | Always `None`: the source has no transactions in SQLN |
| Cassandra/ScyllaDB | Ends the wait only: CQL has no cancel request. The session stays | Back to the keyspace of the connection; without one, close the session after a `USE` | Always `None`: the source has no transactions |
| libSQL | Ends the wait only: Hrana cannot stop a statement, so the session closes | `close` of the Hrana stream; the next statement opens a new stream | `get_autocommit` on the open stream; `None` without a stream |

Databricks sends each statement with `EXTERNAL_LINKS` and `ARROW_STREAM`. The session polls the status, then downloads one result part at a time, inside `ResultSink::memory_limit`, and sends the rows of each Arrow batch before the next download. A second client downloads the links, so the token never goes to cloud storage.

ClickHouse sends each statement with `default_format=TabSeparatedWithNamesAndTypes`, a `query_id`, and the `session_id` of the session, and reads the answer line by line. A line longer than `ResultSink::memory_limit` fails. An error in the middle of the answer ends the statement. A read-only session sends `readonly=2`.

Cassandra/ScyllaDB opens one driver session for each SQLN session, with one connection for each node. A statement without parameters goes with `query_iter`; a statement with parameters is prepared, and each text becomes the type of its marker. The driver reads the result one page at a time. A page of a table tab is the text `SQLN.PAGE <offset> <count>` with the `SELECT` on the next line: the session drops `offset` rows and sends `count`. A read-only session refuses each statement that is not a known read of `sqln_sql::sql::cql`.

libSQL sends `POST /v3/pipeline` with the `baton` of the stream. The whole answer of a statement must fit in `ResultSink::memory_limit`. `sqld` refuses `PRAGMA query_only`, so a read-only session refuses a write with the shared check, as Databricks does.

`run` sends one statement, delivers the rows to `ResultSink`, and obeys the `Flow::Stop` return.
One statement may deliver several results, such as `CALL` in MySQL, and the cap applies to each one.
`ResultSink` sends `ResultDone` at the end of each result.
`set_columns` starts a result without types. `set_typed_columns` also sends the database type of each column: PostgreSQL, MySQL, SQLite, DuckDB, Databricks, ClickHouse, Cassandra/ScyllaDB, and libSQL send it, and Redis, Kafka, MongoDB, Elasticsearch, Prometheus, and Loki do not. Only the MCP replies show the types.
Dropping `ResultSink` returns the rows still in the batch to the budget.
`ResultSink` applies the cap and the budget, and gathers the rows in batches of 200.
`ResultSink::track` gives the screen a `ReadProgress` with the columns of the next result. The connector writes its atomic counts, and the screen reads them at each frame, so the counts never use the event queue. Kafka uses it for its reads.
`ResultSink::notices` sends `SinkEvent::Notice` before the end of the statement. PostgreSQL keeps the notices in the connection task, with `poll_message`. MySQL reads `SHOW WARNINGS` when the count goes above 0. `MAX_NOTICES` limits both to 100 per statement.
`Value` keeps `Null`, `Text`, `Number`, or `Binary`, always with the database text.
`Conn::reset` keeps the current database, so a `USE` would stay in the session without the next step.
The cleaning reads `DATABASE()` and goes back to the database of the connection. Without a database in the connection, the session closes, because MySQL does not leave a database.
The variant serves presentation only, such as aligning numbers.
`Value::binary` classifies binary bytes once, before they reach the interface. The wrapper preserves the original bytes.
A preview reads only the visible prefix. TSV encoding borrows selected values without cloning the selection.

Loki and Prometheus share the JSON HTTP API client in `connector/api.rs`, the sample grids in `connector/samples.rs`, and the session in `connector/rest.rs`: `RestBase` holds the cancel, the read-only check, the note of the first statement, and the trace, and a source that implements `RestSource` (its parser, its query, its answer grids, and the paths of its queries and lists) gets `Session`. Elasticsearch wraps the same client (`Api::with_scheme` with an `ApiKey` or `Basic` sign-in, and `Api::send_with` for the NDJSON body and the `X-Opaque-Id` header). A source without transactions keeps the default `transaction_state` and `control` of `Session`; Redis, Kafka, and Cassandra override `control` to name their own way to group commands. Loki closes the WebSocket when the stop token ends a live query.

## Command before a connection

`connector::open` wraps the connector of a network driver in `tunnel::TunnelConnector` when the definition has `pre_connect`.

1. Nothing starts at construction. The first session chooses a free port on `127.0.0.1`.
2. `sh -c` runs a wrapper with the command of the user, with `SQLN_LOCAL_PORT`, `SQLN_HOST`, and `SQLN_PORT`.
3. The child calls `setsid`, so the command has no terminal and has its own process group.
4. The wrapper holds a pipe on its standard input. The end of the pipe stops the group, also after a kill of SQLN.
5. The connector tries the local port each 100 ms while the command runs. The connect limit of the pool ends the wait.
6. The command stays after the first session. A failure or a cancel of that session drops it. A command that ended starts again at the next session.
7. A release ends each connect in progress. So **Disconnect** does not wait for the connect limit of a command that opens no port.

`NetworkTarget::local_port` exists only at run time, and `NetworkTarget::dial` gives the address of the TCP traffic. The host of the connection stays for TLS, trust, the password, and the vault account. PostgreSQL sends `hostaddr`. MySQL connects to the local address with the host name for TLS. Redis dials the local address. `connector::http` keeps the name in the URL and the `Host` header, resolves it to `127.0.0.1`, uses HTTP/1.1, and uses no system proxy. `connector::auto_tls` runs no probe of the real host.

