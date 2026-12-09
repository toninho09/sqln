//! Loki: LogQL and the requests of its HTTP API. `complete::loki` adds the words that
//! depend on the position.

use super::{CatalogSql, Commands, Engine, Features, ImportStyle, TimeRange, Vocabulary};
use crate::catalog::Catalog;
use crate::complete::Completion;
use crate::sql::window::Window;
use crate::sql::{Statement, request};
use sqln_lang::loki::GUIDE;

pub struct Loki;

const KEYWORDS: &[&str] = &[
    "and",
    "AT",
    "bool",
    "by",
    "decolorize",
    "drop",
    "group_left",
    "group_right",
    "ignoring",
    "json",
    "keep",
    "label_format",
    "LIMIT",
    "line_format",
    "logfmt",
    "offset",
    "on",
    "or",
    "OVER",
    "pattern",
    "regexp",
    "STEP",
    "TAIL",
    "unless",
    "unpack",
    "unwrap",
    "without",
];

const FUNCTIONS: &[(&str, &str)] = &[
    ("absent_over_time", "absent_over_time(range-vector)"),
    ("avg", "avg(v instant-vector) by (labels)"),
    ("avg_over_time", "avg_over_time(range-vector)"),
    ("bottomk", "bottomk(k, v instant-vector)"),
    ("bytes", "bytes(label)"),
    ("bytes_over_time", "bytes_over_time(range-vector)"),
    ("bytes_rate", "bytes_rate(range-vector)"),
    ("count", "count(v instant-vector) by (labels)"),
    ("count_over_time", "count_over_time(range-vector)"),
    ("duration", "duration(label)"),
    ("duration_seconds", "duration_seconds(label)"),
    ("first_over_time", "first_over_time(range-vector)"),
    ("ip", "ip(pattern)"),
    (
        "label_replace",
        "label_replace(v, dst, replacement, src, regex)",
    ),
    ("last_over_time", "last_over_time(range-vector)"),
    ("max", "max(v instant-vector) by (labels)"),
    ("max_over_time", "max_over_time(range-vector)"),
    ("min", "min(v instant-vector) by (labels)"),
    ("min_over_time", "min_over_time(range-vector)"),
    ("quantile_over_time", "quantile_over_time(φ, range-vector)"),
    ("rate", "rate(range-vector)"),
    ("rate_counter", "rate_counter(range-vector)"),
    ("sort", "sort(v instant-vector)"),
    ("sort_desc", "sort_desc(v instant-vector)"),
    ("stddev", "stddev(v instant-vector) by (labels)"),
    ("stddev_over_time", "stddev_over_time(range-vector)"),
    ("stdvar", "stdvar(v instant-vector) by (labels)"),
    ("stdvar_over_time", "stdvar_over_time(range-vector)"),
    ("sum", "sum(v instant-vector) by (labels)"),
    ("sum_over_time", "sum_over_time(range-vector)"),
    ("topk", "topk(k, v instant-vector)"),
    ("vector", "vector(s)"),
];

const VOCABULARY: Vocabulary = Vocabulary {
    keywords: &[KEYWORDS],
    starters: &[],
    types: &[],
    cast_types: None,
    functions: &[FUNCTIONS],
    ilike: false,
    alter_table_actions: &[],
    modify_column: false,
    alter_column_type: false,
    column_options: &[],
    integer_options: &[],
    integer_key_autoincrement: false,
    nulls_order: false,
    join_extra: "",
    query_end: &[],
};

impl Features for Loki {
    fn vocabulary(&self) -> &'static Vocabulary {
        &VOCABULARY
    }

    fn commands(&self) -> Option<&'static dyn Commands> {
        None
    }

    /// Each statement completes here: LogQL with the streams and the labels of the
    /// catalog, or a request in its path.
    fn select_statement(
        &self,
        sql: &str,
        statement: &Statement,
        cursor: usize,
        catalog: Option<&Catalog>,
    ) -> Option<Completion> {
        crate::complete::loki::suggest(sql, statement, cursor, catalog)
    }

    fn catalog_sql(&self) -> Option<&'static dyn CatalogSql> {
        None
    }

    fn ai_language(&self) -> &'static str {
        GUIDE
    }

    fn engine(&self) -> Engine {
        Engine::Loki
    }

    fn default_bound(&self, _: &str, _: u64) -> Option<String> {
        None
    }

    fn agent_name(&self) -> &'static str {
        "Loki"
    }

    fn import(&self) -> Option<ImportStyle> {
        None
    }

    fn time_range(&self) -> Option<&'static dyn TimeRange> {
        Some(&RANGE)
    }
}

/// The range bar of a LogQL expression: `OVER`, `STEP`, and `LIMIT`. A live query has
/// no bar.
struct Range;

static RANGE: Range = Range;

impl TimeRange for Range {
    fn bar_text(&self, sql: &str) -> Option<(String, String, Option<String>)> {
        if !self.is_expression(sql) || sqln_lang::loki::is_continuous(sql) {
            return None;
        }
        let (range, step, limit) = sqln_lang::loki::clause_text(sql).unwrap_or_default();
        Some((range, step, Some(limit)))
    }

    fn expression(&self, text: &str) -> Result<(String, Option<Window>), String> {
        sqln_lang::loki::parse_query(text).map(|parsed| (parsed.expression, parsed.window))
    }

    fn is_expression(&self, text: &str) -> bool {
        matches!(
            sqln_lang::loki::parse_statement(text),
            Ok(request::Statement::Sql(_))
        )
    }

    fn read_only_text(&self) -> &'static str {
        crate::text::LOKI_RANGE_READ_ONLY
    }

    fn keeps_at(&self) -> bool {
        true
    }
}
