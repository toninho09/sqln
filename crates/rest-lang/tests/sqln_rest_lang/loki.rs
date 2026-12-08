use sqln_rest_lang::loki::{clause_text, parse_query, volume_statement};
use sqln_sql::sql::window::Window;
use sqln_sql::sql::{Dialect, changes_state, is_continuous, split};

#[test]
fn reads_range_step_and_limit_without_changing_the_expression() {
    let text = r#"{job="api"} |= `OVER STEP LIMIT TAIL` OVER 100..160 STEP 5s LIMIT 20"#;
    let parsed = parse_query(text).unwrap();
    assert_eq!(
        parsed.expression,
        r#"{job="api"} |= `OVER STEP LIMIT TAIL`"#
    );
    assert_eq!(
        parsed.window,
        Some(Window::Range {
            start: 100.0,
            end: 160.0,
            step: 5.0
        })
    );
    assert_eq!(parsed.limit, Some(20));
    assert_eq!(
        clause_text(text),
        Some(("100..160".into(), "5s".into(), "20".into()))
    );
}

#[test]
fn keeps_uppercase_pipeline_labels_out_of_the_clause() {
    for pipeline in [
        "drop TAIL",
        "keep OVER, LIMIT",
        r#"label_format LIMIT="test""#,
        r#"json OVER="message""#,
        "json LIMIT",
        r#"json LIMIT | line_format "{{.LIMIT}}""#,
        r#"json TAIL | line_format "{{.TAIL}}""#,
        "logfmt --strict TAIL |= `error`",
        "logfmt LIMIT, TAIL",
        "logfmt --strict LIMIT",
        "logfmt --keep-empty --strict OVER",
    ] {
        let expression = format!(r#"{{job="api"}} | {pipeline}"#);
        let parsed = parse_query(&expression).unwrap();
        assert_eq!(parsed.expression, expression);
        assert!(!parsed.tail);
        assert_eq!(clause_text(&expression), None);

        let parsed = parse_query(&format!("{expression} LIMIT 10 TAIL")).unwrap();
        assert_eq!(parsed.expression, expression);
        assert_eq!(parsed.limit, Some(10));
        assert!(parsed.tail);
    }
}

#[test]
fn reads_clauses_after_logfmt_flags_without_label_extraction() {
    let expression = r#"{job="api"} | logfmt --strict --keep-empty"#;
    let parsed = parse_query(&format!("{expression} OVER 1h LIMIT 10")).unwrap();
    assert_eq!(parsed.expression, expression);
    assert!(matches!(parsed.window, Some(Window::Range { .. })));
    assert_eq!(parsed.limit, Some(10));

    let parsed = parse_query(&format!("{expression} TAIL")).unwrap();
    assert_eq!(parsed.expression, expression);
    assert!(parsed.tail);
}

#[test]
fn finds_live_queries_and_refuses_invalid_clauses() {
    sqln_rest_lang::install();
    let dialect = Dialect::Loki;
    assert!(is_continuous(
        r#"{job="api"} LIMIT 10 TAIL # Stop in the console"#,
        dialect
    ));
    assert!(!is_continuous(r#"{job="api"} |= "TAIL""#, dialect));
    for suffix in [
        "STEP 1m",
        "LIMIT 0",
        "AT 100 OVER 1h",
        "OVER 1h TAIL",
        "TAIL LIMIT 10",
        "LIMIT 5 LIMIT 10",
        "LIMIT 10 OVER 1h",
        "OVER LIMIT # Missing range and limit",
    ] {
        assert!(
            parse_query(&format!(r#"{{job="api"}} {suffix}"#)).is_err(),
            "{suffix}"
        );
    }
}

#[test]
fn splits_logql_and_rest_and_checks_read_requests() {
    sqln_rest_lang::install();
    let dialect = Dialect::Loki;
    let script = "{job=\"api\"}\n  |= \"error\" OVER 1h\n\nGET /loki/api/v1/labels\n\nPOST /loki/api/v1/push\n{}";
    assert_eq!(split(script, dialect).len(), 3);
    assert!(!changes_state("GET /loki/api/v1/label/job/values", dialect));
    assert!(!changes_state("POST /loki/api/v1/query_range\n{}", dialect));
    assert!(changes_state("POST /loki/api/v1/push\n{}", dialect));
    assert!(changes_state("GET /loki/api/v1/tail", dialect));
}

#[test]
fn the_volume_statement_keeps_the_range_and_the_step_of_the_log_query() {
    let text = r#"{job="api"} |= "error" OVER 6h STEP 5m LIMIT 100"#;
    assert_eq!(
        volume_statement(text, Some("level")).unwrap(),
        "sum by (level) (count_over_time(\n{job=\"api\"} |= \"error\"\n[300s])) OVER 6h STEP 300s"
    );
}

#[test]
fn the_volume_statement_reads_one_hour_without_a_range() {
    let statement = volume_statement(r#"{job="api"}"#, None).unwrap();
    assert!(statement.starts_with("sum (count_over_time(\n{job=\"api\"}\n["));
    assert!(statement.contains("OVER 1h STEP "));
    assert!(parse_query(&statement).is_ok());
}

#[test]
fn the_volume_statement_refuses_a_metric_query_and_drops_a_bad_label() {
    assert!(volume_statement(r#"rate({job="api"}[5m]) OVER 1h"#, None).is_err());
    let statement = volume_statement(r#"{job="api"} OVER 1h"#, Some("a-b")).unwrap();
    assert!(statement.starts_with("sum (count_over_time("));
}
