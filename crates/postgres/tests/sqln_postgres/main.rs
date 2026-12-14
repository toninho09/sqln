#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failure.
//! Tests with servers that speak the PostgreSQL protocol. Start them with
//! `compose.test.yaml` and load `scripts/test-env.sh`. Without the variable, a test
//! prints "skipped".

use sqln_postgres::PostgresConnector;
use sqln_session::connector::target::parse_uri;
use sqln_session::connector::{Connector, ResetOutcome, TransactionCommand, TransactionState};

fn cockroach() -> Option<PostgresConnector> {
    match std::env::var("SQLN_TEST_COCKROACH") {
        Ok(uri) => Some(PostgresConnector::new(parse_uri(&uri).unwrap())),
        Err(_) => {
            println!("skipped: SQLN_TEST_COCKROACH is not set");
            None
        }
    }
}

/// CockroachDB gives two different clocks in each statement. The probe must not read
/// that difference as an open transaction.
#[tokio::test]
async fn cockroach_shows_a_transaction_only_while_one_is_open() {
    let Some(connector) = cockroach() else { return };
    let mut session = connector.connect().await.unwrap();
    assert_eq!(session.transaction_state().await, TransactionState::None);
    session.control(TransactionCommand::Begin).await.unwrap();
    assert_eq!(session.transaction_state().await, TransactionState::Open);
    session.control(TransactionCommand::Rollback).await.unwrap();
    assert_eq!(session.transaction_state().await, TransactionState::None);
}

/// CockroachDB refuses `DISCARD PLANS`. The pool must keep the session all the same.
#[tokio::test]
async fn cockroach_sessions_return_clean_to_the_pool() {
    let Some(connector) = cockroach() else { return };
    let mut session = connector.connect().await.unwrap();
    assert_eq!(session.reset().await, ResetOutcome::Clean);
    assert_eq!(session.transaction_state().await, TransactionState::None);
}

#[tokio::test]
async fn cockroach_catalog_hides_the_internal_schema() {
    let Some(connector) = cockroach() else { return };
    let mut session = connector.connect().await.unwrap();
    let catalog = session.read_catalog().await.unwrap();
    let names: Vec<&str> = catalog.schemas.iter().map(|s| s.name.as_str()).collect();
    assert!(names.contains(&"public"), "{names:?}");
    assert!(!names.contains(&"crdb_internal"), "{names:?}");
}

/// The preparation of a statement with parameters is its own request. A stop before the
/// start must hold on both paths.
#[tokio::test]
async fn a_stop_before_the_start_writes_nothing() {
    use sqln_sql::sql::parameters::{Kind, Parameter};
    use sqln_testkit::stop::{first_cell, refuse_stopped};
    for name in ["SQLN_TEST_POSTGRES", "SQLN_TEST_COCKROACH"] {
        let Ok(uri) = std::env::var(name) else {
            println!("skipped: {name} is not set");
            continue;
        };
        let connector = PostgresConnector::new(parse_uri(&uri).unwrap());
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
        let insert = "INSERT INTO t_stop_start VALUES ($1)";
        refuse_stopped(session, insert, &[one]).await;
        let count = first_cell(session, "SELECT COUNT(*) FROM t_stop_start").await;
        assert_eq!(count.as_deref(), Some("0"), "{name}");
        first_cell(session, "DROP TABLE t_stop_start").await;
    }
}

/// CockroachDB has no `pg_cancel_backend`, `pg_terminate_backend`, or `pg_blocking_pids`.
/// The error must say the server is not PostgreSQL and name the commands it has.
#[tokio::test]
async fn cockroach_explains_the_missing_session_functions() {
    use sqln_core::text;
    use sqln_testkit::sink::new_sink;
    let Some(connector) = cockroach() else { return };
    let mut session = connector.connect().await.unwrap();
    for sql in [
        "SELECT pg_catalog.pg_cancel_backend(1)",
        "SELECT pg_catalog.pg_terminate_backend(1)",
        "SELECT pg_catalog.pg_blocking_pids(1)",
    ] {
        let error = session.run(sql, new_sink(10).0).await.err().unwrap();
        assert!(
            error
                .message
                .ends_with(text::POSTGRES_LACKS_BACKEND_FUNCTION),
            "{sql}: {}",
            error.message
        );
    }
}
