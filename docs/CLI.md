# Command line

This guide describes the `sqln` command: its options, the connection texts, and the commands that need no terminal interface.
For a first session, see [Getting started](GETTING_STARTED.md).

## Contents

- [Commands and options](#commands-and-options)
- [Connection texts](#connection-texts)
- [Options of a target](#options-of-a-target)
- [Saved connections and shell completions](#saved-connections-and-shell-completions)
- [Schema without the terminal interface](#schema-without-the-terminal-interface)
- [Execution without the terminal interface](#execution-without-the-terminal-interface)
- [Watch a result](#watch-a-result)

## Commands and options

Run SQLN without arguments to open the interface. With a command, it prints the answer and ends:

```sh
sqln store.db --execute "SELECT status, count(*) AS n FROM orders GROUP BY status" --output csv
```

![Terminal with the command and its CSV result](images/cli-execute.png)

`sqln help <topic>` explains one command, such as `execute`, `describe`, or `connections`.

![Terminal with the help of the execute command](images/cli-help.png)


```text
sqln [options] [target]
sqln --demo
sqln <target> --execute <SQL> [--output csv|json|markdown|parquet]
sqln describe <target> [<object>] [options]
sqln watch <target> --execute <SQL> [--interval <s>] [--when <condition>]
           [--exec <command>] [--exit-on-match]
sqln connections list [--project <folder>] [--output json]
sqln connections test <name> [options]
sqln completions bash|zsh|fish
sqln mcp
sqln help [topic]
sqln version
```

`target` is one SQLite file path, one DuckDB target with the `duckdb:` scheme, one data file, or one connection URI. SQLN asks before creating a missing database file.
Supported URI schemes include `postgres`, `postgresql`, `mysql`, `mariadb`, `redis`, `rediss`, `valkey`, `valkeys`, `kafka`, `kafkas`, `databricks`, `clickhouse`, `trino`, `libsql`, `mongodb`, `mongodb+srv`, `elasticsearch`, `opensearch`, `cassandra`, `scylladb`, `prometheus`, and `loki`.

| Option | Purpose |
|---|---|
| `--project <folder>` | Select the project root |
| `--script <file>` | Open a `.sql` file as a console at the start; it needs a target or a saved connection |
| `--demo` | Open a SQLite shop database with a guide console. `demo.db` stays in the global folder and keeps your changes; the `demo` connection lasts for this session. It takes no target, `--connection`, `--script`, or `--execute` |
| `--execute <SQL>` | Run SQL without the terminal interface; `-` reads the script from standard input |
| `--output csv\|json\|markdown\|parquet` | Set the result format for `--execute` and `describe`; optional |
| `-c <name>`, `--connection <name>` | Open the interface on a saved connection, or select it for `--execute` or `describe` instead of a target |
| `--scope global\|project` | Select the scope when a saved connection name is ambiguous |
| `--schema <name>` | Read only this schema with `describe` |
| `--ddl` | Write the DDL of one object with `describe` |
| `--single-transaction` | Run the whole script in one transaction that rolls back on any failure |
| `--continue-on-error` | Keep running after a failed instruction and report every failure |
| `--yes` | Authorize protected execution, missing database creation, a DuckDB extension download or file copy, and a connection without TLS to a remote server that has no TLS (automatic TLS only). It does not authorize trust. |
| `--storage-key <id>` | Set the access key for a DuckDB bucket URL. |
| `--storage-key-file <file>` | Read the secret key from a file. |
| `--storage-region <name>` | Set the region for S3 or Google Cloud Storage. |
| `--storage-endpoint <url>` | Set the storage endpoint. |
| `--password-file <file>` | Read the password of a command without the interface from a UTF-8 file |
| `--interval <seconds>` | Wait this long between the runs of `watch`; 10 by default, 1 at least |
| `--when <condition>` | Set the condition of `watch`: `rows>0` (default), `rows=0`, `changed`, or `<column> <op> <number>` |
| `--exec <command>` | Run this command through the shell when the condition of `watch` goes from false to true |
| `--exit-on-match` | End `watch` with exit code 0 at the first match |
| `--log <file>` | Write the event log |
| `-h`, `--help` | Show command-line help; after a command, show its topic |
| `-V`, `--version` | Show the version |
| `--dialect <name>` | Set `postgres`, `mysql`, `sqlite`, `duckdb`, `redis`, `kafka`, `databricks`, `clickhouse`, `trino`, `mongodb`, `elasticsearch`, `cassandra`, `prometheus`, or `loki` for an unconnected console; development option |

`sqln help` prints the command-line help, and `sqln <command> --help` prints the topic of a command.
`sqln help [topic]` prints the topic `describe`, `execute`, `watch`, `connections`, `completions`, or `mcp`.
`sqln help kafka`, `sqln help mongodb`, `sqln help elasticsearch`, `sqln help cassandra`, `sqln help prometheus`, and `sqln help loki` print the syntax guide of that query language, so a script or an agent can read it.
An invalid command line prints the reason and the line `Run sqln --help for the usage.`
A start of the interface without a terminal fails and names the commands that need none.

## Connection texts

See the examples in [Open a database](../README.md#open-a-database). The rules of each database follow.

For PostgreSQL and MySQL, SQLN asks for a password when the URI omits it in an interactive terminal.
For password-protected Redis, Valkey, or Kafka with SASL, use the connection form to enter the password without shell-history exposure.
For Databricks, type a personal access token in the **Token** field of the form. The path of the connection text is the start catalog, and `warehouse=<id>` is the SQL warehouse.
ClickHouse uses its HTTP interface. The default port is 8123; ClickHouse Cloud uses 8443, so write the port in the connection text. The path is the start database.
For Turso, type the database token in the **Token** field of the form. A connection text has no database path, because each libSQL database has its own URL. A local `sqld` runs without a token, for example `libsql://127.0.0.1:8080`.
MongoDB uses port 27017. The path is the start database of the consoles, `test` without a path, and also the authentication database without `authSource`. Write one host: for a replica set, add `replicaSet=<name>`, or use `mongodb+srv://`, which uses TLS unless the text has `tls=false`. The connection text also accepts `authSource`, `authMechanism`, `readPreference`, `retryWrites`, `retryReads`, `w`, `appName`, `directConnection`, and `tls=true|false`. The **SRV record** field of the form is the `+srv` form.
Elasticsearch and OpenSearch use port 9200, with `elasticsearch://` or `opensearch://`. A user is optional. `auth=apikey` reads the password as an API key, and `cloud_id=<id>` gives the host of an Elastic Cloud deployment, always with TLS.
Prometheus uses port 9090, with `prometheus://`. A user is optional. `auth=bearer` sends the password as a bearer token, `auth=header` sends it as the full `Authorization` value, and `header=<Name>: <value>` adds one more header. Prometheus has no database, no transactions, and no parameters.

Grafana Loki uses `loki://` and port 3100. It uses the same HTTP authentication options as Prometheus.
Loki has no database, no transactions, and no parameters. `TAIL` needs an interactive console.
Cassandra and ScyllaDB use port 9042, with `cassandra://` or `scylladb://`. A user is optional. The path is the keyspace of the consoles, and it keeps the case that you write. SQLN uses each node of the cluster.

Open a data URL with `sqln 'duckdb:https://example.com/sales.parquet'`. The `duckdb:` prefix is required. See [Data URLs](CONNECTIONS.md#data-urls) for the supported schemes and formats.

In batch mode, SQLN asks before it downloads a missing extension. For HTTP and HTTPS, it asks before it copies the file if the download fails. Use `--yes` with `--execute`, `describe`, or `watch` to authorize both. If the server reports a size, SQLN stops the copy above that size or 1 GiB, whichever is larger. For a bucket, give the access key with `--storage-key`. S3 and Google Cloud Storage also accept the access key before `@` in the URL. SQLN reads the secret from `--storage-key-file`, `--password-file`, `SQLN_PASSWORD`, a saved credential, or the terminal, in that order. An access key or endpoint override does not reuse a saved secret.

## Options of a target

A command-line connection lasts for the session only.

A command-line target also takes the options of the connection form, as flags or as URI parameters:

```sh
sqln app.db --read-only --busy-timeout 10 --foreign-keys on
sqln 'postgres://alice@db.example.com/app' --production --pool 2 --sql-timeout 0
sqln 'mysql://alice@db.example.com/app?read_only=true&connect_timeout=5'
sqln 'kafkas://kafka.example.com:9093?registry=https://registry.example.com' --registry-user reader --max-scan 5000
```

| Flag | URI parameter | Applies to |
|---|---|---|
| `--read-only` | `read_only=true` | All, except Kafka |
| `--production` | `production=true` | All |
| `--pool <n>` | `pool=<n>` | All |
| `--connect-timeout <s>` | `connect_timeout=<s>` | Network connections |
| `--sql-timeout <s>` (0 removes the limit) | `sql_timeout=<s>` | All |
| `--idle-timeout <s>` (0 keeps sessions open) | `idle_timeout=<s>` | All |
| `--foreign-keys on\|off` | — | SQLite |
| `--busy-timeout <s>` | — | SQLite |
| `--registry-user <user>` | `registry_user=<user>` | Kafka with `registry=` |
| `--max-scan <n>` | `max_scan=<n>` | Kafka, not with `--execute` or `describe` |
| `--batch-messages <n>` | `batch_messages=<n>` | Kafka, not with `describe` |
| `--batch-bytes <n>` | `batch_bytes=<n>` | Kafka, not with `describe` |

Set each option in the URI or in its flag, not in both. The options need a target: a saved connection keeps the options of its form.
The exception is `--read-only`: `sqln --connection production --read-only` keeps that connection read-only for this start, and saves nothing. The form shows the saved value.
With `--registry-user`, SQLN asks for the Schema Registry password on the terminal.
The URI field of the connection form refuses these parameters; use the form fields there.
To save a connection, start `sqln` and add it through the explorer.

## Saved connections and shell completions

`-c` opens the interface on a saved connection. Do not combine it with a target. With `--script`, the file opens on that connection.

`sqln connections list` writes one line for each saved connection: the name, the scope, and the kind, with a tab between them. It writes no address and no password.
`--output json` writes one array with `name`, `scope`, `kind`, `readOnly`, and `production`.
It reads the global scope and the project of the current folder. `--project <folder>` selects the project of another folder, as in the other commands.
The shell completions call it from the current folder, so they list the project of that folder.
A file with the name of a command, such as `connections`, `describe`, `help`, or `version`, needs a path, such as `./describe`.

`sqln connections test <name>` opens one session of a saved connection inside its connect limit, and closes it. It runs no SQL and creates no database.
It uses the password and the trust rules of `--execute`. In a terminal, it asks for the trust of a new destination, project, or command, so run it one time before a script or CI uses the connection.
It takes `--scope`, `--project`, `--password-file`, and `--log`.

Install the completions of your shell. They complete the commands, the options, the help topics, and the names of the saved connections.

```bash
# bash: add to ~/.bashrc
eval "$(sqln completions bash)"
```

```zsh
# zsh: add to ~/.zshrc, after compinit
source <(sqln completions zsh)
```

```fish
# fish
sqln completions fish > ~/.config/fish/completions/sqln.fish
```

## Schema without the terminal interface

```bash
sqln describe app.db
sqln describe app.db users --output json
sqln describe -c shop --schema public
sqln describe -c shop users --ddl
```

![Terminal with the columns, indexes, and foreign keys of a table](images/cli-describe.png)


`sqln describe` without an object writes one row for each relation and object, with the columns `schema`, `name`, `kind`, and `detail`.
A saved connection with visible schemas gives those schemas and the current schema. `--schema` reads one schema.

With an object, `describe` writes the sections of the structure view, one result set for each section: columns, indexes, foreign keys, and statistics.
A source without a section leaves it out, and standard error names each section. A Kafka topic gives its field paths and types, and a consumer group has the kind `group`. Redis and MongoDB have no structure of an object.
`--ddl` writes the DDL of a table, a view, or another object, such as each overload of a function. PostgreSQL, MySQL, SQLite, and libSQL give it.

The default output is TSV with a header. `--output csv|json|markdown|parquet` selects another format. Markdown writes one table per result set, and Parquet accepts one result set.
`describe` opens a read-only session and creates no database. It uses the password and the trust rules of `--execute`, and it takes the same exit statuses.
Of the connection options, `describe` takes `--read-only`, `--connect-timeout`, `--sql-timeout`, and `--registry-user`; it refuses the others, because they change nothing in a read. `describe` also takes `--yes`, which authorizes only a DuckDB extension download or file copy and a connection without TLS to a remote server without TLS.

## Execution without the terminal interface

```bash
sqln app.db --execute "SELECT * FROM users" --output csv > users.csv
sqln --connection production --execute "SELECT count(*) FROM users" --output json
sqln --connection production --read-only --execute "SELECT * FROM users" --output csv
sqln --connection staging --execute "DELETE FROM logs" --output json --yes
SQLN_PASSWORD="$DB_PASSWORD" sqln --connection app --execute "SELECT 1" --output json
sqln --connection app --password-file /run/secrets/db-password --execute "SELECT 1" --output csv
sqln app.db --execute - --output csv < migration.sql
sqln app.db --execute - --single-transaction --continue-on-error < migration.sql
```

`--execute` runs one instruction or a script of several instructions, in order, on one session.
It accepts a final semicolon, comments, and the `DELIMITER` rule. Use `-` to read the SQL from standard input,
up to 10 MiB; an empty input is an invalid argument. Do not combine `--execute` with `--script` or `--dialect`.
Supply exactly one target or `--connection`. Names ignore case. Use `--scope global` or `--scope project` for an ambiguous name.
A saved connection takes one connection option, `--read-only`, for this command. It saves nothing. Kafka refuses it.
Relative paths of saved connections keep their configured base folder.

Standard output contains only the chosen format, and it stays empty without `--output`. CSV has a header, a comma delimiter, UTF-8, and no BOM. XLSX is not a `--output` format: use the export dialog.
JSON is one array of objects per result set, one set per line, and uses the existing export rules for numbers, binary values, and repeated names.
Several result sets are written in order: CSV repeats the header for each set.
An empty result writes the CSV header or `[]`. A command without columns leaves standard output empty and reports affected rows on standard error.
Without `--output`, every result set reports its row count on standard error.
Database notices and failures also go to standard error. Export dialog preferences do not change these formats.
CSV preserves control bytes and formula-like text. Redirect output to a file or pipe when values are untrusted.

Execution streams all rows, without the grid cap or an added `LIMIT`. The connection SQL timeout still applies.
On Unix, the statement deadline stays active through the final output flush, including blocked output after the query returns.
Notices and affected-row messages on standard error also stop after cancellation or timeout.
The default stops the script at the first failed instruction. `--continue-on-error` runs the rest and reports every failure with its number.
`--single-transaction` opens one transaction, commits when every instruction succeeds, and rolls back on any failure or signal; Redis, Kafka, MongoDB, Elasticsearch, Cassandra, Prometheus, and Loki refuse the flag.
SQLN finishes and flushes result output before the final `COMMIT`; a failure during that flush triggers rollback.
Output can reach the consumer before `COMMIT`, even when `COMMIT` later fails. A successful flush does not guarantee consumer storage.
A script that ends its own transaction makes the final `COMMIT` fail. On PostgreSQL, a failure inside the transaction can make later instructions fail with the server message.
An instruction outside `--single-transaction` that leaves a transaction open fails and SQLN rolls it back.

Without `--yes`, protected execution, database creation, extension downloads, and file copies need a terminal confirmation. The default answer is No.
The question uses the controlling terminal, so redirected input and output stay separate.
Without a terminal, SQLN refuses the operation and reports the required authorization.
`--yes` does not remove read-only protection or certificate checks; it only accepts a remote server that answers that it has no TLS when the connection has no TLS choice. Trust for a saved network connection remains a separate terminal confirmation.
For CI, first confirm the saved destination and project interactively on that machine.

Password priority is `--password-file`, then `SQLN_PASSWORD`, then the saved credential or URI password, then a hidden terminal question.
The file is UTF-8. SQLN removes one final LF or CRLF and preserves other whitespace.
A file read failure does not fall back to another source. SQLN does not save passwords from these sources.
Without a credential or terminal, password-free authentication remains available. A missing referenced credential fails with instructions.
A URI password remains visible in shell history and process arguments. SQL text in `--execute` can also appear there.

SIGINT and SIGTERM request cancellation. A broken pipe or output failure also stops execution.
An error can leave partial or invalid output. Database changes can already be committed when output fails or cancellation arrives.
A full or broken standard error stream can prevent the final error message from appearing. The exit status still reports failure.
Always check the exit status: `0` means success, `1` means an operational failure or refusal, and `2` means invalid arguments.
SQLN does not restore tabs, start MCP, or write workspace, console, history, or export-preference files in this mode. The only file that a run can add is `audit.jsonl`, when **Audit log** is on and the saved connection is marked as production. See [Security](SECURITY.md#audit-log-of-production-connections).

The terminal interface does not read SQL scripts from standard input.
`sqln mcp` uses standard input and output only for MCP. It does not accept raw SQL.
A positional `.sql` path is not a script-opening argument; a positional file target is a SQLite database, except a data file. Use `--script` to open a `.sql` file as a console.

## Watch a result

```bash
sqln watch -c shop --execute "SELECT count(*) AS n FROM jobs WHERE state = 'failed'" --when "n > 0" --exec 'notify-send "failed jobs: $SQLN_WATCH_VALUE"'
sqln watch app.db --execute "SELECT max(id) FROM events" --when changed --interval 2
sqln watch -c shop --execute "SELECT 1 FROM orders WHERE status = 'paid'" --exit-on-match
```

`sqln watch` keeps one read-only session open and runs one statement every `--interval` seconds (10 by default). The text of `--execute` holds one statement that reads; a script or a statement that changes state is an invalid argument (exit code 2). `-` reads the statement from standard input.
Each run writes one line to standard output: the time in UTC, the number of rows, and `match` or `no match`, separated by tabs. SQLN stores no row; it keeps the row count, the first row, and a hash of the rows.

| `--when` | Matches when |
|---|---|
| `rows>0` (default) | The result has at least one row |
| `rows=0` | The result has no row |
| `changed` | The rows differ from the previous run. The first run never matches |
| `<column> <op> <number>` | The first row has a number in `<column>` that meets `<op>`: `>`, `>=`, `<`, `<=`, `=`, or `!=`. NULL, no row, and a missing column or a text value do not match; the last two count as a failure |

`--exec` runs when the condition goes from false to true, not at each run that matches. The command goes through `sh -c` (`cmd /C` on Windows), with no standard input and with its standard output sent to standard error so it does not mix with the watch lines. The values reach it by the environment, never inside the text of the command: `SQLN_WATCH_CONNECTION`, `SQLN_WATCH_ROWS`, and `SQLN_WATCH_VALUE` (the first value of the first row). A command that fails is reported and does not stop the watch. `--exit-on-match` ends the command with exit code 0 at the first match, after `--exec`.
A run that fails prints its reason on standard error. Three failures in a row end the command with exit code 1. SIGINT and SIGTERM end it, along with any running `--exec` command, with exit code 0. The audit log of a production connection records each run with the source `watch`.
`watch` takes the connection options that `describe` takes, the password and trust rules of `--execute`, and refuses `--script`, `--dialect`, `--output`, `--single-transaction`, and `--continue-on-error`. `--yes` authorizes only a DuckDB extension download or file copy and a connection without TLS to a remote server without TLS.
