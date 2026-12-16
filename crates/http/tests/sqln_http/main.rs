#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failure.
// Root of the test binary of sqln-http. Each file in this folder is a mod below, and
// each folder holds the mods of its file; scripts/check-test-files.sh enforces it.

mod clickhouse;
mod elasticsearch;
mod libsql;
mod loki;
mod prometheus;
mod trino;

use sqln_session::connector::target::{NetworkTarget, parse_uri};
use sqln_session::connector::{Connector, Session};
use sqln_testkit::http::HttpServer;

/// The target of a fake server: `{scheme}://{credentials}127.0.0.1:{port}{path}`.
/// `credentials` ends with `@` when it is not empty.
fn local(server: &HttpServer, scheme: &str, credentials: &str, path: &str) -> NetworkTarget {
    parse_uri(&format!(
        "{scheme}://{credentials}127.0.0.1:{}{path}",
        server.port
    ))
    .unwrap()
}

/// Opens a session that must connect.
async fn connect(connector: impl Connector) -> Box<dyn Session> {
    connector.connect().await.unwrap()
}
