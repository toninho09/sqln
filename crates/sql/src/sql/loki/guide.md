# SQLN Loki language

A Loki connection runs LogQL expressions, and requests to the HTTP API of the server.
The server computes each query, and SQLN shows one row per log line or per sample of
the answer. The tables of the explorer come from the API, not from a catalog of SQL.

## LogQL

The console takes LogQL. A blank line separates two expressions. A line with `#` is a
comment, and it belongs to the statement under it.

{job="api"}
{job="api"} |= "error"
{job="api"} | json | line_format "{{.msg}}"
sum by (job) (rate({job="api"} |= "error" [5m]))
count_over_time({job="api"}[1h])

A log query returns the log lines. A metric query, such as `count_over_time` or
`sum by (...) (rate(...))`, returns samples.

## The clause

The clause at the end of an expression sets the time window, the maximum number of
rows, and the live mode. Without a clause, SQLN sends the query with the default
window and the default limit of the server.

`OVER` with a duration queries a range that ends now:

{job="api"} |= "error" OVER 5m
count_over_time({job="api"}[5m]) OVER 1h30m

`OVER` with two times queries a range between them. A time is RFC 3339, such as
`2026-12-01T00:00:00Z`, or Unix seconds, such as `1700000000`:

{job="api"} OVER 2026-12-01T00:00:00Z..2026-12-02T00:00:00Z

`STEP` sets the step of a metric query. Without `STEP`, the step keeps the range at
240 points or fewer. `STEP` needs `OVER`:

sum(rate({job="api"} |= "error" [5m])) OVER 1d STEP 10m

`AT` sets the instant for a metric query. A log query without `OVER` reads the last hour.
With `AT`, a log query reads the hour before that time:

{job="api"} AT 1700000000

`LIMIT` sets the maximum number of rows of a log query. The server returns the newest
rows first, up to the limit. The default is the default of the server, 5000 in Loki 3:

{job="api"} |= "error" LIMIT 100
{job="api"} |= "error" OVER 1h LIMIT 100

`TAIL` at the end starts a live query: the server sends each new log line, and SQLN
shows the rows until you stop the query. `LIMIT` before `TAIL` sets the number of old
rows that the server sends first. `TAIL` needs no `OVER` or `AT`:

{job="api"} |= "error" TAIL
{job="api"} |= "error" LIMIT 1000 TAIL

A live result has `time`, `line`, and `labels` columns. The `labels` cell includes all
labels Loki sends for that line, including labels from the pipeline.

The clause words are the upper case words `OVER`, `STEP`, `AT`, `LIMIT`, and `TAIL`.
A word of an expression with the same name stays in the expression. A clause word
inside quotes, inside `{}`, or inside `()` and `[]` does not count. After `| json` or
`| logfmt`, a final `TAIL` starts a live query. Before another pipeline stage, a
bare `TAIL` extracts the label. Use `TAIL="TAIL"` to extract it before a clause
or at the end.

Durations use the units `ms`, `s`, `m`, `h`, `d`, `w`, and `y`, alone or together, such
as `5m`, `1h30m`, or `1d`. The year has 365 days and the week has 7 days. The ranges
inside `[]` of LogQL use the units of Loki, and SQLN sends them as they are.

## REST requests

A line with an HTTP method and exactly one path starts a request: `GET`, `HEAD`,
`POST`, `PUT`, `DELETE`, or `PATCH`. The method can be in lower case. The lines after
it are the body. The body ends when its brackets close and the next line does not
start with `{` or `[`.

GET /loki/api/v1/labels
GET /loki/api/v1/label/job/values
GET /loki/api/v1/series?match[]={job="api"}
POST /loki/api/v1/query_range
{"query": "{job=\"api\"} |= \"error\"", "start": 1700000000, "end": 1700000300, "limit": 100}

An object with strings, numbers, booleans, or lists of these values goes as form
fields. A list repeats the field name for each value. Other bodies use
`Content-Type: application/json`. Put comments before the method, not on its line.

## Read requests

On a read-only connection, SQLN sends only the requests of this list. LogQL always
reads. A request outside the list asks for a confirmation, as the write requests of
the other sources do.

- `GET` and `HEAD` read: `/loki/api/v1/query`, `query_range`, `labels`, `series`,
  `rules`, `index/stats`, `label/<name>/values`, `/loki/api/v1/status/...`, and
  `/prometheus/api/v1/rules` and `alerts`.
- `POST` reads: `/loki/api/v1/query`, `query_range`, `series`, `labels`, and
  `label/<name>/values`.

## The explorer

The explorer shows four lists side by side, with no schema tab. Each item of a list is
a relation of the catalog.

- `streams`: one item per stream, with the name of its labels, such as
  `{job="api"}` or `{app="web", env="prod"}`.
- `labels`: one item per label name.
- `rules`: one item per rule name. The list is empty when the server has no ruler.
- `alerts`: one item per alert. The list is empty when the server has no ruler.

Enter on an item opens the structure tab. The tab never shows rows.

- A stream shows its labels as the columns, with the values of each label.
- A label shows its values.
- A rule shows its group, its query, its labels, and its state.
- An alert shows its labels, its annotations, its state, and its value.

## Results

A log query shows one row per log line. The columns are the labels of the answer in
alphabetical order, `time` in UTC, and `line`. A label with no value in a stream shows
`NULL`. The keys of a parser, such as `| json` or `| logfmt`, are labels of the line.

A metric query shows one row per sample. The columns are the labels in alphabetical
order, `time` in UTC, and `value` as the server sent it. A scalar or a string result
shows `time` and `value`. A list of label names shows the column `value`. Any other
answer shows one row with the column `response`.

## The range bar

Each result of a log query or of a metric query has a range bar with three fields:
Range, Step, and Limit. The fields hold the parts of the clause of the query.

- Range: empty to keep `AT` or the default window, a duration such as `1h` for
  the range that ends now, or two times with `..` between them.
- Step: `auto`, or a duration such as `1m`. The server uses it for a metric query
  only.
- Limit: a number, or empty for the default of the server. The server uses it for a
  log query only.

`Tab` moves between the fields. `Enter` runs the query again with the clause, and
replaces the result of the same tab. The text of the editor does not change. An
invalid value shows an error in the field, and SQLN sends nothing. A live result and
a REST request have no range bar.

## Read-only connections

A read-only connection sends each LogQL expression, the live queries, and only the
REST requests of the read list. SQLN refuses any other request before it sends it.

## Stop a query

Stop drops the running request, and it ends a live query. The server sees the closed
connection and cancels the query. Stopping does not close the console.

## Limits

- No import, no parameters, no transactions, and no tab of rows.
- No order of the rows by a click of the column.
- A string in backticks has no color, and it can confuse the split of the statements.
- `AT` works in the clause and in REST requests, not in the range bar.
- The completion of the label values uses the streams of the explorer, so a value of a
  label with no stream is not completed.
