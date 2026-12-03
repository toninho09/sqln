//! Tests with a real Cassandra and a real ScyllaDB. Start them with `compose.test.yaml`
//! and load `scripts/test-env.sh`. Without the variables, a test prints "skipped".

use sqln_cassandra::CassandraConnector;
use sqln_core::catalog::RelationKind;
use sqln_core::grid::Value;
use sqln_core::text;
use sqln_session::connector::target::parse_uri;
use sqln_session::connector::{
    Connector, ErrorKind, ResetOutcome, Session, SessionContext, TransactionCommand,
    TransactionState,
};
use sqln_sql::sql::Dialect;
use sqln_sql::sql::cql::page_text;
use sqln_sql::sql::parameters::{self, Kind, Parameter};
use sqln_testkit::stop::{first_cell, refuse_stopped};

use crate::{new_sink, received};

const VARIABLES: [&str; 2] = ["SQLN_TEST_CASSANDRA", "SQLN_TEST_SCYLLA"];

/// Returns the connection texts of the servers that run. Each test runs on both.
fn servers() -> Vec<String> {
    VARIABLES
        .iter()
        .filter_map(|name| match std::env::var(name) {
            Ok(uri) => Some(uri),
            Err(_) => {
                println!("skipped: {name} is not set");
                None
            }
        })
        .collect()
}

async fn connect(uri: &str) -> Box<dyn Session> {
    CassandraConnector::new(parse_uri(uri).unwrap())
        .connect()
        .await
        .unwrap_or_else(|error| panic!("{uri}: {}", error.message))
}

async fn run(session: &mut Box<dyn Session>, sql: &str) {
    if let Err(error) = session.run(sql, new_sink(1000).0).await {
        panic!("{sql}: {}", error.message);
    }
}

/// Makes the keyspace of a test with one table. Each test has its own keyspace, so
/// the tests can run at the same time.
async fn keyspace(session: &mut Box<dyn Session>, name: &str) {
    run(
        session,
        &format!(
            "CREATE KEYSPACE IF NOT EXISTS {name} WITH replication = \
             {{'class': 'NetworkTopologyStrategy', 'replication_factor': 1}}"
        ),
    )
    .await;
    run(
        session,
        &format!(
            "CREATE TABLE IF NOT EXISTS {name}.items (part int, seq int, label text, \
             data blob, price decimal, big varint, at timestamp, tags set<text>, \
             PRIMARY KEY (part, seq))"
        ),
    )
    .await;
}

#[tokio::test]
async fn cql_values_keep_their_type_null_and_bytes() {
    for uri in servers() {
        let mut session = connect(&uri).await;
        keyspace(&mut session, "sqln_values").await;
        run(
            &mut session,
            "INSERT INTO sqln_values.items (part, seq, label, data, price, big, at, tags) \
             VALUES (1, 1, 'it''s', 0x00ff, 12.50, -123456789012345678901234567890, \
             '2026-12-03 10:20:30.456+0000', {'b', 'a'})",
        )
        .await;
        run(
            &mut session,
            "INSERT INTO sqln_values.items (part, seq) VALUES (1, 2)",
        )
        .await;
        let (sink, mut inbox) = new_sink(1000);
        let end = session
            .run(
                "SELECT seq, label, data, price, big, at, tags FROM sqln_values.items \
                 WHERE part = 1",
                sink,
            )
            .await
            .unwrap();
        assert!(end.has_columns);
        assert_eq!(end.rows, 2);
        assert_eq!(end.changed, None);
        let (columns, types, rows) = received(&mut inbox);
        assert_eq!(
            columns,
            ["seq", "label", "data", "price", "big", "at", "tags"]
        );
        assert_eq!(types[0].as_deref(), Some("int"), "{uri}");
        assert_eq!(rows[0].get(0), Some(Value::Number("1")));
        assert_eq!(rows[0].get(1), Some(Value::Text("it's")));
        assert_eq!(rows[0].get(2), Some(Value::binary(&[0x00, 0xff])));
        assert_eq!(rows[0].get(3), Some(Value::Number("12.50")));
        assert_eq!(
            rows[0].get(4),
            Some(Value::Number("-123456789012345678901234567890"))
        );
        assert_eq!(
            rows[0].get(5),
            Some(Value::Text("2026-12-03 10:20:30.456Z"))
        );
        assert_eq!(rows[0].get(6), Some(Value::Text("{'a', 'b'}")));
        for column in 1..7 {
            assert_eq!(rows[1].get(column), Some(Value::Null), "{uri} {column}");
        }
    }
}

#[tokio::test]
async fn cql_catalog_hides_the_system_keyspaces_and_orders_the_key_columns() {
    for uri in servers() {
        let mut session = connect(&uri).await;
        keyspace(&mut session, "sqln_catalog").await;
        let catalog = session.read_catalog().await.unwrap();
        let names: Vec<&str> = catalog.schemas.iter().map(|s| s.name.as_str()).collect();
        assert!(names.contains(&"sqln_catalog"), "{names:?}");
        assert!(
            !names.iter().any(|name| name.starts_with("system")),
            "{names:?}"
        );
        let schema = catalog
            .schemas
            .iter()
            .find(|schema| schema.name == "sqln_catalog")
            .unwrap();
        let kinds: Vec<(&str, RelationKind)> = schema
            .relations
            .iter()
            .map(|relation| (relation.name.as_str(), relation.kind))
            .collect();
        assert_eq!(kinds, [("items", RelationKind::Table)]);
        let columns = session.read_columns("sqln_catalog", "items").await.unwrap();
        assert_eq!(
            columns,
            ["part", "seq", "at", "big", "data", "label", "price", "tags"]
        );
        // A `USE` of a system keyspace shows it.
        run(&mut session, "USE system_schema").await;
        let catalog = session.read_catalog().await.unwrap();
        assert_eq!(catalog.current_schema.as_deref(), Some("system_schema"));
        assert!(catalog.schemas.iter().any(|s| s.name == "system_schema"));
    }
}

#[tokio::test]
async fn a_composite_partition_key_keeps_its_order() {
    for uri in servers() {
        let mut session = connect(&uri).await;
        keyspace(&mut session, "sqln_composite").await;
        // The declared order of the key differs from the alphabetical order of the names.
        run(
            &mut session,
            "CREATE TABLE IF NOT EXISTS sqln_composite.pair (b int, a int, z int, c int, \
             PRIMARY KEY ((b, a), c))",
        )
        .await;
        let columns = session
            .read_columns("sqln_composite", "pair")
            .await
            .unwrap();
        assert_eq!(columns, ["b", "a", "c", "z"], "{uri}");
    }
}

#[tokio::test]
async fn a_page_of_a_table_skips_the_rows_of_the_earlier_pages() {
    for uri in servers() {
        let mut session = connect(&uri).await;
        keyspace(&mut session, "sqln_pages").await;
        for seq in 1..=5 {
            run(
                &mut session,
                &format!("INSERT INTO sqln_pages.items (part, seq) VALUES (1, {seq})"),
            )
            .await;
        }
        let select = "SELECT seq FROM sqln_pages.items WHERE part = 1";
        let (sink, mut inbox) = new_sink(1000);
        let end = session.run(&page_text(select, 2, 2), sink).await.unwrap();
        assert_eq!(end.rows, 2);
        let rows = received(&mut inbox).2;
        assert_eq!(rows[0].get(0), Some(Value::Number("3")));
        assert_eq!(rows[1].get(0), Some(Value::Number("4")));
        let (sink, mut inbox) = new_sink(1000);
        session.run(&page_text(select, 4, 10), sink).await.unwrap();
        assert_eq!(received(&mut inbox).2.len(), 1);
    }
}

#[tokio::test]
async fn named_parameters_bind_to_the_types_of_the_prepared_statement() {
    for uri in servers() {
        let mut session = connect(&uri).await;
        keyspace(&mut session, "sqln_parameters").await;
        let values = [
            Parameter {
                name: "part".to_owned(),
                kind: Kind::Number,
                value: "7".to_owned(),
            },
            Parameter {
                name: "label".to_owned(),
                kind: Kind::Text,
                value: "x'y".to_owned(),
            },
            Parameter {
                name: "data".to_owned(),
                kind: Kind::Text,
                value: "0x0aff".to_owned(),
            },
        ];
        let bound = parameters::bind(
            "INSERT INTO sqln_parameters.items (part, seq, label, data) \
             VALUES (:part, 1, :label, :data)",
            Dialect::Cassandra,
            &values,
        )
        .unwrap();
        session
            .run_parameters(&bound.sql, &bound.parameters, new_sink(10).0)
            .await
            .unwrap();
        let read = parameters::bind(
            "SELECT label, data FROM sqln_parameters.items WHERE part = :part",
            Dialect::Cassandra,
            &values,
        )
        .unwrap();
        let (sink, mut inbox) = new_sink(10);
        session
            .run_parameters(&read.sql, &read.parameters, sink)
            .await
            .unwrap();
        let rows = received(&mut inbox).2;
        assert_eq!(rows[0].get(0), Some(Value::Text("x'y")));
        assert_eq!(rows[0].get(1), Some(Value::binary(&[0x0a, 0xff])));
        // A text that is not a number of the column gives the reason.
        let bad = [Parameter {
            name: "part".to_owned(),
            kind: Kind::Text,
            value: "seven".to_owned(),
        }];
        let bound = parameters::bind(&read_text(), Dialect::Cassandra, &bad).unwrap();
        let error = session
            .run_parameters(&bound.sql, &bound.parameters, new_sink(10).0)
            .await
            .unwrap_err();
        assert!(error.message.contains("part"), "{}", error.message);
        assert!(!error.message.contains("seven"), "{}", error.message);
    }
}

fn read_text() -> String {
    "SELECT label FROM sqln_parameters.items WHERE part = :part".to_owned()
}

#[tokio::test]
async fn the_cleanup_returns_to_the_keyspace_of_the_connection() {
    for uri in servers() {
        let mut session = connect(&uri).await;
        keyspace(&mut session, "sqln_reset").await;
        let base = uri.trim_end_matches('/');
        let mut session = connect(&format!("{base}/sqln_reset")).await;
        let keyspace = "SELECT keyspace_name FROM system_schema.keyspaces LIMIT 1";
        run(&mut session, "USE system_schema").await;
        assert_eq!(session.reset().await, ResetOutcome::Clean);
        let catalog = session.read_catalog().await.unwrap();
        assert_eq!(catalog.current_schema.as_deref(), Some("sqln_reset"));
        // The console selector changes the keyspace of the session.
        let context = SessionContext {
            schema: Some("system_schema".to_owned()),
            ..SessionContext::default()
        };
        session.apply_context(&context).await.unwrap();
        assert!(first_cell(session.as_mut(), keyspace).await.is_some());
        // Without a keyspace in the connection, a `USE` cannot be undone.
        let mut session = connect(base).await;
        assert_eq!(session.reset().await, ResetOutcome::Clean);
        run(&mut session, "USE sqln_reset").await;
        assert_eq!(session.reset().await, ResetOutcome::Discard);
    }
}

#[tokio::test]
async fn a_read_only_session_runs_only_the_known_reads() {
    for uri in servers() {
        let mut session = connect(&uri).await;
        keyspace(&mut session, "sqln_read_only").await;
        let context = SessionContext {
            read_only: true,
            ..SessionContext::default()
        };
        session.apply_context(&context).await.unwrap();
        let error = session
            .run(
                "INSERT INTO sqln_read_only.items (part, seq) VALUES (1, 1)",
                new_sink(10).0,
            )
            .await
            .unwrap_err();
        assert_eq!(error.kind, ErrorKind::Permission);
        assert_eq!(error.message, text::CASSANDRA_READ_ONLY);
        run(&mut session, "SELECT * FROM sqln_read_only.items").await;
        assert_eq!(session.reset().await, ResetOutcome::Clean);
        run(
            &mut session,
            "INSERT INTO sqln_read_only.items (part, seq) VALUES (1, 1)",
        )
        .await;
    }
}

#[tokio::test]
async fn errors_have_their_kind_and_transactions_are_refused() {
    for uri in servers() {
        let mut session = connect(&uri).await;
        let error = session
            .run("SELEC * FROM nowhere", new_sink(10).0)
            .await
            .unwrap_err();
        assert_eq!(error.kind, ErrorKind::Syntax, "{}", error.message);
        let error = session
            .run("SELECT * FROM sqln_missing.items", new_sink(10).0)
            .await
            .unwrap_err();
        assert_eq!(error.kind, ErrorKind::Syntax, "{}", error.message);
        assert_eq!(session.transaction_state().await, TransactionState::None);
        let error = session
            .control(TransactionCommand::Begin)
            .await
            .unwrap_err();
        assert_eq!(error.kind, ErrorKind::Unsupported);
        assert_eq!(error.message, text::CASSANDRA_NO_TRANSACTIONS);
        // The session stays usable after an error.
        run(&mut session, "SELECT release_version FROM system.local").await;
    }
}

#[tokio::test]
async fn a_stop_before_the_start_sends_nothing() {
    for uri in servers() {
        let mut session = connect(&uri).await;
        keyspace(&mut session, "sqln_stop").await;
        let insert = "INSERT INTO sqln_stop.items (part, seq) VALUES (9, 9)";
        refuse_stopped(session.as_mut(), insert, &[]).await;
        let bound = parameters::bind(
            "INSERT INTO sqln_stop.items (part, seq) VALUES (:part, 9)",
            Dialect::Cassandra,
            &[Parameter {
                name: "part".to_owned(),
                kind: Kind::Number,
                value: "9".to_owned(),
            }],
        )
        .unwrap();
        refuse_stopped(session.as_mut(), &bound.sql, &bound.parameters).await;
        let count = first_cell(
            session.as_mut(),
            "SELECT count(*) FROM sqln_stop.items WHERE part = 9",
        )
        .await;
        assert_eq!(count.as_deref(), Some("0"));
    }
}

#[tokio::test]
async fn scylladb_refuses_a_wrong_password_and_asks_for_another() {
    let Ok(uri) = std::env::var("SQLN_TEST_SCYLLA") else {
        println!("skipped: SQLN_TEST_SCYLLA is not set");
        return;
    };
    let mut target = parse_uri(&uri).unwrap();
    target.password = Some(sqln_session::connector::target::Secret::new("wrong"));
    let error = CassandraConnector::new(target)
        .connect()
        .await
        .err()
        .unwrap();
    assert!(error.password_refused, "{}", error.message);
    assert_eq!(error.message, text::CASSANDRA_REFUSED);
    let mut target = parse_uri(&uri).unwrap();
    target.user = String::new();
    target.password = None;
    let error = CassandraConnector::new(target)
        .connect()
        .await
        .err()
        .unwrap();
    assert!(error.password_refused, "{}", error.message);
}

fn tls_server() -> Option<(String, String)> {
    let port = std::env::var("SQLN_SCYLLA_TLS_PORT").ok();
    let certs = std::env::var("SQLN_CERTS").ok();
    match (port, certs, std::env::var("SQLN_TEST_TLS").ok()) {
        (Some(port), Some(certs), Some(_)) => Some((port, certs)),
        _ => {
            println!("skipped: SQLN_TEST_TLS, SQLN_SCYLLA_TLS_PORT, or SQLN_CERTS is not set");
            None
        }
    }
}

/// The certificate of the test server names `localhost`, and the driver checks the
/// address of the node. SQLN accepts the name of the connection.
#[tokio::test]
async fn scylladb_tls_verifies_the_server_with_the_ca_file() {
    let Some((port, certs)) = tls_server() else {
        return;
    };
    let base = format!("scylladb://localhost:{port}");
    let trusted = parse_uri(&format!(
        "{base}?sslmode=verify-full&sslrootcert={certs}/ca.crt"
    ))
    .unwrap();
    let mut session = CassandraConnector::new(trusted)
        .connect()
        .await
        .unwrap_or_else(|error| panic!("{}", error.message));
    run(&mut session, "SELECT release_version FROM system.local").await;
    // The system roots do not hold the test authority.
    let untrusted = parse_uri(&format!("{base}?sslmode=verify-full")).unwrap();
    assert!(CassandraConnector::new(untrusted).connect().await.is_err());
}
