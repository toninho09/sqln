//! The Elasticsearch console: splitting, requests, bodies, the read rules, parameters,
//! and the requests of the index tab and the import.

use sqln_core::catalog::RelationRef;
use sqln_sql::sql::elasticsearch::{
    self, Method, Statement, bulk_head, bulk_item, index_count, index_page, is_known_read, parse,
    request_line,
};
use sqln_sql::sql::parameters::{self, Kind, Parameter};
use sqln_sql::sql::{Dialect, TokenKind, changes_state, is_secret, split, tokenize};
use sqln_sql::structure::{Scope, Section, structure_sql};

fn texts(sql: &str) -> Vec<&str> {
    split(sql, Dialect::Elasticsearch)
        .iter()
        .map(|statement| statement.text(sql))
        .collect()
}

fn request(text: &str) -> elasticsearch::Request {
    match parse(text).unwrap() {
        Statement::Rest(request) => request,
        Statement::Sql(sql) => panic!("SQL, not a request: {sql}"),
    }
}

#[test]
fn a_request_line_has_a_method_and_exactly_one_path() {
    assert_eq!(request_line("GET _search"), Some((Method::Get, "_search")));
    assert_eq!(
        request_line("  post /a/_doc"),
        Some((Method::Post, "/a/_doc"))
    );
    assert_eq!(
        request_line("DELETE orders"),
        Some((Method::Delete, "orders"))
    );
    assert_eq!(request_line("DELETE FROM orders"), None);
    assert_eq!(request_line("delete from"), None);
    assert_eq!(request_line("GET"), None);
    assert_eq!(request_line("SELECT a"), None);
    assert_eq!(request_line("GET /a {\"x\": 1}"), None);
}

#[test]
fn a_body_ends_when_its_brackets_close_and_sql_follows() {
    let sql = "GET /orders/_search\n{\n  \"query\": {\"match_all\": {}}\n}\nSELECT * FROM orders;\nDELETE FROM orders WHERE x = 1;\nDELETE /orders";
    assert_eq!(
        texts(sql),
        [
            "GET /orders/_search\n{\n  \"query\": {\"match_all\": {}}\n}",
            "SELECT * FROM orders",
            "DELETE FROM orders WHERE x = 1",
            "DELETE /orders",
        ]
    );
}

#[test]
fn bulk_lines_stay_in_one_request_and_a_request_line_ends_sql() {
    let sql = "POST /a/_bulk\n{\"index\": {}}\n{\"x\": 1}\n{\"index\": {}}\n{\"x\": 2}\nSELECT 1\nFROM a\nGET /a/_count\nGET _cat/indices";
    assert_eq!(
        texts(sql),
        [
            "POST /a/_bulk\n{\"index\": {}}\n{\"x\": 1}\n{\"index\": {}}\n{\"x\": 2}",
            "SELECT 1\nFROM a",
            "GET /a/_count",
            "GET _cat/indices",
        ]
    );
}

#[test]
fn comments_and_strings_do_not_split_a_statement() {
    let sql = "# a note\nGET /a/_search\n// all\n{\"query\": {\"match\": {\"t\": \"a; b\"}}}\nSELECT 'x; y' -- end\nFROM a;";
    assert_eq!(
        texts(sql),
        [
            "GET /a/_search\n// all\n{\"query\": {\"match\": {\"t\": \"a; b\"}}}",
            "SELECT 'x; y' -- end\nFROM a",
        ]
    );
}

#[test]
fn the_path_of_a_request_line_is_one_token() {
    let sql = "GET /*/_search?q=a:b";
    let tokens = tokenize(sql, Dialect::Elasticsearch);
    assert_eq!(tokens.len(), 2);
    assert_eq!(tokens[1].kind, TokenKind::String);
    assert_eq!(&sql[tokens[1].start()..tokens[1].end()], "/*/_search?q=a:b");
}

#[test]
fn a_request_keeps_its_method_path_and_compact_body() {
    let request =
        request("get _search\n{\n  \"size\": 2, // two\n  \"query\": {\"match_all\": {}}\n}");
    assert_eq!(request.method, Method::Get);
    assert_eq!(request.path, "/_search");
    let body = request.body.unwrap();
    assert_eq!(body.text, "{\"size\":2,\"query\":{\"match_all\":{}}}");
    assert!(!body.ndjson);
}

#[test]
fn triple_quotes_become_a_json_string() {
    let request = request("POST _sql\n{\"query\": \"\"\"SELECT \"a\"\nFROM t\"\"\"}");
    assert_eq!(
        request.body.unwrap().text,
        "{\"query\":\"SELECT \\\"a\\\"\\nFROM t\"}"
    );
}

#[test]
fn a_bulk_body_has_one_value_on_each_line_and_a_last_new_line() {
    let request = request("POST /a/_bulk\n{\"index\": {\"_id\": \"1\"}}\n{\n  \"x\": 1\n}");
    let body = request.body.unwrap();
    assert!(body.ndjson);
    assert_eq!(body.text, "{\"index\":{\"_id\":\"1\"}}\n{\"x\":1}\n");
}

#[test]
fn an_invalid_body_gives_its_place() {
    let text = "PUT /a/_doc/1\n{\"x\": }";
    let error = parse(text).unwrap_err();
    assert!(
        error.message.contains("not valid JSON"),
        "{}",
        error.message
    );
    assert_eq!(&text[error.offset..error.offset + 1], "}");
}

#[test]
fn a_path_with_a_fragment_or_a_host_is_refused() {
    assert!(parse("GET /a/_doc/x#y").is_err());
    assert!(parse("GET http://other/_search").is_err());
}

#[test]
fn other_text_is_sql_without_comments() {
    assert_eq!(
        parse("SELECT a -- note\nFROM t").unwrap(),
        Statement::Sql("SELECT a  \nFROM t".to_owned())
    );
}

#[test]
fn reads_follow_the_fixed_list() {
    for text in [
        "GET /a/_doc/1",
        "HEAD /a",
        "POST /a/_search\n{}",
        "POST /_msearch\n{}\n{}",
        "POST /a/_count",
        "POST /a/_validate/query\n{}",
        "POST /_sql?format=json\n{\"query\": \"SELECT 1\"}",
        "POST /_sql/translate\n{\"query\": \"SELECT 1\"}",
        "POST /_plugins/_sql\n{\"query\": \"SHOW TABLES LIKE %\"}",
        "POST /_plugins/_ppl\n{\"query\": \"source=a\"}",
        "POST /_query\n{\"query\": \"FROM a\"}",
        "SELECT * FROM a",
        "DESCRIBE a",
    ] {
        assert!(is_known_read(text), "{text}");
        assert!(!changes_state(text, Dialect::Elasticsearch), "{text}");
    }
    for text in [
        "PUT /a",
        "DELETE /a",
        "POST /a/_doc\n{}",
        "POST /a/_update_by_query",
        "POST /a/_validate",
        "POST /_plugins/_sql\n{\"query\": \"DELETE FROM a\"}",
        "DELETE FROM a",
        "GET /a {",
    ] {
        assert!(!is_known_read(text), "{text}");
        assert!(changes_state(text, Dialect::Elasticsearch), "{text}");
    }
}

#[test]
fn security_requests_hold_secrets() {
    assert!(is_secret(
        "POST /_security/user/ann\n{\"password\": \"x\"}",
        Dialect::Elasticsearch
    ));
    assert!(!is_secret("GET /a/_search", Dialect::Elasticsearch));
}

#[test]
fn parameters_come_only_from_sql_statements() {
    let sql = "GET /a/_search\n{\"query\": {\"term\": {\"x\":true}}}\nSELECT * FROM a WHERE b = :b AND c::int = 1";
    assert_eq!(parameters::names(sql, Dialect::Elasticsearch), ["b"]);
    let bound = parameters::bind(
        "SELECT * FROM a WHERE b = :b",
        Dialect::Elasticsearch,
        &[Parameter {
            name: "b".to_owned(),
            kind: Kind::Number,
            value: "2".to_owned(),
        }],
    )
    .unwrap();
    assert_eq!(bound.sql, "SELECT * FROM a WHERE b = ?");
}

#[test]
fn the_index_tab_writes_a_search_and_a_count() {
    let relation = RelationRef {
        schema: elasticsearch::CATALOG_SCHEMA.to_owned(),
        relation: "logs-2026.11".to_owned(),
    };
    assert_eq!(
        index_page(
            &relation,
            "status:FAILED AND total:>100",
            "created:desc,_id",
            20,
            11
        ),
        "GET /logs-2026.11/_search?from=20&size=11&q=status%3AFAILED%20AND%20total%3A%3E100&sort=created%3Adesc%2C_id"
    );
    assert_eq!(
        index_page(&relation, " ", "", 0, 5),
        "GET /logs-2026.11/_search?from=0&size=5"
    );
    assert_eq!(index_count(&relation, ""), "GET /logs-2026.11/_count");
    assert_eq!(
        index_count(&relation, "a:1"),
        "GET /logs-2026.11/_count?q=a%3A1"
    );
    let page = index_page(&relation, "x\ny", "", 0, 5);
    assert_eq!(texts(&page), [page.as_str()]);
}

#[test]
fn an_import_writes_bulk_lines_that_the_console_reads() {
    let mut text = bulk_head("people");
    text.push_str(&bulk_item(
        Some("7"),
        &[("name", Some("Ann \"A\"")), ("age", None)],
    ));
    text.push('\n');
    text.push_str(&bulk_item(None, &[("name", Some("Bob"))]));
    let request = request(&text);
    assert_eq!(request.path, "/people/_bulk");
    assert_eq!(
        request.body.unwrap().text,
        "{\"index\":{\"_id\":\"7\"}}\n{\"name\":\"Ann \\\"A\\\"\",\"age\":null}\n{\"index\":{}}\n{\"name\":\"Bob\"}\n"
    );
}

#[test]
fn the_structure_reads_the_mapping_and_the_index_list() {
    let relation = RelationRef {
        schema: elasticsearch::CATALOG_SCHEMA.to_owned(),
        relation: "my index".to_owned(),
    };
    let sql = |scope, section| structure_sql(Dialect::Elasticsearch, scope, &relation, section);
    assert_eq!(
        sql(Scope::Relation, Section::Columns).as_deref(),
        Some("GET /my%20index/_mapping")
    );
    assert_eq!(sql(Scope::Relation, Section::Indexes), None);
    assert_eq!(sql(Scope::Sessions, Section::Columns), None);
    assert!(
        sql(Scope::Connection, Section::Columns)
            .unwrap()
            .starts_with("GET /_cat/indices?format=json")
    );
}
