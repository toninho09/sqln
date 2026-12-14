# 14. Technical proposal in Rust

The application uses the libraries of this table, including the vault adapters.
Section 1 records Keychain and container Secret Service tests. Real Linux desktop validation stays pending.

| Responsibility | Library | Note |
|---|---|---|
| TUI interface | Ratatui | Rendering structure and terminal components |
| Terminal and events | Crossterm | Keyboard, mouse, size, and terminal modes |
| Async execution | Tokio | Separate database work from interface processing |
| TLS | `rustls` with `ring` and `tokio-postgres-rustls` | Defined; system roots and `webpki-roots` |
| PostgreSQL | `tokio-postgres` | Defined |
| MySQL | `mysql_async` | Defined |
| SQLite | `rusqlite` | Defined; needs an own thread |
| Pool | Own implementation | Defined |
| Integrated editor | EdTUI | Defined; needs the conventional mode layer, text replacement, and autocomplete |
| Password vault | `keyring-core` and platform integration | Keychain on macOS and Secret Service on Linux |

The own pool controls the limit, the queue, and the reservation of connections per console, transaction, and read.

The editor is one of the main technical risks.
An editing library does not deliver contextual SQL autocomplete automatically.

**Defined:** use EdTUI as the editor base.
The `ratatui-textarea` offers no syntax highlight and no Vim mode.

The application implements:

- The conventional mode layer, with `Shift`+arrows, IDE shortcuts, and selection without the character under the cursor.
- Typing over a selection, without writing to the clipboard.
- Text replacement.
- The autocomplete suggestion list, positioned by `cursor_screen_position`.
- Syntax highlighting through the project tokenizer and `editor::frame`, after EdTUI draws the visible text.

**Defined:** do not use `syntect`, because EdTUI generates RGB colors and resets the state on each line.
The application requires the ANSI theme, `NO_COLOR`, and multi-line comments.
The `astrodark` theme uses RGB, but that does not change the reason: the own tokenizer covers the three themes.

## Driver decision

**Defined:** use `tokio-postgres`, `mysql_async`, and `rusqlite`, behind the connector contract.
Do not use SQLx.
Implement an own pool.

The tests of [docs/RESULTS.md](../RESULTS.md) justify that decision:

- On SQLx, `timeout` did not interrupt the consumption of a result; on the dedicated drivers, it worked.
- The SQLx pool with a long deadline did not return an error for a refused connection.
- SQLx does not expose the cancellation data nor the MySQL session reset.

The accepted cost is keeping three APIs, the own pool, and the TLS configuration on each driver.
`rusqlite` is synchronous and needs an own thread.

## Own pool requirements

- Limit the connections per definition, with a default of five.
- Serve the queue in arrival order.
- Wait without a deadline for a free connection, with cancellation of the wait.
- Return a connection error as a failure, without turning it into a wait.
- Apply the 30-second deadline only to the connection establishment.
- Keep the connection inside the limit during the cleaning.
- Drop the connection whose cleaning cannot be confirmed.

## Cleaning and transaction state per database

**Defined:** use these mechanisms, according to the tests:

| Database | Session cleaning | Transaction state |
|---|---|---|
| PostgreSQL | The steps of `DISCARD ALL` without `DEALLOCATE ALL`, and `DEALLOCATE` of each `PREPARE` | Clock probe, through the simple protocol |
| MySQL | `Conn::reset` and back to the database of the connection; without a database, close the session | `SERVER_STATUS_IN_TRANS` indicator of the response; after an error, `DO 0` |
| SQLite | Drop the connection | `is_autocommit` |

The `tokio-postgres` does not expose the transaction state.
The PostgreSQL probe needs a round trip to the server after each statement, about 0.3 ms on `localhost`.
The PostgreSQL probe uses `SELECT transaction_timestamp() <> statement_timestamp()`.
The `mysql_async` exposes the last response, and that indicator needs no round trip.
Thus, `SHOW WARNINGS`, `ROW_COUNT()`, and `SET TRANSACTION` keep working in the next statement.
An error response does not carry the indicator, and a deadlock undoes the transaction; therefore, an error needs `DO 0`.
It hit 1,000 of 1,000 reads, without log errors; the `25P02` error marks a transaction with an error.

## Rules confirmed by the tests

- Dispatch one statement at a time, on the same reserved connection.
- Do not send the next statement before ending the read of the current one.
- Preserve the autocommit semantics of the database, without creating a transaction for the whole script.
- Do not undo automatically changes already committed when a later statement fails.
- Respect implicit commits of the database, as happens with DDL on MySQL.
- Validate the SQLite file paths before opening the database. The `:memory:` text opens one database in memory in the single session of its pool.

On PostgreSQL, several statements in one call form an implicit transaction.
That does not equal reserving the connection and running each statement in autocommit.

## Validations of the dedicated drivers

The tests ran with test certificates, on PostgreSQL 18.6 and MySQL 8.4.13.
These rules apply to the connectors:

- **PostgreSQL:** set `SslMode::Require` on remote hosts, because the default `Prefer` accepts a connection without TLS.
- **MySQL:** always set `ssl_opts` on remote hosts, because the default does not use TLS.
- **Verification:** with `rustls`, a wrong CA and a wrong name refused the connection, without an insecure alternative.
- **Client certificate:** worked on both databases.
- **Client key on MySQL:** `mysql_async` 0.37 accepts PKCS#1, PKCS#8, and SEC1. The driver reports invalid keys.
- **Connection deadline:** wrap the whole connection in `timeout`, because `connect_timeout` did not cover a silent server.
- **`rustls`:** build only the `ring` provider. The `mysql_async` uses the default provider of the process, and two providers would need to install one of them at startup.
- **Passwords:** the dedicated drivers do not read environment variables or password files.
- **Logs:** do not record `mysql_async::Opts`, because its `Debug` output shows the password.
- **Connection loss:** both network drivers reported the loss on an idle connection, in a transaction, and during an execution.
- **State on MySQL:** do not use `SET TRANSACTION` as a probe, because a test proved that it erases the user `SET TRANSACTION READ ONLY`.
- **Close on MySQL:** the `drop` of `Conn` reads the result to the end with the socket open. The connector drops the connection outside the runtime to close the socket.
- **Types on PostgreSQL:** the simple protocol does not inform the types, so the connector uses `prepare` before the statement.
- **Error on `prepare`:** return that error without repeating the statement, because the repetition would show only `25P02`.
- **`COMMIT` in a transaction with an error:** refuse, because PostgreSQL answers with a `ROLLBACK` without an error.
- **Late cancellation:** wait for the request to finish before reusing the session. Without that end, the session is dropped.
- **End of the request on PostgreSQL:** `cancel_query` returns after writing the request. The connector reads until the server closes that connection.

Not yet tested: keepalive with a real network failure and the operating system CA.

## Proposed functional contract of the SQL connectors

Isolate the driver behind the responsibilities needed by the initial databases:

- Open and end a physical connection.
- Run a native SQL statement, without silently changing its text.
- Provide rows up to the cap and report whether the result ended.
- Finalize the read before allowing the next statement.
- Cancel a statement through a temporary connection and close the physical connection as the last resort.
- Report the transaction state, including failures and unknown situations.
- Integrate commit and rollback requested by the interface with the transactions controlled by the SQL text.
- Clean the session state before returning the connection to the pool.
- Ask the catalog through the same connection limit.

The interface does not know connection, row, or error types specific to the drivers.
Convert driver data into own application events and values before sending them to the interface.

This contract describes responsibilities, not final trait or method signatures.
It covers the initial SQL connectors.
The future sources need to declare their capabilities, without implementing SQL operations they do not support.

## Proposed application organization

Start with a single Rust crate and separate responsibilities into modules.
Do not create a separate service or a plugin system in this phase of the proposal.

Responsibilities:

- **Interface:** rendering, focus, mouse, shortcuts, and state presentation.
- **Execution:** statement sequence, read up to the cap, and connection reservations.
- **Connectors:** source-specific operations and driver integration.
- **Catalog and autocomplete:** cached metadata and suggestions according to the text and the dialect.
- **Configuration and documents:** scopes, preferences, consoles, and automatic saving.
- **Credentials:** vault access, authorized global exception, and temporary passwords in memory.
- **Result budget:** global accounting of the grid data, load suspension, and release when tabs close.

Keep the interface state in the main loop.
Communicate the asynchronous work with actions and events, without blocking the rendering.
The interface does not touch the driver directly.

Each connection definition keeps shared resources:

- Pool with the configured limit, five by default.
- Reference to the credential and eventual temporary password.
- Catalog in cache.

Each console or table view keeps its execution state and its results.
The corresponding executor keeps the same reservation through the whole script.
After the script, it continues with the reservation if an active manual transaction exists.

The modules, the types, and the communication channels are in [docs/ARCHITECTURE.md](../ARCHITECTURE.md).
This organization is a technical proposal, not a final implementation contract.

## Proposed independent states

Separate the execution state from the mode and the transaction state.

| Dimension | Proposed states or values |
|---|---|
| Execution | Idle, waiting for connection, running, finishing, done, cap reached, error, timeout, stopped, cancelled before start, or interrupted for close |
| Transaction mode | Autocommit or manual |
| Transaction | None, open, with error, or unknown state after a communication failure |
| Reservation | No connection, waiting, in use, or cleaning |

An execution can end and leave the transaction open.
In that case, allow another execution in the console using the same reservation.
Do not clean or return that connection to the pool while the transaction stays open.

## Proposed actions and events

```text
Keyboard or mouse
       │
       ▼
Routing according to focus, mode, and context
       │
       ▼
Interface action or command to the executor
       │
       ▼
Execution, result, and transaction events
       │
       ▼
State update and rendering
```

Tie commands and events to the identity of the console or the table view and to the corresponding execution.
An old response must not update another execution or a different tab.

Apply the one-execution-per-console restriction in the interface and in the command reception by the executor.
The transaction controls do not represent a new script execution.
They act on the already existing transaction, according to the allowed state.

The shortcut priorities are in [docs/KEYMAP.md](../KEYMAP.md).

## Proposed separation of responsibilities

```text
Interface
├── Sources and connections
├── Consoles and editors
└── Results and messages
         │
Execution management
├── State of each console
├── Pending requests
├── Reservation for transactions
└── Read up to the cap
         │
Connectors
├── PostgreSQL
├── MySQL
└── SQLite
```

The autocomplete uses the editor text and the cached catalog.
The catalog read respects the same pool of the connection.

The current contracts are in [docs/ARCHITECTURE.md](../ARCHITECTURE.md) and in `crates/session/src/connector/mod.rs`.

