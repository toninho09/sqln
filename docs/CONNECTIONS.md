# Connections

A connection holds the address of a database and the rules of its sessions.
You can open a database from the command line, or save it with the connection form.
For the command line, see [Command line](CLI.md#connection-texts).

## Add, change, and remove a connection

| You want to | Do this in the explorer |
|---|---|
| Add a connection | Press `a`. |
| Change a connection | Move to it and press `e`. |
| Remove a connection | Move to it and press `Delete` (`x` in Vim mode). SQLN asks first. |
| Remove a saved password | Press `p`. SQLN asks first. |
| Disconnect | Press `D`. |
| Move a connection into a folder | Press `m`. |
| Reorder connections or folders | Press `Alt+Up` or `Alt+Down`. |

Removing a connection keeps its scripts on disk. Find them in **Scripts without a connection**.

![Menu of the commands of the explorer on a connection](images/explorer-commands.png)

## The connection form

The sections are on the left. The fields of the section are on the right.

| Key | Effect |
|---|---|
| `Tab`, `Shift+Tab` | Next or previous field. The section list is one stop. |
| `Up`, `Down` | Change section from the list. Change field elsewhere. |
| `Left`, `Right` | Change a `< choice >`. |
| `Space` | Toggle a `[ ]` box. |
| `Ctrl+O` | Open the file browser or the schema list, on a field with `...`. |
| `Esc` | Cancel. |

The buttons are **Test connection**, **Save**, and **Cancel**.
**Test connection** opens one session and runs no SQL. A failure shows a `Hint:` line that names the field to change.

The form shows only the fields of the selected type.

A connected connection has a short form: **Name**, **Folder**, **Schemas**, **Theme**, **Icon**, and **Production**.
Select **Disconnect** to change the other fields.

## General

![General section of the connection form](images/connection-general.png)

| Field | Default | Rules |
|---|---|---|
| **Type** | PostgreSQL | PostgreSQL, MySQL, Databricks, ClickHouse, Trino, SQLite, libSQL/Turso, Redis/Valkey, MongoDB, Elasticsearch/OpenSearch, Cassandra/ScyllaDB, Prometheus, Grafana Loki, DuckDB, or Kafka. |
| **Name** | Empty | Required. Unique in its scope. Letter case does not make names different. |
| **Folder** | Empty | Optional. Groups connections in the explorer. No space at the start or end. No control characters. |
| **Scope** | Project, when a project is open | **Project** saves in `.sqln/config.json`. **Global** saves in your user folder. The field shows only for a new connection with a project. |
| **Entry** | Fields | **Fields** shows one field for each part. **URI** takes one connection text. SQLite and DuckDB have no choice. |

With **URI**, the form shows **URI** and **Credential** in place of the address, credential, and security fields.
The password comes only from the text. The URI must match the **Type**. Write `/`, `?`, and `@` of the password in percent form: `%2F`, `%3F`, and `%40`. Write an `@` of the database name as `%40` too.
Option parameters such as `read_only=true` are refused here. Use the form fields.

## Address

![Address section with host, port, and database](images/connection-address.png)

| Field | Applies to | Rules |
|---|---|---|
| **Host or socket** | Network types | Required. A text that starts with `/` is a Unix socket. Only PostgreSQL, MySQL, and Redis/Valkey accept a socket. |
| **Port** | Network types | Optional. A number. Empty uses the default port of the type. |
| **Database** | PostgreSQL, MySQL, Redis/Valkey, ClickHouse, Trino (**Catalog**), MongoDB | Optional. Redis needs a number. See the MongoDB rule below. |
| **Catalog** | Databricks | Optional. The start catalog. |
| **Keyspace** | Cassandra/ScyllaDB | Optional. 1 to 48 ASCII letters, digits, or `_`. The letter case stays. |
| **Warehouse** | Databricks | Required. The SQL warehouse id. Letters and digits only. |
| **Cloud ID** | Elasticsearch/OpenSearch | Optional. It gives the host and the port, so **Host** and **Port** hide. The connection always uses TLS. |
| **SRV record** | MongoDB | The `mongodb+srv` form. **Port** hides. |
| **File** | SQLite, DuckDB | Required. A relative path starts at the current folder, and SQLN saves the full path. `:memory:` opens a database in memory. |

Other rules:

- A MongoDB database name has 1 to 63 characters, without spaces and without `/ \ . " $ * < > : | ?`.
- A MongoDB connection has one host. For a replica set, add `replicaSet=<name>`, or use **SRV record**.
- Kafka, libSQL, Elasticsearch, Prometheus, and Loki have no **Database** field.
- If a SQLite file does not exist, **Save** asks before it creates the file.

### Default ports

| Type | Default port | Needs a user |
|---|---|---|
| PostgreSQL | 5432 | Yes |
| MySQL | 3306 | Yes |
| ClickHouse | 8123 (ClickHouse Cloud: write 8443) | Yes |
| Trino | 8080 | Yes |
| Redis/Valkey | 6379 | No |
| Kafka | 9092 | No |
| MongoDB | 27017 | No |
| Elasticsearch/OpenSearch | 9200 | No |
| Cassandra/ScyllaDB | 9042 | No |
| Prometheus | 9090 | No |
| Grafana Loki | 3100 | No |
| Databricks | 443 | No. It uses a token. |
| libSQL/Turso | 443 | No. It uses a token. |

## Data URLs

Select **DuckDB** and enter the URL in **File**. The supported formats are CSV, TSV, JSON, JSONL, NDJSON, and Parquet. The text formats also accept `.gz` or `.zst`. Parquet does not accept outer compression.

| Scheme | Extension | Credentials |
|---|---|---|
| `http`, `https` | `httpfs` | Optional `user:password@` in the URL. SQLN saves the full URL in `file`. |
| `s3`, `gs` | `httpfs` | Access key, Secret key, Region, and Endpoint. |
| `azure`, `abfs`, `abfss` | `azure` | Access key is the account name. Secret key is the account key. Endpoint is optional. |
| `hf` | `httpfs` | Public datasets only. |

A bucket URL can read many files as one table: `s3://bucket/events/**/*.parquet` or `gs://bucket/logs/*.csv.gz`. `*` matches inside a folder name and `**` matches every folder below. SQLN reads the files that match with the same columns by name, and a column that a file lacks is `NULL`. The view and the connection take the name of the folder before the first `*`, or the bucket name. `?` and `[` are refused, and `http`, `https`, and `hf` take no pattern.

For a public bucket, leave the storage fields empty. To set storage fields, enter an access key. For bucket credentials, select **System vault** to keep the secret key after the session. The `storage` object holds `accessKey`, `region`, and `endpoint`. The connection's `credential` field selects how to store the secret key. SQLN does not write the secret key to `storage`.

SQLN asks to download the extension only if it is missing. For HTTP and HTTPS, **Copy the file** uses a temporary copy instead. In the explorer, **Stop** cancels the copy of the selected connection. In a console, **Stop** cancels the copy of that connection when the console is idle. Disconnect to remove the copy and return to the URL. SQLN asks again when the size is unknown or above 1 GiB. If you confirm a copy of unknown size, SQLN copies until the server finishes or you stop it.

## Credentials

![Credentials section with user, password, and credential choice](images/connection-credentials.png)

| Field | Applies to | Rules |
|---|---|---|
| **Sign in with** | Elasticsearch/OpenSearch | **User and password** (default) or **API key**. With an API key, **User** hides. |
| **Sign in with** | Prometheus and Loki | **User and password** (default), **Bearer token**, or **Authorization header**. With a token or a header value, **User** hides, and **Password** holds the secret. The separate **Header** field accepts an optional `Name: value` in all three modes. |
| **User** | All types except Databricks and libSQL | Required for PostgreSQL, MySQL, ClickHouse, and Trino. |
| **Password** | Network types | Named **Token** for Databricks and libSQL, and **API key** with that sign-in. |
| **SASL** | Kafka | `PLAIN`, `SCRAM-SHA-256`, or `SCRAM-SHA-512` (default). Applies with a user. |
| **Credential** | Network types | **Session only** (default) keeps the password in memory. **System vault** saves it in the Keychain or Secret Service. |

See [Password storage](SECURITY.md#password-storage).

## Security (TLS)

![Security section with the TLS choice and certificate files](images/connection-security.png)

| Field | Default | Rules |
|---|---|---|
| **TLS** | Automatic | **Automatic**, **Verify the certificate**, or **Off**. |
| **CA file** | Empty | Needs **Verify the certificate**. |
| **Client certificate** | Empty | Needs **Verify the certificate** and a **Client key**. |
| **Client key** | Empty | Needs **Verify the certificate** and a **Client certificate**. |

**Automatic** uses verified TLS for a remote address, and plain text for a local address. The full rules are in [TLS](SECURITY.md#tls).
MongoDB reads the certificate and the key from one PEM file. Give that file in both fields.

## Schema Registry (Kafka only)

| Field | Rules |
|---|---|
| **Registry URL** | Optional. Starts with `http://` or `https://`. |
| **Registry user** | Optional. Needs a URL. |
| **Registry password** | Used only with a user. |

## Options

![Options section of a PostgreSQL connection](images/connection-options.png)

| Field | Default | Applies to | Rules |
|---|---|---|---|
| **Schemas** (**Databases**, **Keyspaces**) | Empty | PostgreSQL, MySQL, Redis, Databricks, ClickHouse, DuckDB, MongoDB, Cassandra | Names with commas. Limits the explorer, selectors, comparison, and completion. Empty shows all. The current schema always shows. `Ctrl+O` lists the server names. Redis needs numbers. |
| **Consumer group** | Empty (`sqln-read`) | Kafka | No spaces or control characters. SQLN never joins the group and never commits. |
| **Topics** | Empty (all) | Kafka | Patterns with commas, such as `orders.*, !*.dlq`. `*` matches any text. `!` removes topics. |
| **Max scan** | Empty (Settings value, 100000) | Kafka | A number of 1 or more. The `SCAN` added to a read without one. |
| **foreign_keys** | Default | SQLite | **Default**, **On**, or **Off**. |
| **Lock limit (seconds)** | 5 | SQLite | How long a statement waits for a file lock. |
| **Pool limit** | 5 | All | 1 or more sessions. A database in memory uses 1. |
| **Read only** | Off | All except Kafka | SQLN refuses writes. Use database permissions for real protection. |
| **Production** | Off | All | Marks the connection. A run that can change data asks first. |
| **Hide columns** | Empty | All | Names of result columns, with commas and `*`, such as `email, card_*`. Their values show as `********` in the grid, the copy, the export, and the agent. `NULL` stays. A table with a hidden column cannot be edited in the grid. It also hides a column that the statement renames or computes from a hidden column, such as `email AS contact` or `upper(email)`, by reading the select lists of the SQL. A connection with hidden columns refuses `COPY ... TO STDOUT`, because its one `data` column cannot apply the names of the hidden columns. This is best effort, and a view still shows the value: use database permissions for real protection. The summary of a result shows `N columns hidden`, and saving the connection warns when a pattern matches no loaded column. |
| **Startup SQL** | Empty | PostgreSQL, MySQL, SQLite, DuckDB | Statements separated by `;`, such as `SET search_path = app; SET TIME ZONE 'UTC'`. Each session that the pool hands out runs them first: a new session, and one that returns from the idle list, because the cleanup after a run removes its settings. They run before the read-only mode and the schema of the console, which therefore win. A pinned session runs them once. A failure names the statement (`Startup statement 2 failed: …`) and closes the session. A read-only or production connection accepts only `SET`, `RESET`, and `USE` of the session (not `SET GLOBAL`, `SET PERSIST`, or `SET PASSWORD`), because the startup runs before the session turns read-only. The statements show in Messages. Press `Ctrl+O` in the field to edit it on several lines; `Ctrl+S` keeps the text and `Esc` leaves the field as it was. Changing the field opens a new pool. |
| **Connect limit (seconds)** | 30 | Network types | 1 or more. |
| **Password command** | Empty | PostgreSQL, MySQL | A command whose output is the password of each new session, such as a token of Amazon RDS IAM. See [Password command](SECURITY.md#password-command). |
| **Run before connecting** | Empty | PostgreSQL, MySQL, Redis, ClickHouse, Trino, libSQL, Elasticsearch, Databricks | See below. |
| **Statement (s, 0 = none)** | 30 | All | Time limit of one statement. `0` removes the limit. |
| **Idle limit (s, 0 = none)** | 300 | All | An idle pooled session closes after this time. `0` keeps it open. A database in memory never closes. |
| **Theme** | Default | All | Colors the tabs of this connection. |
| **Icon** | Default | All | `warning`, `skull`, `radiation`, `flag`, `crown`, `flask`, `star`, `diamond`, `tools`, `gear`, `home`, `heart`, `snowflake`, or `check`. |

### Run before connecting

The command opens a local port, for example with `ssh` or `kubectl`.

- It is one line, and it uses `SQLN_LOCAL_PORT`.
- It needs a host name. It does not work with a socket.
- Databricks, ClickHouse, Trino, libSQL, and Elasticsearch need a host name, not an IP address.
- SQLN asks you to trust the command before the first run.

See the full rules and examples in [Command before a connection](SECURITY.md#command-before-a-connection).

## Folders

Give the same **Folder** name to several connections of one scope. The explorer shows them under that folder.
Use `m` to move a connection, and `Alt+Up` or `Alt+Down` to change the order.

## Form messages

| Message | What to do |
|---|---|
| The connection needs a name. | Fill **Name**. |
| Another connection has this name. | Choose another name in the same scope. |
| The connection needs a host. | Fill **Host or socket**, or **Cloud ID** for Elasticsearch. |
| The connection needs a user. | Fill **User**. |
| SQLite needs a file. | Fill **File**. DuckDB needs a file too. |
| The pool limit must be 1 or more. | Change **Pool limit**. |
| A client certificate needs its file and its key. | Fill both fields, or clear both. |
| TLS files need the value "Verify the certificate". | Set **TLS** to that value. |
| The registry URL must start with http:// or https://. | Correct **Registry URL**. |
| This connection is connected. | Disconnect it or release its pinned console, then change access, TLS, or the pool. |

## Connections in `config.json`

The form writes this file. Edit it by hand only when you need a value that the form does not have.
See [Settings](SETTINGS.md#files-and-folders) for the file location.

| Key | Meaning |
|---|---|
| `id`, `name`, `kind` | Identity. `kind` is `postgres`, `mysql`, `sqlite`, `duckdb`, `redis`, `kafka`, `databricks`, `clickhouse`, `trino`, `libsql`, `mongodb`, `elasticsearch`, `cassandra`, `prometheus`, or `loki`. |
| `host`, `port`, `database`, `username` | Network address and user. |
| `file` | SQLite or DuckDB file, or a DuckDB data URL. |
| `storage` | Optional bucket settings for a DuckDB data URL. |
| `credential` | `none`, `session`, `vault`, or `globalPlainText` (global file only). |
| `tls` | `mode` (`verify` or `disabled`), `caFile`, `clientCert`, `clientKey`. No object means automatic. |
| `pool.maxConnections` | Pool limit. |
| `connectTimeoutSeconds`, `sqlTimeoutSeconds`, `idleTimeoutSeconds` | Time limits. A missing key means the default. `null` removes the statement or idle limit. |
| `readOnly`, `production` | Safety flags. |
| `foreignKeys`, `busyTimeoutMillis` | SQLite. |
| `theme`, `icon`, `folder`, `schemas` | Appearance and explorer. |
| `maskColumns` | List of the column names to hide. |
| `startupSql` | Statements that each session runs before it is used. PostgreSQL, MySQL, SQLite, and DuckDB only. |
| `sasl`, `schemaRegistry`, `consumerGroup`, `topics`, `maxScan` | Kafka only. |
| `warehouse` | Databricks only, and required there. |
| `srv`, `mongodbOptions` | MongoDB only. Options: `authSource`, `authMechanism`, `replicaSet`, `readPreference`, `retryWrites`, `retryReads`, `w`, `appName`, `directConnection`. |
| `elasticAuth` (`basic`, `apiKey`), `cloudId` | Elasticsearch only. |
| `promAuth` (`basic`, `bearer`, `header`), `promHeader` | Prometheus only. |
| `lokiAuth` (`basic`, `bearer`, `header`), `lokiHeader` | Loki only. |
| `preConnect` | Command before the connection. |
| `passwordCommand` | Command that gives the password, PostgreSQL and MySQL only. Not with `preConnect`. |

A password never goes into this file.
