//! The Prometheus completion and the read rule of the agents.

use sqln_agent::policy::validate;
use sqln_core::catalog::{Catalog, Columns, Relation, RelationKind, Schema};
use sqln_exec::complete::suggest;
use sqln_exec::dialect::{Engine, features};
use sqln_lang::prometheus::{GUIDE, LABELS, METRICS};
use sqln_sql::sql::Dialect;

fn catalog() -> Catalog {
    let relation = |name: &str| Relation {
        name: name.to_owned(),
        kind: RelationKind::Table,
        columns: Columns::NotLoaded,
        ..Relation::default()
    };
    Catalog {
        schemas: vec![
            Schema {
                name: METRICS.to_owned(),
                relations: vec![
                    relation("up"),
                    relation("http_requests_total"),
                    relation("job:request_rate:5m"),
                    relation(r#"request.rate"\µ"#),
                    relation("NaN"),
                ],
                ..Schema::default()
            },
            Schema {
                name: LABELS.to_owned(),
                relations: vec![
                    relation("job"),
                    relation("instance"),
                    relation(r#"zone.id"\µ"#),
                ],
                ..Schema::default()
            },
        ],
        current_schema: Some(METRICS.to_owned()),
    }
}

fn labels(sql: &str) -> Vec<String> {
    suggest(sql, sql.len(), Dialect::Prometheus, Some(&catalog()))
        .items
        .into_iter()
        .map(|item| item.label)
        .collect()
}

fn inserts(sql: &str) -> Vec<String> {
    suggest(sql, sql.len(), Dialect::Prometheus, Some(&catalog()))
        .items
        .into_iter()
        .map(|item| item.insert)
        .collect()
}

#[test]
fn a_word_offers_the_functions_the_keywords_and_the_metrics() {
    let completion = suggest("ra", 2, Dialect::Prometheus, Some(&catalog()));
    let rate = completion
        .items
        .iter()
        .find(|item| item.label == "rate")
        .expect("rate");
    assert_eq!(rate.insert, "rate()");
    assert_eq!(rate.detail.as_deref(), Some("rate(v range-vector)"));
    let items = labels("b");
    assert!(items.contains(&"by".to_owned()), "{items:?}");
    // The metrics of the catalog match the typed word.
    for sql in ["http_", "  http_", "up\n\nhttp_"] {
        assert_eq!(inserts(sql), ["http_requests_total"], "{sql:?}");
        let completion = suggest(sql, sql.len(), Dialect::Prometheus, Some(&catalog()));
        assert_eq!(completion.replace, sql.len() - 5..sql.len());
    }
    // A metric also goes after an operator.
    assert_eq!(inserts("up + http_"), ["http_requests_total"]);
}

#[test]
fn a_recording_rule_name_keeps_its_colons() {
    assert_eq!(inserts("job:"), ["job:request_rate:5m"]);
    assert_eq!(inserts("up + job:request_"), ["job:request_rate:5m"]);
}

#[test]
fn a_metric_that_needs_quotes_uses_an_exact_name_matcher() {
    for (text, name, expected) in [
        (
            "rate(",
            r#"request.rate"\µ"#,
            r#"{__name__="request.rate\"\\µ"}"#,
        ),
        (
            "request",
            r#"request.rate"\µ"#,
            r#"{__name__="request.rate\"\\µ"}"#,
        ),
        ("na", "NaN", r#"{__name__="NaN"}"#),
    ] {
        let completion = suggest(text, text.len(), Dialect::Prometheus, Some(&catalog()));
        let item = completion
            .items
            .iter()
            .find(|item| {
                item.label == name && item.kind == sqln_exec::complete::SuggestionKind::Table
            })
            .unwrap();
        assert_eq!(item.insert, expected, "{text}");
    }
}

#[test]
fn a_metric_completion_keeps_existing_label_matchers() {
    for (text, cursor, expected) in [
        (
            r#"request {job="test"}"#,
            "request".len(),
            r#"{__name__="request.rate\"\\µ",job="test"}"#,
        ),
        (
            "request{}",
            "request".len(),
            r#"{__name__="request.rate\"\\µ"}"#,
        ),
    ] {
        let completion = suggest(text, cursor, Dialect::Prometheus, Some(&catalog()));
        let insert = |name: &str| {
            let mut text = text.to_owned();
            let item = completion
                .items
                .iter()
                .find(|item| item.label == name)
                .unwrap();
            text.replace_range(completion.replace.clone(), &item.insert);
            text
        };
        assert_eq!(insert(r#"request.rate"\µ"#), expected);
        assert_eq!(
            insert("job:request_rate:5m"),
            text.replace("request", "job:request_rate:5m")
        );
    }
}

#[test]
fn a_complete_name_takes_no_metrics_but_takes_the_clause() {
    // After a name the list holds only the words of the window clause.
    assert_eq!(labels("up "), ["AT", "OVER"]);
    // After `)` the list holds the clause words, not the metrics.
    assert_eq!(labels("rate(up[5m]) "), ["AT", "OVER"]);
    for text in ["over ", "STEP ", "up + AT "] {
        assert_eq!(labels(text), ["AT", "OVER"], "{text}");
    }
}

#[test]
fn the_braces_offer_the_label_names() {
    assert_eq!(inserts("up{jo"), ["job"]);
    // A label name also matches in the middle.
    assert_eq!(labels("up{b"), ["job"]);
    assert_eq!(inserts("up{zone"), [r#""zone.id\"\\µ""#]);
}

#[test]
fn a_label_matcher_gets_names_only_before_its_operator() {
    for text in [
        "up{job=",
        "up{job!~ ",
        r#"up{job="jo"#,
        r#"up{job="value\"jo"#,
        r#"up{job="value" "#,
        "up{job=`jo",
    ] {
        assert!(labels(text).is_empty(), "{text}");
    }
    assert_eq!(inserts(r#"up{job="value", jo"#), ["job"]);
}

#[test]
fn the_window_clause_gets_its_words() {
    // `OVER` with its window takes a `STEP`.
    assert_eq!(labels("up OVER 1h "), ["STEP"]);
    // `STEP` and `AT` end the clause.
    let stepped = labels("up STEP 1m ");
    assert!(stepped.is_empty(), "{stepped:?}");
    let timed = labels("up AT now");
    assert!(timed.is_empty(), "{timed:?}");
}

#[test]
fn a_request_line_gets_no_suggestions() {
    assert!(labels("GET /api/v1/query?query=up").is_empty());
    assert!(labels("GET /api/v1/quer").is_empty());
    assert!(labels("# Get the labels\nGET /api/v1/labels").is_empty());
}

#[test]
fn the_agent_sees_the_guide_and_the_name() {
    let features = features(Dialect::Prometheus);
    assert_eq!(features.agent_name(), "Prometheus");
    assert_eq!(features.engine(), Engine::Prometheus);
    assert_eq!(features.import(), None);
    assert_eq!(features.ai_language(), GUIDE);
    assert!(!GUIDE.is_empty());
}

#[test]
fn an_agent_runs_only_the_reads() {
    let run = |text: &str| validate(&[text.to_owned()], Dialect::Prometheus);
    // PromQL always reads.
    assert!(run("rate(http_requests_total[5m]) > 10").is_ok());
    // A request reads when its path is in the list of reads.
    assert!(run("GET /api/v1/query?query=up").is_ok());
    assert!(run("POST /api/v1/admin/tsdb/delete_series").is_err());
    // A clause that does not parse gets the reason.
    let error = run("up OVER").unwrap_err();
    assert!(format!("{error:?}").contains("invalid_sql"), "{error:?}");
}

#[test]
fn the_explorer_puts_metrics_with_a_prefix_in_folders() {
    assert_eq!(
        features(Dialect::Prometheus).prefix_folders(),
        Some((METRICS, '_'))
    );
    assert_eq!(features(Dialect::Postgres).prefix_folders(), None);
    assert_eq!(
        sqln_exec::navigator::name_prefix("http_requests_total", '_'),
        Some("http_")
    );
    assert_eq!(sqln_exec::navigator::name_prefix("up", '_'), None);
    assert_eq!(sqln_exec::navigator::name_prefix("_hidden", '_'), None);
}
