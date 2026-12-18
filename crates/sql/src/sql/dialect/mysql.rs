use super::{BASE, Backslash, Language, SqlDialect, Syntax};
use crate::catalog::RelationRef;
use crate::grid::hex;
use crate::sql::Dialect;
use crate::sql::parameters::{Kind, Parameter, mysql_number};
use crate::sql::quote_literal;
use crate::structure::{Scope, Section, SessionSignal, name_literal};

pub struct MySql;

/// MySQL with a server mode that changes the lexical rules: `NO_BACKSLASH_ESCAPES` reads a
/// backslash inside a string as a plain character, and `ANSI_QUOTES` reads `"…"` as a
/// name. Only the lexical rules differ. The parser and the formatter keep the rules of
/// MySQL, so a string that ends with a backslash does not format.
pub struct MySqlMode(&'static Syntax);

pub static NO_BACKSLASH: MySqlMode = MySqlMode(&NO_BACKSLASH_SYNTAX);
pub static ANSI_QUOTES: MySqlMode = MySqlMode(&ANSI_QUOTES_SYNTAX);
pub static ANSI_NO_BACKSLASH: MySqlMode = MySqlMode(&ANSI_NO_BACKSLASH_SYNTAX);

/// The condition on a schema column that keeps only the schemas of the user. TiDB gives
/// the system schemas in capital letters and compares them by case, and it adds
/// `METRICS_SCHEMA`.
#[macro_export]
macro_rules! mysql_user_schemas {
    ($column:literal) => {
        concat!(
            "LOWER(",
            $column,
            ") NOT IN ('information_schema', 'mysql', 'performance_schema', 'sys', \
             'metrics_schema')"
        )
    };
}

const SYNTAX: Syntax = Syntax {
    dash_comment_needs_space: true,
    hash_comment: true,
    string_backslash: Backslash::Always,
    double_quote_string: true,
    delimiter_command: true,
    identifier_quote: '`',
    literal_backslash: true,
    executable_comment: true,
    ..BASE
};

const NO_BACKSLASH_SYNTAX: Syntax = Syntax {
    string_backslash: Backslash::Never,
    literal_backslash: false,
    ..SYNTAX
};

/// A name in `"…"` reads no backslash escape, as a name in backticks.
const ANSI_QUOTES_SYNTAX: Syntax = Syntax {
    double_quote_string: false,
    ..SYNTAX
};

const ANSI_NO_BACKSLASH_SYNTAX: Syntax = Syntax {
    double_quote_string: false,
    ..NO_BACKSLASH_SYNTAX
};

impl SqlDialect for MySqlMode {
    fn language(&self) -> Language {
        MySql.language()
    }

    fn syntax(&self) -> &'static Syntax {
        self.0
    }

    fn parser(&self) -> Option<&'static dyn sqlparser::dialect::Dialect> {
        MySql.parser()
    }

    fn text_literal(&self, value: &str) -> String {
        MySql.text_literal(value)
    }

    fn parameter_marker(&self, number: usize, parameter: &mut Parameter) -> Result<String, String> {
        MySql.parameter_marker(number, parameter)
    }

    fn structure_sql(
        &self,
        scope: Scope,
        relation: &RelationRef,
        section: Section,
    ) -> Option<String> {
        MySql.structure_sql(scope, relation, section)
    }

    fn statements_setup(&self) -> Option<&'static str> {
        MySql.statements_setup()
    }

    fn statements_missing(&self, message: &str) -> bool {
        MySql.statements_missing(message)
    }

    fn signal_sql(&self, signal: SessionSignal, session: u64) -> Option<String> {
        MySql.signal_sql(signal, session)
    }
}

impl SqlDialect for MySql {
    fn language(&self) -> Language {
        Language::Sql
    }

    fn syntax(&self) -> &'static Syntax {
        &SYNTAX
    }

    fn parser(&self) -> Option<&'static dyn sqlparser::dialect::Dialect> {
        Some(&sqlparser::dialect::MySqlDialect {})
    }

    /// The hexadecimal form does not change with `NO_BACKSLASH_ESCAPES`.
    fn text_literal(&self, value: &str) -> String {
        if value.contains('\\') {
            format!("_utf8mb4 {}", hex(value.as_bytes()))
        } else {
            quote_literal(value, Dialect::MySql)
        }
    }

    /// MySQL binds strings, so a typed cast keeps the precision of a number.
    fn parameter_marker(&self, _: usize, parameter: &mut Parameter) -> Result<String, String> {
        if parameter.kind != Kind::Number {
            return Ok("?".to_owned());
        }
        let (value, precision, scale) = mysql_number(&parameter.value)?;
        parameter.value = value;
        Ok(format!("CAST(? AS DECIMAL({precision},{scale}))"))
    }

    fn structure_sql(
        &self,
        scope: Scope,
        relation: &RelationRef,
        section: Section,
    ) -> Option<String> {
        let schema = name_literal(&relation.schema, Dialect::MySql);
        let table = name_literal(&relation.relation, Dialect::MySql);
        Some(match (scope, section) {
            (Scope::Relation, Section::Columns) => columns(&schema, &table),
            (Scope::Relation, Section::Indexes) => indexes(&schema, &table),
            (Scope::Relation, Section::ForeignKeys) => foreign_keys(&schema, &table),
            (Scope::Relation, Section::Statistics) => statistics(&schema, &table),
            (Scope::Schema, _) => all_columns(Some(&schema)),
            (Scope::Connection, _) => all_columns(None),
            (Scope::Sessions, _) => SESSIONS.to_owned(),
            (Scope::Locks, _) => LOCKS.to_owned(),
            (Scope::Queries, _) => QUERIES.to_owned(),
            (Scope::TableSizes, _) => TABLE_SIZES.to_owned(),
            (Scope::UnusedIndexes, _) => UNUSED_INDEXES.to_owned(),
            (Scope::Statements, _) => STATEMENTS.to_owned(),
        })
    }

    fn statements_setup(&self) -> Option<&'static str> {
        Some(
            "The list needs performance_schema. Start the server with performance_schema=ON, \
             and enable the statements_digest consumer.",
        )
    }

    fn statements_missing(&self, message: &str) -> bool {
        message.contains("events_statements_summary_by_digest")
    }

    fn signal_sql(&self, signal: SessionSignal, session: u64) -> Option<String> {
        Some(match signal {
            SessionSignal::CancelQuery => format!("KILL QUERY {session}"),
            SessionSignal::EndSession => format!("KILL {session}"),
        })
    }
}

/// `SHOW PROCESSLIST` does not accept the `LIMIT` of a page, and this table does.
const SESSIONS: &str = "\
    SELECT ID AS id, USER AS `user`, HOST AS host, DB AS `database`, COMMAND AS command, \
    TIME AS age, STATE AS state, INFO AS query \
    FROM information_schema.PROCESSLIST \
    WHERE ID <> CONNECTION_ID() AND COMMAND <> 'Daemon' \
    ORDER BY COMMAND = 'Sleep', TIME DESC, ID";

/// The statements that run now, the oldest first. A session that sleeps has no statement,
/// so it stays out.
const QUERIES: &str = "\
    SELECT ID AS id, USER AS `user`, HOST AS host, DB AS `database`, COMMAND AS command, \
    TIME AS age, STATE AS state, INFO AS query \
    FROM information_schema.PROCESSLIST \
    WHERE ID <> CONNECTION_ID() AND COMMAND NOT IN ('Sleep', 'Daemon') \
    ORDER BY TIME DESC, ID";

/// The statements that cost the most, by total time, from the digests of the
/// `performance_schema`. The timers count picoseconds, so the columns divide them into
/// milliseconds. The first 200 digests load, so the sort of the grid covers the whole list,
/// and the text of the digest is the last column.
const STATEMENTS: &str = "\
    SELECT SCHEMA_NAME AS `schema`, COUNT_STAR AS calls, \
    ROUND(SUM_TIMER_WAIT / 1000000000, 2) AS total_ms, \
    ROUND(AVG_TIMER_WAIT / 1000000000, 2) AS mean_ms, \
    ROUND(MAX_TIMER_WAIT / 1000000000, 2) AS max_ms, \
    SUM_ROWS_SENT AS rows_sent, SUM_ROWS_EXAMINED AS rows_examined, \
    SUM_NO_INDEX_USED AS no_index, DIGEST_TEXT AS query \
    FROM performance_schema.events_statements_summary_by_digest \
    WHERE DIGEST_TEXT IS NOT NULL \
    ORDER BY SUM_TIMER_WAIT DESC, DIGEST \
    LIMIT 200";

/// The tables of the user with their sizes, the largest first. The count of rows is an
/// estimate of the storage engine.
const TABLE_SIZES: &str = concat!(
    "SELECT TABLE_SCHEMA AS `schema`, TABLE_NAME AS `table`, \
     COALESCE(DATA_LENGTH, 0) + COALESCE(INDEX_LENGTH, 0) AS total_bytes, \
     COALESCE(DATA_LENGTH, 0) AS data_bytes, \
     COALESCE(INDEX_LENGTH, 0) AS index_bytes, TABLE_ROWS AS estimated_rows \
     FROM information_schema.TABLES \
     WHERE TABLE_TYPE = 'BASE TABLE' AND ",
    mysql_user_schemas!("TABLE_SCHEMA"),
    " ORDER BY COALESCE(DATA_LENGTH, 0) + COALESCE(INDEX_LENGTH, 0) DESC, TABLE_SCHEMA, TABLE_NAME"
);

/// The indexes that no statement has read since the server started, from the `sys` schema.
/// MySQL 5.7, MySQL 8, and MariaDB 10.6 or newer give this view; it needs the
/// `performance_schema` and grants on `sys`.
const UNUSED_INDEXES: &str = "\
    SELECT object_schema AS `schema`, object_name AS `table`, index_name AS `index` \
    FROM sys.schema_unused_indexes \
    ORDER BY object_schema, object_name, index_name";

/// The InnoDB lock waits of the `sys` schema, one row for each lock. The first column is
/// the session that blocks, the second is its user, and the last is its query. `chain`
/// follows the wait from the session that waits for no one down to the session of the
/// row, so the rows of a chain stay together. A cycle that no such session reaches starts
/// at its lowest session, and its last row names the session that closes it. MySQL 8.0, MySQL 8.4, and MariaDB 10.6 or
/// newer give the view and the recursive query; it needs grants on `sys` and on
/// `performance_schema` or the InnoDB tables of `information_schema`.
const LOCKS: &str = "\
    WITH RECURSIVE edges AS (\
      SELECT DISTINCT blocking_pid AS blocker, waiting_pid AS waiter \
      FROM sys.innodb_lock_waits), \
    reach AS (\
      SELECT e.blocker AS a, e.waiter AS b FROM edges e \
      UNION \
      SELECT r.a, e.waiter FROM reach r JOIN edges e ON e.blocker = r.b), \
    chain AS (\
      SELECT e.blocker, e.waiter, \
        CAST(CONCAT(e.blocker, ' > ', e.waiter) AS CHAR(500)) AS path, \
        CAST(CONCAT(' ', e.waiter, ' ') AS CHAR(500)) AS seen, \
        e.blocker AS origin, 1 AS depth \
      FROM edges e \
      WHERE NOT EXISTS (SELECT 1 FROM edges r WHERE r.waiter = e.blocker) \
        OR (EXISTS (SELECT 1 FROM reach c WHERE c.a = e.blocker AND c.b = e.blocker) \
          AND NOT EXISTS (SELECT 1 FROM reach c WHERE c.a = e.blocker AND c.b < e.blocker \
            AND EXISTS (SELECT 1 FROM reach d WHERE d.a = c.b AND d.b = e.blocker)) \
          AND NOT EXISTS (SELECT 1 FROM reach x WHERE x.b = e.blocker \
            AND NOT EXISTS (SELECT 1 FROM edges i WHERE i.waiter = x.a))) \
      UNION ALL \
      SELECT e.blocker, e.waiter, CONCAT(c.path, ' > ', e.waiter), \
        CONCAT(c.seen, e.waiter, ' '), c.origin, c.depth + 1 \
      FROM chain c JOIN edges e ON e.blocker = c.waiter \
      WHERE c.waiter <> c.origin AND c.depth < 20 \
        AND LOCATE(CONCAT(' ', e.waiter, ' '), c.seen) = 0) \
    SELECT c.blocker AS blocking_pid, b.USER AS blocking_user, \
    c.waiter AS blocked_pid, a.USER AS blocked_user, c.path AS chain, \
    CONCAT(w.locked_type, ': ', w.waiting_lock_mode) AS `lock`, \
    w.locked_table AS object, CAST(w.wait_age AS CHAR) AS wait_age, \
    w.waiting_query AS blocked_query, b.COMMAND AS blocking_state, \
    CAST(w.blocking_trx_age AS CHAR) AS blocking_transaction_age, \
    w.blocking_query \
    FROM chain c \
    JOIN sys.innodb_lock_waits w \
      ON w.blocking_pid = c.blocker AND w.waiting_pid = c.waiter \
    LEFT JOIN information_schema.PROCESSLIST b ON b.ID = c.blocker \
    LEFT JOIN information_schema.PROCESSLIST a ON a.ID = c.waiter \
    WHERE c.blocker <> CONNECTION_ID() \
    ORDER BY c.path, w.wait_started";

const COLUMN_DATA: &str = "\
    COLUMN_NAME AS name, COLUMN_TYPE AS type, LOWER(IS_NULLABLE) AS nullable, \
    COLUMN_DEFAULT AS `default`";

fn columns(schema: &str, table: &str) -> String {
    format!(
        "SELECT {COLUMN_DATA}, IF(COLUMN_KEY = 'PRI', 'PK', NULL) AS `key`, \
         NULLIF(COLUMN_COMMENT, '') AS `comment` \
         FROM information_schema.COLUMNS \
         WHERE TABLE_SCHEMA = {schema} AND TABLE_NAME = {table} \
         ORDER BY ORDINAL_POSITION"
    )
}

fn all_columns(schema: Option<&str>) -> String {
    let filter = match schema {
        Some(schema) => format!("TABLE_SCHEMA = {schema}"),
        None => mysql_user_schemas!("TABLE_SCHEMA").to_owned(),
    };
    format!(
        "SELECT TABLE_SCHEMA AS `schema`, TABLE_NAME AS relation, {COLUMN_DATA} \
         FROM information_schema.COLUMNS \
         WHERE {filter} \
         ORDER BY TABLE_SCHEMA, TABLE_NAME, ORDINAL_POSITION"
    )
}

fn indexes(schema: &str, table: &str) -> String {
    format!(
        "SELECT INDEX_NAME AS name, \
         GROUP_CONCAT(COALESCE(COLUMN_NAME, 'expression') ORDER BY SEQ_IN_INDEX SEPARATOR ', ') \
           AS columns, \
         IF(NON_UNIQUE = 0, 'yes', 'no') AS `unique` \
         FROM information_schema.STATISTICS \
         WHERE TABLE_SCHEMA = {schema} AND TABLE_NAME = {table} \
         GROUP BY INDEX_NAME, NON_UNIQUE \
         ORDER BY INDEX_NAME"
    )
}

fn foreign_keys(schema: &str, table: &str) -> String {
    format!(
        "SELECT k.CONSTRAINT_NAME AS name, \
         GROUP_CONCAT(k.COLUMN_NAME ORDER BY k.ORDINAL_POSITION SEPARATOR ', ') AS columns, \
         CONCAT(k.REFERENCED_TABLE_SCHEMA, '.', k.REFERENCED_TABLE_NAME, ' (', \
           GROUP_CONCAT(k.REFERENCED_COLUMN_NAME ORDER BY k.ORDINAL_POSITION SEPARATOR ', '), \
           ')') AS `references`, \
         r.UPDATE_RULE AS on_update, r.DELETE_RULE AS on_delete \
         FROM information_schema.KEY_COLUMN_USAGE k \
         JOIN information_schema.REFERENTIAL_CONSTRAINTS r \
           ON r.CONSTRAINT_SCHEMA = k.CONSTRAINT_SCHEMA AND r.TABLE_NAME = k.TABLE_NAME \
           AND r.CONSTRAINT_NAME = k.CONSTRAINT_NAME \
         WHERE k.TABLE_SCHEMA = {schema} AND k.TABLE_NAME = {table} \
         GROUP BY k.CONSTRAINT_NAME, k.REFERENCED_TABLE_SCHEMA, k.REFERENCED_TABLE_NAME, \
           r.UPDATE_RULE, r.DELETE_RULE \
         ORDER BY k.CONSTRAINT_NAME"
    )
}

/// The statistics of a table, from the metadata of the storage engine. The count of
/// rows is an estimate. Each constant row of the `names` list picks one metric.
fn statistics(schema: &str, table: &str) -> String {
    format!(
        "SELECT n.name, \
         CASE n.name \
           WHEN 'estimated rows' THEN CAST(t.TABLE_ROWS AS CHAR) \
           WHEN 'average row bytes' THEN CAST(t.AVG_ROW_LENGTH AS CHAR) \
           WHEN 'data size' THEN CAST(t.DATA_LENGTH AS CHAR) \
           WHEN 'index size' THEN CAST(t.INDEX_LENGTH AS CHAR) \
           WHEN 'free bytes' THEN CAST(t.DATA_FREE AS CHAR) \
           WHEN 'auto increment' THEN CAST(t.AUTO_INCREMENT AS CHAR) \
           WHEN 'last change' THEN CAST(t.UPDATE_TIME AS CHAR) \
           WHEN 'comment' THEN t.TABLE_COMMENT \
         END AS value \
         FROM information_schema.TABLES t \
         JOIN ( \
           SELECT 1 AS place, 'estimated rows' AS name \
           UNION ALL SELECT 2, 'average row bytes' \
           UNION ALL SELECT 3, 'data size' \
           UNION ALL SELECT 4, 'index size' \
           UNION ALL SELECT 5, 'free bytes' \
           UNION ALL SELECT 6, 'auto increment' \
           UNION ALL SELECT 7, 'last change' \
           UNION ALL SELECT 8, 'comment' \
         ) n \
         WHERE t.TABLE_SCHEMA = {schema} AND t.TABLE_NAME = {table} \
         ORDER BY n.place"
    )
}
