//! Tests of the Cassandra/ScyllaDB connector. The tests with a real server are in
//! `server.rs`.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failure.

mod server;

use std::net::TcpListener;

use sqln_cassandra::CassandraConnector;
use sqln_session::connector::target::parse_uri;
use sqln_session::connector::{Connector, ErrorKind};
use sqln_sql::sql::Dialect;
pub(crate) use sqln_testkit::sink::{new_sink, received_types as received};

#[tokio::test]
async fn a_closed_port_is_a_connection_failure_and_not_a_password_failure() {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let target = parse_uri(&format!("cassandra://sqln:spike@127.0.0.1:{port}")).unwrap();
    let connector = CassandraConnector::new(target);
    assert_eq!(connector.dialect(), Dialect::Cassandra);
    let capabilities = connector.capabilities();
    assert!(!capabilities.transactions && !capabilities.data_edit);
    assert!(capabilities.parameters && capabilities.table_filters);
    let error = connector.connect().await.err().unwrap();
    assert_eq!(error.kind, ErrorKind::Connection, "{}", error.message);
    assert!(!error.password_refused);
    assert!(!error.message.contains("spike"), "{}", error.message);
}
