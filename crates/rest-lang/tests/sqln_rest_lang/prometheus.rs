//! The Prometheus console: the window clause, the requests, the read rules, the
//! explorer, the structure tab, and the split of the statements.

use sqln_core::catalog::RelationRef;
use sqln_rest_lang::elasticsearch::{self, Method, Statement, parse};
use sqln_rest_lang::prometheus::{
    self, ALERTS, LABELS, METRICS, RULES, TARGETS, is_known_read, is_read_request, is_request_line,
    parse_statement, parse_window, window,
};
use sqln_sql::sql::{Dialect, changes_state, is_secret, split};
use sqln_sql::structure::{Scope, Section, structure_sql};

fn texts(sql: &str) -> Vec<&str> {
    split(sql, Dialect::Prometheus)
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
fn the_clause_reads_over_at_and_step() {
    assert_eq!(parse_window("up"), Ok(("up".to_owned(), None)));
    assert_eq!(
        parse_window("  rate(x[5m])  "),
        Ok(("rate(x[5m])".to_owned(), None))
    );
    // A relative range ends now, so the test checks the length and the step.
    let (expression, window) = parse_window("up OVER 5m").unwrap();
    assert_eq!(expression, "up");
    let Some(window::Window::Range { start, end, step }) = window else {
        panic!("no range: {window:?}");
    };
    assert!((end - start - 300.0).abs() < 5.0, "{}", end - start);
    assert_eq!(step, window::auto_step(300.0));
    // An absolute range keeps the times and the step of the text.
    assert_eq!(
        parse_window("up OVER 2026-12-01T00:00:00Z..2026-12-02T00:00:00Z STEP 10m"),
        Ok((
            "up".to_owned(),
            Some(window::Window::Range {
                start: 1_796_083_200.0,
                end: 1_796_169_600.0,
                step: 600.0,
            })
        ))
    );
    assert_eq!(
        parse_window("up OVER 1700000000..1700000600"),
        Ok((
            "up".to_owned(),
            Some(window::Window::Range {
                start: 1_700_000_000.0,
                end: 1_700_000_600.0,
                step: window::auto_step(600.0),
            })
        ))
    );
    assert_eq!(
        parse_window("up AT 1700000000"),
        Ok(("up".to_owned(), Some(window::Window::At(1_700_000_000.0))))
    );
    assert_eq!(
        parse_window("up AT 2026-12-01T00:00:00Z"),
        Ok(("up".to_owned(), Some(window::Window::At(1_796_083_200.0))))
    );
}

#[test]
fn the_clause_has_the_errors_of_the_plan() {
    assert_eq!(
        parse_window("OVER 5m"),
        Err("The clause needs an expression before it.".to_owned())
    );
    assert_eq!(
        parse_window("up OVER abc"),
        Err("OVER needs a duration or A..B.".to_owned())
    );
    assert_eq!(
        parse_window("up OVER"),
        Err("OVER needs a duration or A..B.".to_owned())
    );
    assert_eq!(parse_window("up AT"), Err("AT needs a time.".to_owned()));
    assert_eq!(
        parse_window("up AT nope"),
        Err("AT needs a time.".to_owned())
    );
    assert_eq!(
        parse_window("up OVER 5m AT 1700000000"),
        Err("Use OVER or AT, not both.".to_owned())
    );
    assert_eq!(
        parse_window("up AT 1700000000 STEP 5m"),
        Err("STEP needs OVER.".to_owned())
    );
    assert_eq!(
        parse_window("up STEP 5m"),
        Err("STEP needs OVER.".to_owned())
    );
    assert_eq!(
        parse_window("up OVER 5m STEP"),
        Err("STEP needs auto or a positive duration.".to_owned())
    );
    assert_eq!(
        parse_window("up OVER 5m junk"),
        Err("The clause must end the statement.".to_owned())
    );
    assert_eq!(
        parse_window("up AT 1700000000 junk"),
        Err("The clause must end the statement.".to_owned())
    );
}

#[test]
fn the_clause_ignores_words_in_strings_braces_and_comments() {
    // A metric with the name of a clause word stays in the expression.
    assert_eq!(
        parse_window("up over 5m"),
        Ok(("up over 5m".to_owned(), None))
    );
    // The clause does not count inside quotes, braces, or brackets.
    assert_eq!(
        parse_window(r#"up{job="at"} OVER 5m"#).unwrap().0,
        r#"up{job="at"}"#
    );
    assert_eq!(
        parse_window(r#"foo{a="OVER 5m"} OVER 5m"#).unwrap().0,
        r#"foo{a="OVER 5m"}"#
    );
    assert_eq!(
        parse_window(r#"foo{a='AT 1700000000'} OVER 5m"#).unwrap().0,
        r#"foo{a='AT 1700000000'}"#
    );
    assert_eq!(
        parse_window("foo{a=`AT 1700000000`} OVER 5m").unwrap().0,
        "foo{a=`AT 1700000000`}"
    );
    assert_eq!(
        parse_window("rate((x)[5m:AT 1m]) OVER 5m").unwrap().0,
        "rate((x)[5m:AT 1m])"
    );
    // A comment hides the clause words to the end of the line.
    let (expression, window) = parse_window("up # OVER 5m\nOVER 1h").unwrap();
    assert_eq!(expression, "up # OVER 5m");
    let Some(window::Window::Range { .. }) = window else {
        panic!("no range: {window:?}");
    };
}

#[test]
fn upper_case_metrics_are_not_window_clauses_in_operand_positions() {
    for expression in [
        "AT",
        "STEP",
        "OVER{job=\"node\"}",
        "OVER + up",
        "up + OVER",
        "up or AT",
        "up + on (job) group_left (region) STEP",
    ] {
        assert_eq!(parse_window(expression), Ok((expression.to_owned(), None)));
        let (parsed, window) = parse_window(&format!("{expression} OVER 1..241 STEP 5s")).unwrap();
        assert_eq!(parsed, expression);
        assert_eq!(
            window,
            Some(window::Window::Range {
                start: 1.0,
                end: 241.0,
                step: 5.0
            })
        );
    }
    assert_eq!(
        parse_window("up OVER 1..241 # range\nSTEP 5s # step"),
        parse_window("up OVER 1..241 STEP 5s")
    );
}

#[test]
fn auto_step_keeps_the_range_at_240_points() {
    assert_eq!(window::auto_step(239.0), 1.0);
    assert_eq!(window::auto_step(239.9999), 2.0);
    assert_eq!(window::auto_step(240.0), 2.0);
    assert_eq!(window::auto_step(14_399.0), 60.0);
    assert_eq!(window::auto_step(14_400.0), 120.0);
    // One day fits 239 days in 240 points, so the step is not 30 hours.
    assert_eq!(window::auto_step(239.0 * 86_400.0), 86_400.0);
    assert_eq!(window::auto_step(100.0 * 86_400.0), 54_000.0);
    for range in [240.0, 600.0, 864_000.0, 8_640_000.0, 1.0e9] {
        let step = window::auto_step(range);
        assert!((range / step).floor() < 240.0);
    }
    assert_eq!(
        parse_window("up OVER 1..241"),
        parse_window("up OVER 1..241 STEP auto")
    );
    assert!(parse_window("up OVER 1..241 STEP 0s").is_err());
    assert!(parse_window("up OVER 241..1").is_err());
}

#[test]
fn a_comment_before_a_request_keeps_its_path_and_read_classification() {
    let read = "# Show the targets\n\n  GET /api/v1/targets";
    assert!(is_known_read(read));
    assert!(
        matches!(parse_statement(read), Ok(Statement::Rest(request)) if request.path == "/api/v1/targets")
    );
    assert!(!is_known_read(
        "# Explain the command\nPOST /api/v1/admin/tsdb/delete_series\n{}"
    ));
    let bad = "# Explain the path\n  GET /api/v1/targets#bad";
    assert_eq!(
        parse_statement(bad).unwrap_err().offset,
        bad.find('/').unwrap()
    );
}

#[test]
fn durations_read_and_write_in_the_format_of_prometheus() {
    assert_eq!(window::parse_duration("5m"), Some(300.0));
    assert_eq!(window::parse_duration("1h30m"), Some(5_400.0));
    assert_eq!(window::parse_duration("500ms"), Some(0.5));
    assert_eq!(window::parse_duration("1d"), Some(86_400.0));
    assert_eq!(window::parse_duration("1w"), Some(604_800.0));
    assert_eq!(window::parse_duration("1y"), Some(31_536_000.0));
    assert_eq!(window::parse_duration("ms"), None);
    assert_eq!(window::parse_duration("5"), None);
    assert_eq!(window::parse_duration("5x"), None);
    assert_eq!(window::parse_duration("m5"), None);
    assert_eq!(window::duration_text(15.0), "15s");
    assert_eq!(window::duration_text(300.0), "5m");
    assert_eq!(window::duration_text(5_400.0), "1h30m");
    assert_eq!(window::duration_text(86_400.0), "1d");
    assert_eq!(window::duration_text(0.5), "500ms");
    assert_eq!(window::duration_text(0.0), "0s");
    assert_eq!(window::duration_text(15.5), "15s500ms");
}

#[test]
fn times_read_and_write_as_rfc3339_or_unix_seconds() {
    assert_eq!(window::parse_time("1700000000"), Some(1_700_000_000.0));
    assert_eq!(
        window::parse_time("2026-12-01T00:00:00Z"),
        Some(1_796_083_200.0)
    );
    assert_eq!(window::parse_time("nope"), None);
    assert_eq!(window::rfc3339(1_796_083_200.0), "2026-12-01T00:00:00Z");
    assert_eq!(window::rfc3339(1_700_000_000.0), "2023-11-14T22:13:20Z");
}

#[test]
fn out_of_range_times_do_not_make_a_window() {
    for text in [
        "up AT 1e20",
        "up AT 253402300800",
        "up OVER 0..1e20",
        "up OVER 100000000000000000000y",
    ] {
        assert!(parse_window(text).is_err(), "{text}");
    }
}

#[test]
fn only_the_read_list_reads_on_a_read_only_connection() {
    sqln_rest_lang::install();
    // PromQL always reads.
    assert!(is_known_read("up"));
    assert!(is_known_read("up OVER 5m"));
    // The GET and HEAD list of the plan.
    for path in [
        "/api/v1/query?query=up",
        "/api/v1/query_range",
        "/api/v1/series",
        "/api/v1/labels",
        "/api/v1/label/job/values",
        "/api/v1/metadata",
        "/api/v1/targets?state=any",
        "/api/v1/rules",
        "/api/v1/alerts",
        "/api/v1/query_exemplars",
        "/api/v1/format_query",
        "/api/v1/parse_query",
        "/api/v1/status/buildinfo",
    ] {
        let text = format!("GET {path}");
        assert!(is_known_read(&text), "{text}");
        assert!(!changes_state(&text, Dialect::Prometheus), "{text}");
        assert!(is_read_request(&request(&format!("HEAD {}", path))));
    }
    // The POST list of the plan.
    for path in [
        "/api/v1/query",
        "/api/v1/query_range",
        "/api/v1/series",
        "/api/v1/labels",
        "/api/v1/label/job/values",
        "/api/v1/query_exemplars",
        "/api/v1/format_query",
        "/api/v1/parse_query",
    ] {
        assert!(is_read_request(&request(&format!("POST {path}"))), "{path}");
    }
    // A request outside the list writes, so it asks for a confirmation.
    for text in [
        "POST /api/v1/snapshots\n{}",
        "POST /api/v1/admin/tsdb/delete_series\n{}",
        "PUT /api/v1/query",
        "DELETE /api/v1/query",
        "GET /api/v2/query",
        "GET /api/v1/query2",
        "GET /api/v1/status",
    ] {
        assert!(!is_known_read(text), "{text}");
        assert!(changes_state(text, Dialect::Prometheus), "{text}");
    }
}

#[test]
fn no_statement_holds_a_secret_and_requests_need_one_path() {
    sqln_rest_lang::install();
    assert!(!prometheus::is_secret("up"));
    assert!(!prometheus::is_secret("up OVER 5m"));
    assert!(!prometheus::is_secret(
        "GET /api/v1/query\n{\"query\": \"up\"}"
    ));
    // The classify layer routes the Prometheus dialect to the module.
    assert!(!is_secret("up", Dialect::Prometheus));
    assert!(is_request_line("GET /api/v1/query"));
    assert!(is_request_line("  post /api/v1/query"));
    assert!(!is_request_line("up"));
    assert!(!is_request_line("GET"));
    assert!(!is_request_line("GET /api/v1/query extra"));
    assert_eq!(request("get /api/v1/query").method, Method::Get);
}

#[test]
fn the_explorer_hides_only_the_labels_schema() {
    assert!(prometheus::GUIDE.contains("PromQL"));
    assert_eq!(prometheus::METRICS, "metrics");
    assert_eq!(prometheus::TARGETS, "targets");
    assert_eq!(prometheus::RULES, "rules");
    assert_eq!(prometheus::ALERTS, "alerts");
    assert_eq!(prometheus::LABELS, "labels");
    let language = Dialect::Prometheus.language();
    assert!(sqln_sql::sql::hidden_schema(language, LABELS));
    assert!(!sqln_sql::sql::hidden_schema(
        Dialect::Postgres.language(),
        LABELS
    ));
    for name in [METRICS, TARGETS, RULES, ALERTS] {
        assert!(!sqln_sql::sql::hidden_schema(language, name));
    }
}

#[test]
fn the_structure_tab_writes_requests_of_the_api() {
    sqln_rest_lang::install();
    // A metric shows its metadata.
    let metric = RelationRef {
        schema: METRICS.to_owned(),
        relation: "http_requests_total".to_owned(),
    };
    let sql = |scope, section| structure_sql(Dialect::Prometheus, scope, &metric, section);
    assert_eq!(
        sql(Scope::Relation, Section::Statistics).as_deref(),
        Some("GET /api/v1/metadata?metric=http_requests_total")
    );
    assert_eq!(sql(Scope::Relation, Section::Columns), None);
    assert_eq!(sql(Scope::Relation, Section::Indexes), None);
    // A target, a rule, and an alert show their labels and their state.
    let columns = [
        (
            TARGETS,
            "prometheus/localhost:9090",
            "GET /api/v1/targets?state=any&name=prometheus%2Flocalhost%3A9090",
        ),
        (RULES, "my rule", "GET /api/v1/rules?name=my%20rule"),
        (
            ALERTS,
            "HighErrorRate/instance:9090",
            "GET /api/v1/alerts?name=HighErrorRate%2Finstance%3A9090",
        ),
    ];
    for (schema, name, text) in columns {
        let relation = RelationRef {
            schema: schema.to_owned(),
            relation: name.to_owned(),
        };
        assert_eq!(
            structure_sql(
                Dialect::Prometheus,
                Scope::Relation,
                &relation,
                Section::Columns
            )
            .as_deref(),
            Some(text),
            "{schema}"
        );
    }
    // The label names of the connection feed the completion.
    assert_eq!(
        structure_sql(
            Dialect::Prometheus,
            Scope::Connection,
            &metric,
            Section::Columns
        )
        .as_deref(),
        Some("GET /api/v1/label/__name__/values")
    );
    assert_eq!(
        structure_sql(
            Dialect::Prometheus,
            Scope::Schema,
            &metric,
            Section::Columns
        )
        .as_deref(),
        Some("GET /api/v1/label/__name__/values")
    );
    assert_eq!(
        structure_sql(
            Dialect::Prometheus,
            Scope::Sessions,
            &metric,
            Section::Columns
        ),
        None
    );
}

#[test]
fn a_blank_line_separates_two_expressions() {
    assert_eq!(texts("up\n\nrate(x[5m])"), ["up", "rate(x[5m])"]);
    // One line end keeps one expression.
    assert_eq!(texts("up\ncount(up)"), ["up\ncount(up)"]);
    let sql = "up\n\nrate(x[5m])";
    let statements = split(sql, Dialect::Prometheus);
    assert_eq!(statements[0].start, 0);
    assert_eq!(statements[1].start, 4);
    assert!(statements[0].terminated);
}

#[test]
fn a_request_takes_its_body_and_the_next_line_ends_it() {
    let sql = "GET /api/v1/query?query=up\nPOST /api/v1/query\n{\"query\": \"up\", \"time\": \"2026-12-01T00:00:00Z\"}\nGET /api/v1/labels";
    assert_eq!(
        texts(sql),
        [
            "GET /api/v1/query?query=up",
            "POST /api/v1/query\n{\"query\": \"up\", \"time\": \"2026-12-01T00:00:00Z\"}",
            "GET /api/v1/labels",
        ]
    );
    // A blank line and a comment inside the body stay in the request.
    let sql =
        "POST /api/v1/query\n{\n\n# The expression\n\"query\": \"up\"\n}\n\nGET /api/v1/labels";
    assert_eq!(
        texts(sql),
        [
            "POST /api/v1/query\n{\n\n# The expression\n\"query\": \"up\"\n}",
            "GET /api/v1/labels",
        ]
    );
}

#[test]
fn a_blank_line_after_a_request_separates_a_bare_selector() {
    let selector = r#"{job="prometheus"}"#;
    for request in [
        "GET /api/v1/labels",
        "POST /api/v1/query\n{\"query\": \"up\"}",
    ] {
        assert_eq!(
            texts(&format!("{request}\n\n{selector}")),
            [request, selector]
        );
    }
}

#[test]
fn an_escaped_single_quote_does_not_hide_the_next_statement() {
    let first = r"metric{label='a\'b'}";
    let second = "metric{label='q'}";
    assert_eq!(texts(&format!("{first}\n\n{second}")), [first, second]);
}

#[test]
fn a_comment_belongs_to_the_statement_under_it() {
    // The comment joins the expression under it.
    assert_eq!(
        texts("up\n\n# the rate of the errors\nrate(x[5m])"),
        ["up", "# the rate of the errors\nrate(x[5m])"]
    );
    // A comment on the line of the expression stays in the expression.
    assert_eq!(texts("up # OVER 5m"), ["up # OVER 5m"]);
    // Two comments join the one expression under them.
    assert_eq!(texts("# a\n\n# b\nup"), ["# a\n\n# b\nup"]);
    // The comment of a request starts the request.
    assert_eq!(
        texts("# list the targets\nGET /api/v1/targets"),
        ["# list the targets\nGET /api/v1/targets"]
    );
    let sql = "# list the targets\nGET /api/v1/targets";
    assert_eq!(split(sql, Dialect::Prometheus)[0].start, 0);
}

#[test]
fn a_request_line_ends_an_expression_and_starts_a_request() {
    assert_eq!(
        texts("up\nGET /api/v1/labels"),
        ["up", "GET /api/v1/labels"]
    );
    assert_eq!(
        texts("GET /api/v1/labels\n\nup OVER 5m"),
        ["GET /api/v1/labels", "up OVER 5m"]
    );
    // A PromQL expression on one line keeps its tokens together.
    assert_eq!(
        texts("sum by (job) (rate(x[5m])) OVER 1h STEP 1m\n\nup"),
        ["sum by (job) (rate(x[5m])) OVER 1h STEP 1m", "up"]
    );
}
