# Grafana Loki guide

SQLN talks to Grafana Loki with LogQL and with the REST API of the server. A console of a Loki connection takes both: a line with a method and one path is a REST request, and the rest is a LogQL expression. SQLN sends each expression over the HTTP API of the server, turns the log lines into a grid, and turns the samples into a chart. Live queries follow new log lines until you stop them.

There is no import, no parameters, no transactions, and no click sort, and a connection has no database.

## Contents

- [Connect](#connect)
- [Configure the connection](#configure-the-connection)
- [Connection texts and options](#connection-texts-and-options)
- [Explore the lists](#explore-the-lists)
- [Query logs](#query-logs)
- [Query examples](#query-examples)
- [Follow new lines](#follow-new-lines)
- [Write requests](#write-requests)
- [Results](#results)
- [Chart](#chart)
- [Range bar](#range-bar)
- [Read-only connections](#read-only-connections)
- [Stop a query](#stop-a-query)
- [AI completion and MCP](#ai-completion-and-mcp)
- [Troubleshooting](#troubleshooting)
- [Limits](#limits)

## Connect

Connect to a server on port 3100, the default port of Loki:

```sh
sqln 'loki://localhost:3100'
sqln 'loki://loki.example.com'
```

A user and a password send HTTP Basic authentication:

```sh
sqln 'loki://user:password@host:3100'
```

Bearer authentication uses `auth=bearer`. SQLN reads the password as the token:

```sh
sqln 'loki://host:3100?auth=bearer'
```

One free header uses `header=`. Give the name and the value, with a colon between them:

```sh
sqln 'loki://host:3100?header=X-Scope-OrgID%3A%20team'
```

A `%3A` is the colon and a `%20` is the space. The form encodes the value for you.

Use `sslmode=verify-full` and `sslrootcert=/path/to/ca.crt` for a server with a private CA. See [TLS](SECURITY.md#tls).

Do not set `Authorization` with `header=`. Use `auth=header` and enter the value as the password.

## Configure the connection

In the explorer, press `a` to add a connection, then choose **Loki** in **Type**. A Loki connection has no **Database** field. The form has the sections **General**, **Address**, **Credentials**, **Security**, and **Options**.

![General section of a new Loki connection with the Loki type and a name](images/loki-form-general.png)

| Field | Value | Notes |
|---|---|---|
| **Type** | Loki | The icon in the explorer is `lk`. |
| **Name** | Any name, such as `logs-prod` | Unique in its scope. |
| **Folder** | Optional | Groups connections in the explorer. |
| **Scope** | Project or Global | A project connection is saved in `.sqln/config.json`. |

The **Address** section holds the server:

![Address section with the host and port of a Loki server](images/loki-form-address.png)

| Field | Default | Notes |
|---|---|---|
| **Host or socket** | Empty | The host name or IP address of the server. Do not write the scheme. |
| **Port** | 3100 | Change it when the server listens on another port. |

The **Credentials** section chooses how SQLN authenticates:

![Credentials section with a bearer token and a free X-Scope-OrgID header](images/loki-form-credentials.png)

| Field | Notes |
|---|---|
| **Sign in with** | **User and password** (default), **Bearer token**, or **Authorization header**. |
| **User** | The user of HTTP Basic authentication. It hides with a token or a header value. |
| **Password** | The password, the token, or the full `Authorization` value, according to the choice. |
| **Header** | An optional free header, such as `X-Scope-OrgID: team-api`. It applies in all three modes. |
| **Credential** | **Session only** keeps the secret in memory. **System vault** saves it in the Keychain or Secret Service. |

- Use **Bearer token** for a managed Loki that answers `Authorization: Bearer <token>`.
- Use **Authorization header** for a proxy that wants the whole header value, such as `Basic …`.
- Use **Header** for the tenant of a multi-tenant Loki or Grafana Cloud Logs that reads `X-Scope-OrgID`.
- Do not put `Authorization` in **Header**. Choose **Authorization header**, or write `auth=header` in a connection text.

**Security** and **Options** hold the same fields as the other network connections: TLS, pool limit, read-only, production, time limits, theme, and icon. See [Connections](CONNECTIONS.md).

## Connection texts and options

The command line and the URI entry of the form accept the same connection text:

```text
loki://user:password@loki.example.com:3100?auth=bearer&header=X-Scope-OrgID%3A%20team
```

| Part | Values |
|---|---|
| Scheme | `loki` |
| User and password | Optional. The password is percent-encoded. |
| Host and port | Required. The default port is 3100. |
| `auth` | `basic` (default), `bearer`, or `header`. |
| `header` | One `Name: value`, percent-encoded. Use `%3A` for the colon and `%20` for the space. |
| `sslmode` | `verify-full`, `verify-ca`, `require`, or `disable`. `require` and `verify-ca` use full verification. Omitting it uses the automatic mode. |
| `sslrootcert` | Path of a CA file for a private CA. |
| `sslcert`, `sslkey` | Client certificate and key. Give both together. |

Without `sslmode` and without TLS files, a local address uses no TLS, and a remote address uses verified TLS. SQLN never falls back to an unencrypted connection after a TLS error. See [TLS](SECURITY.md#tls).

The form writes this entry in `config.json` under the connection:

| Key | Meaning |
|---|---|
| `host`, `port` | The address of the server. |
| `username` | The user, without the password. |
| `lokiAuth` | `basic`, `bearer`, or `header`. |
| `lokiHeader` | The free header, such as `X-Scope-OrgID: team-api`. |
| `tls` | `mode` (`verify` or `disabled`), `caFile`, `clientCert`, and `clientKey`. |
| `readOnly`, `production` | The safety flags. |
| `pool.maxConnections` | The pool limit. |

A password or a token never goes into this file. See [Connections](CONNECTIONS.md#connections-in-configjson).

## Explore the lists

In the explorer, a Loki connection shows four lists side by side: `streams`, `labels`, `rules`, and `alerts`.

![Loki connection in the explorer with the streams, labels, rules, and alerts lists](images/loki-explorer.png)

| List | Items | Source |
|---|---|---|
| `streams` | One item per stream, named by its labels, such as `{env="prod", job="api", level="error"}` | `/loki/api/v1/series` |
| `labels` | One item per label name | `/loki/api/v1/labels` |
| `rules` | One item per rule name | `/prometheus/api/v1/rules` |
| `alerts` | One item per alert | `/prometheus/api/v1/alerts` |

The explorer writes each stream without the labels that all the streams share. For example, with `env="prod"` in every stream, `{env="prod", job="api"}` shows as `{job="api"}`. The status line shows the full selector of the cursor row. A list shows its first 50 items and a row `… 70 more`, and the row above the list shows `(50 of 120)`. Press `Enter` on the row of more items to show 50 more.

Rules and alerts can be empty when the server runs without a ruler. Open an item to see its structure: a stream shows its labels as columns, and a label shows its values. Loki has no rows tab.

The editor completes label names and values from the catalog. It does not send a request for each completion. The completion of the values uses the streams of the explorer, so a value of a label with no stream is not completed.

## Query logs

A log query returns the log lines. A metric query, such as `count_over_time` or `sum by (...) (rate(...))`, returns samples.

```text
{job="api"}
{job="api"} |= "error"
{job="api"} | json | line_format "{{.msg}}"
sum by (job) (rate({job="api"} |= "error" [5m]))
count_over_time({job="api"}[1h])
```

A stream selector goes inside `{}`, with a comma between the labels:

```text
{job="api"}
{job="api", env="prod"}
{job=~"api|web", level=~"error|warn"}
{job="api", level!="debug"}
```

A filter follows the selector. `|=` keeps the lines that contain a text, `!=` removes the lines that contain it, `|~` and `!~` use a regular expression:

```text
{job="api"} |= "error"
{job="api"} != "health"
{job="api"} |~ "timeout|refused"
{job="api"} |~ `duration=(?P<ms>\d+)ms`
```

A parser turns the line into labels: `| json`, `| logfmt`, or `| regexp`. A line-format function changes the text: `| line_format`. A label-format function adds or changes a label: `| label_format`.

```text
{job="api"} | json
{job="api"} | json level="severity", request_id
{job="api"} | logfmt
{job="api"} | json | level="error"
{job="api"} | logfmt | line_format "{{.method}} {{.path}}"
{job="api"} | json | label_format service="{{.app}}-{{.env}}"
```

A metric query wraps a log query in a range vector `[...]` and a function:

```text
count_over_time({job="api"}[5m])
rate({job="api"} |= "error" [5m])
sum by (level) (count_over_time({job="api"}[5m]))
quantile_over_time(0.95, {job="api"} | json | unwrap duration_ms [5m])
```

`unwrap` turns a numeric label, such as `duration_ms`, into the value that the aggregation uses.

Add a clause at the end of the text to set the window, the step, the limit, and the live mode:

| Clause | Meaning |
|---|---|
| `OVER 1h` | The last hour. |
| `OVER 1h STEP 5m` | The last hour, with a step of 5 minutes. `STEP` applies to a metric query only. |
| `OVER 2026-12-01T00:00:00Z..2026-12-02T00:00:00Z` | An absolute window. |
| `AT 1700000000` | One instant for a metric query. A log query reads the hour before it. |
| `LIMIT 100` | The maximum number of log lines. `LIMIT` applies to a log query only. |
| `TAIL` | Follow new lines until you stop the query. |

- A log query without `OVER` reads the last hour. A metric query without `OVER` reads one instant.
- A time is RFC 3339, such as `2026-12-01T00:00:00Z`, or Unix seconds, such as `1700000000`.
- Without `STEP`, the step keeps the range at 240 points or fewer. `STEP` needs `OVER`.
- Without `LIMIT`, Loki uses its server default, 5000 in Loki 3. The server returns the newest lines first, up to the limit.
- `TAIL` needs no `OVER` or `AT`. `LIMIT` before `TAIL` sets the number of old lines that the server sends first.
- The clause words count only in the upper case, at the top level, and outside the strings. A label with the name `limit` stays in the expression.
- After `| json` or `| logfmt`, a final `TAIL` starts a live query. Before another pipeline stage, a bare `TAIL` extracts the label. Use `TAIL="TAIL"` to extract it before a clause or at the end.

## Query examples

Copy an example, replace the stream and the labels, and run it with `F5`.

### Find an error

![A LogQL log query with the columns env, job, level, time, and line](images/loki-logs.png)

```text
{job="api"} |= "error" OVER 1h LIMIT 100
{env="prod"} |~ "(?i)error|exception|panic" OVER 1h LIMIT 200
{job="api"} != "healthz" != "metrics" OVER 1h LIMIT 100
```

The grid shows one column for each label, then `time` in UTC and `line`. A label that a stream does not have shows `NULL`.

### Parse a JSON log

```text
{job="api"} | json
{job="api"} | json | level="error" OVER 1h LIMIT 100
{job="api"} | json | status >= 500 OVER 1h LIMIT 100
avg_over_time({job="api"} | json | unwrap duration_ms [5m]) OVER 1h STEP 1m
```

`| json` adds each key of the JSON object as a label. A compared label filters the lines. `unwrap` reads a numeric label as the sample value of a metric query.

### Count lines over time

![A LogQL metric query opens as a chart, one line per label set](images/loki-metric.png)

```text
count_over_time({job="api"}[5m]) OVER 1h STEP 5m
sum by (level) (count_over_time({job="api"}[5m])) OVER 1h STEP 5m
sum(rate({job="api"} |= "error" [5m])) OVER 1h STEP 1m
```

A metric query returns one row per sample, with the labels, `time`, and `value`. The range bar shows the **Range**, **Step**, and **Limit** of the query.

### A rate from a parser

```text
sum by (status) (rate({job="api"} | json [5m])) OVER 1h STEP 1m
topk(5, sum by (path) (rate({job="api"} | logfmt [5m]))) OVER 1h STEP 1m
```

The parser adds the labels that the query groups by. The second example shows the five paths with the most lines per second.

### A range of exact times

```text
{job="api"} |= "error" OVER 2026-12-01T00:00:00Z..2026-12-01T01:00:00Z LIMIT 500
count_over_time({job="api"}[5m]) OVER 2026-12-01T00:00:00Z..2026-12-02T00:00:00Z STEP 10m
```

### One instant of a metric

```text
count_over_time({job="api"}[5m]) AT 1700000000
{job="api"} AT 1700000000
```

A metric query reads the sample at that instant. A log query reads the hour before it, because Loki refuses a log query on the instant endpoint.

## Follow new lines

![A live Loki query at 80×24 with the time, line, and labels columns](images/loki-tail.png)

```text
{job="api"} |= "error" LIMIT 50 TAIL
```

`LIMIT` sets the backlog size. **Stop** (`Ctrl+W x`) ends the live result. `TAIL` works only in the console.

- The live grid has three columns: `time` (UTC), `line`, and `labels`.
- The `labels` cell shows all labels for that line, including labels from `| json` or `| logfmt`. SQLN lists them by name, for example `env="prod", job="api"`.
- Select the cell and press `Enter` to read the full value.
- If Loki drops entries, SQLN shows a warning. Run a range query to read the missing entries.
- The server can end the live query. SQLN shows a message; run the query again to continue.

## Write requests

A line with a method and one path starts a REST request, with the same request syntax as the Elasticsearch console. Start the body on the next line. A blank line outside the body brackets separates the request from the next statement:

```text
GET /loki/api/v1/labels
GET /loki/api/v1/label/job/values
GET /loki/api/v1/series?match[]={job="api"}

POST /loki/api/v1/query_range
{"query": "{job=\"api\"} |= \"error\"", "start": 1700000000, "end": 1700003600, "limit": 100}
```

- A JSON object with strings, numbers, booleans, or lists of these values goes as form fields.
- A list repeats the field name for each value. Other bodies use `Content-Type: application/json`.
- SQLN shows the JSON answer of the server in the result.
- The `query` and `query_range` paths turn their `result` into the same grid as LogQL. Any other answer shows its fields as columns.

These requests are handy:

```text
GET /loki/api/v1/labels
GET /loki/api/v1/label/level/values
GET /loki/api/v1/series?match[]={job="api"}
GET /prometheus/api/v1/rules
GET /prometheus/api/v1/alerts
GET /loki/api/v1/index/stats?query={job="api"}
GET /loki/api/v1/status/buildinfo
```

## Results

A log query shows one row per log line. The columns are the labels of the answer in alphabetical order, `time` in UTC, and `line`. A label with no value in a stream shows `NULL`. The keys of a parser, such as `| json` or `| logfmt`, are labels of the line.

A metric query shows one row per sample. The columns are the labels in alphabetical order, `time` in UTC, and `value` as the server sent it. A scalar or a string result shows `time` and `value`. A list of label names shows the column `value`. Any other answer shows one row with the column `response`.

## Chart

`V` switches between the grid and the chart.

- A metric query with `OVER` opens as a chart: one line for each label set over time.
- A log query shows a count of the loaded lines per time bucket. A `level`, `detected_level`, or `severity` label gives one series for each level. The chart reads the loaded lines only and runs no new query, so `LIMIT` caps the count: raise the limit to count more lines, or run **Count the log lines on the server** from the palette (`chartServerCount`). It runs `sum (count_over_time(...))` of the log expression with the same range and step, by the level label when the chart has one, and opens the answer as a chart in a new tab. The editor text does not change.
- A followed query (`TAIL`) updates its count while new lines arrive.

![The loaded log lines in a volume chart: bars of counts per time bucket, one series per level](images/loki-volume.png)

![The count of the log lines on the server in a chart of a new tab](images/loki-server-count.png)

Left and right move a cursor over the points, up and down select a series, `Enter` hides it, and `Ctrl+C` copies the point. `B` chooses the chart type and its columns. The setting **Time charts** turns the automatic chart off.

## Range bar

Each result of a log query or of a metric query has a range bar with three fields: **Range**, **Step**, and **Limit**. The fields hold the parts of the clause of the query.

```text
Range: 1h    Step: 5m    Limit: 100
```

- **Range**: empty to keep `AT` or the default window, a duration such as `1h` for the range that ends now, or two times with `..` between them.
- **Step**: `auto`, or a duration such as `1m`. The server uses it for a metric query only.
- **Limit**: a number, or empty for the default of the server. The server uses it for a log query only.

`Tab` moves between the fields. `Enter` runs the query again with the clause, and replaces the result of the same tab. The text of the editor does not change. An invalid value shows an error in the field, and SQLN sends nothing. A live result and a REST request have no range bar.

## Read-only connections

A read-only connection sends each LogQL expression, the live queries, and only the REST requests of the read list. SQLN refuses any other request before it sends it. A production connection asks before a request outside the list.

- `GET` and `HEAD`: `/loki/api/v1/query`, `query_range`, `labels`, `series`, `rules`, `index/stats`, `label/<name>/values`, `/loki/api/v1/status/...`, and `/prometheus/api/v1/rules` and `alerts`.
- `POST`: `/loki/api/v1/query`, `query_range`, `series`, `labels`, and `label/<name>/values`.

## Stop a query

Press the stop key (`Ctrl+W x`). It drops the running request, and it ends a live query. The server sees the closed connection and cancels the query. Stopping does not close the console.

## AI completion and MCP

The AI completion reads the syntax guide of Loki. It completes stream selectors, label names, pipeline stages, and functions, and it suggests `OVER`, `AT`, `STEP`, `LIMIT`, and `TAIL` at the end of an expression. In an MCP session, the model follows the Loki syntax for a Loki connection. The agent reads LogQL as a read language, and it reads a REST request with the same read list as the console.

Run `sqln help loki` to print the same guide in the terminal.

## Troubleshooting

| Message or symptom | Cause | What to do |
|---|---|---|
| The server is not a Loki server | `GET /loki/api/v1/status/buildinfo` did not answer a success status | Check the host and the port. |
| SQLN cannot read the version of the server | The account cannot read the build information | The console and the explorer use the endpoints that the account can read. |
| The server answered with HTTP status 401 | The user, the password, or the token is wrong | Check the **Sign in with** choice and the secret. |
| The server answered with HTTP status 403 | The account cannot read the stream | Use an account with the permission of the tenant. |
| `log queries are not supported as an instant query type` | A log query on the instant endpoint | SQLN reads the hour before `AT` instead. Add `OVER` for a wider window. |
| `parse error … unexpected …` | A LogQL syntax error | Check the selector and the pipeline. Run `sqln help loki`. |
| No lines, but the application logs | The window is empty, the labels do not match, or the tenant is wrong | Widen the window, run the stream selector alone, and check **Header**. |
| The live query dropped entries | The console could not read fast enough | Stop the query and run a range query for the missing time. |
| The server ended the live query | A server timeout or a restart | Run the query again. |

## Limits

- The test stack uses Loki 3. Run `make test-integration DB=logs` to test with the server.
- No import, no parameters, no transactions, and no rows tab, and no order of the rows by a click of the column.
- A string in backticks has no color, and it can confuse the split of the statements.
- `AT` works in the clause and in REST requests, not in the range bar.
- The completion of the label values uses the streams of the explorer, so a value of a label with no stream is not completed.
- The live grid holds the labels of each line in one cell. Select the cell to read the full value.
