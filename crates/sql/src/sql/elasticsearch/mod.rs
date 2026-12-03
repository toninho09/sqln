//! The console language of an Elasticsearch or OpenSearch connection: REST requests in
//! the form of the Kibana console, and SQL statements. The rules here serve the
//! interface, the agent, and the driver crate, which sends the requests.

mod request;

pub use request::{
    Body, Method, ParseError, Request, Statement, compact_json, json_string, parse, request_line,
    segments,
};

use super::{Dialect, TokenKind, tokenize};
use crate::catalog::RelationRef;
use crate::sql::dialect::Language;

/// The compact syntax guide that the AI completion and the MCP agents read.
pub const GUIDE: &str = include_str!("guide.md");

/// The columns of the hits of a search.
pub const HIT_COLUMNS: [&str; 3] = ["_index", "_id", "_source"];
/// The `_id` cell of the row that holds the aggregations of a search.
pub const AGGREGATIONS_ROW: &str = "aggregations";
/// The column of an answer that is not a table.
pub const RESPONSE_COLUMN: &str = "response";
/// The column of the answer of `_count`.
pub const COUNT_COLUMN: &str = "count";
/// The one schema of the explorer, which holds the indices, the aliases, and the data
/// streams.
pub const CATALOG_SCHEMA: &str = "indices";
/// The import column that gives the id of each document.
pub const ID_COLUMN: &str = "_id";

/// The endpoints that the completion offers after a path.
pub const ENDPOINTS: &[&str] = &[
    "_search",
    "_count",
    "_doc",
    "_mapping",
    "_settings",
    "_bulk",
    "_msearch",
    "_mget",
    "_update",
    "_update_by_query",
    "_delete_by_query",
    "_reindex",
    "_refresh",
    "_field_caps",
    "_validate",
    "_explain",
    "_alias",
    "_aliases",
    "_data_stream",
    "_cat",
    "_cluster",
    "_nodes",
    "_tasks",
    "_sql",
    "_query",
    "_plugins",
    "_ppl",
    "_stats",
    "_analyze",
];

/// The words that the completion offers inside a body: the keys of the Query DSL.
pub const DSL_WORDS: &[&str] = &[
    "query",
    "bool",
    "must",
    "must_not",
    "should",
    "filter",
    "minimum_should_match",
    "match",
    "match_all",
    "match_phrase",
    "multi_match",
    "term",
    "terms",
    "range",
    "gt",
    "gte",
    "lt",
    "lte",
    "exists",
    "prefix",
    "wildcard",
    "regexp",
    "fuzzy",
    "ids",
    "query_string",
    "simple_query_string",
    "nested",
    "path",
    "size",
    "from",
    "sort",
    "order",
    "asc",
    "desc",
    "_source",
    "fields",
    "aggs",
    "aggregations",
    "avg",
    "sum",
    "min",
    "max",
    "cardinality",
    "value_count",
    "date_histogram",
    "histogram",
    "calendar_interval",
    "field",
    "highlight",
    "track_total_hits",
    "search_after",
    "script",
    "source",
    "params",
    "doc",
    "upsert",
    "mappings",
    "properties",
    "type",
    "settings",
    "number_of_shards",
    "number_of_replicas",
    "index",
    "create",
    "update",
    "delete",
    "fetch_size",
    "cursor",
];

/// The SQL words that start a read.
const SQL_READS: &[&str] = &["SELECT", "SHOW", "DESCRIBE", "DESC", "WITH", "EXPLAIN"];

/// Returns the first word of a SQL text, after its comments.
fn first_word(sql: &str) -> Option<&str> {
    tokenize(sql, Dialect::Elasticsearch)
        .into_iter()
        .find(|token| token.kind != TokenKind::Comment)
        .filter(|token| token.kind == TokenKind::Word)
        .map(|token| &sql[token.start()..token.end()])
}

fn is_sql_read(sql: &str) -> bool {
    first_word(sql).is_some_and(|word| SQL_READS.iter().any(|read| word.eq_ignore_ascii_case(read)))
}

/// Returns true for a SQL statement of an Elasticsearch console, not a request.
pub fn is_sql(text: &str, dialect: Dialect) -> bool {
    dialect.language() == Language::Elasticsearch && matches!(parse(text), Ok(Statement::Sql(_)))
}

/// Returns true when the body of a `_sql` request is one object with a SQL read or with
/// the cursor of the next page. The servers run the first of two JSON values, so a body
/// with more than one value is not a read.
fn reads_sql(request: &Request) -> bool {
    let Some(body) = request.body.as_ref().filter(|body| !body.ndjson) else {
        return false;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&body.text) else {
        return false;
    };
    match value.get("query") {
        Some(query) => query.as_str().is_some_and(is_sql_read),
        None => value.get("cursor").is_some(),
    }
}

/// Returns true for a request that only reads. The list is fixed, because the server
/// does not mark its endpoints as reads.
pub fn is_read_request(request: &Request) -> bool {
    match request.method {
        Method::Get | Method::Head => true,
        Method::Put | Method::Delete | Method::Patch => false,
        Method::Post => is_read_post(request),
    }
}

/// Returns true for a part that the server reads as an endpoint. It decodes `%5F`.
fn is_endpoint(part: &str) -> bool {
    part.starts_with('_') || part.to_ascii_lowercase().starts_with("%5f")
}

/// Compares the whole path of a `POST` with the paths that read. A path with only its
/// first endpoint on the list can write: `/_count/_bulk` is a `_bulk`, and each of its
/// items can name its own index.
fn is_read_post(request: &Request) -> bool {
    let segments = request.segments();
    // `_all` is the name of all the indices, not an endpoint.
    let index = segments
        .first()
        .is_some_and(|part| !is_endpoint(part) || *part == "_all");
    match (index, &segments[usize::from(index)..]) {
        (_, ["_search" | "_msearch" | "_count" | "_mget" | "_field_caps"])
        | (_, ["_search" | "_msearch", "template"] | ["_validate", "query"])
        | (false, ["_search", "scroll"] | ["_query"])
        | (false, ["_plugins", "_ppl"] | ["_plugins", "_ppl", "_explain"]) => true,
        (true, ["_explain", id]) => !is_endpoint(id),
        (false, ["_sql"] | ["_sql", "translate"] | ["_plugins", "_sql"]) => reads_sql(request),
        _ => false,
    }
}

/// Returns true for a statement that only reads.
pub fn is_read(statement: &Statement) -> bool {
    match statement {
        Statement::Rest(request) => is_read_request(request),
        Statement::Sql(sql) => is_sql_read(sql),
    }
}

/// Returns true only for a statement that reads. A statement that does not parse
/// returns false.
pub fn is_known_read(text: &str) -> bool {
    parse(text).is_ok_and(|statement| is_read(&statement))
}

/// Returns true for a statement that can hold a password or an API key: a request to a
/// security endpoint, or a text with the word `password`.
pub fn is_secret(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("_security") || lower.contains("password") || lower.contains("api_key")
}

/// Writes a name or a value for a URL. Only the unreserved characters stay.
pub fn encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn query_part(name: &str, text: &str) -> String {
    let text = text.trim();
    if text.is_empty() {
        String::new()
    } else {
        format!("&{name}={}", encode(text))
    }
}

/// Builds the request of one page of an index tab. `filter` is a Lucene query string,
/// and `order` is a list such as `created:desc,_id`.
pub fn index_page(
    relation: &RelationRef,
    filter: &str,
    order: &str,
    offset: usize,
    count: usize,
) -> String {
    format!(
        "GET /{}/_search?from={offset}&size={count}{}{}",
        encode(&relation.relation),
        query_part("q", filter),
        query_part("sort", order)
    )
}

/// Builds the request of the count of an index tab.
pub fn index_count(relation: &RelationRef, filter: &str) -> String {
    let query = query_part("q", filter);
    let query = query.strip_prefix('&').map(|rest| format!("?{rest}"));
    format!(
        "GET /{}/_count{}",
        encode(&relation.relation),
        query.unwrap_or_default()
    )
}

/// Writes the first line of the `_bulk` request of an import.
pub fn bulk_head(index: &str) -> String {
    format!("POST /{}/_bulk\n", encode(index))
}

/// Writes the two lines of one document of a `_bulk` request. Each value goes as text,
/// and the mapping of the index converts it. A missing value is `null`. With an id, the
/// action is `create`: an import only adds documents, so the server refuses an old id.
pub fn bulk_item(id: Option<&str>, fields: &[(&str, Option<&str>)]) -> String {
    let action = match id {
        Some(id) => format!("{{\"create\":{{\"_id\":{}}}}}", json_string(id)),
        None => "{\"index\":{}}".to_owned(),
    };
    let mut document = String::from("{");
    for (index, (name, value)) in fields.iter().enumerate() {
        if index > 0 {
            document.push(',');
        }
        document.push_str(&json_string(name));
        document.push(':');
        match value {
            Some(value) => document.push_str(&json_string(value)),
            None => document.push_str("null"),
        }
    }
    document.push('}');
    format!("{action}\n{document}")
}
