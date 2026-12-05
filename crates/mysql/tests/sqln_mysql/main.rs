#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failure.
//! Tests with servers that speak the MySQL protocol. Start them with
//! `compose.test.yaml` and load `scripts/test-env.sh`. Without the variable, a test
//! prints "skipped".

use sqln_mysql::MySqlConnector;
use sqln_session::connector::target::parse_uri;
use sqln_session::connector::{Connector, ResetOutcome, TransactionState};

fn tidb() -> Option<MySqlConnector> {
    match std::env::var("SQLN_TEST_TIDB") {
        Ok(uri) => Some(MySqlConnector::new(parse_uri(&uri).unwrap())),
        Err(_) => {
            println!("skipped: SQLN_TEST_TIDB is not set");
            None
        }
    }
}

/// TiDB gives the system schemas in capital letters and compares names by case.
#[tokio::test]
async fn tidb_catalog_hides_the_system_schemas() {
    let Some(connector) = tidb() else { return };
    let mut session = connector.connect().await.unwrap();
    let catalog = session.read_catalog().await.unwrap();
    let names: Vec<String> = catalog
        .schemas
        .iter()
        .map(|s| s.name.to_ascii_lowercase())
        .collect();
    assert!(names.contains(&"test".to_owned()), "{names:?}");
    for system in [
        "information_schema",
        "mysql",
        "performance_schema",
        "metrics_schema",
    ] {
        assert!(!names.contains(&system.to_owned()), "{names:?}");
    }
}

#[tokio::test]
async fn tidb_sessions_return_clean_to_the_pool() {
    let Some(connector) = tidb() else { return };
    let mut session = connector.connect().await.unwrap();
    assert_eq!(session.transaction_state().await, TransactionState::None);
    assert_eq!(session.reset().await, ResetOutcome::Clean);
}

/// The preparation of a statement with parameters is its own request. A stop before the
/// start must hold on both paths.
#[tokio::test]
async fn a_stop_before_the_start_writes_nothing() {
    use sqln_sql::sql::parameters::{Kind, Parameter};
    use sqln_testkit::stop::{first_cell, refuse_stopped};
    for name in ["SQLN_TEST_MYSQL", "SQLN_TEST_TIDB"] {
        let Ok(uri) = std::env::var(name) else {
            println!("skipped: {name} is not set");
            continue;
        };
        let connector = MySqlConnector::new(parse_uri(&uri).unwrap());
        let mut session = connector.connect().await.unwrap();
        let session = session.as_mut();
        first_cell(session, "DROP TABLE IF EXISTS t_stop_start").await;
        first_cell(session, "CREATE TABLE t_stop_start (a INT)").await;
        refuse_stopped(session, "INSERT INTO t_stop_start VALUES (1)", &[]).await;
        let one = Parameter {
            name: "a".to_owned(),
            kind: Kind::Number,
            value: "1".to_owned(),
        };
        let insert = "INSERT INTO t_stop_start VALUES (?)";
        refuse_stopped(session, insert, &[one]).await;
        let count = first_cell(session, "SELECT COUNT(*) FROM t_stop_start").await;
        assert_eq!(count.as_deref(), Some("0"), "{name}");
        first_cell(session, "DROP TABLE t_stop_start").await;
    }
}
