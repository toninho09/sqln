//! The languages of SQLN that are not SQL and need no driver library: Kafka, the
//! MongoDB shell, and the requests of Elasticsearch, Loki, and Prometheus. Each module
//! holds its parser, its rules, and its guide. The interface, the agent, and the
//! drivers read them, so this crate depends only on `sqln-core` and `sqln-sql`.

pub mod elasticsearch;
pub mod kafka;
pub mod loki;
pub mod mongodb;
pub mod prometheus;

pub(crate) use sqln_core::{catalog, grid, text};
pub(crate) use sqln_sql::{sql, structure};

use crate::sql::Dialect;

/// Gives the rules of the MongoDB, Elasticsearch, Loki, and Prometheus languages to
/// `sqln-sql`. A second call does nothing.
pub fn install() {
    sql::dialect::register(Dialect::Mongodb, &mongodb::dialect::Mongodb);
    sql::dialect::register(
        Dialect::Elasticsearch,
        &elasticsearch::dialect::Elasticsearch,
    );
    sql::dialect::register(Dialect::Loki, &loki::dialect::Loki);
    sql::dialect::register(Dialect::Prometheus, &prometheus::dialect::Prometheus);
}
