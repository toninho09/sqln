//! The MongoDB connector. It reads the shell subset of SQLN, runs one database command
//! for each statement, and shows each document as Extended JSON in one column.

mod mongodb;

pub use mongodb::*;

pub(crate) use sqln_core::{catalog, grid, sink, text};
pub(crate) use sqln_session::{connector, trace};
pub(crate) use sqln_sql::sql;
