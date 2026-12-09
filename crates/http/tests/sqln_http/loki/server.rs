//! Tests with a real Loki server. Start it with `compose.test.yaml` and load
//! `scripts/test-env.sh`. Without the variables, a test prints "skipped".

use std::time::Duration;

use sqln_core::catalog::RelationKind;
use sqln_core::sink::ReadLimit;
use sqln_session::connector::target::parse_uri;
use sqln_session::connector::{Connector, Session, SessionContext};

use super::{cells, new_sink, received};

fn connector(uri: &str) -> sqln_http::loki::LokiConnector {
    sqln_http::loki::LokiConnector::new(parse_uri(uri).unwrap())
}

/// Connects. A server that the compose file just started can need some seconds.
async fn connect(uri: &str) -> Box<dyn Session> {
    let mut last = None;
    for _ in 0..10 {
        match connector(uri).connect().await {
            Ok(session) => return session,
            Err(error) => last = Some(error),
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    panic!("{uri}: {}", last.unwrap().message);
}

/// Runs a statement and returns its columns and its rows.
async fn run(
    session: &mut Box<dyn Session>,
    text: &str,
) -> (Vec<String>, Vec<Vec<Option<String>>>) {
    let (sink, mut inbox) = new_sink(1000);
    session
        .run(text, sink)
        .await
        .unwrap_or_else(|error| panic!("{text}: {}", error.message));
    let (columns, rows, _) = received(&mut inbox);
    (columns, rows.iter().map(cells).collect())
}

/// Sends lines to the server. The lines have the labels `job` and `host`.
async fn push(session: &mut Box<dyn Session>, job: &str, host: &str, lines: &[&str]) {
    let now = chrono::Utc::now().timestamp_micros() * 1000;
    let values = lines
        .iter()
        .enumerate()
        .map(|(at, line)| format!(r#"["{}","{} {}"]"#, now + at as i64, line, job))
        .collect::<Vec<_>>()
        .join(",");
    let text = format!(
        r#"POST /loki/api/v1/push
{{"streams":[{{"stream":{{"job":"{job}","host":"{host}"}},"values":[{values}]}}]}}"#
    );
    run(session, &text).await;
}

#[tokio::test]
async fn loki_reads_its_lines_its_metrics_and_its_catalog() {
    let Ok(uri) = std::env::var("SQLN_TEST_LOKI") else {
        println!("skipped: SQLN_TEST_LOKI is not set");
        return;
    };
    let mut session = connect(&uri).await;
    let host = format!("test-{}", chrono::Utc::now().timestamp_micros());
    let api = format!(r#"{{job="api",host="{host}"}}"#);
    let web = format!(r#"{{job="web",host="{host}"}}"#);
    push(&mut session, "api", &host, &["line one", "line two"]).await;
    push(&mut session, "web", &host, &["LIMIT=three TAIL=last"]).await;
    // The server needs a moment to index the lines.
    let mut rows = Vec::new();
    for _ in 0..10 {
        let (columns, found) = run(&mut session, &api).await;
        if !found.is_empty() {
            assert!(columns.iter().any(|column| column == "job"));
            assert_eq!(&columns[columns.len() - 2..], ["time", "line"]);
        }
        rows = found;
        if rows.len() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(
        rows.iter()
            .all(|row| row.iter().any(|cell| cell.as_deref() == Some("api")))
    );
    assert!(rows[0].last().unwrap().as_deref().unwrap().ends_with("api"));
    let (columns, rows) = run(&mut session, &format!("count_over_time({api}[1h])")).await;
    assert_eq!(&columns[columns.len() - 2..], ["time", "value"]);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].last().unwrap().as_deref(), Some("2"));
    let (columns, rows) = run(&mut session, &format!(r#"{web} |= "three" OVER 5m"#)).await;
    assert_eq!(&columns[columns.len() - 2..], ["time", "line"]);
    assert_eq!(rows.len(), 1, "{rows:?}");
    for (label, line) in [("LIMIT", "three"), ("TAIL", "last")] {
        let (_, rows) = run(
            &mut session,
            &format!(
                r#"{web} | logfmt --strict {label} | line_format "{{{{.{label}}}}}" LIMIT 10"#
            ),
        )
        .await;
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].last().unwrap().as_deref(), Some(line));
    }
    let (_, rows) = run(&mut session, "GET /loki/api/v1/label/job/values").await;
    assert!(rows.iter().any(|row| row[0].as_deref() == Some("api")));

    let catalog = session.read_catalog().await.unwrap();
    let relations = |name: &str| {
        catalog
            .schemas
            .iter()
            .find(|schema| schema.name == name)
            .unwrap()
            .relations
            .iter()
            .map(|relation| (relation.name.as_str(), relation.kind))
            .collect::<Vec<_>>()
    };
    assert!(
        relations("labels")
            .iter()
            .any(|(name, kind)| *name == "job" && *kind == RelationKind::View)
    );
    assert!(
        relations("streams")
            .iter()
            .any(|(name, kind)| name.contains(r#"job="api""#) && *kind == RelationKind::View),
        "{:?}",
        relations("streams")
    );
    // The ruler of the test server has no rule, so its list is empty.
    assert!(relations("rules").is_empty(), "{:?}", relations("rules"));

    let stream = relations("streams")
        .into_iter()
        .find(|(name, _)| name.contains(r#"job="api""#))
        .unwrap()
        .0;
    let (columns, _) = session.read_noted_columns("streams", stream).await.unwrap();
    assert!(columns.contains(&"job".to_owned()), "{columns:?}");
    let (columns, _) = session.read_noted_columns("labels", "job").await.unwrap();
    assert!(columns.iter().any(|column| column == "api"), "{columns:?}");
}

#[tokio::test]
async fn loki_sends_new_lines_until_the_stop() {
    let Ok(uri) = std::env::var("SQLN_TEST_LOKI") else {
        println!("skipped: SQLN_TEST_LOKI is not set");
        return;
    };
    check_tail(&uri).await;
}

#[tokio::test]
async fn loki_tls_sends_new_lines_until_the_stop() {
    let Some((uri, _)) = tls_uris() else {
        return;
    };
    check_tail(&uri).await;
}

async fn check_tail(uri: &str) {
    let mut session = connect(uri).await;
    let job = format!("tail-{}", chrono::Utc::now().timestamp_micros());
    push(&mut session, &job, "a", &["extracted=backlog"]).await;
    session
        .apply_context(&SessionContext {
            read_only: true,
            ..SessionContext::default()
        })
        .await
        .unwrap();
    let (mut sink, mut inbox) = new_sink(1000);
    sink.live();
    let stop = sink.stop_token();
    let selector = format!(r#"{{job="{job}"}} | logfmt LIMIT 1 TAIL"#);
    let tail = tokio::spawn(async move {
        let result = session.run(&selector, sink).await;
        (session, result)
    });
    let mut lines = Vec::new();
    let mut sent = false;
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let (columns, rows, notices) = received(&mut inbox);
        assert!(
            columns.is_empty() || columns == ["time", "line", "labels"],
            "{columns:?}"
        );
        assert!(notices.is_empty(), "{notices:?}");
        lines.extend(rows);
        if lines.len() >= 2 {
            break;
        }
        if lines.len() == 1 && !sent {
            let mut other = connect(uri).await;
            push(&mut other, &job, "a", &["extracted=new late=yes"]).await;
            sent = true;
        }
    }
    assert_eq!(lines.len(), 2, "{lines:?}");
    let backlog = cells(&lines[0]);
    let new = cells(&lines[1]);
    let backlog_labels = backlog[2].as_deref().unwrap();
    let new_labels = new[2].as_deref().unwrap();
    assert!(
        backlog_labels.contains(r#"extracted="backlog""#),
        "{backlog_labels}"
    );
    assert!(!backlog_labels.contains("late="), "{backlog_labels}");
    assert!(new_labels.contains(r#"extracted="new""#), "{new_labels}");
    assert!(new_labels.contains(r#"late="yes""#), "{new_labels}");
    stop.cancel();
    let (mut session, end) = tokio::time::timeout(Duration::from_secs(5), tail)
        .await
        .expect("the tail did not end after Stop")
        .unwrap();
    assert!(end.is_ok(), "{:?}", end.unwrap_err());
    // The session stays usable after a stop.
    let (_, rows) = run(&mut session, "GET /loki/api/v1/labels").await;
    assert!(!rows.is_empty());
}

fn tls_uris() -> Option<(String, String)> {
    let port = std::env::var("SQLN_LOKI_TLS_PORT").ok();
    let certs = std::env::var("SQLN_CERTS").ok();
    let (Some(port), Some(certs), Some(_)) = (port, certs, std::env::var("SQLN_TEST_TLS").ok())
    else {
        println!("skipped: SQLN_TEST_TLS, SQLN_LOKI_TLS_PORT, or SQLN_CERTS is not set");
        return None;
    };
    let untrusted = format!("loki://localhost:{port}?sslmode=verify-full");
    let trusted = format!("{untrusted}&sslrootcert={certs}/ca.crt");
    Some((trusted, untrusted))
}

#[tokio::test]
async fn loki_tls_verifies_the_server_with_the_ca_file() {
    let Some((trusted, untrusted)) = tls_uris() else {
        return;
    };
    let mut session = connect(&trusted).await;
    let (_, rows) = run(&mut session, "GET /loki/api/v1/status/buildinfo").await;
    assert!(rows[0][0].as_ref().unwrap().contains("\"version\""));
    // The system roots do not hold the test authority.
    assert!(connector(&untrusted).connect().await.is_err());
}

#[tokio::test]
async fn a_range_query_stops_at_the_row_cap_of_the_sink() {
    let Ok(uri) = std::env::var("SQLN_TEST_LOKI") else {
        println!("skipped: SQLN_TEST_LOKI is not set");
        return;
    };
    let mut session = connect(&uri).await;
    let job = format!("cap-{}", chrono::Utc::now().timestamp_micros());
    push(&mut session, &job, "a", &["one", "two", "three"]).await;
    let query = format!(r#"{{job="{job}"}} OVER 5m"#);
    for _ in 0..10 {
        let (sink, mut inbox) = new_sink(1);
        let end = session.run(&query, sink).await.unwrap();
        if end.limit == ReadLimit::RowCap {
            assert_eq!(received(&mut inbox).1.len(), 1);
            return;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    panic!("the range query did not reach the row cap");
}
