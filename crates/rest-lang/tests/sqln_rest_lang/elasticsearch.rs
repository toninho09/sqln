//! The Elasticsearch console: splitting, requests, bodies, the read rules, parameters,
//! and the requests of the index tab and the import.

use sqln_core::catalog::RelationRef;
use sqln_rest_lang::elasticsearch::{
    self, Method, Statement, bulk_head, bulk_item, index_count, index_page, is_known_read, parse,
    request_line,
};
use sqln_sql::sql::parameters::{self, Kind, Parameter};
use sqln_sql::sql::{Dialect, TokenKind, changes_state, is_secret, lacks_where, split, tokenize};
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
    sqln_rest_lang::install();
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
    sqln_rest_lang::install();
    assert!(is_secret(
        "POST /_security/user/ann\n{\"password\": \"x\"}",
        Dialect::Elasticsearch
    ));
    assert!(!is_secret("GET /a/_search", Dialect::Elasticsearch));
}

#[test]
fn parameters_come_only_from_sql_statements() {
    sqln_rest_lang::install();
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
        "{\"create\":{\"_id\":\"7\"}}\n{\"name\":\"Ann \\\"A\\\"\",\"age\":null}\n{\"index\":{}}\n{\"name\":\"Bob\"}\n"
    );
}

#[test]
fn the_structure_reads_the_mapping_and_the_index_list() {
    sqln_rest_lang::install();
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

#[test]
fn a_path_that_the_url_changes_cannot_run() {
    for path in [
        "/_search/../_bulk",
        "_search/../orders/_delete_by_query",
        "/_count/%2e%2e/_bulk",
        "/_count/.%2E/_bulk",
        "/_search/./x",
        r"/_search/..\_bulk",
        "/_search/..",
        "/_search/..?pretty",
    ] {
        let text = format!("POST {path}\n{{}}");
        assert!(parse(&text).is_err(), "{path}");
        assert!(changes_state(&text, Dialect::Elasticsearch), "{path}");
    }
    for path in ["/.kibana/_search", "/a..b/_search", r"/a/_search?q=x:..\/y"] {
        assert_eq!(request(&format!("POST {path}")).path, path);
    }
}

#[test]
fn only_a_whole_path_of_the_list_is_a_read() {
    let body = "{\"index\": {\"_index\": \"a\"}}\n{\"x\": 1}";
    for path in [
        "_count",
        "_search",
        "_msearch",
        "_mget",
        "_field_caps",
        "_query",
        "_explain",
        "_validate",
        "_sql",
        "_plugins/_ppl",
        "_plugins/_sql",
        "_all/_search",
        "a/_explain",
        "a/_count",
        "_search/template",
    ] {
        for end in [
            "_bulk",
            "_doc",
            "_update/1",
            "_delete_by_query",
            "%5Fbulk",
            "%5fbulk",
        ] {
            let text = format!("POST /{path}/{end}\n{body}");
            assert!(!is_known_read(&text), "{text}");
            assert!(changes_state(&text, Dialect::Elasticsearch), "{text}");
        }
    }
    for path in [
        "/_plugins/_query/_datasources",
        "/_plugins/_query",
        "/_plugins/_search",
        "/_query/async",
        "/_snapshot/_count",
        "/%5Fsnapshot/_count",
        "/_search/point_in_time",
        "/a/_search/scroll",
        "/a/b/_search",
        "/a/_sql",
        "/_explain/1",
        "/_all",
        "/",
    ] {
        let text = format!("POST {path}\n{{\"query\": \"SELECT 1\"}}");
        assert!(!is_known_read(&text), "{text}");
    }
    for path in [
        "/a,b/_search?size=1",
        "/a/_search/template",
        "/_search/scroll",
        "/a/_msearch/template",
        "/a/_explain/1",
        "/a/_mget",
        "/a/_field_caps",
        "/%3Clogs-%7Bnow%2Fd%7D%3E/_search",
        "/_plugins/_ppl/_explain",
    ] {
        assert!(is_known_read(&format!("POST {path}\n{{}}")), "{path}");
    }
}

#[test]
fn all_indices_can_be_read_by_name() {
    for endpoint in ["_search", "_count", "_msearch", "_field_caps"] {
        let text = format!("POST /_all/{endpoint}\n{{}}");
        assert!(is_known_read(&text), "{text}");
    }
    for path in [
        "/_all/_delete_by_query",
        "/_all/_update/1",
        "/_all",
        "/_all/_doc",
    ] {
        let text = format!("POST {path}\n{{}}");
        assert!(!is_known_read(&text), "{text}");
    }
}

#[test]
fn a_sql_request_reads_only_with_one_body_that_reads() {
    for text in [
        "POST /_sql\n{\"query\": \"SELECT 1\"}",
        "POST /_sql/translate\n{\"query\": \"SELECT 1\"}",
        "POST /_plugins/_sql\n{\"cursor\": \"abc\"}",
    ] {
        assert!(is_known_read(text), "{text}");
    }
    for text in [
        "POST /_plugins/_sql\n{\"query\": \"DELETE FROM a\"}\n{\"query\": \"SELECT 1\"}",
        "POST /_plugins/_sql?source={\"query\":\"DELETE\"}",
        "POST /_plugins/_sql/close\n{\"cursor\": \"abc\"}",
        "POST /_sql\n{\"query\": 1, \"cursor\": \"abc\"}",
        "POST /_sql\n{}",
        "POST /_sql",
    ] {
        assert!(!is_known_read(text), "{text}");
    }
}

#[test]
fn a_sql_delete_without_where_needs_a_question() {
    let lacks = |text| lacks_where(text, Dialect::Elasticsearch);
    assert!(lacks("DELETE FROM orders"));
    assert!(!lacks("DELETE FROM orders WHERE id = 1"));
    assert!(!lacks("DELETE /orders"));
    assert!(!lacks("POST /orders/_update/1\n{\"doc\": {}}"));
}

#[test]
fn a_path_of_three_quotes_is_an_error_and_a_comment_keeps_the_offsets() {
    assert!(parse("POST /x\n{}\nGET \"\"\"").is_err());
    let text = "GET /a\n// é\n{\"size\": }";
    assert_eq!(parse(text).unwrap_err().offset, text.find('}').unwrap());
}

#[test]
fn a_long_line_is_read_in_linear_time() {
    let item = "{\"a\": \"b\", \"c\": [1, 2, 3]},";
    let statements = "SELECT 1; ".repeat(10_000);
    let values = |start: &str| format!("{start}{}", item.repeat(10_000));
    for (dialect, text) in [
        (Dialect::Elasticsearch, values("POST /a/_doc\n[")),
        (Dialect::Elasticsearch, statements),
        (Dialect::Mongodb, values("db.a.insertMany([")),
        (Dialect::Redis, values("SET key ")),
    ] {
        let started = std::time::Instant::now();
        split(&text, dialect);
        let elapsed = started.elapsed();
        assert!(elapsed.as_secs() < 5, "{dialect:?}: {elapsed:?}");
    }
}

#[test]
fn an_open_quote_ends_before_the_next_request() {
    assert_eq!(
        texts("SELECT * FROM a WHERE b = 'O'Brien';\nGET /a/_count\n\nDELETE /a"),
        [
            "SELECT * FROM a WHERE b = 'O'Brien';",
            "GET /a/_count",
            "DELETE /a"
        ]
    );
    assert_eq!(
        texts("POST /a/_doc\n{\"x\": \"\"\"é\n}\nGET /a"),
        ["POST /a/_doc\n{\"x\": \"\"\"é\n}", "GET /a"]
    );
    // A closed text keeps its lines, also a line that looks like a request.
    assert_eq!(
        texts("SELECT 'one\nGET /a\ntwo' AS t;\nGET /b"),
        ["SELECT 'one\nGET /a\ntwo' AS t", "GET /b"]
    );
    assert_eq!(texts("SELECT 'x\n"), ["SELECT 'x\n"]);
}

#[test]
fn a_line_with_more_than_a_method_and_a_path_is_sql() {
    for text in [
        "POST /a/_delete_by_query ;\n{\"query\": {\"match_all\": {}}}",
        "PUT /a/_doc/1 ; -- note\n{\"x\": 1}",
        "DELETE /a # old index",
        "DELETE /a /* old */",
        "DELETE /a // old\n\n",
        "/* old */ DELETE /a",
        "/* two\nlines */ DELETE /a",
        "SELECT 1; DELETE /a",
        "SELECT 1; /* old */ DELETE /a",
        "; DELETE /a",
        "GET /b\n/* old */ DELETE /a",
    ] {
        for piece in texts(text) {
            let sql = matches!(parse(piece), Ok(Statement::Sql(_)));
            assert!(sql || piece == "GET /b", "{text:?}: {piece:?}");
        }
    }
    assert_eq!(texts("SELECT 1; DELETE /a"), ["SELECT 1", "; DELETE /a"]);
    assert_eq!(
        texts("DELETE FROM a; DELETE FROM b;\nDELETE /a"),
        ["DELETE FROM a", "DELETE FROM b", "DELETE /a"]
    );
    assert_eq!(
        texts("DELETE /a # old\nGET /b\n{\"size\": 1}"),
        ["DELETE /a # old", "GET /b\n{\"size\": 1}"]
    );
    // The `;` of such a line ends its statement, so the next line is a new one.
    assert_eq!(
        texts("DELETE /* c */ FROM logs;\nSELECT 1;\nSELECT 2"),
        ["DELETE /* c */ FROM logs;", "SELECT 1", "SELECT 2"]
    );
    assert_eq!(
        texts("SELECT 1; DELETE /q ; -- c\nSELECT 2;"),
        ["SELECT 1", "; DELETE /q ; -- c", "SELECT 2"]
    );
    assert_eq!(
        texts("GET /a ; /* x\ny */ DELETE /b\nSELECT 1"),
        ["GET /a ; /* x\ny */ DELETE /b", "SELECT 1"]
    );
    for (text, count) in [
        ("SELECT 1; DELETE FROM t; ".repeat(20_000), Some(40_000)),
        ("GET/a;".repeat(20_000), None),
        ("get;\n".repeat(20_000), None),
        ("GET /a ; GET /b ; ".repeat(20_000), None),
    ] {
        let started = std::time::Instant::now();
        let found = split(&text, Dialect::Elasticsearch).len();
        assert!(count.is_none_or(|count| count == found), "{found}");
        assert!(started.elapsed().as_secs() < 2, "{:?}", &text[..12]);
    }
}

proptest::proptest! {
    /// The splitter and the reader agree: only a line with a method and a path is a
    /// request. The statements stay in order, without an overlap.
    #[test]
    fn the_splitter_and_the_reader_find_the_same_requests(
        parts in proptest::collection::vec(
            proptest::sample::select(vec![
                "GET", "DELETE", "POST", "FROM", "SELECT", "/a", "/a/_bulk", "a", "é", "1",
                " ", " ", "\t", "\n", "\n", "\r\n", ";", "{", "}", "[", "]", "'", "\"",
                "\"\"\"", "# c", "// c", "-- c", "/* c */", "/* c\n d */", "/*", "\u{c}",
            ]),
            0..24,
        )
    ) {
        let text = parts.concat();
        let mut last = 0;
        for statement in split(&text, Dialect::Elasticsearch) {
            proptest::prop_assert!(statement.start >= last, "{text:?}");
            proptest::prop_assert!(statement.start < statement.end, "{text:?}");
            proptest::prop_assert!(statement.end <= statement.end_with_delimiter, "{text:?}");
            last = statement.end_with_delimiter;
            let piece = statement.text(&text);
            let start = text[..statement.start].rfind('\n').map_or(0, |at| at + 1);
            let end = text[statement.start..]
                .find('\n')
                .map_or(text.len(), |at| statement.start + at);
            let starts_line = text[start..statement.start].trim().is_empty();
            let request = starts_line && request_line(&text[start..end]).is_some();
            let first = request_line(piece.lines().next().unwrap_or("")).is_some();
            proptest::prop_assert_eq!(request, first, "{:?}: {:?}", &text, piece);
        }
    }
}
