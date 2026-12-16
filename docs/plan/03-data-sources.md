# 3. Data sources

## Defined

Start with:

- PostgreSQL.
- MySQL.
- SQLite in files.
- SQLite in memory, through the `:memory:` text of the file field, with one pooled session.

**Defined — 2026-11-06:** the `:memory:` text opens one database in memory, which lives
in the only session of its pool and ends with a disconnect or the end of the application.
See [DECISIONS](../DECISIONS.md), "SQLite in memory".

**Defined:** support the PostgreSQL and MySQL versions still supported by the vendor.
Treat MariaDB as best effort, through the MySQL connector.
**Defined — 2026-11-27:** CockroachDB, YugabyteDB, and TiDB are also best effort, through the
PostgreSQL and MySQL connectors. See [DECISIONS](../DECISIONS.md), "Compatible servers".

Prepare the structure for sources other than relational databases:

- MongoDB.
- Redis.
- Possibly Kafka.

Those future sources do not enter the first implementation automatically.
Redis and Valkey enter by user request on 2026-10-31.

## Connection form

**Defined:** offer a form with fields and the option to enter a connection URI.
The fields change according to the source; SQLite uses a file path.

**Defined default scope:** with an active project, select project for a new connection and allow choosing global.
Without an active project, offer only the global scope.

**Defined names:** require a required and unique name inside each scope, without case distinction.
Apply that validation when registering and renaming connections.
Allow the same name between the global and project scopes.
Use that comparison also to identify collisions between the scopes and show the origin mark.
The identity of the connection stays independent of the visible name.

**Defined:** offer **Test connection** in the form, with the same TLS rules.
Do not integrate an SSH tunnel in the first version; the user creates the tunnel outside.

**Defined:** offer the **Read only** field on each connection, applied by the database.
Reapply that mode on each reservation, because the session cleaning removes it.
That protection prevents accidents, but it is not a security barrier: the user can undo it through SQL.

| Database | Mechanism |
|---|---|
| PostgreSQL | `SET default_transaction_read_only = on` |
| MySQL | `SET SESSION TRANSACTION READ ONLY` |
| SQLite | `PRAGMA query_only = ON` |

Accept a Unix socket as a local connection.

The input form does not change the scope of the connection or the credential rules.
If the URI contains a password, apply the same storage rules of section 13.
Do not persist a URI with a password in the project configuration.

## Change of a connected connection

**Defined:** require a disconnect before changing access data, TLS, or the pool limit of a connected definition.
Do not save those changes as pending for automatic application after a reconnection.
The disconnect needs to respect the execution and transaction confirmations, without discarding work in silence.

## Connection cycle

**Defined:** connect on first use, without requiring an explicit action.
Get the password only at that moment.
Do not open connections at application startup.
Offer the **Disconnect** action on each connected definition.

**Defined for connection loss:** replace idle connections of the pool without interrupting the user.
Fail a connection reserved by script, read, or transaction, without repeating SQL.
Use TCP keepalive to detect drops.

If the drop hits an open transaction, mark the transaction state as unknown.
Require confirmation before the next execution in that console.
Without that confirmation, the next statement could run in autocommit, outside the lost transaction.

## TLS

**Defined for PostgreSQL and MySQL:** require TLS with certificate verification on remote hosts by default.
Allow turning it off only by explicit user configuration.
**Defined for local addresses:** `localhost`, `127.0.0.0/8`, `::1`, and Unix socket may use a connection without TLS.
The form suggests disabled TLS on those addresses and verification on the others.

- Do not ignore verification failures or fall back silently to insecure transport.
- Do not turn a certificate error into an automatic authorization to disable TLS.
- Treat that policy according to the server address, not according to the local or global scope of the configuration.
- Do not apply TLS requirements to SQLite file access.

**Defined:** offer fields for a custom CA and a client certificate.
The specific modes of each driver still need technical detail.

## Trust on the destination

**Defined for PostgreSQL and MySQL:** before the first connection to a destination on this machine, show host, port, user, and TLS state.
Require confirmation before sending a password.
Record those values in the global folder, never in the project files.
Ask again when one of those values changes.
Do not require that question when the user registers or changes the connection on this machine.
Do not depend on detecting clones or copies of the project.

## SQLite

**Defined:**

- If the file does not exist, ask before creating it.
- Offer a field for `foreign_keys` on each connection, with the SQLite default.
- Offer a configurable lock deadline, with a default of 5 seconds.
- Show a visible error when that deadline ends.

## Future sources

**Defined:** share the structure of the consoles without forcing all sources to use SQL.

| Source | Possible input | Possible results |
|---|---|---|
| PostgreSQL, MySQL, and SQLite | SQL of the respective database | Tables, messages, and affected row count |
| MongoDB | Own queries and commands | Documents and tables |
| Redis | Redis commands | Values, lists, and other structures |
| Kafka | Consumption operations | Continuous message flow |

Each connector must declare its capabilities.
Transactions, cancellation, pagination, and continuous consumption do not behave the same on all sources.

**Defined:** do not create a plugin system in this phase.

