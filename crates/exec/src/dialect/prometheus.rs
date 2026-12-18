//! Prometheus: PromQL and the requests of its HTTP API. `complete::prometheus` adds the
//! words that depend on the position.

use super::{CatalogSql, Commands, Engine, Features, ImportStyle, TimeRange, Vocabulary};
use crate::catalog::Catalog;
use crate::complete::Completion;
use crate::sql::window::Window;
use crate::sql::{Statement, request};
use sqln_lang::prometheus::GUIDE;

pub struct Prometheus;

const KEYWORDS: &[&str] = &[
    "AND",
    "AT",
    "BOOL",
    "BY",
    "GROUP_LEFT",
    "GROUP_RIGHT",
    "IGNORING",
    "INF",
    "NAN",
    "OFFSET",
    "ON",
    "OR",
    "OVER",
    "STEP",
    "UNLESS",
    "WITHOUT",
];

const FUNCTIONS: &[(&str, &str)] = &[
    ("abs", "abs(v instant-vector)"),
    ("absent", "absent(v instant-vector)"),
    ("absent_over_time", "absent_over_time(v range-vector)"),
    ("acos", "acos(v instant-vector)"),
    ("acosh", "acosh(v instant-vector)"),
    ("asin", "asin(v instant-vector)"),
    ("asinh", "asinh(v instant-vector)"),
    ("atan", "atan(v instant-vector)"),
    ("atanh", "atanh(v instant-vector)"),
    ("avg_over_time", "avg_over_time(range-vector)"),
    ("ceil", "ceil(v instant-vector)"),
    ("changes", "changes(v range-vector)"),
    ("clamp", "clamp(v instant-vector, min scalar, max scalar)"),
    ("clamp_max", "clamp_max(v instant-vector, max scalar)"),
    ("clamp_min", "clamp_min(v instant-vector, min scalar)"),
    ("cos", "cos(v instant-vector)"),
    ("cosh", "cosh(v instant-vector)"),
    ("count_over_time", "count_over_time(range-vector)"),
    ("days_in_month", "days_in_month(v instant-vector)"),
    ("day_of_month", "day_of_month(v instant-vector)"),
    ("day_of_week", "day_of_week(v instant-vector)"),
    ("day_of_year", "day_of_year(v instant-vector)"),
    ("deg", "deg(v instant-vector)"),
    ("delta", "delta(v range-vector)"),
    ("deriv", "deriv(v range-vector)"),
    ("exp", "exp(v instant-vector)"),
    ("floor", "floor(v instant-vector)"),
    ("histogram_avg", "histogram_avg(v instant-vector)"),
    ("histogram_count", "histogram_count(v instant-vector)"),
    (
        "histogram_fraction",
        "histogram_fraction(lower, upper, v instant-vector)",
    ),
    (
        "histogram_quantile",
        "histogram_quantile(φ scalar, v instant-vector)",
    ),
    ("histogram_stddev", "histogram_stddev(v instant-vector)"),
    ("histogram_stdvar", "histogram_stdvar(v instant-vector)"),
    (
        "holt_winters",
        "holt_winters(v range-vector, sf scalar, tf scalar)",
    ),
    ("hour", "hour(v instant-vector)"),
    ("idelta", "idelta(v range-vector)"),
    ("increase", "increase(v range-vector)"),
    ("info", "info(v instant-vector, data labels)"),
    ("irate", "irate(v range-vector)"),
    (
        "label_replace",
        "label_replace(v instant-vector, dst_label, replacement, src_label, regex)",
    ),
    (
        "label_join",
        "label_join(v instant-vector, dst_label, separator, src_label...)",
    ),
    ("last_over_time", "last_over_time(range-vector)"),
    ("ln", "ln(v instant-vector)"),
    ("log10", "log10(v instant-vector)"),
    ("log2", "log2(v instant-vector)"),
    ("mad_over_time", "mad_over_time(range-vector)"),
    ("max_over_time", "max_over_time(range-vector)"),
    ("min_over_time", "min_over_time(range-vector)"),
    ("minute", "minute(v instant-vector)"),
    ("month", "month(v instant-vector)"),
    ("pi", "pi()"),
    ("predict_linear", "predict_linear(v range-vector, t scalar)"),
    ("present_over_time", "present_over_time(range-vector)"),
    (
        "quantile_over_time",
        "quantile_over_time(φ scalar, range-vector)",
    ),
    ("rad", "rad(v instant-vector)"),
    ("rate", "rate(v range-vector)"),
    ("resets", "resets(v range-vector)"),
    ("round", "round(v instant-vector, to_nearest scalar)"),
    ("scalar", "scalar(v instant-vector)"),
    ("sgn", "sgn(v instant-vector)"),
    ("sin", "sin(v instant-vector)"),
    ("sinh", "sinh(v instant-vector)"),
    ("sort", "sort(v instant-vector)"),
    ("sort_by_label", "sort_by_label(v instant-vector, label...)"),
    (
        "sort_by_label_desc",
        "sort_by_label_desc(v instant-vector, label...)",
    ),
    ("sort_desc", "sort_desc(v instant-vector)"),
    ("sqrt", "sqrt(v instant-vector)"),
    ("stddev_over_time", "stddev_over_time(range-vector)"),
    ("stdvar_over_time", "stdvar_over_time(range-vector)"),
    ("sum_over_time", "sum_over_time(range-vector)"),
    ("tan", "tan(v instant-vector)"),
    ("tanh", "tanh(v instant-vector)"),
    ("time", "time()"),
    ("timestamp", "timestamp(v instant-vector)"),
    ("vector", "vector(s scalar)"),
    ("year", "year(v instant-vector)"),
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

impl Features for Prometheus {
    fn prefix_folders(&self) -> Option<(&'static str, char)> {
        Some((sqln_lang::prometheus::METRICS, '_'))
    }

    fn vocabulary(&self) -> &'static Vocabulary {
        &VOCABULARY
    }

    fn commands(&self) -> Option<&'static dyn Commands> {
        None
    }

    /// Each statement completes here: PromQL with the metric names and the label names of
    /// the catalog, or a request in its path.
    fn select_statement(
        &self,
        sql: &str,
        statement: &Statement,
        cursor: usize,
        catalog: Option<&Catalog>,
    ) -> Option<Completion> {
        crate::complete::prometheus::suggest(sql, statement, cursor, catalog)
    }

    fn catalog_sql(&self) -> Option<&'static dyn CatalogSql> {
        None
    }

    fn ai_language(&self) -> &'static str {
        GUIDE
    }

    fn engine(&self) -> Engine {
        Engine::Prometheus
    }

    fn default_bound(&self, _: &str, _: u64) -> Option<String> {
        None
    }

    fn agent_name(&self) -> &'static str {
        "Prometheus"
    }

    fn import(&self) -> Option<ImportStyle> {
        None
    }

    fn time_range(&self) -> Option<&'static dyn TimeRange> {
        Some(&RANGE)
    }
}

/// The range bar of a PromQL expression: `OVER` and `STEP`.
struct Range;

static RANGE: Range = Range;

impl TimeRange for Range {
    fn bar_text(&self, sql: &str) -> Option<(String, String, Option<String>)> {
        if !self.is_expression(sql) {
            return None;
        }
        let (range, step) = sqln_lang::prometheus::clause_text(sql).unwrap_or_default();
        Some((range, step, None))
    }

    fn expression(&self, text: &str) -> Result<(String, Option<Window>), String> {
        sqln_lang::prometheus::parse_window(text)
    }

    fn is_expression(&self, text: &str) -> bool {
        matches!(
            sqln_lang::prometheus::parse_statement(text),
            Ok(request::Statement::Sql(_))
        )
    }

    fn read_only_text(&self) -> &'static str {
        crate::text::PROMETHEUS_RANGE_READ_ONLY
    }

    fn keeps_at(&self) -> bool {
        false
    }
}
