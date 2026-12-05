//! Tests of the Cassandra/ScyllaDB connector. The tests with a real server are in
//! `server.rs`.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failure.

mod server;

use std::net::TcpListener;
use std::sync::Arc;

use sqln_cassandra::CassandraConnector;
use sqln_core::grid::{Budget, Row};
use sqln_core::sink::{ResultSink, SinkEvent, StatementKey};
use sqln_session::connector::target::parse_uri;
use sqln_session::connector::{Connector, ErrorKind};
use sqln_sql::sql::Dialect;
use tokio::sync::mpsc::{Receiver, channel};

pub(crate) fn new_sink(cap: usize) -> (ResultSink, Receiver<SinkEvent>) {
    let (events, inbox) = channel(1024);
    let key = StatementKey {
        console: 1,
        execution: 1,
        index: 0,
    };
    (
        ResultSink::new(key, events, Arc::new(Budget::new(1 << 30)), cap),
        inbox,
    )
}

/// Returns the columns, the types, and the rows that reached the sink.
pub(crate) fn received(
    inbox: &mut Receiver<SinkEvent>,
) -> (Vec<String>, Vec<Option<String>>, Vec<Row>) {
    let (mut columns, mut types, mut rows) = (Vec::new(), Vec::new(), Vec::new());
    while let Ok(event) = inbox.try_recv() {
        match event {
            SinkEvent::Columns {
                columns: names,
                types: kinds,
                ..
            } => {
                columns = names;
                types = kinds;
            }
            SinkEvent::Rows { rows: batch, .. } => rows.extend(batch),
            _ => {}
        }
    }
    (columns, types, rows)
}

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
