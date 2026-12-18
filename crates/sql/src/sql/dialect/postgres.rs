use super::{BASE, Backslash, BinaryLiteral, Language, SqlDialect, Syntax};
use crate::catalog::RelationRef;
use crate::sql::Dialect;
use crate::sql::escape_literal;
use crate::sql::parameters::Parameter;
use crate::structure::{Scope, Section, SessionSignal, name_literal};

pub struct Postgres;

/// The condition on `n.nspname` that keeps only the schemas of the user. CockroachDB
/// adds the `crdb_internal` system schema to the catalog.
#[macro_export]
macro_rules! postgres_user_schemas {
    () => {
        "n.nspname !~ '^pg_' AND n.nspname NOT IN ('information_schema', 'crdb_internal')"
    };
}

const SYNTAX: Syntax = Syntax {
    nested_block_comment: true,
    string_backslash: Backslash::AfterEscapePrefix,
    backtick_identifier: false,
    dollar_quote: true,
    begin_needs_atomic: true,
    question_marker: false,
    escaped_name_literal: true,
    binary_literal: BinaryLiteral::HexText,
    booleans: ("true", "false"),
    folds_to_lower: true,
    ..BASE
};

impl SqlDialect for Postgres {
    fn language(&self) -> Language {
        Language::Sql
    }

    fn syntax(&self) -> &'static Syntax {
        &SYNTAX
    }

    fn parser(&self) -> Option<&'static dyn sqlparser::dialect::Dialect> {
        Some(&sqlparser::dialect::PostgreSqlDialect {})
    }

    /// The `E` form does not change with `standard_conforming_strings`.
    fn text_literal(&self, value: &str) -> String {
        escape_literal(value)
    }

    fn parameter_marker(&self, number: usize, _: &mut Parameter) -> Result<String, String> {
        Ok(format!("${number}"))
    }

    fn structure_sql(
        &self,
        scope: Scope,
        relation: &RelationRef,
        section: Section,
    ) -> Option<String> {
        let schema = name_literal(&relation.schema, Dialect::Postgres);
        let table = name_literal(&relation.relation, Dialect::Postgres);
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
            "The list needs the pg_stat_statements extension, from PostgreSQL 13. Add it to \
             shared_preload_libraries, restart the server, and run CREATE EXTENSION \
             pg_stat_statements.",
        )
    }

    fn statements_missing(&self, message: &str) -> bool {
        // A server without the extension names it, and a server before 13 names the column.
        message.contains("pg_stat_statements")
            || message.contains("total_exec_time")
            || message.contains("mean_exec_time")
    }

    fn signal_sql(&self, signal: SessionSignal, session: u64) -> Option<String> {
        Some(match signal {
            SessionSignal::CancelQuery => format!("SELECT pg_catalog.pg_cancel_backend({session})"),
            SessionSignal::EndSession => {
                format!("SELECT pg_catalog.pg_terminate_backend({session})")
            }
        })
    }
}

/// The sessions of each client, without the session that reads them. The active ones come
/// first, with the oldest at the top. The first column is the number that a signal needs,
/// the second is the user, and the last is the text of the query.
const SESSIONS: &str = "\
    SELECT a.pid, a.usename::text AS \"user\", a.datname::text AS database, \
    a.application_name AS application, a.client_addr::text AS client, a.state, \
    a.wait_event_type || ': ' || a.wait_event AS wait, \
    pg_catalog.date_trunc('second', pg_catalog.now() - a.xact_start)::text AS transaction_age, \
    pg_catalog.date_trunc('second', pg_catalog.now() - a.query_start)::text AS query_age, \
    a.query \
    FROM pg_catalog.pg_stat_activity a \
    WHERE a.backend_type = 'client backend' AND a.pid <> pg_catalog.pg_backend_pid() \
    ORDER BY a.state = 'active' DESC NULLS LAST, a.query_start, a.pid";

/// The statements that run now, the oldest first, without the one that reads them. The
/// first column is the number that a signal needs, the second is the user, and the last is
/// the text of the query.
const QUERIES: &str = "\
    SELECT a.pid, a.usename::text AS \"user\", a.datname::text AS database, \
    a.application_name AS application, a.client_addr::text AS client, \
    a.wait_event_type || ': ' || a.wait_event AS wait, \
    pg_catalog.date_trunc('second', pg_catalog.now() - a.xact_start)::text AS transaction_age, \
    pg_catalog.date_trunc('second', pg_catalog.now() - a.query_start)::text AS query_age, \
    a.query \
    FROM pg_catalog.pg_stat_activity a \
    WHERE a.backend_type = 'client backend' AND a.state = 'active' \
    AND a.pid <> pg_catalog.pg_backend_pid() \
    ORDER BY a.query_start, a.pid";

/// The statements of `pg_stat_statements` that cost the most, by total time. The times are
/// in milliseconds. The columns `total_exec_time` and `mean_exec_time` exist from
/// PostgreSQL 13; an older server answers with an error that names the missing column. The
/// first 200 statements load, so the sort of the grid covers the whole list, and the text
/// of the statement is the last column.
const STATEMENTS: &str = "\
    SELECT d.datname::text AS database, r.rolname::text AS \"user\", s.calls, \
    pg_catalog.round(s.total_exec_time::numeric, 2) AS total_ms, \
    pg_catalog.round(s.mean_exec_time::numeric, 2) AS mean_ms, \
    pg_catalog.round(s.max_exec_time::numeric, 2) AS max_ms, \
    s.rows, s.shared_blks_hit AS blocks_hit, s.shared_blks_read AS blocks_read, \
    s.query \
    FROM pg_stat_statements s \
    LEFT JOIN pg_catalog.pg_database d ON d.oid = s.dbid \
    LEFT JOIN pg_catalog.pg_roles r ON r.oid = s.userid \
    ORDER BY s.total_exec_time DESC, s.queryid \
    LIMIT 200";

/// The tables of the user with their sizes, the largest first. The sizes in bytes sort as
/// numbers, and the readable columns repeat them. `reltuples` is the estimate of the last
/// analyze, and it is `-1` for a table that no analyze has read.
const TABLE_SIZES: &str = concat!(
    "SELECT n.nspname::text AS schema, c.relname::text AS \"table\", \
     pg_catalog.pg_size_pretty(pg_catalog.pg_total_relation_size(c.oid)) AS total, \
     pg_catalog.pg_total_relation_size(c.oid) AS total_bytes, \
     pg_catalog.pg_table_size(c.oid) AS data_bytes, \
     pg_catalog.pg_indexes_size(c.oid) AS index_bytes, \
     c.reltuples::bigint AS estimated_rows \
     FROM pg_catalog.pg_class c \
     JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
     WHERE c.relkind IN ('r', 'm') AND ",
    postgres_user_schemas!(),
    " ORDER BY pg_catalog.pg_total_relation_size(c.oid) DESC, n.nspname, c.relname"
);

/// The indexes that no scan has read, the largest first. A unique index and a primary key
/// stay out, because they enforce a rule even when no query reads them. The counters start
/// again after a reset of the statistics, so a new server shows many false positives.
const UNUSED_INDEXES: &str = "\
    SELECT s.schemaname::text AS schema, s.relname::text AS \"table\", \
    s.indexrelname::text AS index, \
    pg_catalog.pg_size_pretty(pg_catalog.pg_relation_size(s.indexrelid)) AS size, \
    pg_catalog.pg_relation_size(s.indexrelid) AS size_bytes, s.idx_scan AS scans \
    FROM pg_catalog.pg_stat_user_indexes s \
    JOIN pg_catalog.pg_index x ON x.indexrelid = s.indexrelid \
    WHERE s.idx_scan = 0 AND NOT x.indisunique AND NOT x.indisprimary \
    ORDER BY pg_catalog.pg_relation_size(s.indexrelid) DESC, s.schemaname, s.indexrelname";

/// The sessions that wait for a lock, one row for each session that blocks them. The
/// first column is the session that blocks, so a signal frees the wait; the second is
/// its user, and the last is its query. `chain` follows the wait from the session that
/// waits for no one down to the session of the row, so a row at the end of a chain shows
/// the session that frees the others, and the rows of a chain stay together. A cycle that
/// no such session reaches starts at its lowest session, and its last row names the
/// session that closes it. The session
/// that reads the list is not offered as a blocker. A relation of another database has
/// no name here, so it shows its number.
const LOCKS: &str = "\
    WITH RECURSIVE edges AS (\
      SELECT w.pid AS waiter, k.pid AS blocker \
      FROM pg_catalog.pg_stat_activity w \
      CROSS JOIN LATERAL pg_catalog.unnest(pg_catalog.pg_blocking_pids(w.pid)) AS k(pid)), \
    reach AS (\
      SELECT e.blocker AS a, e.waiter AS b FROM edges e \
      UNION \
      SELECT r.a, e.waiter FROM reach r JOIN edges e ON e.blocker = r.b), \
    chain AS (\
      SELECT e.blocker, e.waiter, ARRAY[e.blocker, e.waiter] AS path \
      FROM edges e \
      WHERE NOT EXISTS (SELECT 1 FROM edges r WHERE r.waiter = e.blocker) \
        OR (EXISTS (SELECT 1 FROM reach c WHERE c.a = e.blocker AND c.b = e.blocker) \
          AND NOT EXISTS (SELECT 1 FROM reach c WHERE c.a = e.blocker AND c.b < e.blocker \
            AND EXISTS (SELECT 1 FROM reach d WHERE d.a = c.b AND d.b = e.blocker)) \
          AND NOT EXISTS (SELECT 1 FROM reach x WHERE x.b = e.blocker \
            AND NOT EXISTS (SELECT 1 FROM edges i WHERE i.waiter = x.a))) \
      UNION ALL \
      SELECT e.blocker, e.waiter, c.path || e.waiter \
      FROM chain c JOIN edges e ON e.blocker = c.waiter \
      WHERE c.waiter <> c.path[1] AND e.waiter <> ALL (c.path[2:]) \
        AND pg_catalog.cardinality(c.path) < 20) \
    SELECT c.blocker AS blocking_pid, b.usename::text AS blocking_user, \
    c.waiter AS blocked_pid, w.usename::text AS blocked_user, \
    pg_catalog.array_to_string(c.path, ' > ') AS chain, \
    l.locktype || ': ' || l.mode AS \"lock\", \
    CASE WHEN l.relation IS NULL THEN NULL \
      WHEN l.database = (SELECT d.oid FROM pg_catalog.pg_database d \
        WHERE d.datname = pg_catalog.current_database()) \
      THEN l.relation::pg_catalog.regclass::text \
      ELSE 'oid ' || l.relation::text END AS object, \
    pg_catalog.date_trunc('second', pg_catalog.now() - w.query_start)::text \
      AS blocked_query_age, \
    w.query AS blocked_query, b.state AS blocking_state, \
    pg_catalog.date_trunc('second', pg_catalog.now() - b.xact_start)::text \
      AS blocking_transaction_age, \
    b.query AS blocking_query \
    FROM chain c \
    JOIN pg_catalog.pg_stat_activity w ON w.pid = c.waiter \
    JOIN pg_catalog.pg_stat_activity b ON b.pid = c.blocker \
    LEFT JOIN LATERAL (SELECT x.locktype, x.mode, x.relation, x.database \
      FROM pg_catalog.pg_locks x WHERE x.pid = c.waiter AND NOT x.granted \
      FETCH FIRST 1 ROW ONLY) l ON true \
    WHERE c.blocker <> pg_catalog.pg_backend_pid() \
    ORDER BY c.path, c.waiter";

/// The columns that a table and a schema share, after the name.
const COLUMN_DATA: &str = "\
    pg_catalog.format_type(a.atttypid, a.atttypmod) AS type, \
    CASE WHEN a.attnotnull THEN 'no' ELSE 'yes' END AS nullable, \
    pg_catalog.pg_get_expr(d.adbin, d.adrelid) AS \"default\"";
const COLUMN_SOURCE: &str = "\
    FROM pg_catalog.pg_attribute a \
    JOIN pg_catalog.pg_class c ON c.oid = a.attrelid \
    JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
    LEFT JOIN pg_catalog.pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum \
    WHERE a.attnum > 0 AND NOT a.attisdropped AND c.relkind IN ('r', 'p', 'f', 'v', 'm')";

fn columns(schema: &str, table: &str) -> String {
    format!(
        "SELECT a.attname::text AS name, {COLUMN_DATA}, \
         CASE WHEN EXISTS (SELECT 1 FROM pg_catalog.pg_index i \
           WHERE i.indrelid = c.oid AND i.indisprimary AND a.attnum = ANY (i.indkey)) \
         THEN 'PK' END AS key, \
         pg_catalog.col_description(c.oid, a.attnum::int) AS comment \
         {COLUMN_SOURCE} AND n.nspname = {schema} AND c.relname = {table} \
         ORDER BY a.attnum"
    )
}

fn all_columns(schema: Option<&str>) -> String {
    let filter = match schema {
        Some(schema) => format!("n.nspname = {schema}"),
        None => postgres_user_schemas!().to_owned(),
    };
    format!(
        "SELECT n.nspname::text AS schema, c.relname::text AS relation, \
         a.attname::text AS name, {COLUMN_DATA} \
         {COLUMN_SOURCE} AND {filter} \
         ORDER BY n.nspname, c.relname, a.attnum"
    )
}

fn indexes(schema: &str, table: &str) -> String {
    format!(
        "SELECT i.relname::text AS name, \
         (SELECT pg_catalog.string_agg(pg_catalog.pg_get_indexdef(x.indexrelid, k, true), ', ' \
            ORDER BY k) \
          FROM pg_catalog.generate_series(1, x.indnatts) AS k) AS columns, \
         CASE WHEN x.indisunique THEN 'yes' ELSE 'no' END AS \"unique\" \
         FROM pg_catalog.pg_index x \
         JOIN pg_catalog.pg_class i ON i.oid = x.indexrelid \
         JOIN pg_catalog.pg_class c ON c.oid = x.indrelid \
         JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname = {schema} AND c.relname = {table} \
         ORDER BY i.relname"
    )
}

/// Lists the names of the attributes of a key, in the order of the key.
fn key_names(key: &str, owner: &str) -> String {
    format!(
        "(SELECT pg_catalog.string_agg(a.attname::text, ', ' ORDER BY u.place) \
         FROM pg_catalog.unnest({key}) WITH ORDINALITY AS u(attnum, place) \
         JOIN pg_catalog.pg_attribute a ON a.attrelid = {owner} AND a.attnum = u.attnum)"
    )
}

fn action(code: &str) -> String {
    format!(
        "CASE {code} WHEN 'a' THEN 'NO ACTION' WHEN 'r' THEN 'RESTRICT' WHEN 'c' THEN 'CASCADE' \
         WHEN 'n' THEN 'SET NULL' WHEN 'd' THEN 'SET DEFAULT' END"
    )
}

fn foreign_keys(schema: &str, table: &str) -> String {
    let columns = key_names("k.conkey", "k.conrelid");
    let targets = key_names("k.confkey", "k.confrelid");
    let on_update = action("k.confupdtype");
    let on_delete = action("k.confdeltype");
    format!(
        "SELECT k.conname::text AS name, {columns} AS columns, \
         rn.nspname::text || '.' || r.relname::text || ' (' || {targets} || ')' AS \"references\", \
         {on_update} AS on_update, {on_delete} AS on_delete \
         FROM pg_catalog.pg_constraint k \
         JOIN pg_catalog.pg_class c ON c.oid = k.conrelid \
         JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
         JOIN pg_catalog.pg_class r ON r.oid = k.confrelid \
         JOIN pg_catalog.pg_namespace rn ON rn.oid = r.relnamespace \
         WHERE k.contype = 'f' AND n.nspname = {schema} AND c.relname = {table} \
         ORDER BY k.conname"
    )
}

/// The statistics of a table: sizes from the catalog, and counts and dates from the
/// statistics view. A view has no statistics row, so its counts read as `NULL`.
fn statistics(schema: &str, table: &str) -> String {
    format!(
        "SELECT v.name, v.value \
         FROM pg_catalog.pg_class c \
         JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
         LEFT JOIN pg_catalog.pg_stat_user_tables s ON s.relid = c.oid \
         CROSS JOIN LATERAL (VALUES \
           (1, 'estimated rows', NULLIF(c.reltuples, -1)::bigint::text), \
           (2, 'estimated live rows', s.n_live_tup::text), \
           (3, 'estimated dead rows', s.n_dead_tup::text), \
           (4, 'total size', pg_catalog.pg_size_pretty( \
             pg_catalog.pg_total_relation_size(c.oid))), \
           (5, 'table size', pg_catalog.pg_size_pretty( \
             pg_catalog.pg_relation_size(c.oid))), \
           (6, 'indexes size', pg_catalog.pg_size_pretty( \
             pg_catalog.pg_indexes_size(c.oid))), \
           (7, 'sequential scans', s.seq_scan::text), \
           (8, 'index scans', s.idx_scan::text), \
           (9, 'last vacuum', s.last_vacuum::text), \
           (10, 'last analyze', s.last_analyze::text), \
           (11, 'last autovacuum', s.last_autovacuum::text), \
           (12, 'last autoanalyze', s.last_autoanalyze::text) \
         ) AS v(place, name, value) \
         WHERE n.nspname = {schema} AND c.relname = {table} \
         ORDER BY v.place"
    )
}
