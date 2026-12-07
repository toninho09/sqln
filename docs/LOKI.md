# Grafana Loki

Connect with `loki://localhost:3100`. A Loki connection has no database or transactions.
Use `sslmode=verify-full` and `sslrootcert=/path/to/ca.crt` for a server with a private CA.

## Sign in

- **User and password** sends HTTP Basic authentication.
- **Bearer token** sends the password as a bearer token. In a URI, use `auth=bearer`.
- **Authorization header** sends the password as the full header value. In a URI, use `auth=header`.
- **Header** adds a separate header, such as `X-Scope-OrgID: team`. In a URI, use `header=X-Scope-OrgID%3A%20team`.

## Query logs

```text
{job="api"} |= "error" OVER 1h LIMIT 100
count_over_time({job="api"}[5m]) OVER 1h STEP 1m
GET /loki/api/v1/labels
```

A log query without `OVER` reads the last hour. With `AT`, it reads the hour before that time.
A metric query without `OVER` reads one instant. `AT` sets that instant.
If you omit `LIMIT`, Loki uses its server default.

A non-live log grid shows one column for each label, then `time` and `line`. Missing labels show `NULL`.
A metric result shows samples with their labels, time, and value.
In the range bar, edit **Range**, **Step**, or **Limit**. Press Enter to run the query again.
**Step** sets the interval of metric samples. **Limit** bounds the number of log lines.
If **Range** is empty, the query keeps its `AT` time.

## Follow new lines

```text
{job="api"} |= "error" LIMIT 50 TAIL
```

`LIMIT` sets the backlog size. **Stop** ends the live result. `TAIL` works only in the console.
To extract the `TAIL` label before a clause or at the end, use `TAIL="TAIL"`.
Before another pipeline stage, a bare `TAIL` also extracts the label.
If Loki drops entries, SQLN shows a warning. Run a range query to read the missing entries.
The live grid has three columns: `time` (UTC), `line`, and `labels`.
The `labels` cell shows all labels for that line, including labels from `| json` or `| logfmt`.
SQLN lists them by name, for example `env="prod", job="api"`.
Select the cell and press Enter to read the full value.

![Loki live grid at 80×24 with time, line, and labels columns](images/loki-tail.png)

## Explore and complete

The explorer shows `streams`, `labels`, `rules`, and `alerts`. Rules and alerts can be empty when the ruler is off.
Open an item to see its structure. Loki has no rows tab.
The editor completes label names and values from the catalog. It does not send a request for each completion.

Run `sqln help loki` for the LogQL clauses, REST syntax, and read-only request list.
The integration tests use Loki 3. Run `make test-integration DB=logs` to test with the server.
