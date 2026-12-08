# SQLN Prometheus language

A Prometheus connection runs PromQL expressions, and requests to the HTTP API of the
server. The server computes each query, and SQLN shows one row per sample of the
answer. The tables of the explorer come from the API, not from a catalog of SQL.

## PromQL

The console takes PromQL. A blank line separates two expressions. A line with `#` is a
comment, and it belongs to the statement under it.

up
up{job="prometheus", instance="localhost:9090"}
rate(http_requests_total[5m])
sum by (job) (rate(node_cpu_seconds_total{mode!="idle"}[5m]))
histogram_quantile(0.9, sum by (le) (rate(http_request_duration_seconds_bucket[10m])))
count(count by (job) (up)) OVER 1h

A selector goes inside `{}`, with a comma between the labels. A range goes inside `[]`,
such as `[5m]`. A subquery goes inside `[]` with a `:`, such as `[1h:1m]`.

## The window clause

The clause at the end of an expression chooses the window of the query. Without a
clause, SQLN sends an instant query for the current time.

`OVER` with a duration queries a range that ends now:

up OVER 5m
rate(x[5m]) OVER 1h30m

`OVER` with two times queries a range between them. A time is RFC 3339, such as
`2026-12-01T00:00:00Z`, or Unix seconds, such as `1700000000`:

up OVER 2026-12-01T00:00:00Z..2026-12-02T00:00:00Z

`STEP` sets the step of the range. A step is a duration:

up OVER 1d STEP 10m
up OVER 2026-12-01T00:00:00Z..2026-12-02T00:00:00Z STEP 10m

Without `STEP`, the step keeps the range at 240 points or fewer, rounded up to a full
step: 1, 2, 5, 10, 15, or 30 of a second, of a minute, or of an hour, then 1 day or
1 week.

`AT` with a time queries one instant:

up AT 1700000000
up AT 2026-12-01T00:00:00Z

The clause words are the upper case words `OVER`, `STEP`, and `AT`. A word of an
expression with the same name stays in the expression. A clause word inside quotes,
inside `{}`, or inside `()` and `[]` does not count.

Durations use the units of Prometheus: `ms`, `s`, `m`, `h`, `d`, `w`, and `y`, alone
or together, such as `5m`, `1h30m`, or `1d`. The year has 365 days and the week has
7 days.

## REST requests

A line with an HTTP method and exactly one path starts a request: `GET`, `HEAD`,
`POST`, `PUT`, `DELETE`, or `PATCH`. The method can be in lower case. The lines after
it are the body. The body ends when its brackets close and the next line does not
start with `{` or `[`.

GET /api/v1/labels
GET /api/v1/query?query=up
GET /api/v1/targets?state=any
POST /api/v1/query
{"query": "up", "time": "2026-12-01T00:00:00Z"}
POST /api/v1/query_range
{"query": "up", "start": 1700000000, "end": 1700000300, "step": "15s"}

An object with strings, numbers, booleans, or lists of these values goes as form
fields. A list repeats the field name for each value. Other bodies use
`Content-Type: application/json`. Put comments before the method, not on its line.

## Read requests

On a read-only connection, SQLN sends only the requests of this list. PromQL always
reads. A request outside the list asks for a confirmation, as the write requests of
the other sources do.

- `GET` and `HEAD` read: `/api/v1/query`, `query_range`, `series`, `labels`,
  `label/<name>/values`, `metadata`, `targets`, `rules`, `alerts`, `query_exemplars`,
  `format_query`, `parse_query`, and `/api/v1/status/...`.
- `POST` reads: `/api/v1/query`, `query_range`, `series`, `labels`,
  `label/<name>/values`, `query_exemplars`, `format_query`, and `parse_query`.

## The explorer

The explorer shows four lists side by side, with no schema tab. Each item of a list is
a relation of the catalog.

- `metrics`: one item per metric name.
- `targets`: one item per target, with the name `job/instance`, such as
  `prometheus/localhost:9090`.
- `rules`: one item per rule name.
- `alerts`: one item per alert, with the name `alertname/instance`.

Enter on an item opens the structure tab. The tab never shows rows.

- A metric shows its labels as the columns, and the metadata `type`, `help`, and
  `unit` under Statistics.
- A target shows its labels, its health, and its scrape state.
- A rule shows its group, its query, its labels, and its state.
- An alert shows its labels, its annotations, its state, and its value.

## Results

A query shows one row per sample. The columns are `__name__`, the labels in
alphabetical order, `time` in UTC, and `value` as the server sent it. A scalar or a
string result shows `time` and `value`. A list of label names shows the column
`label`. Any other answer shows one row with the column `response`.

## The range bar

Each result of a PromQL expression has a range bar with two fields, Range and Step.
The fields hold the parts of the clause of the query.

- Range: empty for an instant query now, a duration such as `1h` for the range that
  ends now, or two times with `..` between them.
- Step: `auto`, or a duration such as `1m`.

`Tab` moves between the fields. `Enter` runs the query again with the clause, and
replaces the result of the same tab. The text of the editor does not change. An
invalid value shows an error in the field, and SQLN sends nothing.

## Read-only connections

A read-only connection sends each PromQL expression, and only the REST requests of
the read list. SQLN refuses any other request before it sends it.

## Stop a request

Stop drops the running request. The server sees the closed connection and cancels the
query. Stopping does not close the console.

## Limits

- No import, no parameters, no transactions, and no tab of rows.
- No order of the rows by a click of the column.
- A string in backticks has no color, and it can confuse the split of the statements.
- `AT` works in the clause and in REST requests, not in the range bar.
- The values of the labels are not completed.
