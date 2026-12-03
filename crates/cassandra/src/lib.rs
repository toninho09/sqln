//! The Cassandra and ScyllaDB connector. It sends CQL statements over the native
//! protocol with the ScyllaDB driver, which serves both servers.

mod cassandra;

pub use cassandra::*;

pub(crate) use sqln_core::{catalog, grid, sink, text};
pub(crate) use sqln_session::{connector, trace};
pub(crate) use sqln_sql::sql;
