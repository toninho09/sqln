//! The MCP agent on a Cassandra connection: the syntax guide.

use super::*;
use crate::common::mock::{MockConnector, RunHandler};
use sqln::connector::StatementEnd;
use sqln::sql::cql::GUIDE;
use std::sync::Arc;

#[test]
fn the_cql_guide_comes_once_per_session() {
    let handler: RunHandler = Arc::new(|_, _| Box::pin(async { Ok(StatementEnd::default()) }));
    let mut h = Harness::options(
        Options {
            connector: Some(Arc::new(MockConnector::new(Dialect::Cassandra, handler))),
            ..Default::default()
        },
        KeyboardMode::Conventional,
    );
    h.authorize();
    let first = h.tool(json!({"method":"get_context"})).unwrap();
    assert_eq!(first["syntax"], json!({ "Cassandra": GUIDE }));
    let later = h.tool(json!({"method":"get_context"})).unwrap();
    let note = later["syntax"]["Cassandra"].as_str().unwrap();
    assert!(note.contains("include_syntax"), "{note}");
}
