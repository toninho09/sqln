# 4. Connection form

Offer form and URI input, with the same credential policy.
With an active project, select project by default and allow choosing global.
Without an active project, offer only global.
The example below considers an active project.

```text
╭ New connection ┬──────────────────────────────────────────────────────────╮
│                │                                                          │
│ > General      │   GENERAL                                                │
│   Address      │                                                          │
│   Credentials  │ > Type                     < PostgreSQL >                │
│   Security     │   Name                     app                           │
│   Options      │   Scope                    < Project >                   │
│                │   Entry                    < Fields >                    │
│                │                                                          │
│                │   [Test connection]  [Save]  [Cancel]                    │
╰────────────────┴──────────────────────────────────────────────────────────╯
```

The fields change according to the type. SQLite uses a file, not an in-memory database.

The form has a sidebar, as the Settings dialog has. Each section shows its own fields:

| Section | Fields |
|---|---|
| General | Type, Name, Scope of a new connection with a project, Entry of a network source |
| Address | Host, Port, and Database; or the URI; or the SQLite file |
| Credentials | User, Password, Password command (PostgreSQL and MySQL), and Credential |
| Security | TLS, CA file, client certificate, and client key |
| Options | Schemas (Databases in MySQL, ClickHouse, and Redis; Keyspaces in Cassandra/ScyllaDB), SQLite foreign keys and busy limit, Kafka consumer group and topics, Pool, Read only (not in Kafka), Production, Connect limit, Run before connecting, Statement limit, Idle limit, Theme, and Icon |

A section without fields stays out of the sidebar, so SQLite has no Credentials and no Security. DuckDB shows File and Schemas, and it has no busy timeout or foreign keys. For a bucket URL, Address adds Region and Endpoint. Credentials shows Access key, Secret key, and Credential. A form test offers only Download and Cancel when the extension is missing.
Databricks shows Catalog and Warehouse in Address, and Token in place of User and Password. The Schemas field holds `catalog.schema` names.
ClickHouse shows the fields of MySQL: its databases are the schemas of the explorer. libSQL shows Host and Port in Address, and Token in place of User and Password; it has no Database and no Schemas field.
The **Type** choice has this order: PostgreSQL, MySQL, Databricks, ClickHouse, SQLite, libSQL/Turso, Redis/Valkey, MongoDB, Elasticsearch/OpenSearch, Cassandra/ScyllaDB, Prometheus, Loki, DuckDB, and Kafka. MongoDB adds the **SRV record** flag after **Host**, and the flag hides **Port**.
Elasticsearch/OpenSearch adds **Cloud ID** before **Host**, and a Cloud ID hides **Host** and **Port**. It has no **Database**. **Sign in with** chooses **User and password** or **API key**; **API key** hides **User** and names the password field **API key**.
Cassandra/ScyllaDB names **Database** as **Keyspace**. Its **User** is optional.
Prometheus and Loki have no **Database**. **Sign in with** chooses **User and password**, **Bearer token**, or **Authorization header**. **Bearer token** and **Authorization header** hide **User**, and **Password** holds the token or the header value. The separate **Header** field accepts an optional `Name: value` in all three modes.
The buttons stay at the bottom of each section.
All sections keep the height of the largest section, so the window does not move. The width starts at 76 columns, grows to 140 columns on a larger screen, and leaves 8 columns free.
The form of a connected connection also has the sidebar: General holds the name, and Options holds the schemas, the theme, the icon, and the production mark.
A save or a test with a bad value opens the section of the field and puts the focus on it.
**Password command** holds one command whose output is the password of each new session. A command in the field hides **Password** and **Credential**. It cannot stand with **Run before connecting**.
**Run before connecting** holds one command, such as `ssh -N -o BatchMode=yes -L $SQLN_LOCAL_PORT:$SQLN_HOST:$SQLN_PORT bastion`. The field is not on files, sockets, Kafka, MongoDB, and Cassandra/ScyllaDB. A save or a test refuses a command without `SQLN_LOCAL_PORT`.
**Idle limit** closes a session that waits in the pool for that time, with 300 seconds as the default and 0 for no limit. A console with an open transaction keeps its session.
**Schemas** holds the schemas, or the databases, that the connection shows, with commas between them. Empty shows all. `Ctrl+O` or the `...` button reads the names from the server and opens a list with a mark on each row. The current schema always appears. A connection with a list shows `(filtered)` in the explorer.

The focused field has a mark at the start of the line, a highlighted label, and its own background.
Without color, the mark is `>`, and the label is bold.
The form note ends on the line above the buttons. A long note takes the two lines of the area.
A test success uses the success color. A progress note uses the warning color, and an error uses the error color.
Resolve relative paths of `config.json` according to the scope: project root or global configuration folder.
In the form, a typed SQLite file starts from the current directory, and the connection saves the full path.
A saved and unchanged path continues as it is in the file, and the test uses the folder of the scope.

The TLS field has three values: **Automatic** (the default), **Verify the certificate**, and **Off**. **Automatic** starts without TLS on `localhost`, `127.0.0.0/8`, `::1`, and Unix socket, and with verification on the others. It tries the other mode once, only after the server refuses the first one. A fallback to no TLS writes a notice in **Messages**. CA and client files need **Verify the certificate**.
The **Read only** field is applied by the database and prevents accidents.

The **Production** field shows `PROD` in the status bar, including with `NO_COLOR`.
It also asks for confirmation before an execution that is not a plain read.
The field changes with the active connection, like the name and the theme.

Require a required and unique name per scope, without case distinction, including on rename.
Allow equal names between global and project, with an origin mark when there is a collision.

Require a disconnect before changing access data, TLS, or the pool limit of a connected definition.
A URI does not authorize saving a password in the project configuration.
Do not show passwords in examples, error messages, or public representations of the connection.

