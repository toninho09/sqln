// The queries of a structure tab. The tests of text need no database, and the data tests
// use real SQLite. `tests/servers.rs` runs the queries of PostgreSQL and MySQL.

use rusqlite::Connection;
use rusqlite::types::ValueRef;
use sqln_core::catalog::RelationRef;
use sqln_sql::sql::{Dialect, changes_state};
use sqln_sql::structure::{
    STATEMENTS_BOUND, Scope, Section, SessionSignal, Structure, has_locks, has_monitor, signal_sql,
    statements_missing, statements_setup, structure_sql,
};

const SETUP: &str = "
    CREATE TABLE pairs (x INT, y INT, PRIMARY KEY (x, y));
    CREATE TABLE users (
        id INTEGER PRIMARY KEY,
        email TEXT NOT NULL UNIQUE,
        active BOOLEAN DEFAULT 1
    );
    CREATE TABLE orders (
        id INTEGER PRIMARY KEY,
        user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
        owner INTEGER REFERENCES users,
        total REAL,
        a INT,
        b INT,
        FOREIGN KEY (a, b) REFERENCES pairs (x, y)
    );
    CREATE INDEX orders_pair ON orders (b, a);
    CREATE INDEX orders_double ON orders (total * 2);
    CREATE VIEW paid AS SELECT id FROM orders;
";

fn relation(schema: &str, table: &str) -> RelationRef {
    RelationRef {
        schema: schema.to_owned(),
        relation: table.to_owned(),
    }
}

/// A read-only connection of libSQL or DuckDB refuses a statement that the check reads
/// as a change, so each structure query must pass it.
#[test]
fn each_structure_query_of_sqlite_and_duckdb_reads() {
    for dialect in [Dialect::Sqlite, Dialect::DuckDb] {
        for scope in [Scope::Relation, Scope::Schema, Scope::Connection] {
            for section in Section::ALL {
                let relation = relation("main", "users");
                if let Some(sql) = structure_sql(dialect, scope, &relation, section) {
                    assert!(!changes_state(&sql, dialect), "{sql}");
                }
            }
        }
    }
}

fn database() -> Connection {
    let connection = Connection::open_in_memory().unwrap();
    connection.execute_batch(SETUP).unwrap();
    connection
}

/// Runs a query and returns its header and its rows as text.
fn read(connection: &Connection, sql: &str) -> (Vec<String>, Vec<Vec<String>>) {
    let mut statement = connection.prepare(sql).unwrap();
    let header: Vec<String> = statement.column_names().map(str::to_owned).collect();
    let count = header.len();
    let rows = statement
        .query_map([], |row| {
            (0..count)
                .map(|index| {
                    Ok(match row.get_ref(index)? {
                        ValueRef::Null => "NULL".to_owned(),
                        ValueRef::Integer(number) => number.to_string(),
                        ValueRef::Text(text) => String::from_utf8_lossy(text).into_owned(),
                        other => panic!("not text: {other:?}"),
                    })
                })
                .collect()
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    (header, rows)
}

fn sqlite_grid(
    connection: &Connection,
    scope: Scope,
    target: &RelationRef,
    section: Section,
) -> (Vec<String>, Vec<Vec<String>>) {
    let sql = structure_sql(Dialect::Sqlite, scope, target, section).unwrap();
    read(connection, &sql)
}

#[test]
fn the_columns_of_a_table_show_the_type_the_null_rule_the_default_and_the_key() {
    let connection = database();
    let target = relation("main", "users");
    let (header, rows) = sqlite_grid(&connection, Scope::Relation, &target, Section::Columns);
    assert_eq!(header, ["name", "type", "nullable", "default", "key"]);
    assert_eq!(
        rows,
        [
            ["id", "INTEGER", "yes", "NULL", "PK"],
            ["email", "TEXT", "no", "NULL", "NULL"],
            ["active", "BOOLEAN", "yes", "1", "NULL"],
        ]
    );
}

#[test]
fn each_column_of_a_composite_primary_key_is_marked() {
    let connection = database();
    let target = relation("main", "pairs");
    let (_, rows) = sqlite_grid(&connection, Scope::Relation, &target, Section::Columns);
    assert_eq!(rows[0][4], "PK");
    assert_eq!(rows[1][4], "PK");
}

#[test]
fn an_index_keeps_the_order_of_its_columns_and_names_an_expression() {
    let connection = database();
    let target = relation("main", "orders");
    let (header, rows) = sqlite_grid(&connection, Scope::Relation, &target, Section::Indexes);
    assert_eq!(header, ["name", "columns", "unique"]);
    assert_eq!(
        rows,
        [
            ["orders_double", "expression", "no"],
            ["orders_pair", "b, a", "no"],
        ]
    );
}

#[test]
fn an_index_shows_that_it_is_unique() {
    let connection = database();
    let target = relation("main", "users");
    let (_, rows) = sqlite_grid(&connection, Scope::Relation, &target, Section::Indexes);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0][1..], ["email", "yes"]);
}

#[test]
fn a_foreign_key_shows_its_columns_its_target_and_its_actions() {
    let connection = database();
    let target = relation("main", "orders");
    let (header, rows) = sqlite_grid(&connection, Scope::Relation, &target, Section::ForeignKeys);
    assert_eq!(
        header,
        ["name", "columns", "references", "on_update", "on_delete"]
    );
    let cells: Vec<&[String]> = rows.iter().map(|row| &row[1..]).collect();
    assert_eq!(
        cells,
        [
            ["a, b", "pairs (x, y)", "NO ACTION", "NO ACTION"],
            ["owner", "users", "NO ACTION", "NO ACTION"],
            ["user_id", "users (id)", "NO ACTION", "CASCADE"],
        ]
    );
}

#[test]
fn a_view_has_columns_and_no_keys() {
    let connection = database();
    let target = relation("main", "paid");
    let columns = sqlite_grid(&connection, Scope::Relation, &target, Section::Columns);
    assert_eq!(columns.1[0][0], "id");
    let indexes = sqlite_grid(&connection, Scope::Relation, &target, Section::Indexes);
    assert!(indexes.1.is_empty());
    let keys = sqlite_grid(&connection, Scope::Relation, &target, Section::ForeignKeys);
    assert!(keys.1.is_empty());
}

#[test]
fn a_schema_lists_each_column_of_its_tables_and_views() {
    let connection = database();
    let target = relation("main", "");
    let (header, rows) = sqlite_grid(&connection, Scope::Schema, &target, Section::Columns);
    assert_eq!(
        header,
        ["schema", "relation", "name", "type", "nullable", "default"]
    );
    let places: Vec<(&str, &str)> = rows
        .iter()
        .map(|row| (row[1].as_str(), row[2].as_str()))
        .collect();
    assert_eq!(places[0], ("orders", "id"));
    assert!(places.contains(&("paid", "id")));
    assert!(places.contains(&("users", "active")));
    assert!(!rows.iter().any(|row| row[1].starts_with("sqlite_")));
}

#[test]
fn a_schema_reads_only_itself_and_a_connection_reads_each_schema() {
    let connection = database();
    connection
        .execute_batch("ATTACH ':memory:' AS other; CREATE TABLE other.extra (id INT);")
        .unwrap();
    connection
        .execute_batch("CREATE TEMP TABLE scratch (id INT);")
        .unwrap();

    let schema = relation("other", "");
    let (_, rows) = sqlite_grid(&connection, Scope::Schema, &schema, Section::Columns);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0][..3], ["other", "extra", "id"]);

    let all = RelationRef::default();
    let (_, rows) = sqlite_grid(&connection, Scope::Connection, &all, Section::Columns);
    assert!(rows.iter().any(|row| row[0] == "main"));
    assert!(rows.iter().any(|row| row[0] == "other"));
    assert!(!rows.iter().any(|row| row[1] == "scratch"));
}

#[test]
fn a_hostile_name_stays_a_name() {
    let connection = database();
    let name = "x'); DROP TABLE users; --";
    connection
        .execute_batch(&format!("CREATE TABLE \"{name}\" (id INT);"))
        .unwrap();
    let target = relation("main", name);
    for section in Section::sections(Dialect::Sqlite) {
        sqlite_grid(&connection, Scope::Relation, &target, *section);
    }
    let (_, rows) = sqlite_grid(&connection, Scope::Relation, &target, Section::Columns);
    assert_eq!(rows[0][0], "id");
    read(&connection, "SELECT * FROM users");
}

#[test]
fn postgres_writes_a_name_in_a_literal_that_ignores_the_session_settings() {
    let target = relation("pu'b", "t\\");
    let sql = structure_sql(
        Dialect::Postgres,
        Scope::Relation,
        &target,
        Section::Columns,
    )
    .unwrap();
    assert!(sql.contains(r"n.nspname = E'pu''b'"), "{sql}");
    assert!(sql.contains(r"c.relname = E't\\'"), "{sql}");
}

#[test]
fn mysql_doubles_a_backslash_in_a_name() {
    let target = relation("app", "t\\'x");
    let sql = structure_sql(Dialect::MySql, Scope::Relation, &target, Section::Indexes).unwrap();
    assert!(sql.contains(r"TABLE_NAME = 't\\''x'"), "{sql}");
}

#[test]
fn postgres_reads_one_metric_per_row_with_a_stable_order() {
    let target = relation("app", "orders");
    let sql = structure_sql(
        Dialect::Postgres,
        Scope::Relation,
        &target,
        Section::Statistics,
    )
    .unwrap();
    assert!(sql.contains("CROSS JOIN LATERAL (VALUES"), "{sql}");
    assert!(sql.contains("'estimated rows'"), "{sql}");
    assert!(sql.contains("pg_catalog.pg_size_pretty"), "{sql}");
    assert!(sql.contains("ORDER BY v.place"), "{sql}");
    assert!(sql.contains(r"n.nspname = E'app'"), "{sql}");
    assert!(sql.contains(r"c.relname = E'orders'"), "{sql}");
    assert!(sql.trim_end().ends_with("ORDER BY v.place"), "{sql}");
}

#[test]
fn mysql_reads_one_metric_per_row_with_a_stable_order() {
    let target = relation("app", "orders");
    let sql = structure_sql(
        Dialect::MySql,
        Scope::Relation,
        &target,
        Section::Statistics,
    )
    .unwrap();
    assert!(sql.contains("FROM information_schema.TABLES t"), "{sql}");
    assert!(
        sql.contains("WHEN 'estimated rows' THEN CAST(t.TABLE_ROWS AS CHAR)"),
        "{sql}"
    );
    assert!(sql.contains("ORDER BY n.place"), "{sql}");
    assert!(sql.contains(r"t.TABLE_SCHEMA = 'app'"), "{sql}");
    assert!(sql.contains(r"t.TABLE_NAME = 'orders'"), "{sql}");
}

#[test]
fn sqlite_duckdb_and_databricks_have_no_statistics_section() {
    let target = relation("main", "orders");
    for dialect in [Dialect::Sqlite, Dialect::DuckDb, Dialect::Databricks] {
        assert_eq!(
            structure_sql(dialect, Scope::Relation, &target, Section::Statistics),
            None
        );
    }
}

#[test]
fn duckdb_filters_an_attached_database_by_catalog_and_schema() {
    let attached = relation("db.public", "player");
    let sql = structure_sql(
        Dialect::DuckDb,
        Scope::Relation,
        &attached,
        Section::Columns,
    )
    .unwrap();
    assert!(
        sql.contains("database_name = 'db'") && sql.contains("schema_name = 'public'"),
        "{sql}"
    );
    let local = structure_sql(
        Dialect::DuckDb,
        Scope::Relation,
        &relation("main", "t"),
        Section::Columns,
    )
    .unwrap();
    assert!(!local.contains("database_name = '"), "{local}");
}

#[test]
fn a_connection_hides_the_schemas_that_the_navigator_hides() {
    let all = RelationRef::default();
    let postgres =
        structure_sql(Dialect::Postgres, Scope::Connection, &all, Section::Columns).unwrap();
    assert!(postgres.contains("n.nspname !~ '^pg_'"), "{postgres}");
    assert!(postgres.contains("'information_schema'"), "{postgres}");
    assert!(postgres.contains("'crdb_internal'"), "{postgres}");
    let mysql = structure_sql(Dialect::MySql, Scope::Connection, &all, Section::Columns).unwrap();
    assert!(mysql.contains("LOWER(TABLE_SCHEMA) NOT IN"), "{mysql}");
    assert!(mysql.contains("'performance_schema'"), "{mysql}");
    assert!(mysql.contains("'metrics_schema'"), "{mysql}");
}

#[test]
fn redis_has_no_structure() {
    let all = RelationRef::default();
    for scope in [Scope::Relation, Scope::Schema, Scope::Connection] {
        assert_eq!(
            structure_sql(Dialect::Redis, scope, &all, Section::Columns),
            None
        );
    }
}

#[test]
fn the_sections_turn_in_a_circle() {
    let shown = Section::ALL;
    assert_eq!(Section::Columns.step(&shown, true), Section::Indexes);
    assert_eq!(Section::Statistics.step(&shown, true), Section::Columns);
    assert_eq!(
        Section::Columns.step(&Section::WITHOUT_STATISTICS, true),
        Section::Indexes
    );
    assert_eq!(
        Section::ForeignKeys.step(&Section::WITHOUT_STATISTICS, true),
        Section::Columns
    );
    assert_eq!(Section::Columns.step(&shown, false), Section::Statistics);
    assert_eq!(
        Section::Columns.step(&Section::WITHOUT_STATISTICS, false),
        Section::ForeignKeys
    );
}

#[test]
fn a_source_without_a_statistics_read_hides_the_statistics_section() {
    assert_eq!(Section::sections(Dialect::Postgres), &Section::ALL);
    assert_eq!(Section::sections(Dialect::MySql), &Section::ALL);
    assert_eq!(
        Section::sections(Dialect::Sqlite),
        &Section::WITHOUT_STATISTICS
    );
    assert_eq!(
        Section::sections(Dialect::DuckDb),
        &Section::WITHOUT_STATISTICS
    );
    assert_eq!(
        Section::sections(Dialect::Databricks),
        &Section::WITHOUT_STATISTICS
    );
}

#[test]
fn only_a_relation_has_sections() {
    let name = "name".to_owned();
    assert!(Structure::new(Scope::Relation, name.clone()).has_sections());
    assert!(!Structure::new(Scope::Schema, name.clone()).has_sections());
    assert!(!Structure::new(Scope::Connection, name).has_sections());
}

// ---------------------------------------------------------------------------
// The sessions of a server. `tests/servers.rs` runs these queries.

fn sessions_sql(dialect: Dialect) -> Option<String> {
    let nothing = RelationRef::default();
    structure_sql(dialect, Scope::Sessions, &nothing, Section::Columns)
}

#[test]
fn postgres_and_mysql_list_their_sessions_without_the_reader() {
    let postgres = sessions_sql(Dialect::Postgres).unwrap();
    assert!(
        postgres.starts_with("SELECT a.pid, a.usename"),
        "{postgres}"
    );
    assert!(postgres.contains("pg_backend_pid()"), "{postgres}");
    let mysql = sessions_sql(Dialect::MySql).unwrap();
    assert!(
        mysql.starts_with("SELECT ID AS id, USER AS `user`"),
        "{mysql}"
    );
    assert!(mysql.contains("CONNECTION_ID()"), "{mysql}");
}

#[test]
fn sqlite_and_redis_have_no_sessions() {
    assert_eq!(sessions_sql(Dialect::Sqlite), None);
    assert_eq!(sessions_sql(Dialect::Redis), None);
}

// ---------------------------------------------------------------------------
// The lock waits of a server. `tests/servers.rs` runs these queries.

fn locks_sql(dialect: Dialect) -> Option<String> {
    let nothing = RelationRef::default();
    structure_sql(dialect, Scope::Locks, &nothing, Section::Columns)
}

#[test]
fn only_postgres_and_mysql_list_lock_waits() {
    assert!(has_locks(Dialect::Postgres));
    assert!(has_locks(Dialect::MySql));
    for dialect in [
        Dialect::Sqlite,
        Dialect::DuckDb,
        Dialect::Redis,
        Dialect::Kafka,
        Dialect::Databricks,
    ] {
        assert!(!has_locks(dialect), "{dialect:?}");
    }
}

/// A signal reads the first column, so the session that blocks comes first, and the
/// reader is never offered as a blocker.
#[test]
fn a_lock_wait_starts_with_the_blocking_session_and_hides_the_reader() {
    let postgres = locks_sql(Dialect::Postgres).unwrap();
    assert!(
        postgres.contains("SELECT c.blocker AS blocking_pid, b.usename"),
        "{postgres}"
    );
    assert!(postgres.contains("c.blocker <> pg_catalog.pg_backend_pid()"));
    assert!(postgres.trim_end().ends_with("ORDER BY c.path, c.waiter"));
    let mysql = locks_sql(Dialect::MySql).unwrap();
    assert!(
        mysql.contains("SELECT c.blocker AS blocking_pid, b.USER AS blocking_user"),
        "{mysql}"
    );
    assert!(mysql.contains("c.blocker <> CONNECTION_ID()"));
}

/// A chain of waits starts at a session that waits for no one. A cycle that no such session
/// reaches starts at its lowest session, so a deadlock that waits for its detector still
/// shows. A long chain ends. The rows of a chain stay together, and `chain` is a column of
/// the list.
#[test]
fn a_lock_wait_lists_the_chain_from_the_session_that_waits_for_no_one() {
    for dialect in [Dialect::Postgres, Dialect::MySql] {
        let sql = locks_sql(dialect).unwrap();
        assert!(sql.starts_with("WITH RECURSIVE edges AS"), "{sql}");
        assert!(sql.contains("NOT EXISTS (SELECT 1 FROM edges r WHERE r.waiter = e.blocker)"));
        assert!(sql.contains("AS chain"), "{sql}");
        assert!(
            sql.contains("reach AS ("),
            "{dialect:?} has no start for a cycle"
        );
        assert!(sql.contains("< 20"), "{dialect:?} has no bound for a chain");
    }
}

#[test]
fn only_lists_of_sessions_take_signals() {
    assert!(Scope::Sessions.takes_signals());
    assert!(Scope::Locks.takes_signals());
    assert!(Scope::Queries.takes_signals());
    assert!(!Scope::TableSizes.takes_signals());
    assert!(!Scope::UnusedIndexes.takes_signals());
    assert!(!Scope::Statements.takes_signals());
    assert!(!Scope::Relation.takes_signals());
    assert!(!Scope::Schema.takes_signals());
    assert!(!Scope::Connection.takes_signals());
}

#[test]
fn each_signal_has_its_statement() {
    let sql = |dialect, signal| signal_sql(dialect, signal, 42).unwrap();
    assert_eq!(
        sql(Dialect::Postgres, SessionSignal::CancelQuery),
        "SELECT pg_catalog.pg_cancel_backend(42)"
    );
    assert_eq!(
        sql(Dialect::Postgres, SessionSignal::EndSession),
        "SELECT pg_catalog.pg_terminate_backend(42)"
    );
    assert_eq!(
        sql(Dialect::MySql, SessionSignal::CancelQuery),
        "KILL QUERY 42"
    );
    assert_eq!(sql(Dialect::MySql, SessionSignal::EndSession), "KILL 42");
}

#[test]
fn a_source_without_sessions_has_no_signal() {
    assert_eq!(
        signal_sql(Dialect::Sqlite, SessionSignal::EndSession, 1),
        None
    );
    assert_eq!(
        signal_sql(Dialect::Redis, SessionSignal::CancelQuery, 1),
        None
    );
}

// ---------------------------------------------------------------------------
// The monitor lists: the running queries, the table sizes, and the unused indexes.
// `tests/servers.rs` runs these queries.

const MONITORS: [Scope; 4] = [
    Scope::Queries,
    Scope::TableSizes,
    Scope::UnusedIndexes,
    Scope::Statements,
];

fn monitor_sql(dialect: Dialect, scope: Scope) -> Option<String> {
    structure_sql(dialect, scope, &RelationRef::default(), Section::Columns)
}

#[test]
fn only_postgres_and_mysql_have_monitor_lists() {
    for scope in MONITORS {
        assert!(has_monitor(Dialect::Postgres, scope), "{scope:?}");
        assert!(has_monitor(Dialect::MySql, scope), "{scope:?}");
        for dialect in [
            Dialect::Sqlite,
            Dialect::DuckDb,
            Dialect::Redis,
            Dialect::Kafka,
            Dialect::Databricks,
            Dialect::Cassandra,
        ] {
            assert!(!has_monitor(dialect, scope), "{dialect:?} {scope:?}");
            assert_eq!(monitor_sql(dialect, scope), None, "{dialect:?} {scope:?}");
        }
    }
}

#[test]
fn a_catalog_scope_is_not_a_monitor_list() {
    for scope in [Scope::Relation, Scope::Schema, Scope::Connection] {
        assert!(!scope.is_monitor(), "{scope:?}");
        assert!(!has_monitor(Dialect::Postgres, scope), "{scope:?}");
    }
}

/// A signal reads the first column, so the running queries start with the session, and the
/// reader is never listed.
#[test]
fn the_running_queries_start_with_the_session_and_hide_the_reader() {
    let postgres = monitor_sql(Dialect::Postgres, Scope::Queries).unwrap();
    assert!(
        postgres.starts_with("SELECT a.pid, a.usename"),
        "{postgres}"
    );
    assert!(postgres.contains("a.state = 'active'"), "{postgres}");
    assert!(postgres.contains("pg_backend_pid()"), "{postgres}");
    let mysql = monitor_sql(Dialect::MySql, Scope::Queries).unwrap();
    assert!(
        mysql.starts_with("SELECT ID AS id, USER AS `user`"),
        "{mysql}"
    );
    assert!(
        mysql.contains("COMMAND NOT IN ('Sleep', 'Daemon')"),
        "{mysql}"
    );
    assert!(mysql.contains("CONNECTION_ID()"), "{mysql}");
}

#[test]
fn the_table_sizes_leave_out_the_system_schemas_and_sort_by_bytes() {
    let postgres = monitor_sql(Dialect::Postgres, Scope::TableSizes).unwrap();
    assert!(postgres.contains("pg_total_relation_size"), "{postgres}");
    assert!(postgres.contains("pg_table_size"), "{postgres}");
    assert!(postgres.contains("c.relkind IN ('r', 'm')"), "{postgres}");
    assert!(postgres.contains("n.nspname !~ '^pg_'"), "{postgres}");
    assert!(postgres.contains("'information_schema'"), "{postgres}");
    assert!(postgres.contains("DESC"), "{postgres}");
    let mysql = monitor_sql(Dialect::MySql, Scope::TableSizes).unwrap();
    assert!(
        mysql.contains("COALESCE(DATA_LENGTH, 0) + COALESCE(INDEX_LENGTH, 0)"),
        "{mysql}"
    );
    assert!(mysql.contains("TABLE_TYPE = 'BASE TABLE'"), "{mysql}");
    assert!(mysql.contains("'performance_schema'"), "{mysql}");
}

#[test]
fn the_unused_indexes_keep_the_ones_that_enforce_a_rule_out() {
    let postgres = monitor_sql(Dialect::Postgres, Scope::UnusedIndexes).unwrap();
    assert!(postgres.contains("s.idx_scan = 0"), "{postgres}");
    assert!(postgres.contains("NOT x.indisunique"), "{postgres}");
    assert!(postgres.contains("NOT x.indisprimary"), "{postgres}");
    let mysql = monitor_sql(Dialect::MySql, Scope::UnusedIndexes).unwrap();
    assert!(mysql.contains("sys.schema_unused_indexes"), "{mysql}");
}

#[test]
fn the_statements_rank_by_total_time_with_a_bound_and_the_text_last() {
    let postgres = monitor_sql(Dialect::Postgres, Scope::Statements).unwrap();
    assert!(postgres.contains("FROM pg_stat_statements"), "{postgres}");
    assert!(postgres.contains("s.total_exec_time"), "{postgres}");
    assert!(
        postgres.contains("ORDER BY s.total_exec_time DESC, s.queryid"),
        "{postgres}"
    );
    let bound = format!("LIMIT {STATEMENTS_BOUND}");
    assert!(postgres.ends_with(&bound), "{postgres}");
    assert!(postgres.contains("s.query FROM"), "{postgres}");
    let mysql = monitor_sql(Dialect::MySql, Scope::Statements).unwrap();
    assert!(
        mysql.contains("performance_schema.events_statements_summary_by_digest"),
        "{mysql}"
    );
    assert!(
        mysql.contains("ORDER BY SUM_TIMER_WAIT DESC, DIGEST"),
        "{mysql}"
    );
    assert!(mysql.ends_with(&bound), "{mysql}");
    assert!(mysql.contains("DIGEST_TEXT AS query FROM"), "{mysql}");
}

#[test]
fn only_postgres_and_mysql_say_what_the_statements_need() {
    for dialect in [Dialect::Postgres, Dialect::MySql] {
        assert!(statements_setup(dialect).is_some(), "{dialect:?}");
    }
    assert!(
        statements_setup(Dialect::Postgres)
            .unwrap()
            .contains("pg_stat_statements")
    );
    assert!(
        statements_setup(Dialect::MySql)
            .unwrap()
            .contains("performance_schema")
    );
    for dialect in [
        Dialect::Sqlite,
        Dialect::DuckDb,
        Dialect::Redis,
        Dialect::Kafka,
    ] {
        assert_eq!(statements_setup(dialect), None, "{dialect:?}");
    }
}

#[test]
fn the_setup_of_the_statements_follows_the_error() {
    assert!(statements_missing(
        Dialect::Postgres,
        "ERROR: relation \"pg_stat_statements\" does not exist"
    ));
    assert!(statements_missing(
        Dialect::Postgres,
        "ERROR: column s.total_exec_time does not exist"
    ));
    assert!(!statements_missing(
        Dialect::Postgres,
        "ERROR: syntax error at or near \"LIMIT\""
    ));
    assert!(statements_missing(
        Dialect::MySql,
        "Table 'performance_schema.events_statements_summary_by_digest' doesn't exist"
    ));
    assert!(!statements_missing(
        Dialect::MySql,
        "ERROR 1064 (42000): You have an error in your SQL syntax"
    ));
    assert!(!statements_missing(
        Dialect::Sqlite,
        "no such table: pg_stat_statements"
    ));
}

#[test]
fn the_mysql_modes_share_the_monitor_lists() {
    for scope in MONITORS {
        let plain = monitor_sql(Dialect::MySql, scope);
        for mode in [
            Dialect::MySqlNoBackslash,
            Dialect::MySqlAnsiQuotes,
            Dialect::MySqlAnsiNoBackslash,
        ] {
            assert_eq!(monitor_sql(mode, scope), plain, "{mode:?} {scope:?}");
        }
    }
}
