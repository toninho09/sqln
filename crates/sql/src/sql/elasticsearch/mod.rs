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

/// The endpoints whose `POST` reads. `_validate` reads only with `query` after it, and
/// `_sql` reads only with a SQL read in its body.
const POST_READS: &[&str] = &[
    "_search",
    "_msearch",
    "_count",
    "_mget",
    "_field_caps",
    "_explain",
    "_query",
    "_ppl",
];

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

/// Returns the SQL text of the body of a `_sql` request. A body without `query` is the
/// next page of a cursor.
fn body_query(request: &Request) -> Option<String> {
    let body = request.body.as_ref()?;
    let value: serde_json::Value = serde_json::from_str(&body.text).ok()?;
    value.get("query")?.as_str().map(str::to_owned)
}

/// Returns true for a request that only reads. The list is fixed, because the server
/// does not mark its endpoints as reads.
pub fn is_read_request(request: &Request) -> bool {
    match request.method {
        Method::Get | Method::Head => true,
        Method::Put | Method::Delete | Method::Patch => false,
        Method::Post => {
            let segments = request.segments();
            let mut at = segments.iter().position(|part| part.starts_with('_'));
            if at.is_some_and(|at| segments[at] == "_plugins") {
                at = at.map(|at| at + 1);
            }
            let endpoint = at.and_then(|at| segments.get(at)).copied();
            let next = at.and_then(|at| segments.get(at + 1)).copied();
            match endpoint {
                Some("_validate") => next == Some("query"),
                Some("_sql") => body_query(request).is_none_or(|sql| is_sql_read(&sql)),
                Some(endpoint) => POST_READS.contains(&endpoint),
                None => false,
            }
        }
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
/// and the mapping of the index converts it. A missing value is `null`.
pub fn bulk_item(id: Option<&str>, fields: &[(&str, Option<&str>)]) -> String {
    let action = match id {
        Some(id) => format!("{{\"index\":{{\"_id\":{}}}}}", json_string(id)),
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
