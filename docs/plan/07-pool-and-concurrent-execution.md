# 7. Pool and concurrent execution

## Defined

A connection definition needs to offer the option to use only one physical connection.

In that mode, the consoles do not open a physical connection of their own.
The requests wait for a free connection in the pool.
The temporary cancellation connection of this section is the only exception to that limit.

Use one pool per connection definition, with a configurable limit.

**Default limit: 5 physical connections per connection definition.**
Allow changing that limit, including to a single connection.
That value does not represent a limit shared between all the definitions of the application.

| Situation | Behavior |
|---|---|
| A free connection exists | The execution can take that connection |
| All the connections are busy | The execution waits in the pool |
| Limit equal to one | The consoles share the only available connection |
| Limit above one | The executions can happen at the same time up to the limit |

The wait for a connection does not block the editor or the interface.

## Reservation rules

- Reserve the same physical connection through the whole script, including in autocommit.
- Do not return the connection to the pool between the statements of the same script.
- A manual transaction reserves its connection for the corresponding console.
- Another console cannot run commands inside that transaction.
- Other consoles use free connections, when they exist.
- Other consoles wait only when no free connection exists.
- A read in progress keeps the connection busy.

The reservation during the script keeps session settings and temporary tables between its statements.
Reserving the connection does not start a transaction and does not turn off autocommit.

Example with three connections:

```text
Connection 1 → Console A: open transaction
Connection 2 → Console B: query running
Connection 3 → Console C: query running

Console D → waits for a free connection
```

The limit must also apply to internal operations, such as asking for tables and columns.

## Cleaning before the return

**Defined:** clean the session state before returning the connection to the pool.
Prevent another console from inheriting `SET` settings, temporary tables, or other transient state of the previous execution.

- Clean only when there is no script in progress, read in progress, or active transaction.
- Use the already reserved connection, without opening an extra connection for that cleaning.
- Do not use the cleaning to change persistent data of the database tables.
- Keep the connection unavailable to other executors during the cleaning.
- Count the connection in cleaning inside the configured pool limit.

**Defined:** drop a connection whose cleaning cannot be confirmed.
Do not try to recover it.

## Wait and cancellation of the wait

**Defined:** wait for a free connection without a maximum queue deadline.
Offer the option to cancel that wait.

- Keep the interface and the editors available during the wait.
- If the cancellation is confirmed before the execution, do not send the SQL to the database.
- Do not cancel or end transactions or queries of other consoles.
- Tell the cancellation of the queue apart from the cancellation of a query already running.

The absence of a deadline applies to the wait for availability in the pool.
Do not apply that policy to the establishment of a network connection or to the duration of a query.
Connection errors or pool shutdown stay as failures, not an indefinite wait for availability.

## Connection establishment deadline

**Defined:** use a configurable default deadline of **30 seconds** to establish a connection with the database.

That deadline does not limit the wait for availability in the pool.
It also does not define a duration limit of the SQL queries.
Tell those phases apart in the implementation and in the interface messages.
The time the user spends on the password prompt does not count as network connection establishment.

## SQL execution deadline

**Defined:** offer a configurable SQL execution timeout, with a default of **30 seconds**.
Allow turning that timeout off to run without a maximum deadline.
That value is independent of the 30 seconds of connection establishment and of the deadline-less pool wait.

On a timeout, report the reason and do not start the next statements of the script.
Do not run commit, rollback, or SQL repetition automatically because of the timeout.
Do not promise immediate interruption at the server or claim that a change command produced no effects without database confirmation.

**Defined counting:** apply the timeout to each statement separately, not to the whole script.
Subtract the pool wait.
Include the row read in the statement deadline.
Each new statement receives its own configured deadline.
In the table view, each page query receives its own deadline.
The interruption and finalization strategy depends on the validation of each driver.

## Interruption of a running statement

**Defined:** cancel first and close the connection only as the last resort.
Apply this sequence to **Stop script** and the SQL timeout:

1. Send the cancellation to the database through a temporary connection.
2. Wait 5 seconds for the statement response.
3. Without an open transaction, close the physical connection.
4. With an open transaction, ask for confirmation before closing, because that ends the transaction and loses the uncommitted changes.

If the user refuses the close, keep waiting for the end of the statement and do not send the next ones.
If the temporary connection cannot be opened, continue from step 3.
After cancelling, keep reading and discarding the rows until the statement response arrives.
Do not abandon the read, because that can block the server and delay the cancellation.
Do not reuse the connection before receiving the statement response.
A late cancellation must not hit another statement.

The temporary connection stays outside the pool limit and ends right after the request.
It runs no user SQL and receives no reservation.
It follows the TLS and credential rules of the connection definition.

After closing the connection, report that the result of the statement is unknown.
Open a replacement connection only when a new need exists and respecting the pool limit.
Do not run a rollback automatically after a cancellation.
Report the database effect to the user, without presenting it as an application action:

| Database | Effect of the cancellation on an open transaction |
|---|---|
| PostgreSQL | The transaction stays with an error until `ROLLBACK` |
| MySQL | The statement is undone, and the transaction stays open |
| SQLite | A change command undoes the whole transaction; a read keeps it |

A cancelled statement can return success, such as `SLEEP` on MySQL.

The cancellation may have no effect, and the database does not confirm the request directly.
Closing the connection also does not guarantee the stop of the command at the server.
A change command can finish and commit after the close.
The tests confirmed that effect on PostgreSQL and MySQL.
On PostgreSQL, `client_connection_check_interval` prevented that effect in the test.
The old command can keep locks and occupy a server session.

## State between executions and pending validations

**Defined for the first version:** do not guarantee the preservation of that state between separate executions of the same console, outside a transaction.
A later execution can receive another physical connection from the pool.
Do not reserve an idle connection only to preserve the console session.

The same connection stays guaranteed during the script and during an open manual transaction.

**Defined:** offer a database or schema selector in each console.
Apply the choice to each execution, even when it receives another physical connection.
Do not change the console text to apply that choice.
On PostgreSQL, the selector changes the schema, not the database.
`USE` and `SET` commands typed by the user stay limited to the execution or the transaction.

**Defined:** do not detect two definitions that point to the same physical database in the first version.
Do not limit the request queue, because each console keeps only one execution.

The cleaning per database is defined in section 14.

Do not assume that dropping a Rust task cancels the query at the server at once.

