//! The languages of the consoles that send HTTP requests: Elasticsearch and OpenSearch,
//! Grafana Loki, and Prometheus. The interface, the agent, and the driver crates read
//! them. `install` gives their rules to `sqln-sql`, which reads the request line of a
//! console itself.

pub mod elasticsearch;
pub mod loki;
pub mod prometheus;

pub(crate) use sqln_core::catalog;
pub(crate) use sqln_sql::{sql, structure};

use crate::sql::Dialect;

/// Gives the rules of the three languages to `sqln-sql`. A second call does nothing.
pub fn install() {
    sql::dialect::register(
        Dialect::Elasticsearch,
        &elasticsearch::dialect::Elasticsearch,
    );
    sql::dialect::register(Dialect::Loki, &loki::dialect::Loki);
    sql::dialect::register(Dialect::Prometheus, &prometheus::dialect::Prometheus);
}
