//! Prometheus: PromQL and the requests of its HTTP API. `complete::prometheus` adds the
//! words that depend on the position.

use super::{Engine, Family, Features, ImportStyle, Vocabulary};
use crate::catalog::Catalog;
use crate::complete::Completion;
use crate::plan::PlanSyntax;
use crate::sql::Statement;
use sqln_rest_lang::prometheus::GUIDE;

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
    fn vocabulary(&self) -> &'static Vocabulary {
        &VOCABULARY
    }

    fn command_argument(&self, _: &str, _: Option<&Catalog>) -> Option<Vec<String>> {
        None
    }

    fn command_line(&self, _: &str, _: usize, _: Option<&Catalog>) -> Option<Completion> {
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

    fn plan(&self) -> Option<&'static PlanSyntax> {
        None
    }

    fn diagram_sql(&self, _: &str) -> Option<[String; 2]> {
        None
    }

    fn ai_language(&self) -> &'static str {
        GUIDE
    }

    fn ai_comments_sql(&self, _: &str) -> Option<String> {
        None
    }

    fn engine(&self) -> Engine {
        Engine::Prometheus
    }

    fn family(&self) -> Option<Family> {
        None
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
}
