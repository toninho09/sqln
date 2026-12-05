# Cassandra and ScyllaDB guide

This guide shows how to work with Cassandra and ScyllaDB in SQLN. The two servers speak the same protocol, so one connection type, **Cassandra/ScyllaDB**, serves both. A console runs CQL, not SQL.

## Contents

- [Connect](#connect)
- [Explore the keyspaces](#explore-the-keyspaces)
- [Write statements](#write-statements)
- [Parameters](#parameters)
- [Values](#values)
- [Table tabs](#table-tabs)
- [Read-only and production connections](#read-only-and-production-connections)
- [Stop a statement](#stop-a-statement)
- [AI completion and MCP](#ai-completion-and-mcp)
- [Limits](#limits)

## Connect

Open a connection with `cassandra://` or `scylladb://`. The two schemes are equal:

```sh
sqln 'cassandra://localhost'
sqln 'scylladb://alice@node1.example.com/shop'
```

- The default port is 9042.
- The path is the keyspace of each console. Without a path, a console has no keyspace, and each table name needs its keyspace, such as `shop.orders`.
- The keyspace of the text is case-sensitive. Write it as the server stores it. `DESCRIBE KEYSPACES` shows the stored names. `cqlsh` folds a name without quotes to lowercase; SQLN keeps the text that you write.
- A user is optional. A server with `PasswordAuthenticator` needs one. Without a password in the text, SQLN asks for it in a terminal.
- SQLN finds the other nodes of the cluster and uses each one. Each node must be reachable at the address that it gives (`broadcast_rpc_address`).
- A socket is refused.

In the connection form, choose **Cassandra/ScyllaDB** in **Type**. The **Keyspace** field is the path of the text, and **Keyspaces** chooses the keyspaces that the explorer shows.

TLS:

- Without a TLS choice, a local address uses no TLS, and a remote address uses verified TLS. SQLN does not try again without TLS.
- Without a CA file, SQLN verifies the server with the system roots.
- The certificate of a node can name the address of the node or the host of the connection.

The command before the connection is refused, because the nodes give their own addresses.

## Explore the keyspaces

The explorer shows each keyspace, with its tables and its materialized views. The system keyspaces (`system` and the keyspaces that start with `system_`) stay hidden, except the keyspace of the console. A statement can still read them.

The columns of a table come in the order of the key: the partition key, the clustering columns, then the other columns by name.

Choose the keyspace of a console in the keyspace selector, or run `USE <keyspace>`. A console session goes back to the keyspace of the connection after each run. Without a keyspace in the connection, a session after a `USE` closes.

## Write statements

Write CQL. A `;` ends a statement. Comments are `--`, `//`, and `/* */`. A `$$ … $$` body of a function stays one value.

```sql
SELECT * FROM shop.orders WHERE customer_id = 42;

BEGIN BATCH
  INSERT INTO shop.orders (customer_id, id, total) VALUES (42, now(), 10.5);
  UPDATE shop.totals SET amount = 10.5 WHERE customer_id = 42;
APPLY BATCH;
```

`BEGIN BATCH … APPLY BATCH` is one statement, with its inner `;`.

Completion offers the tables, the columns, the CQL words, the types, and the functions such as `now()`, `uuid()`, `token()`, `writetime()`, and `ttl()`. After a clause, it also offers `ALLOW FILTERING`.

The commands of `cqlsh`, such as `CONSISTENCY`, `COPY`, `SOURCE`, and `EXPAND`, are not CQL. The server refuses them.

## Parameters

A named parameter such as `:id` becomes a marker of a prepared statement:

```sql
SELECT * FROM shop.orders WHERE customer_id = :customer AND id = :id;
```

SQLN converts the text of each value to the type of its column: the number types, `text`, `ascii`, `boolean`, `uuid`, `timeuuid`, `timestamp`, `date`, `time`, `inet`, and `blob` (as `0x…`). A value that does not fit the type gives the name of the parameter and the reason. A list, a set, a map, a tuple, a user type, and `duration` cannot be parameters: write them in the statement.

## Values

- Numbers, `decimal`, `varint`, and `counter` keep their text and align as numbers.
- A `blob` shows as bytes.
- A `timestamp` shows in UTC, such as `2026-12-03 10:20:30.456Z`.
- A list, a set, a map, a tuple, and a user type show in the CQL form, such as `{'a', 'b'}`.
- `NULL` stays `NULL`.

A statement that writes shows no count of changed rows, because CQL does not give one.

## Table tabs

A table tab reads the table with **Filter** as its `WHERE` clause and **Order** as its `ORDER BY` clause. CQL accepts only some of them: a filter on a column outside the primary key needs `ALLOW FILTERING` at its end, and an order needs a clustering column of one partition.

CQL has no `OFFSET`. Page N runs the read again and drops the rows of the earlier pages, so a late page reads more rows.

The count of a table tab is `SELECT count(*)`, which reads the whole table. A large table can reach the timeout of the server; the error shows.

The structure tab shows the columns with their place in the key, and the indexes. The structure of the connection includes the system keyspaces.

## Read-only and production connections

The server has no read-only session, so SQLN checks each statement. A read-only connection runs only the known reads: `SELECT`, `DESCRIBE`, `DESC`, and `LIST`, and `USE`. It refuses another statement with the reason.

A production connection asks before a statement outside the reads and `USE`.

## Stop a statement

CQL has no cancel request. **Stop** ends the wait of the statement, and the session stays usable. A write that the server already has can still happen.

## AI completion and MCP

AI completion writes CQL. AI completion and MCP get a short CQL guide for a Cassandra or ScyllaDB connection. An agent runs only `SELECT`, `DESCRIBE`, `DESC`, and `LIST`. It cannot run `USE`; it names the keyspace in each table name.

Without the interface, `sqln help cassandra` prints the same guide.

## Limits

- No transactions, grid editing, `EXPLAIN`, ER diagram, schema compare, import, or SQL formatting.
- An export of all rows has no `INSERT` format.
- The count of a table tab reads the whole table.
- A late page of a table tab reads the rows of the earlier pages again.
- Behind a NAT or a port forward, the address that each node gives must be reachable from SQLN.
