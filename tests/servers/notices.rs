//! Notices and warnings.

use super::*;

#[test]
fn a_notice_of_postgres_arrives_with_its_detail_and_its_hint() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let mut h = Harness::open(&server, Settings::default());
    let run = h
        .run_ok(&["DO $$ BEGIN RAISE NOTICE 'hello' USING DETAIL = 'more', HINT = 'look'; END $$"]);
    assert_eq!(run.notices, ["NOTICE: hello\nmore\nlook"]);
}

#[test]
fn a_notice_before_an_error_of_postgres_stays() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let mut h = Harness::open(&server, Settings::default());
    let run = h.run(&["DO $$ BEGIN RAISE NOTICE 'before'; RAISE EXCEPTION 'boom'; END $$"]);
    assert_eq!(run.end, Some(ExecutionEnd::Failed));
    assert_eq!(run.notices, ["NOTICE: before"]);
}

#[test]
fn a_loop_of_notices_stops_at_the_limit_and_counts_the_rest() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let mut h = Harness::open(&server, Settings::default());
    let run =
        h.run_ok(&["DO $$ BEGIN FOR i IN 1..250 LOOP RAISE NOTICE 'n%', i; END LOOP; END $$"]);
    assert_eq!(run.notices.len(), 101);
    assert_eq!(run.notices[99], "NOTICE: n100");
    assert_eq!(run.notices[100], "150 more notices.");
}

#[test]
fn a_statement_on_a_missing_table_reports_a_notice_on_each_server() {
    for server in servers() {
        let mut h = Harness::open(&server, Settings::default());
        let run = h.run_ok(&["DROP TABLE IF EXISTS t_never_created"]);
        assert_eq!(run.notices.len(), 1, "{:?}: {run:?}", server.kind);
        assert!(
            run.notices[0].contains("t_never_created"),
            "{:?}: {run:?}",
            server.kind
        );
    }
}

#[test]
fn a_new_run_has_no_old_notice() {
    for server in servers() {
        let mut h = Harness::open(&server, Settings::default());
        h.run_ok(&["DROP TABLE IF EXISTS t_never_created"]);
        let run = h.run_ok(&["SELECT 1"]);
        assert_eq!(run.notices, Vec::<String>::new(), "{:?}", server.kind);
    }
}

#[test]
fn a_value_cut_by_mysql_reports_the_warning_of_the_server() {
    let Some(server) = only(Kind::MySql) else {
        return;
    };
    let mut h = Harness::open(&server, sessions(1));
    h.run_ok(&[
        "DROP TABLE IF EXISTS t_notice",
        "CREATE TABLE t_notice (a VARCHAR(2))",
    ]);
    let run = h.run_ok(&[
        "SET SESSION sql_mode = ''",
        "INSERT INTO t_notice VALUES ('abc')",
    ]);
    assert_eq!(
        run.notices,
        ["Warning: Data truncated for column 'a' at row 1 (1265)"]
    );
}

#[test]
fn a_read_with_a_warning_keeps_its_rows_in_mysql() {
    let Some(server) = only(Kind::MySql) else {
        return;
    };
    let mut h = Harness::open(&server, Settings::default());
    let run = h.run_ok(&["SELECT CAST('abc' AS SIGNED)"]);
    assert_eq!(run.text(0, 0), "0");
    assert_eq!(run.notices.len(), 1, "{run:?}");
    assert!(run.notices[0].contains("1292"), "{run:?}");
}

#[test]
fn show_warnings_of_the_user_still_works_and_adds_no_copy_in_mysql() {
    let Some(server) = only(Kind::MySql) else {
        return;
    };
    let mut h = Harness::open(&server, sessions(1));
    let run = h.run_ok(&["SELECT CAST('abc' AS SIGNED)", "SHOW WARNINGS"]);
    assert_eq!(run.rows.len(), 2, "{run:?}");
    assert_eq!(run.notices.len(), 1, "{run:?}");
}
