# Credentials and connection security

This guide describes how SQLN keeps passwords, how it uses TLS, and how it reaches a database behind another host.
For each field of the connection form, see [Connections](CONNECTIONS.md).

## Contents

- [Password storage](#password-storage)
- [Trust confirmation](#trust-confirmation)
- [DuckDB data URLs](#duckdb-data-urls)
- [TLS](#tls)
- [Command before a connection](#command-before-a-connection)
- [Password command](#password-command)
- [Hidden columns](#hidden-columns)
- [Local data and diagnostics](#local-data-and-diagnostics)

## Password storage

Passwords stay in the session by default. Saving requires an explicit choice.

- **macOS:** system Keychain.
- **Linux:** Secret Service, such as GNOME Keyring, in the user session.
- **No supported vault:** SQLN can offer a global plain-text fallback after explicit confirmation.

A vault error does not silently enable plain-text storage. SQLN offers retry, session use, or cancellation.
A Prometheus or Loki bearer token stays in the vault like a password. The value of an `Authorization` header stays in the vault too. Neither value goes into `config.json`.
A real Linux desktop unlock dialog still needs manual validation; container tests do not cover that dialog.

Imported destinations and new project paths require trust confirmation before stored-credential access.
Use `p` in the explorer to remove a saved password. Removing a connection asks about password deletion separately.

## Trust confirmation

The first connection to a destination that SQLN does not know yet shows a confirmation before it reads a stored credential or opens the session. The dialog shows the name, the type, and the address of the destination, with **Cancel** and **Confirm**, and `Esc` cancels. Until you confirm, SQLN sends no password and runs no query. A new project path asks its own confirmation before it reads a stored credential.

![The trust confirmation of a new destination](images/trust-dialog.png)

## DuckDB data URLs

When you open a URL as a data file, SQLN asks before it downloads a missing DuckDB extension. DuckDB installs the extension in your user folder. DuckDB SQL in a console keeps its usual automatic installation behavior.

Save bucket secret keys in **System vault**, not in a URL. HTTP and HTTPS credentials in the URL remain in plain text in the saved **File** field. Treat that configuration as a secret.

The HTTP or HTTPS copy option writes the data to a temporary folder. **Stop** removes a partial copy. SQLN removes completed copies when you disconnect or close the connection. The next session uses the original URL.

## TLS

Without a TLS choice, SQLN uses the automatic mode:

- A remote address uses TLS with certificate and hostname verification. When the server answers that it has no TLS, SQLN asks before it connects without TLS; the acceptance lasts until the disconnect. In batch mode, `--execute --yes` accepts it, and without `--yes` the connection fails. After the acceptance, a notice in **Messages** (stderr in batch mode) records the connection without TLS.
- `localhost`, loopback IP addresses, and Unix sockets start without TLS. When the server refuses a connection without TLS, SQLN connects with verified TLS.
- A connection with a command before the connection, such as `ssh -L`, counts as a remote address, also when its host is `localhost`.
- A certificate or hostname error never causes a connection without TLS.
- Kafka, Databricks, ClickHouse, Trino, libSQL, Cassandra, and ScyllaDB do not retry: a remote address uses verified TLS, and a local address uses no TLS.

The automatic mode applies when the connection text has no `sslmode` and no TLS files, when the form TLS field is **Automatic**, and when `config.json` has no `tls` object.
Use `sslmode=verify-full` to require verified TLS explicitly, including for a local endpoint:

```sh
sqln 'postgres://alice@db.example.com/app?sslmode=verify-full'
sqln 'mysql://alice@db.example.com/app?sslmode=verify-full&sslrootcert=/path/to/ca.crt'
sqln 'rediss://redis.example.com/0'
sqln 'valkeys://valkey.example.com/0'
```

The form also accepts CA files and client certificates.
URI parameters include `sslrootcert`, `sslcert`, and `sslkey`; a client certificate requires both certificate and key.
MySQL client keys can use PKCS#1, PKCS#8, or SEC1 format. PostgreSQL client keys use PKCS#8 in the test setup.

SQLN does not use an unverified TLS connection. Even `sslmode=require` and `verify-ca` use full verification, and they never fall back to no TLS.
`sslmode=prefer` and `allow` are refused, because they fall back after any TLS error; omit `sslmode` for the automatic mode.
An explicit `sslmode=disable` removes TLS; use it only when the connection environment permits unencrypted traffic.
`rediss`, `valkeys`, and `kafkas` always require verified TLS.
Kafka takes `sasl=plain`, `sasl=scram-sha-256`, or `sasl=scram-sha-512` (the default) for a user, and `registry=<url>` for the Schema Registry.
Kafka takes `group=<id>` for the consumer group id of the reads, such as a group with the prefix that the cluster permits. The form has the same **Consumer group** field. Without it, the reads use `sqln-read`. SQLN never joins the group and never commits. The **Max scan** field (`maxScan` in `config.json`) sets the `SCAN` that SQLN adds to a read without its own `SCAN`, from a console or an MCP agent. Empty uses **Kafka max scan** of Settings, 100000 by default.
Kafka takes `topics=<patterns>` to show only some topics in the catalog, such as `topics=orders.*,!*.dlq`. The form has the same **Topics** field. Reads of other topics still run.
A read with a filter or with selected columns examines its messages in batches, and one task for blocking work examines each batch. **Batch messages** and **Batch bytes** in Settings (global or project; 256 and 1048576 by default) bound a batch, `batchMessages` and `batchBytes` of a connection in `config.json` replace them for that connection, and `--batch-messages <n>` and `--batch-bytes <n>` (or `batch_messages=` and `batch_bytes=` in the connection text) replace them on the command line. One message or one byte is the least. The connection form has no field for them. A larger batch pays the handoff of the task fewer times; a smaller one holds fewer messages in memory at once. A change reaches the connections that open after it. Stop still answers within one message.
Without a CA file, Kafka and MongoDB verify with the system roots only.
MongoDB reads the client certificate and its key from one PEM file: give that file as the certificate and as the key.

## Command before a connection

The **Run before connecting** field of a network connection holds one command. SQLN runs it before the first session, to reach a database behind a bastion host or a cluster:

```sh
ssh -N -o BatchMode=yes -o ExitOnForwardFailure=yes -L $SQLN_LOCAL_PORT:$SQLN_HOST:$SQLN_PORT user@bastion.example.com
kubectl port-forward service/postgres $SQLN_LOCAL_PORT:5432
```

SQLN chooses a free local port and runs the command with `sh -c`. The command gets these variables:

| Variable | Value |
|---|---|
| `SQLN_LOCAL_PORT` | The free port on `127.0.0.1` that the command must open |
| `SQLN_HOST` | The host of the connection |
| `SQLN_PORT` | The port of the connection |

Keep the host and the port of the real database in the connection. Only the TCP traffic goes to `127.0.0.1`. TLS checks the certificate for the real host name, and the password belongs to that host.

- The command must use `SQLN_LOCAL_PORT` and stay in the foreground. Do not use `ssh -f`.
- The command has no terminal, so it cannot ask for a password. Use an SSH key or an agent.
- SQLN waits until the local port accepts a connection, inside the connect limit.
- SQLN shows the command and asks for confirmation before its first run, and again when its text or the project folder changes. In batch mode, `--yes` does not give this confirmation.
- One command serves all sessions of a connection. It stops on **Disconnect**, on a change of the connection, and at the end of SQLN. A command that ended starts again at the next session.
- PostgreSQL, MySQL, Redis, Valkey, ClickHouse, Trino, libSQL, Elasticsearch, OpenSearch, and Databricks accept the command. Kafka, MongoDB, Cassandra, ScyllaDB, and sockets do not. An HTTP source needs a host name, not an IP address.

In `config.json`, the command is the `preConnect` field of the connection. An older SQLN refuses a configuration with this field.

## Password command

A PostgreSQL or MySQL connection can take its password from a command, as in Amazon RDS IAM, Cloud SQL IAM, or Azure AD. The command writes a short token to its standard output, and SQLN uses the token as the password.

```text
aws rds generate-db-auth-token --hostname $SQLN_HOST --port $SQLN_PORT --username $SQLN_USER --region us-east-1
az account get-access-token --resource-type oss-rdbms --query accessToken -o tsv
```

- The command runs through `sh -c` at each new session of the pool, so a new session has a fresh token. A session that is open stays valid after its token expires.
- The command reads `SQLN_HOST`, `SQLN_PORT`, `SQLN_USER`, and `SQLN_DATABASE`. It has no terminal and no standard input, so it cannot ask a question.
- The output is the token without the spaces around it. SQLN refuses an empty output, an output of more than one line, and an output of more than 16 KiB. The command has 60 seconds, and the connect limit of the connection also applies.
- With a password command, the form hides the Password field and the Credential choice, and SQLN keeps no password for the connection. The system vault and `--password-file` are not used. A token that the server refuses gives an error with the cause, and no password question.
- SQLN shows the command and asks for confirmation before its first run, and again when its text or the project folder changes. In batch mode, `--yes` does not give this confirmation.
- The token and the messages of the command never go to the logs or to the audit log. An error shows the exit status and the first line of its standard error, without control characters.
- A connection cannot have a password command and a command before the connection: the tunnel stays open for all sessions, and the token changes at each session.
- Use TLS with verification. Amazon RDS needs it for IAM tokens; set **CA file** to the bundle of the region.

In `config.json`, the command is the `passwordCommand` field of the connection. An older SQLN refuses a configuration with this field.

## Hidden columns

**Hide columns** in a connection replaces the values of the named result columns with `********` before the grid, the copy, the export, the batch, and the agent read the row. It is a display rule, not a permission: the statement still reads the real values, and a view, or a function of the server, can still show them. A column that the statement renames (`SELECT email AS contact`) or computes (`SELECT upper(email)`) from a hidden column is hidden too, because SQLN reads the select lists of the text, including subqueries and `WITH`. A connection with hidden columns refuses `COPY ... TO STDOUT`, because its one `data` column cannot apply the names of the hidden columns; `COPY ... FROM STDIN` stays allowed. This is best effort. Use database permissions to protect data. A table with a hidden column cannot be edited in the grid. The summary of a result shows `N columns hidden`, and saving a connection warns about a pattern that matches no loaded column.

## Local data and diagnostics

Query history is on by default. SQLN filters recognized secret-bearing statements, but SQL literals can still contain sensitive data.
Disable **Query history** when needed. This does not remove old history or saved console text.

## Audit log of production connections

**Audit log** is off by default. When it is on, each statement that SQLN sends to a connection marked as production adds one JSON line to the global `audit.jsonl`: the time, the connection name, the source (`interface`, `agent`, `batch`, `watch`, `edit`, or `import`), the SQL, the status (`ok`, `error`, or `cancelled`), the rows when known, and the time in milliseconds. It keeps no result value, no database error text, and no bound parameter.

- The SQL is kept as typed. The history filters recognized secrets, but an audit that hides statements proves nothing, so a literal with a secret reaches the file. The file has the permissions of the other private files. Keep it out of backups and shares that the connection does not allow.
- A statement over 64 KiB keeps its first 64 KiB, and its line has `"truncated": true`.
- A file of 8 MiB or more moves to `audit.jsonl.1`, and each older file moves up one number. Ten rotated files stay, and the next rotation removes the oldest. Copy the files first if you must keep them.
- The navigator reads, the plans, the lock reads of the data edit, and internal catalog reads (DDL, diagrams, schema compare, and import columns) are not user statements and stay out. A statement that a protection refuses before it runs leaves no line.
- A failed write shows one warning and never stops a statement. `sqln --execute` on a saved production connection records too; its other rules still hold.

A save of the project settings refuses a `.sqln/config.json` that links to a file outside the project, so a cloned repository cannot make SQLN change another file. Replace the link with a file. A save writes a new temporary file with a unique name, so it never follows a link that another program left, and it keeps the permissions of the file that it replaces.

`--log` records event kinds without SQL, result values, or passwords.
Before sharing any diagnostic file, inspect it for private paths and connection details.
