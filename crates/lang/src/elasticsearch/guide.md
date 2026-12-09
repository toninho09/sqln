# SQLN Elasticsearch and OpenSearch language

An Elasticsearch or OpenSearch connection accepts REST requests in the form of the Kibana console, and SQL statements.

## REST requests

A line with an HTTP method and exactly one path starts a request: `GET`, `HEAD`, `POST`, `PUT`, `DELETE`, or `PATCH`. The method can be in lower case. The lines after it are the JSON body. The body ends when its brackets close and the next line does not start with `{` or `[`. A `_bulk` or `_msearch` body has one JSON value on each line.

GET _cat/indices?format=json
GET /orders/_search
{"query": {"match": {"status": "FAILED"}}, "size": 20}
GET /orders/_doc/42
POST /orders/_count
{"query": {"range": {"total": {"gt": 100}}}}
PUT /orders/_doc/42
{"status": "PAID"}
POST /orders/_bulk
{"index": {"_id": "1"}}
{"status": "NEW"}
POST /_query
{"query": "FROM orders | STATS total = SUM(total) BY status"}

`"""…"""` is a text on more lines, as in Kibana. Comments are `#`, `//`, `--`, and `/* */`. A path cannot hold `.` or `..` as a part, or `\`. Do not put a comment on the line of the method.

## SQL

Any other text is SQL. A `;` ends a statement. Elasticsearch runs it with `_sql`, and OpenSearch with `_plugins/_sql`. A line that starts with `DELETE FROM` is SQL.

SELECT status, COUNT(*) FROM orders GROUP BY status;

## Results

- A search shows the columns `_index`, `_id`, and `_source`, with `_source` as JSON. Aggregations come in one more row, with `aggregations` in `_id`.
- SQL, ES|QL, and PPL show their columns.
- A list of objects, such as `_cat/...?format=json`, shows one column for each key.
- Any other answer shows one row with the column `response`.
