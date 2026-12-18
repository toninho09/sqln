# 8. Files

## `config.json`

This schema applies to the global and project scopes.
No scope receives `password`. The plain-text authorized password stays in `credentials.json`.

```json
{
  "version": 1,
  "preferences": {
    "keyboardMode": "conventional",
    "pageSize": 100,
    "rowCap": 1000,
    "maxScan": 100000,
    "capInSql": true,
    "gridBudgetBytes": 268435456,
    "undoLimitBytes": 67108864,
    "keymap": {},
    "theme": "auto",
    "icons": "unicode",
    "explorerSide": "left",
    "reopenTabs": true,
    "queryHistory": true,
    "auditProduction": false,
    "formatJson": true,
    "showSystemCommands": false,
    "headerSort": "memory",
    "bellAfterSeconds": 10,
    "suggestionKeys": "tab",
    "mcp": true,
    "mcpDefaultAccess": "ask",
    "mcpMaxAccess": "full",
    "mcpRememberClients": true,
    "aiCompletion": { "enabled": false }
  },
  "connections": [
    {
      "id": "0f3726f5-16d2-46af-82f9-54736aaa81f8",
      "name": "app",
      "kind": "postgres",
      "host": "db.example.test",
      "port": 5432,
      "database": "app_db",
      "username": "app_user",
      "credential": "vault",
      "readOnly": false,
      "tls": { "mode": "verify", "caFile": null, "clientCert": null, "clientKey": null },
      "pool": { "maxConnections": 5 },
      "connectTimeoutSeconds": 30,
      "sqlTimeoutSeconds": 30,
      "idleTimeoutSeconds": 300,
      "theme": "nord",
      "schemas": ["public", "sales"]
    },
    {
      "id": "6a1d4c12-7c0e-4f0b-9a55-0c2f4b6f7d10",
      "name": "local",
      "kind": "sqlite",
      "file": "data/app.db",
      "foreignKeys": false,
      "busyTimeoutMillis": 5000,
      "readOnly": false,
      "pool": { "maxConnections": 5 },
      "sqlTimeoutSeconds": 30
    }
  ]
}
```

| Field | Values |
|---|---|
| `kind` | `postgres`, `mysql`, `sqlite`, `duckdb`, `redis`, `kafka`, `databricks`, `clickhouse`, `trino`, `libsql`, `mongodb`, `elasticsearch`, or `cassandra` |
| `elasticAuth` | Optional, only for `elasticsearch`. `basic` (the default) or `apiKey`: the password field holds an API key |
| `cloudId` | Optional, only for `elasticsearch`. The Elastic Cloud ID, which gives the host and the port, and always uses TLS |
| `credential` | `vault`, `session`, `globalPlainText`, or `none` |
| `tls.mode` | `verify` or `disabled` |
| `theme` | Optional. A value of `theme` of `preferences`. Without the field, the connection uses the default theme |
| `icon` | Optional. `warning`, `skull`, `radiation`, `flag`, `crown`, `flask`, `star`, `diamond`, `tools`, `gear`, `home`, `heart`, `snowflake`, or `check`. Without the field, the connection uses the database icon |
| `folder` | Optional. The folder of the connection in the explorer, without spaces at the ends and without control characters. The order of `connections` is the order of the explorer |
| `schemas` | Optional. The schemas, or the Redis databases, that the catalog keeps. The current schema always stays. Without the field, or with an empty list, the catalog keeps all. Kafka and libSQL refuse the field |
| `sasl` | Optional, only for `kafka`. `plain`, `scram-sha-256`, or `scram-sha-512`. Without the field, a Kafka user uses `scram-sha-512` |
| `schemaRegistry` | Optional, only for `kafka`. `url` (`http://` or `https://`) and an optional `username`. The password stays in the system vault or in the session |
| `consumerGroup` | Optional, only for `kafka`. The `group.id` of the reads, without spaces or control characters. Without the field, the reads use `sqln-read`. SQLN never joins the group and never commits |
| `maxScan` | Optional, only for `kafka`. A number greater than 0: the `SCAN` that SQLN adds to a read without its own `SCAN`, from a console or an MCP agent. Without the field, the read gets `maxScan` of the preferences, 100000 by default |
| `warehouse` | Required for `databricks`, and refused for other kinds. The SQL warehouse id, with only ASCII letters and digits. `host` is the workspace host, `database` is the optional start catalog, and the token is the password |
| `srv` | Optional, only for `mongodb`. `true` for a `mongodb+srv` host, which has SRV records and no port |
| `mongodbOptions` | Optional, only for `mongodb`. The driver parameters `authSource`, `authMechanism`, `replicaSet`, `readPreference`, `retryWrites`, `retryReads`, `w`, `appName`, and `directConnection`, as an object of texts |
| `topics` | Optional, only for `kafka`. A list of topic patterns that the catalog shows: `*` matches any text, and `!` at the start removes topics. Without the field, or with an empty list, the catalog shows all topics. Reads of other topics still run |
| `preConnect` | Optional, only for network connections without a socket, and not for `kafka` or `mongodb`. One line: the command that runs before the connection. It must use `SQLN_LOCAL_PORT`, and an HTTP source needs a host name |
| `passwordCommand` | Optional, only for `postgres` and `mysql` network connections, and not with `preConnect`. One line: the command whose output is the password of each new session. SQLN keeps no other password for the connection |

The `globalPlainText` value exists only in the global scope.
The value `sqlTimeoutSeconds: null` runs without a deadline, and the absence of the field means 30 seconds.
`idleTimeoutSeconds` defaults to 300. The value `null` disables idle expiry. It does not close a reserved transaction session. A time limit of 0 invalidates the file.

Reading rules, according to the code:

- `version` is required and equals 1. An unknown field invalidates the file.
- All fields of `preferences` are optional, and `keymap` has the `conventional` and `vim` sections.
- `preferences.export` keeps the choices of the export modal: `format`, `header`, `delimiter`, `nullText`, `bom`, `grouped`, `batch`, and `folder`. The application writes that field when it confirms an export, and it is valid only in the global file.
- `preferences.import` keeps the choices of the import modal: `encoding`, `header`, `delimiter`, `nullText`, `batch`, `recordMib`, and `folder`. The default of `recordMib` (16) stays out of the file. It exists only in the global file, as `preferences.export` does.
- An absent `credential` means `none`. An absent `pool` means 5 connections.
- A repeated `id` or `name` in the same file invalidates the file. The name ignores case.
- A relative path (`file`, `caFile`, `clientCert`, `clientKey`) stays as the user wrote it in the file. The resolution happens at connection open.
- The form writes the full path of a typed SQLite file, from the current directory. A saved and unchanged `file` keeps its text.
- A network connection without `tls` uses TLS with verification, except on `localhost`, loopback, and Unix socket.
`apply_context` reapplies `readOnly` on each reservation, because the session cleaning removes it.

## Console metadata

Each console has `consoles/<id>.sql` and `consoles/<id>.json`:

```json
{
  "version": 1,
  "id": "9b2e7d44-3f6a-4c55-8e21-1d4f0a7c9e33",
  "name": "investigate-orders",
  "connectionId": "0f3726f5-16d2-46af-82f9-54736aaa81f8",
  "connectionScope": "project",
  "schema": "public"
}
```

## Local state

`workspace.json` never enters Git.
If the file is unreadable, SQLN uses the initial state and shows a non-blocking warning.

Example:

```json
{
  "version": 1,
  "consoles": {
    "9b2e7d44-3f6a-4c55-8e21-1d4f0a7c9e33": {
      "cursor": { "row": 3, "col": 5 },
      "scroll": { "row": 0, "col": 0 }
    }
  },
  "layout": { "navigatorCollapsed": false, "navigatorWidth": 24, "editorRatio": 0.5 },
  "openTabs": {
    "tabs": [
      { "kind": "console", "scope": "project", "id": "018f…" },
      { "kind": "table", "scope": "global", "connection": "g1", "schema": "public", "relation": "users", "view": false }
    ],
    "active": 0
  }
}
```

## File list

| File | Place | Git |
|---|---|---|
| `config.json` | Global and project | Versionable in the project |
| `consoles/<id>.sql` | Global and project | Versionable in the project |
| `consoles/<id>.json` | Global and project | Versionable in the project |
| `themes/<id>.json` | Global and project | Versionable in the project |
| `snippets/<name>.sql` | Global and project | Versionable in the project |
| `workspace.json` | Global and project | Ignored |
| `locks/<id>.lock` | Global and project | Ignored |
| `.gitignore` | Project | Versionable |
| `trust.json` | Global only | Outside the project |
| `credentials.json` | Global only | Outside the project |
| `history.jsonl` | Global only | Outside the project |
| `profiles.jsonl` | Global only | Outside the project |
| `audit.jsonl`, `audit.jsonl.1` to `.10` | Global only | Outside the project |

Content of `.sqln/.gitignore`:

```text
workspace.json
locks/
*.tmp
```

`history.jsonl` keeps one line per statement, with `at`, `connection`, `ok`, and `sql`.
`profiles.jsonl` keeps one line per statement that succeeded, with `at`, `connection`, `fingerprint`, `text` (normalized, without values), `ms`, and `plan` (the steps of a plan).
`audit.jsonl` keeps one line per statement of a production connection, with `at`, `connection`, `source`, `sql`, `truncated`, `status`, `rows`, and `elapsedMs`. The option `auditProduction` turns it on.
A connection receives `"production": true` to show the badge and confirm the changes. The field leaves the file when it equals `false`.

`trust.json` keeps the confirmed destinations and the known paths of the projects.
The implemented format has `version: 1`, `destinations`, `projects`, and the optional `commands`.
Each destination includes engine, TCP address or socket, user, and TLS configuration, without a password.
Each project records `connectionId` and a list of canonical `paths`.
The path does not take part in the vault account; a new path needs a separate confirmation.
Each entry of `commands` records `connectionId`, the canonical project folder when the connection is of a project, and the exact text of the command. A file without a confirmed command has no `commands` key.
`Trust::required` does not create files. An invalid or unreadable file returns an error, without authorizing the destination.
`Trust::confirm` takes `locks/trust.lock`, rereads the file, and writes with a hash check.
The file and its temporary file have permission `0600` on Unix.
No call writes trust into the project files.

`credentials.json` keeps the plain-text authorized passwords.
The file stays in the global folder and has permission `0600` on Unix, including the temporary file.
`PlainFile` refuses a link, a file with an open permission, and an invalid content, without overwriting.
Each entry uses the account of section 9 as key, for global and project connections.
Without a vault, the application reads that file by identity before it asks for the password.
Changing the destination, the user, or the TLS changes the key, so the previous password is not sent.

