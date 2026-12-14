//! The connectors of SQLN that speak HTTP: ClickHouse, Trino, libSQL, Elasticsearch, Loki, and
//! Prometheus. They share `reqwest` and the REST layer of `sqln-session`. Each one is a
//! feature, so a build keeps only the drivers that it names.

#[cfg(feature = "clickhouse")]
pub mod clickhouse;
#[cfg(feature = "elasticsearch")]
pub mod elasticsearch;
#[cfg(feature = "libsql")]
pub mod libsql;
#[cfg(feature = "loki")]
pub mod loki;
#[cfg(feature = "prometheus")]
pub mod prometheus;
#[cfg(feature = "trino")]
pub mod trino;

// Each driver uses a part of these names, so a build with few features leaves some unused.
#[allow(unused_imports)]
pub(crate) use sqln_core::{catalog, grid, sink, text};
#[allow(unused_imports)]
pub(crate) use sqln_session::{connector, trace};
#[allow(unused_imports)]
pub(crate) use sqln_sql::sql;
