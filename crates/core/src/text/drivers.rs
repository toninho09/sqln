//! Redis, Databricks, ClickHouse, Trino, libSQL, MongoDB, and DuckDB.

/// The refusal of a transaction command on a source without transactions.
pub const NO_TRANSACTIONS: &str =
    "This connection does not support transactions. Run each statement alone.";
pub const FORM_REDIS_DATABASE: &str = "The Redis database must be a number.";
pub const FORM_REDIS_SCHEMAS: &str = "Each Redis database must be a number.";
pub const DATABRICKS_BAD_WAREHOUSE: &str =
    "The warehouse id must have only letters and digits. Copy it from the SQL warehouse page.";
pub const DATABRICKS_READ_ONLY: &str = "This connection is read only. Databricks keeps no session state, so SQLN refuses the write here.";
pub const DATABRICKS_NO_TOKEN: &str =
    "A Databricks connection needs a personal access token. Type the token in the password field.";
pub const DATABRICKS_REFUSED: &str =
    "Databricks refused the token. Make a new personal access token and try again.";
pub const DATABRICKS_NO_SUCH_WAREHOUSE: &str =
    "Databricks does not know this warehouse id. Copy the id from the SQL warehouse page.";
pub const DATABRICKS_CANCELED: &str = "Databricks canceled the statement.";
pub const DATABRICKS_CLOSED: &str =
    "Databricks closed the statement before SQLN read its result. Run it again.";
pub const DATABRICKS_BAD_ANSWER: &str = "Databricks sent an answer that SQLN cannot read.";
pub const DATABRICKS_UNSAFE_LINK: &str =
    "Databricks sent a result link without TLS. SQLN does not download it.";
pub fn databricks_status(status: u16) -> String {
    format!("Databricks answered with HTTP status {status}.")
}
pub fn databricks_chunk_too_large(bytes: u64, limit: usize) -> String {
    format!(
        "A result part of Databricks has {bytes} bytes, and the memory limit is {limit} bytes. Add LIMIT, or increase the memory limit."
    )
}
pub const DATABRICKS_NO_WAREHOUSE: &str =
    "A Databricks connection needs a warehouse id. Set warehouse=<id>.";
pub const CLICKHOUSE_REFUSED: &str =
    "ClickHouse refused the user or the password. Check them and try again.";
pub const CLICKHOUSE_BAD_ANSWER: &str = "ClickHouse sent an answer that SQLN cannot read.";
pub fn clickhouse_status(status: u16) -> String {
    format!("ClickHouse answered with HTTP status {status}.")
}
pub const TRINO_REFUSED: &str = "Trino refused the user or the password. Check them and try again.";
pub const TRINO_BAD_ANSWER: &str = "Trino sent an answer that SQLN cannot read.";
pub const TRINO_CANCELED: &str = "Trino canceled the query.";
pub const TRINO_NEEDS_TLS: &str =
    "Trino takes a password only over TLS. Turn on TLS, or remove the password.";
pub const POSTGRES_LACKS_BACKEND_FUNCTION: &str = "This server speaks the PostgreSQL protocol but lacks a PostgreSQL function, so it is not PostgreSQL. On CockroachDB, run CANCEL QUERY or CANCEL SESSION in a console.";
pub const TRINO_NO_CATALOG: &str =
    "A Trino connection needs a catalog to show its tables. Set the catalog in the connection.";
pub const TRINO_READ_ONLY: &str =
    "This connection is read only. Trino keeps no session state, so SQLN refuses the write here.";
pub fn trino_status(status: u16) -> String {
    format!("Trino answered with HTTP status {status}.")
}
/// The refusal of a socket for a source that `Engine::accepts_socket` refuses.
pub fn socket_refused(source: &str) -> String {
    format!("A {source} connection needs a host name, not a socket.")
}
pub const LIBSQL_NO_DATABASE: &str =
    "A libSQL connection has no database. Each database has its own URL.";
pub const LIBSQL_READ_ONLY: &str = "This connection is read only. The libSQL server has no read-only session, so SQLN refuses the write here.";
pub const LIBSQL_REFUSED: &str =
    "The libSQL server refused the token. Make a new token and try again.";
pub const LIBSQL_BAD_ANSWER: &str = "The libSQL server sent an answer that SQLN cannot read.";
pub const LIBSQL_CANCELED: &str = "SQLN stopped the wait for the libSQL server. The server can complete the statement, and SQLN closed the session.";
pub const LIBSQL_OTHER_HOST: &str = "The libSQL server sent the session to another host. SQLN does not send the token to another host, so it closed the session. An open transaction ended without a commit. Check the address of the connection.";
pub const LIBSQL_STREAM_CLOSED: &str = "The libSQL server closed the session, because it was idle for too long. An open transaction ended without a commit. Run the statement again.";
pub fn libsql_status(status: u16) -> String {
    format!("The libSQL server answered with HTTP status {status}.")
}
pub fn answer_too_large(source: &str, limit: usize) -> String {
    format!(
        "An answer part of {source} has more than {limit} bytes, the memory limit. Add LIMIT, or increase the memory limit."
    )
}
pub const TLS_FALLBACK_NOTICE: &str =
    "The server does not support TLS. SQLN connected without TLS.";
pub const TLS_PLAIN_REFUSED: &str =
    "The remote server does not support TLS, and SQLN did not connect without TLS.";
pub const TITLE_PLAIN_TLS: &str = "Connection without TLS";
pub const OPTION_CONNECT_WITHOUT_TLS: &str = "Connect without TLS";
pub const PLAIN_TLS_ALLOWED: &str =
    "SQLN connects without TLS until the disconnect. Repeat the action that failed.";
pub const PLAIN_TLS_CANCELED: &str = "SQLN did not connect without TLS.";
pub fn plain_tls_question(connection: &str) -> String {
    format!(
        "The server of {connection} does not support TLS. Without TLS, the password and the data travel without encryption, and anyone on the network can read or change them. Connect without TLS until the disconnect?"
    )
}
pub const REDIS_SERVER_HAS_NO_TLS: &str = "The server answered without TLS.";
pub const REDIS_SERVER_NEEDS_TLS: &str = "The server did not answer without TLS.";
pub const REDIS_SOCKET_TLS: &str = "A Unix socket does not use TLS. Turn off TLS.";
pub const REDIS_NO_SOCKET: &str = "This system has no Unix sockets.";
pub const REDIS_NO_STOP: &str = "The server cannot stop this command.";
pub const REDIS_BAD_QUOTES: &str = "The command has a quote that does not close.";
pub const REDIS_NO_COMMAND: &str = "The line has no command.";
pub const REDIS_NO_KEY: &str = "The key does not exist.";
pub const REDIS_BAD_PAGE: &str = "SQLN.VALUE needs a database, a key, an offset, and a count.";
pub const REDIS_BAD_REPLY: &str = "The server sent a reply that SQLN cannot read.";
pub const REDIS_NO_TRANSACTIONS: &str = "Redis has no manual transactions. Use MULTI in a script.";
pub const REDIS_READ_ONLY: &str =
    "This connection is read only, and the server does not mark this command as a read.";
/// DuckDB fixes its access mode when the file opens, so a session refuses a write here.
pub const DUCKDB_READ_ONLY: &str = "This connection is read only. A DuckDB connection cannot change its access mode, so SQLN refuses the write here.";
pub const CONTINUOUS_NOT_LAST: &str = "A command that does not end must be the last command of the run. Move it to the end or run it alone.";
pub const CONTINUOUS_CONSOLE_ONLY: &str = "A command that does not end runs only in a console. Run it in a console and use Stop to end it.";
pub const REDIS_IDENTITY: &str =
    "This command changes the login of a shared session, so SQLN refuses it.";
pub const REDIS_NO_REPLY: &str =
    "This command stops the answers of the server, so SQLN refuses it.";
pub const REDIS_COLUMN_VALUE: &str = "value";
pub const REDIS_COLUMN_FIELD: &str = "field";
pub const REDIS_COLUMN_MEMBER: &str = "member";
pub const REDIS_COLUMN_SCORE: &str = "score";
pub const REDIS_COLUMN_ID: &str = "id";
pub const REDIS_COLUMN_FIELDS: &str = "fields";
pub const REDIS_COLUMN_STREAM: &str = "stream";
pub const REDIS_COLUMN_RECEIVED_AT: &str = "received_at";
pub const REDIS_COLUMN_KIND: &str = "kind";
pub const REDIS_COLUMN_PATTERN: &str = "pattern";
pub const REDIS_COLUMN_CHANNEL: &str = "channel";
pub const REDIS_COLUMN_MESSAGE: &str = "message";
pub const REDIS_COLUMN_TIME: &str = "time";
pub const REDIS_COLUMN_DATABASE: &str = "database";
pub const REDIS_COLUMN_CLIENT: &str = "client";
pub const REDIS_COLUMN_COMMAND: &str = "command";
pub const REDIS_SYNC_STATUS: &str = "status";
pub const REDIS_SYNC_RDB: &str = "rdb";
pub const REDIS_SYNC_COMMAND: &str = "command";
pub const REDIS_LIVE_CLOSED: &str =
    "The server closed the connection of the stream. Run the command again.";
pub const REDIS_LIVE_BAD: &str =
    "The server sent a reply that SQLN cannot read. Run the command again.";

pub fn redis_subscribed(channel: &str, count: &str) -> String {
    format!("Subscribed to {channel}. Subscriptions: {count}.")
}

pub fn redis_unknown_type(kind: &str) -> String {
    format!("SQLN cannot show a value of type {kind}. Use the console.")
}
pub const MONGODB_BAD_DATABASE: &str = "The MongoDB database name needs 1 to 63 characters, without spaces and without / \\ . \" $ * < > : | ?.";
pub const MONGODB_ONE_HOST: &str =
    "Write one host. For a replica set, add replicaSet=<name>, or use mongodb+srv://.";
pub const MONGODB_CLIENT_FILE: &str = "MongoDB reads the client certificate and its key from one PEM file. Put both in one file, and give that file as the certificate and as the key.";
pub const MONGODB_REFUSED: &str = "MongoDB refused the user or the password. Check them and the authSource parameter, and try again.";
pub const MONGODB_READ_ONLY: &str = "This connection is read only, and this MongoDB command can write. SQLN runs only the known reads here.";
pub const MONGODB_CANCELED: &str = "MongoDB stopped the command.";
/// The end of a write that is not one unit, such as `updateMany`.
pub const WRITE_STOPPED: &str =
    "The server can have changed some documents before the stop. It does not undo them.";
pub const MONGODB_NO_SORT_CLICK: &str = "Write a sort document in Order, such as {age: -1}.";
pub const MONGODB_NO_ROOTS: &str =
    "SQLN found no system root certificates for MongoDB. Give the CA file of the server.";

pub const CASSANDRA_BAD_KEYSPACE: &str =
    "The keyspace name must have 1 to 48 ASCII letters, digits, or underscores.";
pub const CASSANDRA_REFUSED: &str =
    "Cassandra refused the user or the password. Check them and try again.";
pub const CASSANDRA_NO_TRANSACTIONS: &str =
    "Cassandra connections do not support transactions. Use a BATCH statement.";
pub const CASSANDRA_READ_ONLY: &str = "This connection is read only, and this CQL statement can write. SQLN runs only the known reads here.";
pub const CASSANDRA_CANCELED: &str = "SQLN stopped the wait. The server can still complete the statement, because CQL has no cancel.";
pub fn cassandra_no_parameter_type(kind: &str) -> String {
    format!(
        "SQLN cannot send a parameter of the CQL type {kind}. Write the value in the statement."
    )
}
pub fn cassandra_bad_parameter(name: &str, kind: &str) -> String {
    format!("The parameter :{name} is not a valid {kind} value.")
}
pub fn cassandra_parameter_count(markers: usize, values: usize) -> String {
    format!("The statement has {markers} markers, but {values} parameters have values.")
}

pub const ELASTIC_NO_DATABASE: &str =
    "An Elasticsearch connection has no database. Write the index in the console.";
pub const ELASTIC_BAD_CLOUD_ID: &str =
    "The Cloud ID is not valid. Copy it again from the Elastic Cloud console.";
pub const ELASTIC_CLOUD_ID_AND_HOST: &str =
    "Use a Cloud ID or a host, not both. The Cloud ID gives the host.";
pub const ELASTIC_REFUSED: &str =
    "The server refused the user, the password, or the API key. Check them and try again.";
pub const PROMETHEUS_NO_DATABASE: &str =
    "A Prometheus connection has no database. Write the metric in the console.";
pub const PROMETHEUS_NO_TABLE_TAB: &str = "A Prometheus item has no rows tab. Select it in the explorer to see its structure, or query it in the console.";
pub const HTTP_BAD_HEADER: &str =
    "header must be Name: value, such as header=X-Scope-OrgID:team. The name is a plain word.";
pub const PROMETHEUS_REFUSED: &str =
    "The server refused the user or the password. Check them in the connection form.";
pub const PROMETHEUS_NO_VERSION: &str = "SQLN cannot read the version of the server, because the account cannot read the build information. The console and the explorer use the endpoints that the account can read.";
pub const PROMETHEUS_NOT_SERVER: &str = "The server is not a Prometheus server: GET /api/v1/status/buildinfo did not answer a success status. Check the address and the port.";
pub const PROMETHEUS_TOO_LARGE: &str =
    "The answer exceeds the memory limit. Ask for less data, a shorter range, or a larger step.";
pub const PROMETHEUS_RANGE_READ_ONLY: &str = "The range bar runs only PromQL expressions.";
pub const PROMETHEUS_READ_ONLY: &str = "This connection is read only, and this request can write. SQLN runs only the known reads here.";
pub const PROMETHEUS_BAD_ANSWER: &str = "The server sent an answer that SQLN cannot read.";
pub const PROMETHEUS_TIMED_OUT: &str =
    "The server stopped the query after a timeout. Ask for a shorter range or a larger step.";
pub const PROMETHEUS_CANCEL_CLOSED: &str = "SQLN closed the connection to stop the request. Prometheus stops the query when it writes its answer.";
pub const PROMETHEUS_NO_PARAMETERS: &str =
    "Prometheus connections have no parameters. Write the values in the expression.";
pub const PROMETHEUS_ITEM_NOT_FOUND: &str =
    "The server did not return the item. Check its name in the explorer.";

pub const LOKI_NO_DATABASE: &str =
    "A Loki connection has no database. Write the log selector in the console.";
pub const LOKI_NO_TABLE_TAB: &str = "A Loki item has no rows tab. Select it in the explorer to see its structure, or query it in the console.";
pub const LOKI_REFUSED: &str =
    "The server refused the user or the password. Check them in the connection form.";
pub const LOKI_NO_VERSION: &str = "SQLN cannot read the version of the server, because the account cannot read the build information. The console and the explorer use the endpoints that the account can read.";
pub const LOKI_NOT_SERVER: &str = "The server is not a Loki server: GET /loki/api/v1/status/buildinfo did not answer a success status. Check the address and the port.";
pub const LOKI_TOO_LARGE: &str =
    "The answer exceeds the memory limit. Ask for less data, a shorter range, or a lower limit.";
/// The refusal of the range bar for a statement that needs a question before it runs.
/// Returns the first paragraph of a run question on one line.
fn question_reason(warning: &str) -> String {
    warning
        .lines()
        .take_while(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
pub fn range_needs_question(warning: &str) -> String {
    let reason = question_reason(warning);
    format!("{reason} The range bar does not ask. Run the statement from the console.")
}
pub fn sort_needs_question(warning: &str) -> String {
    let reason = question_reason(warning);
    format!("{reason} A click on a header does not ask. Run the statement from the console.")
}
pub const LOKI_RANGE_READ_ONLY: &str = "The range bar runs only LogQL expressions.";
pub const LOKI_READ_ONLY: &str = "This connection is read only, and this request can write. SQLN runs only the known reads here.";
pub const LOKI_BAD_ANSWER: &str = "The server sent an answer that SQLN cannot read.";
pub const LOKI_TIMED_OUT: &str =
    "The server stopped the query after a timeout. Ask for a shorter range or a lower limit.";
pub const LOKI_CANCEL_CLOSED: &str = "SQLN closed the connection to stop the request. Loki stops the query when it writes its answer.";
pub const LOKI_NO_PARAMETERS: &str =
    "Loki connections have no parameters. Write the values in the expression.";
pub const LOKI_ITEM_NOT_FOUND: &str =
    "The server did not return the item. Check its name in the explorer.";
pub const LOKI_TAIL_DROPPED: &str =
    "Loki dropped entries from the live query. Run a range query to read the missing entries.";
pub const LOKI_TAIL_ENDED: &str = "The server ended the live query. Run it again to continue.";

pub fn loki_tail_closed(code: u16, reason: &str) -> String {
    if reason.is_empty() {
        format!("The server stopped the live query with WebSocket error {code}.")
    } else {
        format!("The server stopped the live query with WebSocket error {code}: {reason}")
    }
}

/// The window of a PromQL read in the summary of its result, such as `over 1h · step 1m`.
/// An empty range reads an instant, and an empty step lets the connector pick the step.
pub fn prometheus_window(range: &str, step: &str) -> String {
    window_parts(&[("over", range), ("step", step)])
}

/// The clause of a LogQL read in the summary of its result, such as `over 1h · step 1m ·
/// limit 100`. An empty text leaves its part out.
pub fn loki_window(range: &str, step: &str, limit: &str) -> String {
    window_parts(&[("over", range), ("step", step), ("limit", limit)])
}

fn window_parts(parts: &[(&str, &str)]) -> String {
    let mut texts = Vec::new();
    for (name, value) in parts {
        if !value.is_empty() {
            texts.push(format!("{name} {value}"));
        }
    }
    texts.join(super::SUMMARY_GAP)
}
pub const ELASTIC_READ_ONLY: &str = "This connection is read only, and this request can write. SQLN runs only the known reads here.";
pub const ELASTIC_CANCELED: &str = "The server stopped the request.";
pub const ELASTIC_CANCEL_CLOSED: &str = "The server did not let SQLN cancel the task, so SQLN closed the connection. A search stops on the server; other tasks can continue. Ask for the monitor and cancel_task privileges.";
pub const ELASTIC_NO_SORT_CLICK: &str = "Write the order in Order, such as created:desc,_id.";
pub const ELASTIC_BAD_ANSWER: &str = "The server sent an answer that SQLN cannot read.";
pub const ELASTIC_PARAMETERS_REST: &str =
    "Query parameters work only in SQL statements. Write the values in the JSON body.";
pub const ELASTIC_STRUCTURE_ONE_PAGE: &str =
    "This structure has one page. Use the console to read the whole answer.";
pub const ELASTIC_ALL_OR_NOTHING: &str = "Elasticsearch has no transactions, so All or nothing is not available. Use By batch or Log errors.";
pub const ELASTIC_WINDOW_FIX: &str =
    "Use a filter or an order to reach the hits after the first 10,000.";
pub fn elastic_status(status: u16) -> String {
    format!("The server answered with HTTP status {status}.")
}
pub fn elastic_old_version(product: &str, version: &str) -> String {
    format!(
        "{product} {version} has no support in SQLN. Some features can fail. Use Elasticsearch 8 or newer, or OpenSearch 2 or newer."
    )
}
pub fn elastic_hits_note(shown: usize, total: u64, at_least: bool) -> String {
    let more = if at_least { "at least " } else { "" };
    format!(
        "The grid shows {shown} of {more}{total} hits. Use size and from in the body to read other hits."
    )
}
pub fn elastic_bulk_rejected(rejected: usize, total: usize) -> String {
    format!("The server refused {rejected} of {total} documents. See the response for the reasons.")
}
pub fn elastic_failed_shards(failed: u64) -> String {
    format!("The answer is not complete: {failed} shards failed.")
}
pub const ELASTIC_TIMED_OUT: &str =
    "The answer is not complete: the server stopped the search at its time limit.";
pub const ELASTIC_PARTIAL: &str = "The answer is not complete: a part of the query failed.";
pub const ELASTIC_FIRST_PAGE: &str = "This is the first page, and the answer has more rows. To read all the rows, write the SQL without the request.";
pub const ELASTIC_TOO_LARGE: &str = "The answer is larger than the memory limit of a result. Ask for fewer hits, such as a smaller size.";
pub const ELASTIC_NO_VERSION: &str = "SQLN cannot read the version of the server, because the account cannot read GET /. SQL statements use the Elasticsearch endpoint.";
pub const ELASTIC_NO_VERSION_OPENSEARCH: &str = "SQLN cannot read the version of the server, because the account cannot read GET /. The OpenSearch SQL endpoint answered, so SQL statements use it.";
