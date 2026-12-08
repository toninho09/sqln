//! Tests with a real Prometheus server. Start it with `compose.test.yaml` and load
//! `scripts/test-env.sh`. Without the variables, a test prints "skipped".

use sqln_core::catalog::RelationKind;
use sqln_session::connector::target::parse_uri;
use sqln_session::connector::{Connector, Session};

use super::{cells, new_sink, received};

fn connector(uri: &str) -> sqln_http::prometheus::PrometheusConnector {
    sqln_http::prometheus::PrometheusConnector::new(parse_uri(uri).unwrap())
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

#[tokio::test]
async fn prometheus_reads_its_metrics_its_samples_and_its_catalog() {
    let Ok(uri) = std::env::var("SQLN_TEST_PROMETHEUS") else {
        println!("skipped: SQLN_TEST_PROMETHEUS is not set");
        return;
    };
    let mut session = connector(&uri).connect().await.unwrap();
    // The test server reads itself, so `up` has a sample after some seconds.
    let mut found = false;
    for _ in 0..12 {
        let (columns, rows) = run(&mut session, "up").await;
        // Without a sample, the answer names no label.
        if !rows.is_empty() {
            assert_eq!(columns, ["__name__", "instance", "job", "time", "value"]);
        } else {
            assert_eq!(columns, ["__name__", "time", "value"]);
        }
        if !rows.is_empty() {
            assert!(
                rows.iter().any(|row| row[4].as_deref() == Some("1")),
                "{rows:?}"
            );
            found = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
    assert!(found, "the test server reads itself");
    let (_, rows) = run(&mut session, "POST /api/v1/query\n{\"query\":\"1 + 2\"}").await;
    assert_eq!(rows[0][1].as_deref(), Some("3"));
    // A new server has a sample only for the seconds since its first read, so the
    // range holds fewer points than its ten minutes. The points are one minute apart.
    let (columns, rows) = run(&mut session, "up OVER 10m STEP 1m").await;
    assert!(!rows.is_empty(), "{rows:?}");
    assert!(rows.len() <= 11, "{rows:?}");
    let time = columns.iter().position(|column| column == "time").unwrap();
    for pair in rows.windows(2) {
        assert_ne!(pair[0][time], pair[1][time], "{rows:?}");
    }
    assert!(
        rows.windows(2).all(|pair| pair[0][time] < pair[1][time]),
        "{rows:?}"
    );
    let (_, rows) = run(&mut session, "GET /api/v1/label/__name__/values").await;
    assert!(rows.iter().any(|row| row[0].as_deref() == Some("up")));

    let catalog = session.read_catalog().await.unwrap();
    let metrics = catalog
        .schemas
        .iter()
        .find(|schema| schema.name == "metrics")
        .unwrap();
    assert!(
        metrics
            .relations
            .iter()
            .any(|relation| relation.name == "up" && relation.kind == RelationKind::Table)
    );
    let targets = catalog
        .schemas
        .iter()
        .find(|schema| schema.name == "targets")
        .unwrap();
    assert!(
        !targets.relations.is_empty(),
        "the test server reads itself"
    );
    let labels = catalog
        .schemas
        .iter()
        .find(|schema| schema.name == "labels")
        .unwrap();
    assert!(
        labels
            .relations
            .iter()
            .any(|relation| relation.name == "instance")
    );

    let (columns, _) = session.read_noted_columns("metrics", "up").await.unwrap();
    assert!(
        columns.iter().any(|column| column == "instance"),
        "{columns:?}"
    );
    let (columns, _) = session
        .read_noted_columns("targets", &targets.relations[0].name)
        .await
        .unwrap();
    assert!(
        columns.iter().any(|column| column == "health"),
        "{columns:?}"
    );
}

#[tokio::test]
async fn prometheus_tls_verifies_the_server_with_the_ca_file() {
    let port = std::env::var("SQLN_PROMETHEUS_TLS_PORT").ok();
    let certs = std::env::var("SQLN_CERTS").ok();
    let (Some(port), Some(certs), Some(_)) = (port, certs, std::env::var("SQLN_TEST_TLS").ok())
    else {
        println!("skipped: SQLN_TEST_TLS, SQLN_PROMETHEUS_TLS_PORT, or SQLN_CERTS is not set");
        return;
    };
    let base = format!("prometheus://localhost:{port}");
    let trusted = format!("{base}?sslmode=verify-full&sslrootcert={certs}/ca.crt");
    let mut session = connector(&trusted).connect().await.unwrap();
    run(&mut session, "GET /api/v1/status/buildinfo").await;
    // The system roots do not hold the test authority.
    let untrusted = format!("{base}?sslmode=verify-full");
    assert!(connector(&untrusted).connect().await.is_err());
}
