# Redis and Valkey guide

Redis and Valkey do not speak SQL. SQLN sends each line as one Redis command,
reads the reply into the results grid, and shows the keys of the database in the
explorer. This guide covers the connection, the commands, the key views, and the
commands that never end.

## Contents

- [Connect](#connect)
- [Configure the connection](#configure-the-connection)
- [Connection texts and options](#connection-texts-and-options)
- [Explore the keys](#explore-the-keys)
- [Read the value of a key](#read-the-value-of-a-key)
- [Run commands](#run-commands)
- [Watch the server live](#watch-the-server-live)
- [Limits](#limits)
- [AI completion and MCP](#ai-completion-and-mcp)
- [Troubleshooting](#troubleshooting)

## Connect

1. Open the connection form with `Ctrl+W c` and choose the **Redis** or **Valkey** type.
2. Write a name and the host and port of the server, such as `127.0.0.1:6379`.
3. Connect. The first connection shows the confirmation of the destination: SQLN
   sends no password and runs no command until you confirm it. See
   [Security](SECURITY.md).
4. The explorer shows the keys of the database. Open a console with `Ctrl+W e`.

![Redis explorer with the keys of the database](images/redis-explorer.png)

## Configure the connection

The form takes a name, the host, the port, and the password of the server when it
requires one. The **Databases** field limits the database indexes the explorer and
the consoles show; the current index always appears. Valkey uses the same form.

A connection with a password keeps it in the vault of the system. See
[Security](SECURITY.md#credential-reference).

## Connection texts and options

A target of the command line takes the options of the connection form, such as
`--read-only` or `--pool 2`. See [options of a target](CLI.md#options-of-a-target).
A read-only connection refuses every command that the server does not mark as a
read, and the agent refuses its writes too.

## Explore the keys

The explorer lists the keys of the current database with their type. Select a key
to see its value: the fields and values of a hash, the members of a set, the
elements of a list, or the members and scores of a sorted set. The grid of a value
has no filter fields: Redis has no tables to filter.

## Read the value of a key

Commands read keys directly. `HGETALL`, `SMEMBERS`, `LRANGE`, and `ZRANGE` read in
parts, so a large reply stops at the limit of the grid instead of filling the
memory:

```text
HGETALL user:1
LRANGE team:members 0 9
ZRANGE scores 0 -1 WITHSCORES
```

![Redis console with the fields and values of the `user:1` hash](images/redis-grid.png)

## Run commands

Each Redis command occupies one line and starts with its command name, such as
`GET`, `HSET`, or `EXPIRE`. Arguments with a space go inside double quotes. The
completion offers the command names and the keys of the database.

The console refuses `AUTH`, `HELLO`, and `RESET`: SQLN handles the protocol itself.
`CLIENT` with `REPLY` also fails, because the session waits for each answer and a
command without an answer has no end.

## Watch the server live

`MONITOR`, `SYNC`, `PSYNC`, `SUBSCRIBE`, `PSUBSCRIBE`, and `SSUBSCRIBE` do not end.
Their result grows live until you press **Stop**:

```text
MONITOR
PSUBSCRIBE news:*
```

![Redis console with `MONITOR` showing the commands of the server as they arrive](images/redis-live.png)

The replication commands show the answer of the server, the size of the RDB file,
and then each command of the stream, as a replica receives them.

## Limits

Redis connections have no transactions, no manual transaction controls, no grid
editing, and no query parameters. The grid of a value is read-only: SQLN does not
write the grid of a Redis database.

## AI completion and MCP

AI completion does not support the Redis consoles. The local completion offers the
command names and the keys. The agent reads a Redis database with its read-only
runs and explains the errors of a command.

## Troubleshooting

- **`WRONGTYPE`**: the command reads a key of another type. Check the type in the
  explorer and use the command of that type.
- **The explorer shows no keys**: the explorer and the completion show the
  database indexes of the **Databases** field of the connection form. Check that
  field and the index of the server.
- **A command hangs**: a command without an answer keeps the session waiting.
  Press **Stop** and check the command in the server log.