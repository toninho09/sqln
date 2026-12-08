//! Turns a JSON answer of the server into the columns and the rows of a grid: the
//! samples of a query, the item of a list, and the answer of a REST request.

use sqln_session::connector::samples;
pub use sqln_session::connector::samples::{Cell, Grid, List};
pub use sqln_session::connector::samples::{items, rest, whole};

use super::ExecError;
use crate::text;
use serde_json::Value;

/// The paths of the query endpoints.
pub(super) const QUERY_PATHS: &[&str] = &["/api/v1/query", "/api/v1/query_range"];

/// The paths of the lists whose `name` filter chooses one item.
pub(super) const LISTS: &[(&str, List)] = &[
    ("/api/v1/targets", List::Targets),
    ("/api/v1/rules", List::Rules),
    ("/api/v1/alerts", List::Alerts),
];

/// Builds a grid of samples in series order. Each series keeps its time order.
pub fn query(data: &Value) -> Result<Grid<'_>, ExecError> {
    samples::query(data).ok_or_else(|| ExecError::new(text::PROMETHEUS_BAD_ANSWER))
}

/// The path of a request of a list with the item of its filter.
pub fn item_of(path: &str) -> Option<(List, String)> {
    sqln_session::connector::rest::item_of(path, LISTS)
}
