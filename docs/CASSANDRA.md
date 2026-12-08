# Cassandra and ScyllaDB guide

This guide shows how to work with Cassandra and ScyllaDB in SQLN. The two servers speak the same protocol, so one connection type, **Cassandra/ScyllaDB**, serves both. A console runs CQL, not SQL.

## Contents

- [Connect](#connect)
- [Configure the connection](#configure-the-connection)
- [Connection texts and options](#connection-texts-and-options)
- [Explore the keyspaces](#explore-the-keyspaces)
- [Write statements](#write-statements)
- [Parameters](#parameters)
- [Values](#values)
- [Table tabs](#table-tabs)
- [Read-only and production connections](#read-only-and-production-connections)
- [Stop a statement](#stop-a-statement)
- [AI completion and MCP](#ai-completion-and-mcp)
- [Troubleshooting](#troubleshooting)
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

## Configure the connection

In the explorer, press `a` to add a connection, then choose **Cassandra/ScyllaDB** in **Type**. The form has the sections **General**, **Address**, **Credentials**, **Security**, and **Options**.

![General section of a new Cassandra connection with the Cassandra/ScyllaDB type and a name](images/cassandra-form-general.png)

| Field | Value | Notes |
|---|---|---|
| **Type** | Cassandra/ScyllaDB | The icon in the explorer is `cs`. One type serves both servers. |
| **Name** | Any name, such as `shop-prod` | Unique in its scope. |
| **Folder** | Optional | Groups connections in the explorer. |
| **Scope** | Project or Global | A project connection is saved in `.sqln/config.json`. |

The **Address** section holds a node and the keyspace:

![Address section with the host, port, and keyspace of a Cassandra node](images/cassandra-form-address.png)

| Field | Default | Notes |
|---|---|---|
| **Host or socket** | Empty | The host name or IP address of one node. SQLN finds the other nodes. A socket is refused. |
| **Port** | 9042 | The CQL native transport port. |
| **Keyspace** | Empty | The keyspace of each console. Without it, each table name needs its keyspace, such as `shop.orders`. The name is case-sensitive. |

The **Credentials** section holds the user:

![Credentials section with the user of a Cassandra connection](images/cassandra-form-credentials.png)

| Field | Notes |
|---|---|
| **User**, **Password** | The user. Leave both empty for a server without authentication. |
| **Credential** | **Session only** keeps the password in memory. **System vault** saves it in the Keychain or Secret Service. |

The **Security** section holds the TLS files. The **Options** section holds the keyspaces that the explorer shows, plus the shared settings:

| Field | Default | Notes |
|---|---|---|
| **Keyspaces** | Empty (all) | The keyspaces that the explorer shows. The system keyspaces stay hidden. |
| **Pool limit** | 5 | The number of connections. |
| **Read only** | Off | Runs only the known reads. See [Read-only and production connections](#read-only-and-production-connections). |
| **Production** | Off | Asks before a statement outside the reads and `USE`. |

## Connection texts and options

The command line and the URI entry of the form accept the same connection text:

```text
cassandra://alice:secret@node1.example.com:9042/shop
scylladb://alice:secret@node1.example.com/shop
```

| Part | Values |
|---|---|
| Scheme | `cassandra` or `scylladb`. They are equal. |
| User and password | Optional. A server with `PasswordAuthenticator` needs one. Without a password, SQLN asks for it in a terminal. |
| Host and port | The node. The default port is 9042. |
| Path | The keyspace. It is case-sensitive. |

`config.json` keeps the settings under the connection:

| Key | Meaning |
|---|---|
| `host`, `port`, `username` | The node and the user. |
| `database` | The keyspace of each console. |
| `schemas` | The keyspaces that the explorer shows. |

The password stays in the vault. The other nodes come from the cluster, so a text cannot set them, and the **pre-connect** command is refused.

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

![Cassandra console showing the rows of the `demo.orders` table](images/cassandra-grid.png)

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

## Troubleshooting

| Symptom | Cause and fix |
|---|---|
| `Cassandra refused the user or the password.` | Check the user and the password. A server with `PasswordAuthenticator` needs a user. |
| `The keyspace name must have 1 to 48 ASCII letters, digits, or underscores.` | Fix the keyspace name. The name is case-sensitive, so write it as the server stores it. |
| A node of the cluster is missing. | Each node must be reachable at the address it gives (`broadcast_rpc_address`). Behind a NAT or a port forward, that address must reach SQLN. |
| `SQLN cannot send a parameter of the CQL type …` | A list, a set, a map, a tuple, a user type, and a `duration` cannot be parameters. Write them in the statement. |
| A table tab fails with `ALLOW FILTERING`. | A filter on a column outside the primary key needs `ALLOW FILTERING` in **Filter**. An order needs a clustering column of one partition. |
| A statement still runs after **Stop**. | CQL has no cancel request. **Stop** ends the wait, and the server can still complete a write. |

## Limits

- No transactions, grid editing, `EXPLAIN`, ER diagram, schema compare, import, or SQL formatting.
- An export of all rows has no `INSERT` format.
- The count of a table tab reads the whole table.
- A late page of a table tab reads the rows of the earlier pages again.
- Behind a NAT or a port forward, the address that each node gives must be reachable from SQLN.
