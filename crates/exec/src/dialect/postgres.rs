//! The completion words of PostgreSQL. DuckDB shares most of them.

use super::{
    CatalogSql, Commands, Engine, Family, Features, ImportStyle, TimeRange, Upsert, Vocabulary,
};
use crate::catalog::Catalog;
use crate::complete::Completion;
use crate::complete::keywords::{COMMON, STARTERS};
use crate::complete::vocabulary::COMMON_FUNCTIONS;
use crate::diagram::sql::{postgres_columns, postgres_keys};
use crate::import::infer::Kind;
use crate::plan::{PlanFormat, PlanSyntax};
use crate::sql::Statement;

pub struct Postgres;

pub(super) const KEYWORDS: &[&str] = &[
    "ARRAY",
    "CONCURRENTLY",
    "COPY",
    "CTID",
    "DISCARD",
    "EXTENSION",
    "FETCH",
    "FILTER",
    "GRANT",
    "ILIKE",
    "LATERAL",
    "MATERIALIZED",
    "NOTIFY",
    "NULLS",
    "ONLY",
    "OVER",
    "PARTITION",
    "REINDEX",
    "RETURNING",
    "REVOKE",
    "SCHEMA",
    "SEQUENCE",
    "SHOW",
    "SIMILAR",
    "TRUNCATE",
    "VACUUM",
    "WINDOW",
];

pub(super) const STARTERS_EXTRA: &[&str] =
    &["COPY", "GRANT", "REVOKE", "SHOW", "TRUNCATE", "VACUUM"];

pub(super) const TYPES: &[&str] = &[
    "SMALLINT",
    "INTEGER",
    "BIGINT",
    "SMALLSERIAL",
    "SERIAL",
    "BIGSERIAL",
    "NUMERIC",
    "DECIMAL",
    "REAL",
    "DOUBLE PRECISION",
    "BOOLEAN",
    "CHAR",
    "VARCHAR",
    "TEXT",
    "BYTEA",
    "DATE",
    "TIME",
    "TIMESTAMP",
    "TIMESTAMPTZ",
    "INTERVAL",
    "UUID",
    "JSON",
    "JSONB",
    "INET",
    "CIDR",
    "MONEY",
];

pub(super) const FUNCTIONS: &[(&str, &str)] = &[
    ("SUBSTRING", "SUBSTRING(text, start, count)"),
    ("CONCAT", "CONCAT(value, ...)"),
    ("STRING_AGG", "STRING_AGG(value, delimiter)"),
    ("NOW", "NOW()"),
    ("DATE_TRUNC", "DATE_TRUNC(unit, timestamp)"),
    ("TO_CHAR", "TO_CHAR(value, format)"),
    ("AGE", "AGE(timestamp, timestamp)"),
    ("JSONB_BUILD_OBJECT", "JSONB_BUILD_OBJECT(key, value, ...)"),
];

pub(super) const ALTER_TABLE_ACTIONS: &[&str] = &[
    "ADD COLUMN",
    "DROP COLUMN",
    "ALTER COLUMN",
    "RENAME COLUMN",
    "RENAME TO",
    "ADD CONSTRAINT",
    "DROP CONSTRAINT",
];

const PLAN: PlanSyntax = PlanSyntax {
    explain: "EXPLAIN (FORMAT JSON) ",
    analyze: Some("EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) "),
    format: PlanFormat::PostgresJson,
};

const VOCABULARY: Vocabulary = Vocabulary {
    keywords: &[COMMON, KEYWORDS],
    starters: &[STARTERS, STARTERS_EXTRA],
    types: TYPES,
    cast_types: None,
    functions: &[COMMON_FUNCTIONS, FUNCTIONS],
    ilike: true,
    alter_table_actions: ALTER_TABLE_ACTIONS,
    modify_column: false,
    alter_column_type: true,
    column_options: &[],
    integer_options: &["GENERATED ALWAYS AS IDENTITY"],
    integer_key_autoincrement: false,
    nulls_order: true,
    join_extra: "FULL JOIN",
    query_end: &[],
};

impl Features for Postgres {
    fn vocabulary(&self) -> &'static Vocabulary {
        &VOCABULARY
    }

    fn commands(&self) -> Option<&'static dyn Commands> {
        None
    }

    fn catalog_sql(&self) -> Option<&'static dyn CatalogSql> {
        Some(&Postgres)
    }

    fn select_statement(
        &self,
        _: &str,
        _: &Statement,
        _: usize,
        _: Option<&Catalog>,
    ) -> Option<Completion> {
        None
    }

    fn ai_language(&self) -> &'static str {
        "Write PostgreSQL SQL. Quote an identifier with double quotes only when it needs quotes."
    }

    fn engine(&self) -> Engine {
        Engine::Postgres
    }

    fn default_bound(&self, _: &str, _: u64) -> Option<String> {
        None
    }

    fn agent_name(&self) -> &'static str {
        "Postgres"
    }

    fn import(&self) -> Option<ImportStyle> {
        Some(ImportStyle::Rows)
    }

    fn upsert(&self) -> Option<Upsert> {
        Some(Upsert::OnConflict)
    }

    fn copy_import(&self) -> bool {
        true
    }

    fn creates_table(&self) -> bool {
        true
    }

    fn import_type(&self, kind: Kind) -> &'static str {
        match kind {
            Kind::Integer => "bigint",
            Kind::Decimal => "numeric",
            Kind::Date => "date",
            Kind::Timestamp => "timestamp",
            Kind::Text => "text",
        }
    }

    fn time_range(&self) -> Option<&'static dyn TimeRange> {
        None
    }
}

impl CatalogSql for Postgres {
    fn family(&self) -> Family {
        Family::Postgres
    }

    fn plan(&self) -> &'static PlanSyntax {
        &PLAN
    }

    fn diagram_sql(&self, schema: &str) -> [String; 2] {
        [postgres_columns(schema), postgres_keys(schema)]
    }

    fn ai_comments_sql(&self, literal: &str) -> Option<String> {
        Some(format!(
            "SELECT c.relname::text AS relation, a.attname::text AS column_name, pg_catalog.col_description(c.oid,a.attnum) AS comment FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid=c.relnamespace LEFT JOIN pg_catalog.pg_attribute a ON a.attrelid=c.oid AND a.attnum>0 AND NOT a.attisdropped WHERE n.nspname={literal} AND c.relkind IN ('r','p','f','v','m') UNION ALL SELECT c.relname::text,NULL::text,pg_catalog.obj_description(c.oid,'pg_class') FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname={literal} AND c.relkind IN ('r','p','f','v','m')"
        ))
    }

    /// Views by their dependencies, which also name each column; routines by the text of
    /// their body, because PostgreSQL keeps no dependency of a routine body.
    fn usage_sql(&self, names: &crate::usage::UsageNames) -> Option<String> {
        let column = names.column.as_ref().map_or_else(String::new, |column| {
            format!(
                " JOIN pg_catalog.pg_attribute a ON a.attrelid = t.oid AND a.attnum = d.refobjsubid AND a.attname = {column}"
            )
        });
        let views = format!(
            "SELECT DISTINCT 'view' AS kind, vn.nspname::text AS schema_name, v.relname::text AS name, 'depend' AS found FROM pg_catalog.pg_depend d JOIN pg_catalog.pg_rewrite r ON r.oid = d.objid JOIN pg_catalog.pg_class v ON v.oid = r.ev_class JOIN pg_catalog.pg_namespace vn ON vn.oid = v.relnamespace JOIN pg_catalog.pg_class t ON t.oid = d.refobjid JOIN pg_catalog.pg_namespace tn ON tn.oid = t.relnamespace{column} WHERE d.classid = 'pg_catalog.pg_rewrite'::regclass AND d.refclassid = 'pg_catalog.pg_class'::regclass AND v.oid <> t.oid AND tn.nspname = {} AND t.relname = {}",
            names.schema, names.relation
        );
        let Some(mut text) = text_condition(names, "p.prosrc ~* ") else {
            return Some(format!("{views} ORDER BY 1, 2, 3"));
        };
        text.insert_str(0, " AND ");
        Some(format!(
            "{views} UNION ALL SELECT DISTINCT 'routine', n.nspname::text, p.proname::text, 'text' FROM pg_catalog.pg_proc p JOIN pg_catalog.pg_namespace n ON n.oid = p.pronamespace WHERE {}{text} ORDER BY 1, 2, 3",
            sqln_sql::postgres_user_schemas!()
        ))
    }
}

/// The condition that finds the relation name, and the column name for a column, in the
/// text of an object: `test` comes before each pattern. `None` when a name cannot be a
/// pattern.
pub(super) fn text_condition(names: &crate::usage::UsageNames, test: &str) -> Option<String> {
    let relation = names.relation_pattern.as_ref()?;
    let mut condition = format!("{test}{relation}");
    if names.column.is_some() {
        let column = names.column_pattern.as_ref()?;
        condition.push_str(&format!(" AND {test}{column}"));
    }
    Some(condition)
}
