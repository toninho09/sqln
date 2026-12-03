//! CQL of Cassandra and ScyllaDB: splitting, comments, the read rules, parameters, the
//! page text of a table tab, and the structure queries.

use sqln_core::catalog::RelationRef;
use sqln_sql::sql::cql::{Page, is_known_read, page_text, parse_page};
use sqln_sql::sql::literal::bytes_literal;
use sqln_sql::sql::parameters::{self, Kind, Parameter};
use sqln_sql::sql::{Dialect, TokenKind, changes_state, split, tokenize, with_row_limit};
use sqln_sql::structure::{Scope, Section, has_sessions, has_structure, structure_sql};

const CQL: Dialect = Dialect::Cassandra;

fn texts(sql: &str) -> Vec<&str> {
    split(sql, CQL)
        .iter()
        .map(|statement| statement.text(sql))
        .collect()
}

#[test]
fn a_batch_is_one_statement_with_its_inner_semicolons() {
    let sql = "USE shop;\n\
               BEGIN UNLOGGED BATCH\n\
                 INSERT INTO t (id) VALUES (1);\n\
                 DELETE FROM t WHERE id = 2;\n\
               APPLY BATCH;\n\
               SELECT * FROM t;";
    assert_eq!(
        texts(sql),
        [
            "USE shop",
            "BEGIN UNLOGGED BATCH\nINSERT INTO t (id) VALUES (1);\nDELETE FROM t WHERE id = 2;\nAPPLY BATCH",
            "SELECT * FROM t",
        ]
    );
}

#[test]
fn double_slashes_start_a_comment_and_dollars_quote_a_body() {
    let sql = "SELECT 1; // one; two\nCREATE FUNCTION f() RETURNS NULL ON NULL INPUT \
               RETURNS int LANGUAGE java AS $$ return 1; $$;";
    let statements = texts(sql);
    assert_eq!(statements.len(), 2, "{statements:?}");
    assert!(statements[1].ends_with("$$ return 1; $$"), "{statements:?}");
    let kinds: Vec<_> = tokenize("// note", CQL)
        .iter()
        .map(|token| token.kind)
        .collect();
    assert_eq!(kinds, [TokenKind::Comment]);
}

#[test]
fn only_the_known_reads_count_as_reads() {
    for sql in [
        "SELECT * FROM t",
        "select count(*) from t",
        "DESCRIBE TABLE t",
        "DESC KEYSPACES",
        "LIST ROLES",
        "-- note\nSELECT 1",
    ] {
        assert!(is_known_read(sql), "{sql}");
        assert!(!changes_state(sql, CQL), "{sql}");
    }
    for sql in [
        "INSERT INTO t (id) VALUES (1)",
        "UPDATE t SET a = 1 WHERE id = 1",
        "BEGIN BATCH INSERT INTO t (id) VALUES (1); APPLY BATCH",
        "TRUNCATE t",
        "CREATE TABLE t (id int PRIMARY KEY)",
    ] {
        assert!(!is_known_read(sql), "{sql}");
        assert!(changes_state(sql, CQL), "{sql}");
    }
    // `USE` controls the session, so a production connection does not ask.
    assert!(!is_known_read("USE shop"));
    assert!(!changes_state("USE shop", CQL));
}

#[test]
fn a_page_holds_its_offset_its_count_and_its_select() {
    let text = page_text("SELECT * FROM \"ks\".\"t\"\nWHERE a = 1", 200, 101);
    assert_eq!(
        parse_page(&text),
        Some(Page {
            offset: 200,
            count: 101,
            select: "SELECT * FROM \"ks\".\"t\"\nWHERE a = 1",
        })
    );
    assert!(is_known_read(&text));
    assert!(!changes_state(&text, CQL));
    assert_eq!(parse_page("SELECT 1"), None);
    assert_eq!(parse_page("SQLN.PAGE 1\nSELECT 1"), None);
    assert_eq!(parse_page("SQLN.PAGE 1 2 3\nSELECT 1"), None);
    // A page of a write is not a read.
    assert!(!is_known_read(&page_text("DELETE FROM t", 0, 10)));
}

#[test]
fn a_read_keeps_its_text_without_an_added_limit() {
    // `ALLOW FILTERING` comes after `LIMIT`, so SQLN never adds one.
    assert_eq!(
        with_row_limit("SELECT * FROM t WHERE a = 1 ALLOW FILTERING", CQL, 10),
        None
    );
}

#[test]
fn parameters_become_question_marks_in_their_order() {
    assert!(parameters::accepts(CQL));
    let values = [
        Parameter {
            name: "id".to_owned(),
            kind: Kind::Number,
            value: "7".to_owned(),
        },
        Parameter {
            name: "name".to_owned(),
            kind: Kind::Text,
            value: "x".to_owned(),
        },
    ];
    let bound = parameters::bind(
        "SELECT * FROM t WHERE id = :id AND name = :name AND other = :id",
        CQL,
        &values,
    )
    .unwrap();
    assert_eq!(
        bound.sql,
        "SELECT * FROM t WHERE id = ? AND name = ? AND other = ?"
    );
    let names: Vec<_> = bound
        .parameters
        .iter()
        .map(|value| value.name.as_str())
        .collect();
    assert_eq!(names, ["id", "name", "id"]);
}

#[test]
fn a_blob_literal_uses_the_hexadecimal_form_of_cql() {
    assert_eq!(bytes_literal(&[0, 255], CQL), "0x00FF");
}

#[test]
fn the_structure_reads_the_columns_and_the_indexes_of_system_schema() {
    let relation = RelationRef {
        schema: "shop".to_owned(),
        relation: "it's".to_owned(),
    };
    let columns = structure_sql(CQL, Scope::Relation, &relation, Section::Columns).unwrap();
    assert!(columns.contains("FROM system_schema.columns"), "{columns}");
    assert!(
        columns.contains("keyspace_name = 'shop' AND table_name = 'it''s'"),
        "{columns}"
    );
    let indexes = structure_sql(CQL, Scope::Relation, &relation, Section::Indexes).unwrap();
    assert!(indexes.contains("FROM system_schema.indexes"), "{indexes}");
    assert_eq!(
        structure_sql(CQL, Scope::Relation, &relation, Section::ForeignKeys),
        None
    );
    assert!(has_structure(CQL));
    assert!(!has_sessions(CQL));
    // Each structure query passes the read rule of a read-only connection.
    for scope in [Scope::Relation, Scope::Schema, Scope::Connection] {
        for section in Section::ALL {
            if let Some(sql) = structure_sql(CQL, scope, &relation, section) {
                assert!(is_known_read(&sql), "{sql}");
            }
        }
    }
}
