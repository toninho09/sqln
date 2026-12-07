//! The Grafana Loki connector. It sends the LogQL statements and the requests of a
//! console to the HTTP API of the server, it follows the live tail of a log selector,
//! and it turns each JSON answer into the rows of a grid.

mod loki;

pub use loki::*;

pub(crate) use sqln_core::{catalog, sink, text};
pub(crate) use sqln_session::{connector, trace};
pub(crate) use sqln_sql::sql;
