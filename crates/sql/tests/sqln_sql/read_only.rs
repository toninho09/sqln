//! One table for each engine of the statements that only read and of the statements
//! that write. A production connection confirms each statement that `changes_state`
//! marks, and a read-only connection refuses it. A new engine or a new read command
//! adds its rows here.

use sqln_sql::sql::{Dialect, changes_state, is_session_setup, keeps_session_state};

/// A statement, and true when it only reads.
type Row = (&'static str, bool);

const SQL: &[Row] = &[
    ("SELECT 1", true),
    ("select * from t where a = 1", true),
    ("WITH x AS (SELECT 1) SELECT * FROM x", true),
    ("-- note\nSELECT 1", true),
    ("-- only a note", true),
    ("SELECT 1; SELECT 2", true),
    ("INSERT INTO t VALUES (1)", false),
    ("UPDATE t SET a = 1", false),
    ("DELETE FROM t", false),
    ("DROP TABLE t", false),
    ("CREATE TABLE t (a int)", false),
    ("TRUNCATE t", false),
    ("SELECT 1; DROP TABLE t", false),
    ("BEGIN; DROP TABLE t", false),
    (
        "WITH x AS (DELETE FROM t RETURNING *) SELECT * FROM x",
        false,
    ),
];

const POSTGRES: &[Row] = &[
    ("SELECT 1 AS a$$b$; DROP TABLE t", false),
    ("SELECT $$a;b$$", true),
    ("COPY t FROM '/tmp/x'", false),
];

const MYSQL: &[Row] = &[
    ("SHOW TABLES", true),
    ("/*!50000 DROP TABLE t */", false),
    ("REPLACE INTO t VALUES (1)", false),
];

const REDIS: &[Row] = &[
    ("GET key", true),
    ("HGETALL key", true),
    ("SCAN 0", true),
    ("SET key 1", false),
    ("DEL key", false),
    ("FLUSHALL", false),
];

const KAFKA: &[Row] = &[("TOPICS", true), ("SELECT * FROM orders", true)];

const MONGODB: &[Row] = &[
    ("db.users.find({})", true),
    ("db.users.countDocuments({})", true),
    ("db.users.aggregate([{$match: {a: 1}}])", true),
    ("db.users.insertOne({a: 1})", false),
    ("db.users.deleteMany({})", false),
    ("db.users.drop()", false),
    ("db.users.aggregate([{$out: 'copy'}])", false),
    ("db.users.aggregate([{$merge: {into: 'copy'}}])", false),
];

const ELASTICSEARCH: &[Row] = &[
    ("GET /orders/_search", true),
    ("GET /_cat/indices", true),
    ("POST /orders/_count\n{}", true),
    ("SELECT * FROM orders", true),
    ("DELETE /orders", false),
    ("PUT /orders", false),
    ("POST /orders/_doc\n{\"a\": 1}", false),
    ("POST /orders/_delete_by_query\n{}", false),
];

const CASSANDRA: &[Row] = &[
    ("SELECT * FROM ks.t", true),
    ("DESCRIBE TABLES", true),
    ("INSERT INTO ks.t (a) VALUES (1)", false),
    ("DROP TABLE ks.t", false),
    ("TRUNCATE ks.t", false),
];

fn check(dialect: Dialect, rows: &[Row]) {
    for (text, reads) in rows {
        assert_eq!(
            !changes_state(text, dialect),
            *reads,
            "{dialect:?}: {text:?} should {}",
            if *reads { "only read" } else { "write" }
        );
    }
}

#[test]
fn each_sql_engine_reads_and_writes_the_same_statements() {
    let engines = [
        Dialect::Postgres,
        Dialect::MySql,
        Dialect::Sqlite,
        Dialect::DuckDb,
        Dialect::Databricks,
        Dialect::ClickHouse,
    ];
    for dialect in engines {
        check(dialect, SQL);
    }
    check(Dialect::Postgres, POSTGRES);
    check(Dialect::MySql, MYSQL);
}

#[test]
fn each_command_engine_reads_only_its_known_reads() {
    sqln_lang::install();
    check(Dialect::Redis, REDIS);
    check(Dialect::Kafka, KAFKA);
    check(Dialect::Mongodb, MONGODB);
    check(Dialect::Elasticsearch, ELASTICSEARCH);
    check(Dialect::Cassandra, CASSANDRA);
}

#[test]
fn a_session_setup_sets_only_the_session() {
    for (sql, dialect) in [
        ("SET search_path = app", Dialect::Postgres),
        ("RESET search_path", Dialect::Postgres),
        ("set time zone 'UTC';", Dialect::Postgres),
        ("SET SESSION sql_mode = 'ANSI'", Dialect::MySql),
        ("USE app", Dialect::MySql),
        ("SET schema = 'main'", Dialect::DuckDb),
    ] {
        assert!(is_session_setup(sql, dialect), "{sql}");
    }
    for (sql, dialect) in [
        ("SET GLOBAL max_connections = 10", Dialect::MySql),
        ("SET @@global.sql_mode = ''", Dialect::MySql),
        ("SET PERSIST sql_mode = ''", Dialect::MySql),
        ("SET PASSWORD = 'x'", Dialect::MySql),
        ("SET a = 1; DROP TABLE t", Dialect::Postgres),
        ("DELETE FROM t", Dialect::Postgres),
        ("-- only a comment", Dialect::Postgres),
    ] {
        assert!(!is_session_setup(sql, dialect), "{sql}");
    }
}

#[test]
fn a_statement_that_keeps_session_state_is_known() {
    for (sql, dialect) in [
        ("SET search_path = app", Dialect::Postgres),
        ("USE app", Dialect::MySql),
        ("CREATE TEMP TABLE t(a int)", Dialect::Postgres),
        ("create temporary table t (a int)", Dialect::MySql),
    ] {
        assert!(keeps_session_state(sql, dialect), "{sql}");
    }
    for (sql, dialect) in [
        ("SET LOCAL search_path = app", Dialect::Postgres),
        ("SET GLOBAL sql_mode = ''", Dialect::MySql),
        ("RESET search_path", Dialect::Postgres),
        ("CREATE TABLE t(a int)", Dialect::Postgres),
        ("SELECT 1", Dialect::Postgres),
    ] {
        assert!(!keeps_session_state(sql, dialect), "{sql}");
    }
}
