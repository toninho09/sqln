# Prometheus guide

SQLN talks to a Prometheus server with PromQL and with the REST API of the server. A console of a Prometheus connection takes both: a line with a method and one path is a REST request, and the rest is a PromQL expression. SQLN sends each expression over the HTTP API of the server, turns the samples into a chart, and shows the grid of an instant read.

The console supports the read paths of the API. There is no import, no parameters, no transactions, and no click sort.

Run the same PromQL that you write in Grafana or in the Prometheus web interface. Add a window clause to read a range instead of one instant, and use the range bar to change the window without editing the text.

## Contents

- [Connect](#connect)
- [Configure the connection](#configure-the-connection)
- [Connection texts and options](#connection-texts-and-options)
- [Explore the lists](#explore-the-lists)
- [Write PromQL](#write-promql)
- [Query examples](#query-examples)
- [Write requests](#write-requests)
- [Results](#results)
- [Chart](#chart)
- [Range bar](#range-bar)
- [Read-only connections](#read-only-connections)
- [Stop a request](#stop-a-request)
- [AI completion and MCP](#ai-completion-and-mcp)
- [Troubleshooting](#troubleshooting)
- [Limits](#limits)

## Connect

Connect to a server on port 9090, the default port of Prometheus:

```sh
sqln 'prometheus://localhost:9090'
sqln 'prometheus://prometheus.example.com'
```

A user and a password use Basic authentication:

```sh
sqln 'prometheus://user:password@host:9090'
```

Bearer authentication uses `auth=bearer`. SQLN reads the password as the token:

```sh
sqln 'prometheus://host:9090?auth=bearer'
```

One free header uses `header=`. Give the name and the value, with a colon between them:

```sh
sqln 'prometheus://host:9090?header=X-Scope-OrgID%3A%20team'
```

A `%3A` is the colon and a `%20` is the space. The form encodes the value for you.

Do not set `Authorization` with `header=`. Use `auth=header` and enter the value as the password. SQLN does not save it in `config.json`.

SQLN uses the TLS rules of every network connection. See [TLS](SECURITY.md#tls).

## Configure the connection

In the explorer, press `a` to add a connection, then choose **Prometheus** in **Type**. A Prometheus connection has no **Database** field. The form has the sections **General**, **Address**, **Credentials**, **Security**, and **Options**.

![General section of a new Prometheus connection with the Prometheus type and a name](images/prometheus-form-general.png)

| Field | Value | Notes |
|---|---|---|
| **Type** | Prometheus | The icon in the explorer is `pm`. |
| **Name** | Any name, such as `metrics-prod` | Unique in its scope. |
| **Folder** | Optional | Groups connections in the explorer. |
| **Scope** | Project or Global | A project connection is saved in `.sqln/config.json`. |

The **Address** section holds the server:

![Address section with the host and port of a Prometheus server](images/prometheus-form-address.png)

| Field | Default | Notes |
|---|---|---|
| **Host or socket** | Empty | The host name or IP address of the server. Do not write the scheme. |
| **Port** | 9090 | Change it when the server listens on another port. |

The **Credentials** section chooses how SQLN authenticates:

![Credentials section with a bearer token and a free X-Scope-OrgID header](images/prometheus-form-credentials.png)

| Field | Notes |
|---|---|
| **Sign in with** | **User and password** (default), **Bearer token**, or **Authorization header**. |
| **User** | The user of HTTP Basic authentication. It hides with a token or a header value. |
| **Password** | The password, the token, or the full `Authorization` value, according to the choice. |
| **Header** | An optional free header, such as `X-Scope-OrgID: team-api`. It applies in all three modes. |
| **Credential** | **Session only** keeps the secret in memory. **System vault** saves it in the Keychain or Secret Service. |

- Use **Bearer token** for a managed Prometheus that answers `Authorization: Bearer <token>`.
- Use **Authorization header** for a proxy that wants the whole header value, such as `Basic …`.
- Use **Header** for the tenant of a multi-tenant gateway, such as Grafana Mimir or Cortex, that reads `X-Scope-OrgID`.
- Do not put `Authorization` in **Header**. Choose **Authorization header**, or write `auth=header` in a connection text.

**Security** and **Options** hold the same fields as the other network connections: TLS, pool limit, read-only, production, time limits, theme, and icon. See [Connections](CONNECTIONS.md).

- Turn on **Read only** for a production server that must not receive a write request. See [Read-only connections](#read-only-connections).
- Turn on **Production** to ask before a REST request outside the read list.
- The **Pool limit** is the number of HTTP connections. A dashboard with many tabs can keep the default of 5.

## Connection texts and options

The command line and the URI entry of the form accept the same connection text:

```text
prometheus://user:password@prometheus.example.com:9090?auth=bearer&header=X-Scope-OrgID%3A%20team
```

| Part | Values |
|---|---|
| Scheme | `prometheus` |
| User and password | Optional. The password is percent-encoded. |
| Host and port | Required. The default port is 9090. |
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
| `promAuth` | `basic`, `bearer`, or `header`. |
| `promHeader` | The free header, such as `X-Scope-OrgID: team-api`. |
| `tls` | `mode` (`verify` or `disabled`), `caFile`, `clientCert`, and `clientKey`. |
| `readOnly`, `production` | The safety flags. |
| `pool.maxConnections` | The pool limit. |

A password or a token never goes into this file. See [Connections](CONNECTIONS.md#connections-in-configjson).

## Explore the lists

In the explorer, a Prometheus connection shows four lists side by side: `metrics`, `targets`, `rules`, and `alerts`.

![Prometheus connection in the explorer with the metrics, targets, rules, and alerts lists](images/prometheus-explorer.png)

| List | Items | Source |
|---|---|---|
| `metrics` | Metric names | `/api/v1/label/__name__/values` |
| `targets` | `job/instance` of each active target | `/api/v1/targets?state=any` |
| `rules` | Rule names | `/api/v1/rules` |
| `alerts` | `alertname/instance` of each alert | `/api/v1/alerts` |

A target without `job` or `instance` uses an empty part in its name.

When 10 or more metrics start with the same text up to the first `_`, they go in a folder, such as `http_ (12)`. The other metrics follow the folders. A list shows its first 50 items and a row `… 70 more`, and the row above the list shows `(50 of 120)`. Press `Enter` on the row of more items to show 50 more. The filter `/` finds every metric and shows no folders.

Press `Enter` on an item to open its structure tab:

- A metric shows its labels as columns. It shows the available metadata under `metadata.type`, `metadata.help`, and `metadata.unit`.
- A target shows its labels, the scrape URL, the health, the last scrape, and the error.
- A rule shows its group, file, type, query, labels, annotations, and health.
- An alert shows its labels, annotations, state, start time, and value.

A fifth list, `labels`, feeds the autocomplete of label names. SQLN keeps it out of the explorer, the describe output, the AI context, and the agent objects.

A rows tab does not exist. Pressing `Enter` on the rows tab of a Prometheus result shows a message.

## Write PromQL

The rest of the console is PromQL. A blank line separates two expressions, and `#` starts a comment:

```text
rate(http_requests_total[5m])

sum by (job) (up)
```

A selector goes inside `{}`, with a comma between the labels. A range goes inside `[]`, such as `[5m]`. A subquery goes inside `[]` with a `:`, such as `[1h:1m]`.

```text
up
up{job="api", instance="10.0.0.12:9100"}
up{job=~"api|web"}
up{instance!=""}
http_requests_total{status=~"5.."} > 0
```

Add a clause at the end of the text to read a window instead of the instant. The clause stays outside parentheses, brackets, and strings:

| Clause | Meaning |
|---|---|
| `OVER 1h` | The last hour, with the auto step. |
| `OVER 1h STEP 5m` | The last hour, with a step of 5 minutes. |
| `OVER 2026-12-01T00:00:00Z..2026-12-02T00:00:00Z STEP 10m` | An absolute window, with a step of 10 minutes. |
| `AT 1700000000` | One instant, at a Unix time. |

- A relative window uses a PromQL duration, such as `5m`, `1h30m`, or `1d`. The year has 365 days and the week has 7 days.
- An absolute time uses RFC 3339, such as `2026-12-01T00:00:00Z`, or Unix seconds, such as `1700000000`.
- A window with a step reads `/api/v1/query_range`. A window without a step uses the auto step.
- `STEP auto` gives at most 240 points per series, including the first point. It rounds the step up to a whole unit: 1, 2, 5, 10, 15, or 30 of a second, of a minute, or of an hour, then 1 day or 1 week.
- `OVER` and `AT` do not go together. `STEP` needs `OVER`.
- The clause words count only in the upper case, at the top level, and outside the strings. A metric or a label with the name `over` stays in the expression.

SQLN does not complete label values.

The `F1` guide repeats these keys with an example for each. `Tab` moves to its next page.

![Help guide on the Prometheus topic](images/help-prometheus.png)

## Query examples

Copy an example, replace the metric and the labels, and run it with `F5`. Add a window clause to read the example over time.

### One instant

```text
up
up{job="prometheus"}
up == 0
absent(up{job="api"})
```

`up` is 1 when the scrape works. `up == 0` keeps the targets that are down. `absent` returns a series when no target matches, which shows a missing job.

An instant result shows its grid; `V` opens it as a bar chart, one bar per series.

![An instant result opened with `V` as a bar chart, one bar per series](images/prometheus-bar.png)

### A range over time

![A PromQL range result opens as a line chart, one line per label set, with the Range and Step fields above it](images/prometheus-range.png)

```text
sum by (job, status) (rate(http_requests_total[5m])) OVER 1h STEP 5m
up OVER 1h
up OVER 2026-12-01T00:00:00Z..2026-12-02T00:00:00Z STEP 10m
up AT 1700000000
```

A range result opens as a chart; `V` shows the grid again. The grid shows one row per sample, and the `time` column is RFC 3339 in UTC.

### Requests per second

```text
rate(http_requests_total[5m])
sum by (job) (rate(http_requests_total[5m]))
sum without (instance) (rate(http_requests_total[5m]))
```

A counter needs `rate` or `increase`. `rate` gives the per-second average over the range. `sum by` keeps only the labels that you name.

### Error ratio

```text
sum(rate(http_requests_total{status=~"5.."}[5m]))
  / sum(rate(http_requests_total[5m]))
```

Divide one vector by another to get a ratio between 0 and 1. Multiply by `100` for a percent. This reads one instant; add `OVER 1h STEP 1m` to read a range.

### Latency from a histogram

```text
histogram_quantile(0.9, sum by (le) (rate(http_request_duration_seconds_bucket[5m])))
histogram_quantile(0.99, sum by (le, job) (rate(http_request_duration_seconds_bucket[5m])))
```

`histogram_quantile` needs the `le` label of the buckets. Sum the buckets of the whole service and keep `le`, or split the sum by another label and keep `le` in it.

### CPU and memory

```text
100 - (avg by (instance) (rate(node_cpu_seconds_total{mode="idle"}[5m])) * 100)
process_resident_memory_bytes
node_memory_MemAvailable_bytes / node_memory_MemTotal_bytes
```

The first expression gives the percent of CPU that is not idle. The last one gives the share of memory that is free.

### A disk that fills up

```text
node_filesystem_avail_bytes
predict_linear(node_filesystem_avail_bytes[1h], 4 * 3600) < 0
```

`predict_linear` reads the last hour and predicts the value in four hours. The second expression finds a disk that will be full in four hours.

### Rank and count

```text
topk(5, sum by (job) (rate(http_requests_total[5m])))
count(up)
count by (job) (up)
count(count by (job) (up)) OVER 1h
```

`topk` keeps the largest series. `count by` counts the series of each group. The last example counts, over an hour, how many jobs answered.

### Alerts and rules

```text
ALERTS
ALERTS{alertstate="firing"}
ALERTS_FOR_STATE
```

`ALERTS` and `ALERTS_FOR_STATE` are series that the server adds to itself. They show the firing alerts and the time since each started.

## Write requests

A line with a method and one path starts a REST request, with the same request syntax as the Elasticsearch console. Start the body on the next line. A blank line outside the body brackets separates the request from the next statement:

![A REST request of the Prometheus API with its answer as a grid](images/prometheus-rest.png)

```text
GET /api/v1/targets?state=any

POST /api/v1/query
{
  "query": "up",
  "time": "2026-12-01T00:00:00Z"
}
```

- A JSON object with strings, numbers, booleans, or lists of these values goes as form fields.
- A list repeats the field name for each value. Other bodies use `Content-Type: application/json`.
- SQLN shows the JSON answer of the server in the result.
- The path starts with `/`, unlike Kibana. The query part stays as written.

These requests are handy:

```text
GET /api/v1/labels
GET /api/v1/label/__name__/values
GET /api/v1/label/job/values
GET /api/v1/series?match[]=up
GET /api/v1/targets?state=any
GET /api/v1/rules
GET /api/v1/alerts
GET /api/v1/metadata?metric=http_requests_total

POST /api/v1/query_range
{"query": "up", "start": 1700000000, "end": 1700003600, "step": "15s"}
```

The `query` and `query_range` paths turn their `result` into the same grid as PromQL. Any other answer shows its fields as columns.

## Results

The grid shows one row per sample:

- A vector or a matrix gives the columns `__name__`, the labels in alphabetical order, `time`, and `value`.
- `time` is an RFC 3339 text in UTC.
- `value` keeps `NaN` and `+Inf` as text. A native histogram is compact JSON in this column.
- Labels named `time` or `value` keep their own columns before the final two columns.
- A scalar or a string gives one row with `time` and `value`.
- A label list gives one `label` column. A plain list gives one `value` column.
- Another answer gives one row with the JSON in a `response` column.

A REST request shows the JSON answer of the server. When an object list becomes rows, the rows also show the other fields of the object. A list with objects and other values keeps all its items. Nested values that do not become rows stay as JSON. A backslash marks a literal dot or backslash in a column name. Messages shows the warnings and information that the server sends.

The error of the server maps to the message of SQLN: a bad request is a syntax error, an execution error is an internal error, and a timeout or an unavailable server is a timeout error.

## Chart

A range result, with `OVER`, opens as a chart: one line for each label set, with the time on the X axis. The legend under the chart numbers each series, and the series with the largest values come first when more than 12 exist. An instant result opens as the grid; `V` shows its samples as bars.

- `V` switches between the grid and the chart.
- Left and right move a cursor over the points. The footer shows the series, the time, and the value.
- Up and down select another series at the same time. `Enter` hides or shows it.
- `Ctrl+C` copies the point under the cursor.
- `B` chooses the chart type and its columns.

A value such as `NaN`, `+Inf`, or a native histogram stays out of the chart, and the footer counts these rows. The setting **Time charts** turns the automatic chart off.

## Range bar

Every PromQL result shows two fields above the grid and above the chart: **Range** and **Step**.

![PromQL chart result with the Range field focused, ready to run the expression again](images/prometheus-range-bar.png)

- **Range** empty means an instant at the current time. `1h` means the last hour. `A..B` means absolute times.
- **Step** is `auto` or a duration.
- The fields also show on an instant result, and they do not show on a REST result.
- On a narrow screen, both fields stay visible. A long value shows its end when its field has focus.

The focus keys are the keys of `WHERE` and `ORDER BY`. `Tab` changes the field. Click a field to move the focus to it. Press `Esc` or click the grid to move the focus back to the grid.

Press `Enter` in a field to run the expression again with the clause. SQLN sends the text with the clause added, and it replaces the result of the same tab number. The editor text and its marks do not change.

Typing in a field runs nothing. An invalid value shows the error, and SQLN runs nothing. The range bar runs only PromQL.

The summary of the result shows the window, for example `36 rows · over 1h · step 5m`.

## Read-only connections

The read-only flag of the connection refuses writes:

- PromQL always passes. The language reads only.
- A REST request passes only when its method and path are on the fixed read list of SQLN. `GET /api/v1/targets` passes. A write path does not.
- A production connection asks before a REST request outside the read list.

The read list is:

- `GET` and `HEAD`: `/api/v1/query`, `query_range`, `series`, `labels`, `label/<name>/values`, `metadata`, `targets`, `rules`, `alerts`, `query_exemplars`, `format_query`, `parse_query`, and `/api/v1/status/...`.
- `POST`: `/api/v1/query`, `query_range`, `series`, `labels`, `label/<name>/values`, `query_exemplars`, `format_query`, and `parse_query`.

There are no transactions. A run with `--single-transaction` refuses a Prometheus connection.

## Stop a request

Press the stop key (`Ctrl+W x`) to cancel the current request. SQLN drops the request, and the server cancels the query when it writes its answer.

Each request has its own cancel token. A stop cancels only the current request, and the rest of the console stays usable.

## AI completion and MCP

The AI completion reads the syntax guide of Prometheus. It completes metric names, label names, keywords, and functions with their signatures, and it suggests `OVER`, `AT`, and `STEP` at the end of an expression. The first version completes no REST request.

Completion keeps `:` in recording rule names. It uses an `__name__` matcher if a metric name needs quotes.

Run `sqln help prometheus` to print the same syntax guide in the terminal. In an MCP session, the prompt of the server tells the model to follow the Prometheus syntax for a Prometheus connection.

The agent reads PromQL as a read language. It reads a REST request with the same read list as the console.

## Troubleshooting

| Message or symptom | Cause | What to do |
|---|---|---|
| The server is not a Prometheus server | `GET /api/v1/status/buildinfo` did not answer a success status | Check the host and the port. |
| SQLN cannot read the version of the server | The account cannot read the build information | The console and the explorer use the endpoints that the account can read. Use an account with the `status` permission to remove the note. |
| The server answered with HTTP status 401 | The user, the password, or the token is wrong | Check the **Sign in with** choice and the secret. |
| The server answered with HTTP status 403 | The account cannot read the endpoint | Use an account with the permission of the metric or the request. |
| This connection is read only, and this request can write | A REST request outside the read list | Turn off **Read only**, or run a path of the read list. |
| The range bar runs only PromQL expressions | A REST request in the range bar | The range bar acts on PromQL only. |
| The server sent an answer that SQLN cannot read | An error body or an HTML page | Check the answer in the command history, and check that the address is a Prometheus API. |
| `STEP` needs `OVER` | A clause with `STEP` and without `OVER` | Add `OVER <duration>` before `STEP`. |
| No samples, but the metric exists | The window is empty, or the labels do not match | Widen the window, and run the metric name alone to see its labels. |

## Limits

- The test stack uses Prometheus 3. Prometheus 2.x, Mimir, Thanos, and VictoriaMetrics should work, but no test covers them.
- The memory limit covers the answer body and its decoded JSON. SQLN reports a resource error if either exceeds the remaining limit.
- Backtick strings have no color, and they can confuse the splitter.
- `AT` works only in the clause and in REST. The range bar does not choose the instant.
- SQLN does not complete label values.
- A target without `job` or `instance` uses an empty part in its name.
- There is no import, no parameters, no transactions, no click sort, and no rows tab.
