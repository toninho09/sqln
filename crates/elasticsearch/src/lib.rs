//! The Elasticsearch and OpenSearch connector. It sends the REST requests and the SQL
//! statements of a console to the REST API of the server, and it turns each JSON answer
//! into the rows of a grid.

mod elasticsearch;

pub use elasticsearch::*;

pub(crate) use sqln_core::{catalog, grid, sink, text};
pub(crate) use sqln_session::{connector, trace};
pub(crate) use sqln_sql::sql;
