//! Turns a JSON answer of the server into the columns and the rows of a grid: the
//! samples of a query, the item of a list, and the answer of a REST request.

use sqln_session::connector::samples;
pub use sqln_session::connector::samples::{Cell, Grid, List};
pub use sqln_session::connector::samples::{items, rest, whole};

use super::ExecError;
use crate::text;
use serde_json::Value;

/// Returns true for the path of a query endpoint.
pub(super) fn is_query(path: &str) -> bool {
    matches!(
        path.trim_start_matches('/').split('?').next().unwrap_or(""),
        "api/v1/query" | "api/v1/query_range"
    )
}

/// Builds a grid of samples in series order. Each series keeps its time order.
pub fn query(data: &Value) -> Result<Grid<'_>, ExecError> {
    samples::query(data).ok_or_else(|| ExecError::new(text::PROMETHEUS_BAD_ANSWER))
}

/// The path of a request of a list with the item of its filter.
pub fn item_of(path: &str) -> Option<(List, String)> {
    let Ok(url) = reqwest::Url::parse("http://server").and_then(|url| url.join(path)) else {
        return None;
    };
    let list = match url.path().trim_end_matches('/') {
        "/api/v1/targets" => List::Targets,
        "/api/v1/rules" => List::Rules,
        "/api/v1/alerts" => List::Alerts,
        _ => return None,
    };
    let item = url
        .query_pairs()
        .find(|(name, _)| name == "name")
        .map(|(_, item)| item.into_owned())
        .filter(|item| !item.is_empty())?;
    Some((list, item))
}
