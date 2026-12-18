// These tests keep the rules that `spikes/tests/splitter.rs` approved.

use sqln_sql::sql::{
    CopyDirection, Dialect, TokenKind, changes_state, copy_stdio, counts_rows, is_plain_read,
    production_row_limit, quote_literal, removes_prepared_statements, split, split_tokens,
    statement_at, tokenize, with_row_limit,
};

fn texts(sql: &str, dialect: Dialect) -> Vec<&str> {
    split(sql, dialect)
        .into_iter()
        .map(|statement| statement.text(sql))
        .collect()
}

#[test]
fn semicolons_in_strings_and_comments_do_not_split() {
    let sql = "SELECT 'a;b'; -- x;y\nSELECT /* c;d */ 2;";
    for dialect in [Dialect::Postgres, Dialect::MySql, Dialect::Sqlite] {
        assert_eq!(
            texts(sql, dialect),
            ["SELECT 'a;b'", "SELECT /* c;d */ 2"],
            "{dialect:?}"
        );
    }
}

#[test]
fn doubled_quotes_stay_in_the_string() {
    assert_eq!(
        texts("SELECT 'it''s;'; SELECT 2", Dialect::Sqlite),
        ["SELECT 'it''s;'", "SELECT 2"]
    );
}

#[test]
fn several_statements_on_one_line_and_one_statement_on_several_lines() {
    assert_eq!(
        texts("SELECT 1; SELECT 2;\nSELECT\n  3\n;", Dialect::Postgres),
        ["SELECT 1", "SELECT 2", "SELECT\n  3"]
    );
}

#[test]
fn postgres_dollar_quotes_keep_function_bodies() {
    let sql = "CREATE FUNCTION f() RETURNS int AS $body$ BEGIN; RETURN 1; END; $body$ LANGUAGE plpgsql; SELECT 1;";
    let found = texts(sql, Dialect::Postgres);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].ends_with("LANGUAGE plpgsql"));
}

#[test]
fn postgres_dollar_inside_a_name_opens_no_quote() {
    let sql = "SELECT 1 AS a$$b$; DROP TABLE users; SELECT $b$x$b$";
    let found = texts(sql, Dialect::Postgres);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(changes_state(sql, Dialect::Postgres));
    assert_eq!(
        texts("SELECT $$a;b$$; SELECT 2", Dialect::Postgres).len(),
        2
    );
}

#[test]
fn postgres_positional_parameter_is_not_a_dollar_quote() {
    assert_eq!(
        texts("SELECT $1; SELECT $2;", Dialect::Postgres),
        ["SELECT $1", "SELECT $2"]
    );
}

#[test]
fn postgres_block_comments_nest() {
    assert_eq!(
        texts("/* a /* b; */ c; */ SELECT 1;", Dialect::Postgres),
        ["SELECT 1"]
    );
}

#[test]
fn postgres_escape_string_uses_backslash() {
    assert_eq!(
        texts(r"SELECT E'a\';b'; SELECT 2;", Dialect::Postgres),
        [r"SELECT E'a\';b'", "SELECT 2"]
    );
    assert_eq!(
        texts(r"SELECT 'a\'; SELECT 2;", Dialect::Postgres),
        [r"SELECT 'a\'", "SELECT 2"]
    );
}

#[test]
fn duckdb_reads_strings_and_comments_as_postgres_does() {
    assert_eq!(
        texts("SELECT $$a;b$$; SELECT 2;", Dialect::DuckDb),
        ["SELECT $$a;b$$", "SELECT 2"]
    );
    // A quote that opens right after the end of another one is still a quote.
    assert_eq!(
        texts("SELECT $$a$$$$x;y$$; SELECT 2;", Dialect::DuckDb),
        ["SELECT $$a$$$$x;y$$", "SELECT 2"]
    );
    assert_eq!(
        texts("/* a /* b */ SELECT 1; */ SELECT 2;", Dialect::DuckDb),
        ["SELECT 2"]
    );
    assert_eq!(
        texts(r"SELECT E'a\';b'; SELECT 2;", Dialect::DuckDb),
        [r"SELECT E'a\';b'", "SELECT 2"]
    );
}

#[test]
fn postgres_begin_atomic_is_one_statement() {
    let sql = "CREATE FUNCTION f() RETURNS int LANGUAGE sql BEGIN ATOMIC SELECT 1; SELECT 2; END; SELECT 3;";
    assert_eq!(texts(sql, Dialect::Postgres).len(), 2);
}

#[test]
fn mysql_backslash_and_hash_comment() {
    assert_eq!(
        texts(r"SELECT 'a\';b'; # c;d", Dialect::MySql),
        [r"SELECT 'a\';b'"]
    );
}

#[test]
fn mysql_double_dash_needs_a_space() {
    assert_eq!(
        texts("SELECT 5--1; SELECT 2;", Dialect::MySql),
        ["SELECT 5--1", "SELECT 2"]
    );
}

#[test]
fn mysql_delimiter_changes_the_separator() {
    let sql = "DELIMITER $$\nCREATE PROCEDURE p() BEGIN SELECT 1; SELECT 2; END$$\nDELIMITER ;\nSELECT 3;";
    let found = texts(sql, Dialect::MySql);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].ends_with("END"));
    assert_eq!(found[1], "SELECT 3");
}

#[test]
fn mysql_word_delimiter_keeps_a_whole_word() {
    let sql = "DELIMITER go\nSELECT * FROM goods\ngo\nSELECT 2\ngo";
    assert_eq!(
        texts(sql, Dialect::MySql),
        ["SELECT * FROM goods", "SELECT 2"],
        "a delimiter must not cut an identifier that starts with it"
    );
}

#[test]
fn mysql_word_delimiter_matches_at_the_end_of_the_text() {
    assert_eq!(
        texts("DELIMITER go\nSELECT 1 go", Dialect::MySql),
        ["SELECT 1"]
    );
}

#[test]
fn a_non_ascii_letter_keeps_a_compound_word_whole() {
    // `ATOMIC\u{e9}` is one identifier, so `BEGIN` opens no body and the first
    // semicolon ends the statement.
    let sql = "CREATE FUNCTION f() BEGIN ATOMIC\u{e9} SELECT 1; END; SELECT 2;";
    assert_eq!(
        texts(sql, Dialect::Postgres),
        [
            "CREATE FUNCTION f() BEGIN ATOMIC\u{e9} SELECT 1",
            "END",
            "SELECT 2"
        ]
    );
}

#[test]
fn mysql_compound_body_without_delimiter() {
    let sql = "CREATE PROCEDURE p() BEGIN IF 1 THEN SELECT 1; END IF; WHILE 0 DO SELECT 2; END WHILE; END; SELECT 3;";
    let found = texts(sql, Dialect::MySql);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[1], "SELECT 3");
}

#[test]
fn sqlite_trigger_body_is_one_statement() {
    let sql = "CREATE TRIGGER t AFTER INSERT ON a BEGIN UPDATE a SET x = CASE WHEN x THEN 1 ELSE 2 END; DELETE FROM b; END; SELECT 1;";
    let found = texts(sql, Dialect::Sqlite);
    assert_eq!(found.len(), 2, "{found:?}");
}

#[test]
fn a_routine_word_as_a_name_does_not_join_the_next_statements() {
    for dialect in [Dialect::MySql, Dialect::Sqlite, Dialect::DuckDb] {
        let sql = "CREATE TABLE event (id INT, begin DATE); SELECT 1; DELETE FROM t;";
        assert_eq!(
            texts(sql, dialect),
            [
                "CREATE TABLE event (id INT, begin DATE)",
                "SELECT 1",
                "DELETE FROM t"
            ],
            "{dialect:?}"
        );
        let sql = "CREATE VIEW trigger AS SELECT begin FROM t; DELETE FROM t;";
        assert_eq!(texts(sql, dialect).len(), 2, "{dialect:?}");
    }
    // A parameter named `begin` stays inside the parentheses of the routine.
    let sql = "CREATE PROCEDURE p(begin INT) BEGIN SELECT 1; END; SELECT 2;";
    assert_eq!(
        texts(sql, Dialect::MySql),
        [
            "CREATE PROCEDURE p(begin INT) BEGIN SELECT 1; END",
            "SELECT 2"
        ]
    );
}

#[test]
fn end_and_begin_as_names_inside_a_routine_body_keep_the_body_whole() {
    let sql = "CREATE TRIGGER t AFTER UPDATE ON stays BEGIN UPDATE stays SET end = NEW.start; INSERT INTO audit VALUES (1); END; SELECT 2;";
    assert_eq!(
        texts(sql, Dialect::Sqlite).len(),
        2,
        "{:?}",
        texts(sql, Dialect::Sqlite)
    );
    let sql = "CREATE TRIGGER t AFTER UPDATE ON a BEGIN UPDATE a SET x = NEW.end; UPDATE a SET begin = 1; DELETE FROM b; END; SELECT 2;";
    assert_eq!(
        texts(sql, Dialect::Sqlite).len(),
        2,
        "{:?}",
        texts(sql, Dialect::Sqlite)
    );
    let sql = "CREATE PROCEDURE p() BEGIN SELECT start, end FROM t; SELECT CASE WHEN a THEN 1 END, b FROM t; lbl: BEGIN END lbl; CASE v WHEN 1 THEN SELECT 1; END CASE; REPEAT SET x = x + 1; UNTIL x > 5 END REPEAT; END; SELECT 3;";
    let found = texts(sql, Dialect::MySql);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[1], "SELECT 3");
    for sql in [
        "CREATE PROCEDURE p() BEGIN SELECT begin FROM t; END; DELETE FROM accounts;",
        "CREATE PROCEDURE p() BEGIN CASE WHEN 1 THEN SELECT end FROM t; END CASE; END; DELETE FROM accounts;",
        "CREATE PROCEDURE p() BEGIN SELECT CASE WHEN end = 1 THEN begin ELSE 2 END FROM t; END; DELETE FROM accounts;",
        "CREATE PROCEDURE p() BEGIN IF 1 THEN BEGIN SELECT 1; END; ELSE BEGIN END; END IF; END; DELETE FROM accounts;",
        "CREATE PROCEDURE p() BEGIN DECLARE EXIT HANDLER FOR SQLEXCEPTION BEGIN ROLLBACK; END; SELECT 1; END; DELETE FROM accounts;",
        "CREATE PROCEDURE p(IN v INT) BEGIN CASE v WHEN 1 THEN SELECT 1; ELSE END CASE; END; DELETE FROM accounts;",
        "CREATE PROCEDURE p() BEGIN DECLARE begin INT DEFAULT 0; SET begin = 1; IF begin THEN SET @v = @begin + 1; END IF; END; DELETE FROM accounts;",
        "CREATE FUNCTION f(a INT) RETURNS INT BEGIN RETURN CASE WHEN a > 0 THEN 0 ELSE 1. END; END; DELETE FROM accounts;",
    ] {
        let found = texts(sql, Dialect::MySql);
        assert_eq!(found.len(), 2, "{sql}: {found:?}");
        assert_eq!(found[1], "DELETE FROM accounts", "{sql}");
    }
    let sql = "CREATE TRIGGER t AFTER INSERT ON a WHEN NEW.x > 1 BEGIN UPDATE a SET x = begin; END; SELECT 2;";
    assert_eq!(
        texts(sql, Dialect::Sqlite).len(),
        2,
        "{:?}",
        texts(sql, Dialect::Sqlite)
    );
}

#[test]
fn a_comment_between_two_words_of_a_routine_changes_nothing() {
    for sql in [
        "CREATE PROCEDURE p() BEGIN IF 1 THEN SELECT 1; END /* if */ IF; SELECT 2; END; SELECT 3;",
        "CREATE PROCEDURE p() BEGIN SET begin /* c */ = 1; SELECT 2; END; SELECT 3;",
        "CREATE PROCEDURE p() BEGIN CASE v WHEN 1 THEN SELECT 1; END -- case\n CASE; END; SELECT 3;",
    ] {
        let found = texts(sql, Dialect::MySql);
        assert_eq!(found.len(), 2, "{sql}: {found:?}");
        assert_eq!(found[1], "SELECT 3", "{sql}");
    }
    let sql = "CREATE FUNCTION f() RETURNS int LANGUAGE sql BEGIN /* c */ ATOMIC SELECT 1; SELECT 2; END; SELECT 3;";
    assert_eq!(texts(sql, Dialect::Postgres).len(), 2);
    // The tokens of an editor give the same statements.
    let tokens = tokenize(sql, Dialect::Postgres);
    assert_eq!(split_tokens(sql, Dialect::Postgres, &tokens).len(), 2);
}

#[test]
fn transaction_begin_is_not_a_compound_block() {
    for dialect in [Dialect::Postgres, Dialect::MySql, Dialect::Sqlite] {
        assert_eq!(
            texts("BEGIN; UPDATE a SET x = 1; COMMIT;", dialect),
            ["BEGIN", "UPDATE a SET x = 1", "COMMIT"],
            "{dialect:?}"
        );
    }
}

#[test]
fn sqlite_bracket_identifier_keeps_semicolon() {
    assert_eq!(
        texts("SELECT [a;b] FROM t; SELECT 2;", Dialect::Sqlite),
        ["SELECT [a;b] FROM t", "SELECT 2"]
    );
}

#[test]
fn postgres_array_brackets_do_not_quote() {
    assert_eq!(
        texts("SELECT a[1]; SELECT 2;", Dialect::Postgres),
        ["SELECT a[1]", "SELECT 2"]
    );
}

#[test]
fn incomplete_text_does_not_fail() {
    for sql in [
        "SELECT 'open",
        "SELECT /* open",
        "SELECT $$ open",
        "SELECT \"open",
        "",
    ] {
        for dialect in [Dialect::Postgres, Dialect::MySql, Dialect::Sqlite] {
            let found = split(sql, dialect);
            assert!(found.iter().all(|s| !s.terminated), "{sql:?} {dialect:?}");
        }
    }
}

#[test]
fn comment_only_text_has_no_statement() {
    assert!(split("-- only\n/* comment */\n", Dialect::Sqlite).is_empty());
    assert!(split(" ; ;; ", Dialect::Sqlite).is_empty());
}

#[test]
fn multibyte_text_keeps_byte_offsets() {
    let sql = "SELECT 'ação;'; SELECT '日本語';";
    let found = split(sql, Dialect::Postgres);
    assert_eq!(found.len(), 2);
    assert_eq!(&sql[found[1].start..found[1].end], "SELECT '日本語'");
}

#[test]
fn cursor_rules_follow_the_plan() {
    let sql = "SELECT 1;\n\n-- comment\nSELECT 2;";
    let inside = sql.find("SELECT 2").unwrap() + 3;
    assert_eq!(
        statement_at(sql, Dialect::Sqlite, inside)
            .unwrap()
            .text(sql),
        "SELECT 2"
    );

    let after_semicolon = sql.find(';').unwrap() + 1;
    assert_eq!(
        statement_at(sql, Dialect::Sqlite, after_semicolon)
            .unwrap()
            .text(sql),
        "SELECT 1"
    );

    let blank_line = after_semicolon + 1;
    assert!(statement_at(sql, Dialect::Sqlite, blank_line).is_none());

    let in_comment = sql.find("comment").unwrap();
    assert!(statement_at(sql, Dialect::Sqlite, in_comment).is_none());
}

#[test]
fn tokens_show_the_kind_and_the_closing_mark() {
    let kinds = |sql: &str, dialect| {
        tokenize(sql, dialect)
            .into_iter()
            .map(|t| (t.kind, t.closed))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        kinds("\"a\" 'b", Dialect::Postgres),
        [
            (TokenKind::QuotedIdentifier, true),
            (TokenKind::String, false)
        ]
    );
    assert_eq!(
        kinds("\"a\" `b`", Dialect::MySql),
        [
            (TokenKind::String, true),
            (TokenKind::QuotedIdentifier, true)
        ]
    );
    assert_eq!(
        kinds("[a 12 -- x", Dialect::Sqlite),
        [(TokenKind::QuotedIdentifier, false)]
    );
    assert_eq!(
        kinds("a 12 -- x", Dialect::Sqlite),
        [
            (TokenKind::Word, true),
            (TokenKind::Number, true),
            (TokenKind::Comment, false)
        ]
    );
}

#[test]
fn every_token_starts_and_ends_on_a_character_boundary() {
    let sql = "SELECT 'ação', \"日本\", açúcar /* ç */ -- é\n, 'x\\é";
    for dialect in [Dialect::Postgres, Dialect::MySql, Dialect::Sqlite] {
        for token in tokenize(sql, dialect) {
            assert!(
                sql.get(token.start()..token.end()).is_some(),
                "{token:?} {dialect:?}"
            );
        }
    }
}

#[test]
fn reused_tokens_split_like_a_new_read() {
    let samples = [
        "SELECT 1; SELECT 2",
        "BEGIN; UPDATE a SET x = 1; COMMIT;",
        "CREATE TRIGGER t AFTER INSERT ON a BEGIN UPDATE a SET x = CASE WHEN x THEN 1 ELSE 2 END; DELETE FROM b; END; SELECT 1;",
        "CREATE FUNCTION f() RETURNS int LANGUAGE sql BEGIN ATOMIC SELECT 1; SELECT 2; END; SELECT 3;",
        "CREATE PROCEDURE p() BEGIN IF 1 THEN SELECT 1; END IF; WHILE 0 DO SELECT 2; END WHILE; END; SELECT 3;",
        "DELIMITER $$\nCREATE PROCEDURE p() BEGIN SELECT 1; END$$\nDELIMITER ;\nSELECT 3;",
        "SELECT 'ação;' /* ; */ ; -- x;\nSELECT $$a;b$$;",
        "SELECT 'open",
        " ; ;; ",
        "",
    ];
    for sql in samples {
        for dialect in [Dialect::Postgres, Dialect::MySql, Dialect::Sqlite] {
            let tokens = tokenize(sql, dialect);
            assert_eq!(
                split_tokens(sql, dialect, &tokens),
                split(sql, dialect),
                "{sql:?} {dialect:?}"
            );
        }
    }
}

#[test]
fn large_script_splits_quickly() {
    let sql = "INSERT INTO t VALUES (1, 'text;value');\n".repeat(50_000);
    let started = std::time::Instant::now();
    let found = split(&sql, Dialect::Postgres);
    let elapsed = started.elapsed();
    println!("split {} bytes in {elapsed:?}", sql.len());
    assert_eq!(found.len(), 50_000);
    assert!(elapsed.as_millis() < 500, "{elapsed:?}");
}

#[test]
fn plain_reads_can_end_with_a_cancellation() {
    for sql in [
        "SELECT * FROM t",
        "select a, count(*) from t group by a",
        "SELECT lower(a), coalesce(b, 'x') FROM t WHERE a IN (1, 2)",
        "SELECT generate_series(1, 100)",
        "WITH c AS (SELECT 1) SELECT * FROM c",
        "VALUES (1), (2)",
        "TABLE t",
        "SHOW TABLES",
        "DESCRIBE t",
        "EXPLAIN SELECT * FROM t",
        "SELECT * FROM a JOIN (SELECT 1) b ON (a.x = b.y)",
        "-- comment\nSELECT 1",
        "SELECT 'INSERT INTO t' FROM t",
        "SELECT \"update\" FROM t",
    ] {
        assert!(is_plain_read(sql, Dialect::Postgres), "{sql}");
    }
}

#[test]
fn a_statement_with_a_possible_effect_consumes_its_rows() {
    for sql in [
        "INSERT INTO t VALUES (1) RETURNING id",
        "UPDATE t SET a = 1 RETURNING a",
        "DELETE FROM t RETURNING a",
        "WITH d AS (DELETE FROM t RETURNING a) SELECT * FROM d",
        "SELECT * INTO copy_of_t FROM t",
        "SELECT * FROM t FOR UPDATE",
        "EXPLAIN ANALYZE DELETE FROM t",
        "EXPLAIN ANALYZE SELECT 1",
        "SELECT write_row(id) FROM t",
        "SELECT public.count(id) FROM t",
        "SELECT \"count\"(id) FROM t",
        "SELECT nextval('s')",
        "CALL p()",
        "SELECT * FROM t WHERE id = 1 FOR SHARE",
        "SELECT * FROM t FOR KEY SHARE",
        "SELECT * FROM t for no key update",
        "SELECT * FROM t LOCK IN SHARE MODE",
        "(SELECT 1)",
        "",
        "-- only a comment",
    ] {
        assert!(!is_plain_read(sql, Dialect::Postgres), "{sql}");
    }
}

#[test]
fn a_plain_read_without_its_own_limit_receives_the_limit_on_a_new_line() {
    for dialect in [Dialect::Postgres, Dialect::MySql, Dialect::Sqlite] {
        for sql in [
            "SELECT * FROM t",
            "select a, count(*) from t group by a order by a",
            "WITH c AS (SELECT 1 LIMIT 1) SELECT * FROM c",
            "SELECT 1 UNION ALL SELECT 2",
            "VALUES (1), (2)",
            "TABLE t",
            "SELECT * FROM (SELECT * FROM t LIMIT 5) s",
            "SELECT * FROM t WHERE a IN (SELECT b FROM u OFFSET 1)",
            "-- comment\nSELECT 1",
            "SELECT 'LIMIT 1' AS \"limit\" FROM t",
        ] {
            let expected = format!("{sql}\nLIMIT 1001");
            assert_eq!(
                with_row_limit(sql, dialect, 1001).as_deref(),
                Some(expected.as_str()),
                "{sql} ({dialect:?})"
            );
        }
    }
}

#[test]
fn a_line_comment_at_the_end_stays_before_the_added_limit() {
    let sql = "SELECT * FROM t -- note  ";
    assert_eq!(
        with_row_limit(sql, Dialect::Postgres, 3).as_deref(),
        Some("SELECT * FROM t -- note\nLIMIT 3")
    );
}

#[test]
fn a_statement_with_its_own_limit_or_a_possible_effect_keeps_its_text() {
    for sql in [
        "SELECT * FROM t LIMIT 100000",
        "select * from t limit 5 offset 10",
        "SELECT * FROM t OFFSET 10",
        "SELECT * FROM t FETCH FIRST 5 ROWS ONLY",
        "SELECT * FROM t FOR SHARE",
        "SELECT * FROM t FOR UPDATE",
        "SELECT * FROM t LOCK IN SHARE MODE",
        "SELECT * INTO copy_of_t FROM t",
        "SHOW TABLES",
        "DESCRIBE t",
        "EXPLAIN SELECT * FROM t",
        "SELECT write_row(id) FROM t",
        "SELECT nextval('s')",
        "INSERT INTO t SELECT * FROM u",
        "(SELECT 1)",
        "",
        "-- only a comment",
    ] {
        assert_eq!(with_row_limit(sql, Dialect::Postgres, 1001), None, "{sql}");
    }
}

#[test]
fn a_clickhouse_read_with_settings_or_format_keeps_its_text() {
    for sql in [
        "SELECT name FROM system.tables SETTINGS max_threads = 1",
        "SELECT name FROM system.tables FORMAT JSONEachRow",
    ] {
        assert_eq!(
            with_row_limit(sql, Dialect::ClickHouse, 1001),
            None,
            "{sql}"
        );
    }
}

#[test]
fn a_mysql_executable_comment_is_not_a_plain_read() {
    for sql in [
        "SELECT 1 /*! INTO OUTFILE '/tmp/out.txt' */",
        "SELECT 1 /*M!100000 INTO OUTFILE '/tmp/out.txt' */",
    ] {
        assert!(!is_plain_read(sql, Dialect::MySql), "{sql}");
        assert!(changes_state(sql, Dialect::MySql), "{sql}");
    }
}

#[test]
fn settings_and_format_block_the_limit_only_in_clickhouse() {
    assert!(with_row_limit("SELECT * FROM system.settings", Dialect::ClickHouse, 5).is_some());
    assert!(with_row_limit("SELECT format('%s', name) FROM users", Dialect::Postgres, 5).is_some());
    // Only MySQL runs the text of an executable comment.
    assert!(is_plain_read("SELECT 1 /*! note */", Dialect::Postgres));
}

#[test]
fn a_redis_command_never_receives_a_limit() {
    assert_eq!(with_row_limit("SCAN 0", Dialect::Redis, 1001), None);
}

#[test]
fn row_counts_belong_to_changes() {
    for sql in [
        "INSERT INTO t VALUES (1)",
        "update t set a = 1",
        "/* c */ DELETE FROM t",
        "WITH c AS (SELECT 1) UPDATE t SET a = 1",
    ] {
        assert!(counts_rows(sql, Dialect::Postgres), "{sql}");
    }
    for sql in [
        "CREATE TABLE t (a int)",
        "DROP TABLE t",
        "BEGIN",
        "CALL p()",
        "",
    ] {
        assert!(!counts_rows(sql, Dialect::Postgres), "{sql}");
    }
}

#[test]
fn copy_with_a_client_stream_is_found() {
    let found = |sql: &str| copy_stdio(sql, Dialect::Postgres);
    for sql in ["COPY t FROM STDIN", "copy t (a) from stdin with csv"] {
        assert_eq!(
            found(sql).map(|copy| copy.direction),
            Some(CopyDirection::In),
            "{sql}"
        );
    }
    for sql in ["COPY t TO STDOUT", "COPY (SELECT 1) TO stdout"] {
        assert_eq!(
            found(sql).map(|copy| copy.direction),
            Some(CopyDirection::Out),
            "{sql}"
        );
    }
    for sql in [
        "COPY t FROM '/tmp/stdin'",
        "COPY t TO '/tmp/file'",
        "SELECT stdin FROM t",
        "",
    ] {
        assert_eq!(found(sql), None, "{sql}");
    }
    // Only `FROM STDIN` and `TO STDOUT` name the channel, outside the other lists.
    for sql in [
        "COPY stdin TO '/tmp/out'",
        "COPY t (stdout) FROM '/tmp/in'",
        "COPY (SELECT * FROM stdout) TO '/tmp/x'",
        "COPY t TO PROGRAM 'cat > stdout'",
    ] {
        assert_eq!(found(sql), None, "{sql}");
    }
    for sql in [
        "COPY t (stdout, to) FROM STDIN",
        "COPY t (stdin) TO STDOUT",
        "COPY (SELECT stdin FROM t) TO STDOUT",
    ] {
        assert!(found(sql).is_some(), "{sql}");
    }
}

#[test]
fn a_copy_that_reads_a_table_is_found() {
    let table = |sql: &str| copy_stdio(sql, Dialect::Postgres).map(|copy| copy.table);
    assert_eq!(table("COPY t TO STDOUT"), Some(true));
    assert_eq!(table("COPY s.t (a, b) FROM STDIN"), Some(true));
    // A query can change data, such as `DELETE ... RETURNING`.
    assert_eq!(
        table("COPY (DELETE FROM t RETURNING *) TO STDOUT"),
        Some(false)
    );
}

#[test]
fn the_binary_format_of_a_copy_is_read_after_the_channel() {
    let binary = |sql: &str| copy_stdio(sql, Dialect::Postgres).map(|copy| copy.binary);
    assert_eq!(binary("COPY t TO STDOUT (FORMAT binary)"), Some(true));
    assert_eq!(binary("COPY t TO STDOUT BINARY"), Some(true));
    assert_eq!(binary("COPY t (binary) TO STDOUT"), Some(false));
    assert_eq!(binary("COPY t TO STDOUT (FORMAT csv)"), Some(false));
    // The options hold lists of columns, and a column of a list is not the format.
    assert_eq!(
        binary("COPY t TO STDOUT (FORMAT csv, FORCE_QUOTE (binary))"),
        Some(false)
    );
}

#[test]
fn the_removal_of_prepared_statements_is_found() {
    for sql in [
        "DEALLOCATE ALL",
        "deallocate prepare all",
        "DEALLOCATE s7",
        "/* x */ DISCARD ALL",
        "discard all",
    ] {
        assert!(removes_prepared_statements(sql, Dialect::Postgres), "{sql}");
    }
    for sql in [
        "DISCARD PLANS",
        "DISCARD TEMP",
        "SELECT 'DEALLOCATE ALL'",
        "-- DISCARD ALL\nSELECT 1",
        "",
    ] {
        assert!(
            !removes_prepared_statements(sql, Dialect::Postgres),
            "{sql}"
        );
    }
}

#[test]
fn mysql_without_backslash_escapes_reads_a_backslash_as_a_plain_character() {
    let sql = "SELECT 'a\\'; SELECT \"b\\\"; SELECT 3";
    assert_eq!(texts(sql, Dialect::MySql).len(), 1);
    assert_eq!(
        texts(sql, Dialect::MySqlNoBackslash),
        ["SELECT 'a\\'", "SELECT \"b\\\"", "SELECT 3"]
    );
    assert_eq!(
        quote_literal("a\\b'c", Dialect::MySqlNoBackslash),
        "'a\\b''c'"
    );
    assert_eq!(quote_literal("a\\b", Dialect::MySql), "'a\\\\b'");
    assert_eq!(Dialect::MySqlNoBackslash.base(), Dialect::MySql);
    assert_eq!(Dialect::MySqlNoBackslash.name(), "mysql");
}

#[test]
fn mysql_with_ansi_quotes_reads_double_quotes_as_a_name() {
    // Regression: `"…"` was a string with backslash escapes, so the DELETE hid inside it.
    let sql = "SELECT 1 AS \"\\\"; DELETE FROM t WHERE 1=1; -- \"";
    assert_eq!(texts(sql, Dialect::MySql).len(), 1);
    for dialect in [Dialect::MySqlAnsiQuotes, Dialect::MySqlAnsiNoBackslash] {
        let parts = texts(sql, dialect);
        assert_eq!(
            parts[..2],
            ["SELECT 1 AS \"\\\"", "DELETE FROM t WHERE 1=1"]
        );
        assert!(changes_state(parts[1], dialect));
        assert_eq!(dialect.base(), Dialect::MySql);
    }
    // A string in single quotes keeps the backslash rule of the mode.
    assert_eq!(
        texts("SELECT 'a\\'; SELECT 2", Dialect::MySqlAnsiQuotes).len(),
        1
    );
    assert_eq!(
        texts("SELECT 'a\\'; SELECT 2", Dialect::MySqlAnsiNoBackslash).len(),
        2
    );
    assert_eq!(
        Dialect::mysql_with_modes(true, true),
        Dialect::MySqlAnsiNoBackslash
    );
    assert_eq!(Dialect::mysql_with_modes(false, false), Dialect::MySql);
}

#[test]
fn a_session_word_first_does_not_hide_a_later_write() {
    for dialect in [Dialect::DuckDb, Dialect::Sqlite, Dialect::Databricks] {
        assert!(changes_state("BEGIN; DROP TABLE t", dialect));
        assert!(changes_state("USE x; DELETE FROM t", dialect));
        assert!(!changes_state("BEGIN; SELECT 1; COMMIT", dialect));
        assert!(!changes_state("USE x", dialect));
    }
}

#[test]
fn a_savepoint_keeps_the_transaction_and_an_end_closes_it() {
    use sqln_sql::sql::{TransactionControl, transaction_control};
    for sql in ["BEGIN", "start transaction", "/* c */ BEGIN TRANSACTION"] {
        assert_eq!(
            transaction_control(sql, Dialect::DuckDb),
            Some(TransactionControl::Begin),
            "{sql}"
        );
    }
    for sql in ["COMMIT", "end", "ROLLBACK", "ROLLBACK WORK", "ABORT"] {
        assert_eq!(
            transaction_control(sql, Dialect::Postgres),
            Some(TransactionControl::End),
            "{sql}"
        );
    }
    for sql in [
        "SAVEPOINT a",
        "RELEASE SAVEPOINT a",
        "ROLLBACK TO a",
        "rollback transaction to savepoint a",
        "SELECT 1",
    ] {
        assert_eq!(transaction_control(sql, Dialect::Postgres), None, "{sql}");
    }
    assert!(!sqln_sql::sql::changes_state(
        "RELEASE a",
        Dialect::Postgres
    ));
}

#[test]
fn production_row_limit_applies_only_to_writes_without_transaction_control() {
    let statements = |sql: &str| vec![sql.to_owned()];
    let limit = |sql: &str| {
        production_row_limit(
            &statements(sql),
            Dialect::Postgres,
            100,
            true,
            true,
            false,
            false,
        )
    };
    for sql in [
        "INSERT INTO t VALUES (1)",
        "UPDATE t SET a = 1",
        "DELETE FROM t",
        "REPLACE INTO t VALUES (1)",
        "WITH x AS (SELECT 1) UPDATE t SET a = 1",
    ] {
        assert_eq!(limit(sql), Some(100), "{sql}");
    }
    for sql in ["SELECT 1", "CREATE TABLE t (a int)", "COPY t FROM STDIN"] {
        assert_eq!(limit(sql), None, "{sql}");
    }
    assert_eq!(
        production_row_limit(
            &statements("UPDATE t SET a = 1"),
            Dialect::Postgres,
            100,
            false,
            true,
            false,
            false,
        ),
        None
    );
    assert_eq!(
        production_row_limit(
            &statements("UPDATE t SET a = 1"),
            Dialect::Postgres,
            100,
            true,
            false,
            false,
            false,
        ),
        None
    );
    assert_eq!(
        production_row_limit(
            &statements("UPDATE t SET a = 1"),
            Dialect::Postgres,
            100,
            true,
            true,
            true,
            false,
        ),
        None
    );
    assert_eq!(
        production_row_limit(
            &statements("UPDATE t SET a = 1"),
            Dialect::Postgres,
            100,
            true,
            true,
            false,
            true,
        ),
        None
    );
    let script = vec![
        "BEGIN".to_owned(),
        "UPDATE t SET a = 1".to_owned(),
        "COMMIT".to_owned(),
    ];
    assert_eq!(
        production_row_limit(&script, Dialect::Postgres, 100, true, true, false, false),
        None
    );
}

#[test]
fn a_write_with_ddl_gets_no_row_limit_on_mysql() {
    use sqln_sql::sql::commits_implicitly;
    let script = |sql: &[&str]| {
        sql.iter()
            .map(|item| (*item).to_owned())
            .collect::<Vec<_>>()
    };
    let write = "UPDATE t SET a = 1";
    let limit = |sql: &[&str], dialect| {
        production_row_limit(&script(sql), dialect, 100, true, true, false, false)
    };
    // MySQL ends the open transaction at the DDL. The rows before it cannot roll back.
    let mixed = [write, "CREATE TABLE u (a int)"];
    assert_eq!(limit(&mixed, Dialect::MySql), None);
    assert_eq!(limit(&mixed, Dialect::Postgres), Some(100));
    // `SET autocommit = 1` ends the transaction too.
    assert_eq!(limit(&[write, "SET autocommit = 1"], Dialect::MySql), None);
    // A read or a session variable does not end the transaction.
    assert_eq!(
        limit(&[write, "SELECT 1", "SET @x = 1"], Dialect::MySql),
        Some(100)
    );

    for sql in [
        "CREATE TABLE u (a int)",
        "ALTER TABLE t ADD c int",
        "DROP TABLE u",
        "TRUNCATE TABLE t",
        "SET autocommit = 1",
        "SET @@SESSION.autocommit = 1",
    ] {
        assert!(commits_implicitly(sql, Dialect::MySql), "{sql}");
        assert!(commits_implicitly(sql, Dialect::MySqlAnsiQuotes), "{sql}");
        assert!(!commits_implicitly(sql, Dialect::Postgres), "{sql}");
    }
    for sql in [
        "SELECT 1",
        "SET @x = 1",
        "SET names utf8",
        "INSERT INTO t VALUES (1)",
    ] {
        assert!(!commits_implicitly(sql, Dialect::MySql), "{sql}");
    }
}

#[test]
fn a_fingerprint_ignores_values_comments_case_and_spacing() {
    use sqln_sql::sql::fingerprint;
    let one = fingerprint(
        "SELECT * FROM Fruits WHERE id = 7 AND name = 'pear' -- first\n",
        Dialect::Postgres,
    );
    let two = fingerprint(
        "select *   from fruits /* second */ where ID = 42 and name = 'apple'",
        Dialect::Postgres,
    );
    assert_eq!(one, two);
    assert_eq!(one.text, "select * from fruits where id = ? and name = ?");
    assert_eq!(one.hash.len(), 16);
    let other = fingerprint("SELECT * FROM fruits WHERE id > 7", Dialect::Postgres);
    assert_ne!(one.hash, other.hash);
}

#[test]
fn a_fingerprint_folds_a_list_of_values_and_keeps_a_quoted_name() {
    use sqln_sql::sql::fingerprint;
    let short = fingerprint("SELECT 1 FROM \"Fruit\" WHERE id IN (1)", Dialect::Postgres);
    let long = fingerprint(
        "SELECT 1 FROM \"Fruit\" WHERE id IN (1, 2, 3, 4)",
        Dialect::Postgres,
    );
    assert_eq!(short, long);
    assert!(short.text.contains("\"Fruit\""), "{}", short.text);
    let lower = fingerprint("SELECT 1 FROM \"fruit\" WHERE id IN (1)", Dialect::Postgres);
    assert_ne!(short.hash, lower.hash);
}
