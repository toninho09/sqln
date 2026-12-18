use sqln_agent::policy::validate;
use sqln_core::catalog::{Catalog, Relation, Schema};
use sqln_exec::complete::suggest;
use sqln_lang::loki::{LABELS, STREAMS};
use sqln_sql::sql::Dialect;

#[test]
fn completes_names_and_values_from_the_catalog() {
    let schema = |name: &str, names: &[&str]| Schema {
        name: name.into(),
        relations: names
            .iter()
            .map(|name| Relation {
                name: (*name).into(),
                ..Relation::default()
            })
            .collect(),
        ..Schema::default()
    };
    let catalog = Catalog {
        schemas: vec![
            schema(LABELS, &["job", "host"]),
            schema(
                STREAMS,
                &[
                    r#"{host="a", job="api"}"#,
                    r#"{job="web"}"#,
                    r#"{job="app\"test"}"#,
                ],
            ),
        ],
        current_schema: Some(STREAMS.into()),
    };
    let inserts = |text: &str| {
        suggest(text, text.len(), Dialect::Loki, Some(&catalog))
            .items
            .into_iter()
            .map(|item| item.insert)
            .collect::<Vec<_>>()
    };
    assert!(inserts("{").contains(&"job".to_owned()));
    assert_eq!(inserts("{jo"), ["job"]);
    for operator in ["=", "=~", "!=", "!~"] {
        assert_eq!(inserts(&format!("{{job{operator}")).len(), 3);
        assert_eq!(inserts(&format!("{{job{operator}\"we")), ["web"]);
    }
    assert_eq!(inserts(r#"{job="app"#), [r#"app\"test"#]);
    assert!(
        inserts(r#"{job="api"} OVER 1h "#)
            .iter()
            .any(|item| item.eq_ignore_ascii_case("STEP"))
    );
    assert!(inserts("GET /loki/api/v1/labels").is_empty());
}

#[test]
fn completes_logql_words_and_sqln_clauses_with_their_own_syntax() {
    let inserts = |text: &str| {
        suggest(text, text.len(), Dialect::Loki, None)
            .items
            .into_iter()
            .map(|item| item.insert)
            .collect::<Vec<_>>()
    };
    assert!(inserts("histogram_").is_empty());
    assert_eq!(inserts("rate_c"), ["rate_counter()"]);
    assert_eq!(inserts(r#"{job="api"} | REG"#), ["regexp"]);
    assert_eq!(inserts(r#"{job="api"} ov"#), ["OVER"]);
    assert_eq!(inserts(r#"{job="api"} ta"#), ["TAIL"]);
}

#[test]
fn agents_accept_reads_but_not_writes_or_live_queries() {
    let check = |text: &str| validate(&[text.into()], Dialect::Loki);
    assert!(check(r#"{job="api"} OVER 5m LIMIT 5"#).is_ok());
    assert!(check("GET /loki/api/v1/labels").is_ok());
    assert!(check("POST /loki/api/v1/push\n{}").is_err());
    assert!(check(r#"{job="api"} TAIL"#).is_err());
}

#[test]
fn the_explorer_writes_streams_without_the_labels_that_all_streams_share() {
    let features = sqln_exec::dialect::features(Dialect::Loki);
    let names = [
        r#"{env="prod", job="api", level="error"}"#,
        r#"{env="prod", job="web", level="error"}"#,
        r#"{env="prod", job="api, b", level="error"}"#,
    ];
    let shared = features.shared_parts(STREAMS, &mut names.iter().copied());
    assert_eq!(shared, [r#"env="prod""#, r#"level="error""#]);
    assert_eq!(
        features.short_name(names[2], &shared).as_deref(),
        Some(r#"{job="api, b"}"#)
    );
    // A stream of only shared labels keeps its full name.
    assert_eq!(
        features.short_name(r#"{env="prod", level="error"}"#, &shared),
        None
    );
    // One stream, or another schema, has no shared labels.
    assert!(
        features
            .shared_parts(STREAMS, &mut names[..1].iter().copied())
            .is_empty()
    );
    assert!(
        features
            .shared_parts(LABELS, &mut names.iter().copied())
            .is_empty()
    );
    // Streams without a common label keep their names.
    let apart = [r#"{job="a"}"#, r#"{host="b"}"#];
    assert!(
        features
            .shared_parts(STREAMS, &mut apart.iter().copied())
            .is_empty()
    );
}
