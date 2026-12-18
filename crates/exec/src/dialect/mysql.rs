//! The completion words of MySQL.

use super::{
    CatalogSql, Commands, Engine, Family, Features, ImportStyle, TimeRange, Upsert, Vocabulary,
};
use crate::catalog::Catalog;
use crate::complete::Completion;
use crate::complete::keywords::{COMMON, STARTERS};
use crate::complete::vocabulary::COMMON_FUNCTIONS;
use crate::diagram::sql::{mysql_columns, mysql_keys};
use crate::import::infer::Kind;
use crate::plan::{PlanFormat, PlanSyntax};
use crate::sql::Statement;

pub struct MySql;

const KEYWORDS: &[&str] = &[
    "AUTO_INCREMENT",
    "CALL",
    "CHANGE",
    "CHARSET",
    "COLLATE",
    "DATABASE",
    "DATABASES",
    "DELIMITER",
    "DESCRIBE",
    "DUPLICATE",
    "ENGINE",
    "EVENT",
    "FORCE",
    "GRANT",
    "IGNORE",
    "KILL",
    "LOCK",
    "MODIFY",
    "PROCEDURE",
    "REGEXP",
    "RENAME",
    "REPLACE",
    "RETURNS",
    "REVOKE",
    "RLIKE",
    "SHOW",
    "STATUS",
    "STRAIGHT_JOIN",
    "TABLES",
    "TRUNCATE",
    "UNLOCK",
    "UNSIGNED",
    "USE",
    "ZEROFILL",
];

const STARTERS_EXTRA: &[&str] = &[
    "CALL",
    "DELIMITER",
    "DESCRIBE",
    "GRANT",
    "REPLACE",
    "REVOKE",
    "SHOW",
    "TRUNCATE",
    "USE",
];

const TYPES: &[&str] = &[
    "TINYINT",
    "SMALLINT",
    "MEDIUMINT",
    "INT",
    "INTEGER",
    "BIGINT",
    "DECIMAL",
    "NUMERIC",
    "FLOAT",
    "DOUBLE",
    "BIT",
    "BOOLEAN",
    "CHAR",
    "VARCHAR",
    "BINARY",
    "VARBINARY",
    "TINYTEXT",
    "TEXT",
    "MEDIUMTEXT",
    "LONGTEXT",
    "TINYBLOB",
    "BLOB",
    "MEDIUMBLOB",
    "LONGBLOB",
    "DATE",
    "TIME",
    "DATETIME",
    "TIMESTAMP",
    "YEAR",
    "JSON",
    "ENUM",
    "SET",
];

/// The types that `CAST` accepts.
const CAST_TYPES: &[&str] = &[
    "BINARY", "CHAR", "DATE", "DATETIME", "DECIMAL", "DOUBLE", "FLOAT", "JSON", "NCHAR", "REAL",
    "SIGNED", "TIME", "UNSIGNED", "YEAR",
];

const FUNCTIONS: &[(&str, &str)] = &[
    ("SUBSTRING", "SUBSTRING(text, start, length)"),
    ("CONCAT", "CONCAT(value, ...)"),
    ("GROUP_CONCAT", "GROUP_CONCAT(expression)"),
    ("NOW", "NOW()"),
    ("DATE_FORMAT", "DATE_FORMAT(date, format)"),
    ("DATEDIFF", "DATEDIFF(date, other_date)"),
    ("IFNULL", "IFNULL(value, fallback)"),
    ("JSON_EXTRACT", "JSON_EXTRACT(document, path, ...)"),
];

const ALTER_TABLE_ACTIONS: &[&str] = &[
    "ADD COLUMN",
    "DROP COLUMN",
    "MODIFY COLUMN",
    "CHANGE COLUMN",
    "RENAME COLUMN",
    "RENAME TO",
    "ADD CONSTRAINT",
    "DROP FOREIGN KEY",
];

const PLAN: PlanSyntax = PlanSyntax {
    explain: "EXPLAIN FORMAT=TREE ",
    analyze: Some("EXPLAIN ANALYZE "),
    format: PlanFormat::MySqlTree,
};

const VOCABULARY: Vocabulary = Vocabulary {
    keywords: &[COMMON, KEYWORDS],
    starters: &[STARTERS, STARTERS_EXTRA],
    types: TYPES,
    cast_types: Some(CAST_TYPES),
    functions: &[COMMON_FUNCTIONS, FUNCTIONS],
    ilike: false,
    alter_table_actions: ALTER_TABLE_ACTIONS,
    modify_column: true,
    alter_column_type: false,
    column_options: &["COMMENT"],
    integer_options: &["AUTO_INCREMENT", "UNSIGNED"],
    integer_key_autoincrement: false,
    nulls_order: false,
    join_extra: "STRAIGHT_JOIN",
    query_end: &[],
};

impl Features for MySql {
    fn vocabulary(&self) -> &'static Vocabulary {
        &VOCABULARY
    }

    fn commands(&self) -> Option<&'static dyn Commands> {
        None
    }

    fn catalog_sql(&self) -> Option<&'static dyn CatalogSql> {
        Some(&MySql)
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
        "Write MySQL SQL. Quote an identifier with backticks only when it needs quotes."
    }

    fn engine(&self) -> Engine {
        Engine::MySql
    }

    fn default_bound(&self, _: &str, _: u64) -> Option<String> {
        None
    }

    fn agent_name(&self) -> &'static str {
        "MySql"
    }

    fn import(&self) -> Option<ImportStyle> {
        Some(ImportStyle::Rows)
    }

    fn upsert(&self) -> Option<Upsert> {
        Some(Upsert::OnDuplicate)
    }

    fn creates_table(&self) -> bool {
        true
    }

    fn ddl_commits(&self) -> bool {
        true
    }

    fn import_type(&self, kind: Kind) -> &'static str {
        match kind {
            Kind::Integer => "BIGINT",
            Kind::Decimal => "DECIMAL(65,30)",
            Kind::Date => "DATE",
            Kind::Timestamp => "DATETIME(6)",
            Kind::Text => "LONGTEXT",
        }
    }

    fn time_range(&self) -> Option<&'static dyn TimeRange> {
        None
    }
}

impl CatalogSql for MySql {
    fn family(&self) -> Family {
        Family::MySql
    }

    fn plan(&self) -> &'static PlanSyntax {
        &PLAN
    }

    fn diagram_sql(&self, schema: &str) -> [String; 2] {
        [mysql_columns(schema), mysql_keys(schema)]
    }

    fn ai_comments_sql(&self, literal: &str) -> Option<String> {
        Some(format!(
            "SELECT TABLE_NAME AS relation,COLUMN_NAME AS column_name,COLUMN_COMMENT AS comment FROM information_schema.COLUMNS WHERE TABLE_SCHEMA={literal} UNION ALL SELECT TABLE_NAME,NULL,TABLE_COMMENT FROM information_schema.TABLES WHERE TABLE_SCHEMA={literal}"
        ))
    }

    /// MySQL and MariaDB keep no dependency of a view: each object matches by its text.
    fn usage_sql(&self, names: &crate::usage::UsageNames) -> Option<String> {
        let part = |kind: &str, table: &str, schema: &str, name: &str, body: &str| {
            let text = super::postgres::text_condition(names, &format!("{body} REGEXP "))?;
            let user = format!(sqln_sql::mysql_user_schemas!("{}"), schema);
            Some(format!(
                "SELECT '{kind}' AS kind, {schema} AS schema_name, {name} AS name, 'text' AS found FROM information_schema.{table} WHERE {user} AND {text}"
            ))
        };
        let views = part(
            "view",
            "VIEWS",
            "TABLE_SCHEMA",
            "TABLE_NAME",
            "VIEW_DEFINITION",
        )?;
        let routines = part(
            "routine",
            "ROUTINES",
            "ROUTINE_SCHEMA",
            "ROUTINE_NAME",
            "ROUTINE_DEFINITION",
        )?;
        let triggers = part(
            "trigger",
            "TRIGGERS",
            "TRIGGER_SCHEMA",
            "TRIGGER_NAME",
            "ACTION_STATEMENT",
        )?;
        Some(format!(
            "{views} UNION ALL {routines} UNION ALL {triggers} ORDER BY 1, 2, 3"
        ))
    }
}
