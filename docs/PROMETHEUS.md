# Prometheus guide

SQLN talks to a Prometheus server with PromQL and with the REST API of the server. A console of a Prometheus connection takes both: a line with a method and one path is a REST request, and the rest is a PromQL expression. SQLN sends each expression over the HTTP API of the server and turns the samples into a grid.

The console supports the read paths of the API. There is no import, no parameters, no transactions, and no click sort.

## Contents

- [Connect](#connect)
- [Explore the lists](#explore-the-lists)
- [Write requests](#write-requests)
- [Write PromQL](#write-promql)
- [Results](#results)
- [Range bar](#range-bar)
- [Read-only connections](#read-only-connections)
- [Stop a request](#stop-a-request)
- [AI completion and MCP](#ai-completion-and-mcp)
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
sqln 'prometheus://host:9090?header=X-Scope-OrgID:team'
```

Do not set `Authorization` with `header=`. Use `auth=header` and enter the value as the password. SQLN does not save it in `config.json`.

The connection form has a **Sign in with** choice: **User and password**, **Bearer token**, or **Authorization header**. With a token or a header value, SQLN hides **User**, and **Password** holds the secret. The separate **Header** field is optional in all three modes.

SQLN uses the TLS rules of every network connection. See [TLS](SECURITY.md#tls).

## Explore the lists

In the navigator, a Prometheus connection shows four lists side by side: `metrics`, `targets`, `rules`, and `alerts`.

| List | Items | Source |
|---|---|---|
| `metrics` | Metric names | `/api/v1/label/__name__/values` |
| `targets` | `job/instance` of each active target | `/api/v1/targets?state=any` |
| `rules` | Rule names | `/api/v1/rules` |
| `alerts` | `alertname/instance` of each alert | `/api/v1/alerts` |

A target without `job` or `instance` uses an empty part in its name.

Press `Enter` on an item to open its structure tab:

- A metric shows its labels as columns. It shows the available metadata under `metadata.type`, `metadata.help`, and `metadata.unit`.
- A target shows its labels, the scrape URL, the health, the last scrape, and the error.
- A rule shows its group, file, type, query, labels, annotations, and health.
- An alert shows its labels, annotations, state, start time, and value.

A fifth list, `labels`, feeds the autocomplete of label names. SQLN keeps it out of the explorer, the describe output, the AI context, and the agent objects.

A rows tab does not exist. Pressing `Enter` on the rows tab of a Prometheus result shows a message.

## Write requests

A line with a method and one path starts a REST request, with the same request syntax as the Elasticsearch console. Start the body on the next line. A blank line outside the body brackets separates the request from the next statement:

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

## Write PromQL

The rest of the console is PromQL. A blank line separates two expressions, and `#` starts a comment:

```text
rate(http_requests_total[5m])

sum by (job) (up)
```

Add a clause at the end of the text to read a window instead of the instant. The clause stays outside parentheses, brackets, and strings:

| Clause | Meaning |
|---|---|
| `OVER 1h` | The last hour, with the auto step. |
| `OVER 1h STEP 5m` | The last hour, with a step of 5 minutes. |
| `OVER 2026-12-01T00:00:00Z..2026-12-02T00:00:00Z STEP 10m` | An absolute window, with a step of 10 minutes. |
| `AT 1700000000` | One instant, at a Unix time. |

- A relative window uses a PromQL duration, such as `5m`, `1h30m`, or `1d`.
- An absolute time uses RFC 3339, such as `2026-12-01T00:00:00Z`, or Unix seconds, such as `1700000000`.
- A window with a step reads `/api/v1/query_range`. A window without a step uses the auto step.
- `STEP auto` gives at most 240 points per series, including the first point. It rounds the step up to a whole unit.
- `OVER` and `AT` do not go together. `STEP` needs `OVER`.

SQLN does not complete label values.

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

## Range bar

Every PromQL result shows two fields above the grid: **Range** and **Step**.

- **Range** empty means an instant at the current time. `1h` means the last hour. `A..B` means absolute times.
- **Step** is `auto` or a duration.
- The fields also show on an instant result, and they do not show on a REST result.
- On a narrow screen, both fields stay visible. A long value shows its end when its field has focus.

The focus keys are the keys of `WHERE` and `ORDER BY`. `Tab` changes the field. Click a field to move the focus to it. Press `Esc` or click the grid to move the focus back to the grid.

Press `Enter` in a field to run the expression again with the clause. SQLN sends the text with the clause added, and it replaces the result of the same tab number. The editor text and its marks do not change.

Typing in a field runs nothing. An invalid value shows the error, and SQLN runs nothing. The range bar runs only PromQL.

The summary of the result shows the window, for example `1h · step 1m · 240 points`.

## Read-only connections

The read-only flag of the connection refuses writes:

- PromQL always passes. The language reads only.
- A REST request passes only when its method and path are on the fixed read list of SQLN. `GET /api/v1/targets` passes. A write path does not.
- A production connection asks before a REST request outside the read list.

There are no transactions. A run with `--single-transaction` refuses a Prometheus connection.

## Stop a request

Press the stop key to cancel the current request. SQLN drops the request, and the server cancels the query.

Each request has its own cancel token. A stop cancels only the current request, and the rest of the console stays usable.

## AI completion and MCP

The AI completion reads the syntax guide of Prometheus. It completes metric names, label names, keywords, and functions with their signatures, and it suggests `OVER`, `AT`, and `STEP` at the end of an expression. The first version completes no REST request.

Completion keeps `:` in recording rule names. It uses an `__name__` matcher if a metric name needs quotes.

Run `sqln help prometheus` to print the same syntax guide in the terminal. In an MCP session, the prompt of the server tells the model to follow the Prometheus syntax for a Prometheus connection.

The agent reads PromQL as a read language. It reads a REST request with the same read list as the console.

## Limits

- The test stack uses Prometheus 3. Prometheus 2.x, Mimir, Thanos, and VictoriaMetrics should work, but no test covers them.
- The memory limit covers the answer body and its decoded JSON. SQLN reports a resource error if either exceeds the remaining limit.
- Backtick strings have no color, and they can confuse the splitter.
- `AT` works only in the clause and in REST. The range bar does not choose the instant.
- SQLN does not complete label values.
- A target without `job` or `instance` uses an empty part in its name.
- There is no import, no parameters, no transactions, no click sort, and no rows tab.
