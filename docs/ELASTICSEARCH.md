# Elasticsearch and OpenSearch guide

This guide shows how to work with Elasticsearch and OpenSearch in SQLN. One connection type serves both products. A console accepts REST requests in the form of the Kibana console, and SQL statements.

## Contents

- [Connect](#connect)
- [Configure the connection](#configure-the-connection)
- [Connection texts and options](#connection-texts-and-options)
- [Explore the indices](#explore-the-indices)
- [Write requests](#write-requests)
- [Write SQL](#write-sql)
- [Results](#results)
- [Index tabs](#index-tabs)
- [Import](#import)
- [Read-only connections](#read-only-connections)
- [Stop a request](#stop-a-request)
- [AI completion and MCP](#ai-completion-and-mcp)
- [Troubleshooting](#troubleshooting)
- [Limits](#limits)

## Connect

```sh
sqln 'elasticsearch://elastic@localhost:9200'
sqln 'opensearch://admin@search.example.com'
sqln 'elasticsearch://:<api-key>@search.example.com?auth=apikey'
sqln 'elasticsearch://elastic@?cloud_id=my-deployment:dXMtZWFzdC0x...'
```

- `elasticsearch://` and `opensearch://` open the same type. The default port is 9200. A connection has no database.
- Without a user, the server must run without security, or use an API key.
- `auth=apikey` reads the password as an API key. Use the encoded key, which the server sends in `Authorization: ApiKey`.
- `cloud_id=` gives the host and the port of an Elastic Cloud deployment. A Cloud ID always uses TLS, so the text has no host.
- SQLN reads `GET /` at each connection. The answer tells the product, which chooses the SQL endpoint. An account without the `monitor` privilege cannot read `GET /`; SQLN then sends `SELECT 1` to the OpenSearch SQL endpoint. When it answers, SQL statements use it. Otherwise they use the Elasticsearch endpoint. A note tells which one.
- SQLN supports Elasticsearch 8 and newer, and OpenSearch 2 and newer. An older version connects with a note.

TLS uses the rules of the other HTTP connections: without a TLS choice, a local address uses no TLS, and a remote address uses verified TLS. SQLN does not try again without TLS.

## Configure the connection

In the navigator, press `a` to add a connection, then choose **Elasticsearch/OpenSearch** in **Type**. The form has the sections **General**, **Address**, **Credentials**, **Security**, and **Options**.

![General section of a new Elasticsearch connection with the Elasticsearch type and a name](images/elasticsearch-form-general.png)

| Field | Value | Notes |
|---|---|---|
| **Type** | Elasticsearch/OpenSearch | The icon in the navigator is `es`. |
| **Name** | Any name, such as `search-prod` | Unique in its scope. |
| **Folder** | Optional | Groups connections in the explorer. |
| **Scope** | Project or Global | A project connection is saved in `.sqln/config.json`. |

The **Address** section holds the server or a Cloud ID:

![Address section with the host and port of an Elasticsearch server](images/elasticsearch-form-address.png)

| Field | Default | Notes |
|---|---|---|
| **Cloud ID** | Empty | The Cloud ID of an Elastic Cloud deployment. It gives the host and the port, and it hides **Host** and **Port**. It always uses TLS. |
| **Host or socket** | Empty | The host name or IP address. Leave it empty when you use a Cloud ID. |
| **Port** | 9200 | The HTTP port of the server. |

The **Credentials** section chooses how SQLN authenticates:

![Credentials section with an API key](images/elasticsearch-form-credentials.png)

| Field | Notes |
|---|---|
| **Sign in with** | **User and password** (default) or **API key**. |
| **User** | The user of HTTP Basic authentication. It hides with an API key. |
| **Password** | The password, or the encoded API key. |
| **Credential** | **Session only** keeps the secret in memory. **System vault** saves it in the Keychain or Secret Service. |

- Use **API key** with the encoded key, which the server sends in `Authorization: ApiKey`. It hides **User**, because an API key needs no user.
- A server without security needs neither a user nor an API key.

The **Security** section holds the TLS files. The **Options** section holds the shared settings:

| Field | Default | Notes |
|---|---|---|
| **Pool limit** | 5 | The number of HTTP connections. |
| **Read only** | Off | Runs only the read list. See [Read-only connections](#read-only-connections). |
| **Production** | Off | Asks before each statement outside the read list. |

## Connection texts and options

The command line and the URI entry of the form accept the same connection text:

```text
elasticsearch://elastic:secret@search.example.com:9200
opensearch://admin:secret@search.example.com:9200
elasticsearch://:<api-key>@search.example.com?auth=apikey
elasticsearch://elastic@?cloud_id=my-deployment:dXMtZWFzdC0x...
```

| Part | Values |
|---|---|
| Scheme | `elasticsearch` or `opensearch`. They open the same type. |
| User and password | Optional. The password is percent-encoded. |
| Host and port | The HTTP address. The default port is 9200. A Cloud ID text has no host. |
| `auth` | `apikey` reads the password as an API key. |
| `cloud_id` | The Cloud ID of an Elastic Cloud deployment. It replaces the host and the port, and it always uses TLS. |

`config.json` keeps the settings under the connection:

| Key | Meaning |
|---|---|
| `host`, `port`, `username` | The server and the user. |
| `elasticAuth` | `basic` or `apikey`. |
| `cloudId` | The Cloud ID. It wins over `host` and `port`. |

The secret stays in the vault. **Cloud ID** and **Host** are exclusive: a text cannot hold both.

## Explore the indices

The explorer shows one schema, `indices`:

![Explorer with the indices alias, a data stream, and the schema of Elasticsearch](images/elasticsearch-explorer.png)

The list holds the indices, the aliases, and the data streams in alphabetical order. An alias and a data stream show as views. The hidden indices, the system indices, and the backing indices of a data stream start with a dot, and they stay out of the list. A request can still read them.

The structure tab of an index shows its fields (`_mapping`), with the sub-fields such as `name.keyword`. The structure of the connection shows `_cat/indices`. A structure has one page.

## Write requests

A line with an HTTP method and exactly one path starts a request: `GET`, `HEAD`, `POST`, `PUT`, `DELETE`, or `PATCH`, in upper or lower case. The path can start without `/`, as in Kibana. The lines after it are the JSON body. The body ends when its brackets close and the next line does not start with `{` or `[`.

```text
GET _cat/indices?format=json

GET /orders/_search
{
  "query": {"match": {"status": "FAILED"}},
  "sort": [{"created": "desc"}],
  "size": 20
}

POST /orders/_bulk
{"index": {"_id": "1"}}
{"status": "NEW"}

DELETE /orders/_doc/1
```

- A `_bulk` or `_msearch` body has one JSON value on each line. SQLN sends it as NDJSON.
- `"""…"""` is a text on more lines, as in Kibana. SQLN sends it as a JSON string.
- Comments are `#`, `//`, `--`, and `/* */`. Do not put a comment on the line of the method: that line must hold only the method and the path.
- A path cannot hold `#`; write `%23`. It cannot hold `\`, or `.` or `..` as a part.

## Write SQL

Any other text is SQL. A `;` or the next request line ends a statement. A text without its closing `'` or `"""` also ends at the next request line. A line with more than a method and a path, such as `DELETE /orders # old` or `POST /orders/_bulk ;`, is SQL too, so it never runs as a request. It ends at its line end when it holds a `;`. **Run selection** reads only the selected text, so a selected line with only a method and a path is a request. A line that starts with `DELETE FROM` is SQL. Elasticsearch runs it with `_sql`, and OpenSearch with `_plugins/_sql`.

```sql
SELECT status, COUNT(*) AS orders FROM orders GROUP BY status;
```

- SQLN reads the pages of the answer with a cursor until the end or the row cap. At the cap, it closes the cursor.
- `:name` parameters work in SQL statements only. A REST request refuses them; write the values in the body.
- ES|QL (`POST /_query`) and PPL (`POST /_plugins/_ppl`) run as requests.

## Results

A `_search` request shows `_index`, `_id`, and `_source`:

![A search grid with the _index, _id, and _source columns](images/elasticsearch-search.png)

An SQL statement shows the columns and the rows of the answer, which the `_sql` endpoint of Elasticsearch or the `_plugins/_sql` endpoint of OpenSearch returns:

![A SQL grid with a status column and an orders count](images/elasticsearch-sql.png)

- A search shows `_index`, `_id`, and `_source`. `_source` is JSON on one line, with the fields in the order of the server.
- Aggregations come in one more row, with `aggregations` in `_id` and their JSON in `_source`.
- When the search found more hits than the grid shows, **Messages** gives the total. Use `size` and `from` in the body to read other hits.
- SQL, ES|QL, and PPL show their columns. A `POST /_sql` request shows its first page: when the answer has more rows, **Messages** tells it, and SQLN asks the server to close the cursor. Write the SQL without the request to read all the rows.
- When shards fail, the search reaches its time limit, or an ES|QL answer is partial, **Messages** tells that the answer is not complete.
- `_count` shows the column `count`. `_mapping` shows `name`, `type`, and `index`.
- A list of objects with plain values, such as `_cat/...?format=json`, shows one column for each key.
- `HEAD` shows the HTTP status.
- Any other answer shows one row with the column `response`. A text answer, such as `_cat` without `format=json`, shows one row for each line.

## Index tabs

`Enter` on an index opens an index tab:

- **Filter** takes a Lucene query string, such as `status:FAILED AND total:>100`.
- **Order** takes a list such as `created:desc,_id`.
- The pages use `from` and `size`. The server refuses hits after `index.max_result_window` (10,000 by default); use a filter or an order to reach them.
- The total uses `_count` with the filter.
- A click on a column header does not sort, because the tab shows `_source` as one column. Write the order in **Order**.

## Import

The import dialog of an index loads CSV, TSV, JSON, or JSON Lines with one `_bulk` request for each batch.

- The index must exist. An alias and a data stream do not take an import.
- The `_id` column of the dialog gives the id of each document. Without it, the server makes the id. The import only adds documents: the server refuses an id that exists.
- Each value goes as text, and the mapping of the index converts it. An empty value is `null`.
- Elasticsearch has no transactions, so **All or nothing** is not available. **By batch** stops at the first batch with refused documents; the other documents of that batch stay saved. **Log errors** writes each refused document to the log and continues, and it does not send the batch again. When a whole request fails, or you stop the import during a request, the import ends. The report gives the lines that the server can have saved.

## Read-only connections

The server does not mark its endpoints as reads, so SQLN has a fixed list. A read-only connection runs only these:

- `GET` and `HEAD`.
- `POST` to `_search`, `_search/template`, `_msearch`, `_msearch/template`, `_count`, `_mget`, `_field_caps`, and `_validate/query`, with or without an index before them.
- `POST` to `<index>/_explain/<id>`, `_search/scroll`, `_query`, `_plugins/_ppl`, and `_plugins/_ppl/_explain`. Any other path after these endpoints is a write, such as `_count/_bulk`.
- `POST` to `_sql`, `_sql/translate`, and `_plugins/_sql` with one JSON object that holds a SQL read, or the cursor of the next page.
- SQL that starts with `SELECT`, `SHOW`, `DESCRIBE`, `DESC`, `WITH`, or `EXPLAIN`.

A production connection asks before each statement out of this list. The auto-refresh repeats only these reads. Outside production, a destructive request, such as `DELETE /orders`, runs without an extra question, as `DROP` does.

## Stop a request

Each request carries `X-Opaque-Id: sqln-<uuid>`. **Stop** finds the task of the request in `_tasks` and cancels it. The account needs the `monitor` and `cancel_task` privileges. Without them, SQLN closes the connection: a search then stops on the server, but a task such as `_reindex` or `_update_by_query` can continue. The statement time limit uses the same path. A write of many documents is not one unit: after a stop or a time limit, some documents can have changed, and **Messages** tells it.

## AI completion and MCP

The AI completion and the MCP agents get a short guide of this syntax (`syntax.Elasticsearch` of `get_context`). Without full access, an agent runs only the reads of the list above.

Without the interface, `sqln help elasticsearch` prints the same guide, `sqln describe <target>` lists the indices, and `sqln describe <target> <index>` writes the sections of the index.

## Troubleshooting

| Symptom | Cause and fix |
|---|---|
| `The server refused the user, the password, or the API key.` | Check the secret and **Sign in with**. An API key must be the encoded key, and the choice must be **API key**. |
| `The Cloud ID is not valid.` | Copy the Cloud ID again from the Elastic Cloud console, with its `name:base64` form. |
| `Use a Cloud ID or a host, not both.` | Clear **Host** when you set a **Cloud ID**; the Cloud ID gives the host. |
| `The server answered with HTTP status 404.` | The path of a request is wrong. Use the Kibana console form, and check the endpoint against the version of the server. |
| `This is the first page, and the answer has more rows.` | A `POST /_sql` request shows one page. Write the SQL without the request prefix to read all the rows with the cursor. |
| `Use a filter or an order to reach the hits after the first 10,000.` | The pages stop at `index.max_result_window`. Add a filter or an order, or raise the setting. |
| `Write the order in Order, such as created:desc,_id.` | A click on a column does not sort an index tab, which shows `_source` as one column. |

## Limits

- No transactions, grid editing, `EXPLAIN` plan, ER diagram, schema compare, or export of all rows.
- No AWS SigV4. Amazon OpenSearch Service needs fine-grained access control with a user and a password.
- A structure tab has one page.
- The local syntax warnings do not check requests or SQL.
- A request body goes to the server as written, without other checks than valid JSON.
