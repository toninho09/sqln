//! The Prometheus connector. It sends the PromQL statements and the requests of a console
//! to the HTTP API of the server, and it turns each JSON answer into the rows of a grid.

mod prometheus;

pub use prometheus::*;

pub(crate) use sqln_core::{catalog, grid, sink, text};
pub(crate) use sqln_session::{connector, trace};
pub(crate) use sqln_sql::sql;
