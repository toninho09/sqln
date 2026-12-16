//! Results, the row cap, and stop.

use super::*;

#[test]
fn changes_report_their_rows_and_ddl_reports_none() {
    for server in servers() {
        let mut h = Harness::open(&server, Settings::default());
        let run = h.run_ok(&[
            "DROP TABLE IF EXISTS t_changes",
            "CREATE TABLE t_changes (a int)",
            "INSERT INTO t_changes VALUES (1), (2), (3)",
            "UPDATE t_changes SET a = 9 WHERE a > 1",
            "DELETE FROM t_changes WHERE a = 100",
            "DROP TABLE t_changes",
        ]);
        assert_eq!(
            run.changed,
            [None, None, Some(3), Some(2), Some(0), None],
            "{:?}",
            server.kind
        );
    }
}

#[test]
fn an_empty_result_keeps_its_columns() {
    for server in servers() {
        let mut h = Harness::open(&server, Settings::default());
        let run = h.run_ok(&[
            "SELECT 1 AS first_name, 2 AS second_name FROM (SELECT 1 AS x) s WHERE x = 2",
        ]);
        assert_eq!(
            run.columns,
            [["first_name", "second_name"]],
            "{:?}",
            server.kind
        );
        assert!(run.rows.is_empty());
        assert_eq!(run.results, [(0, ReadLimit::None)]);
    }
}

#[test]
fn the_row_cap_ends_a_large_read_soon_and_the_session_stays_usable() {
    for server in servers() {
        let settings = Settings {
            row_cap: 100,
            max_connections: 1,
            ..Settings::default()
        };
        let mut h = Harness::open(&server, settings);
        server.prepare_huge_read(&mut h);
        let started = Instant::now();
        let run = h.run(&[server.huge_read(), "SELECT 7"]);
        let elapsed = started.elapsed();
        assert_eq!(
            run.end,
            Some(ExecutionEnd::Completed),
            "{:?}: {run:?}",
            server.kind
        );
        assert_eq!(run.statuses, success(2));
        assert_eq!(run.limits[0], ReadLimit::RowCap);
        assert_eq!(run.rows.len(), 101);
        assert_eq!(run.text(100, 0), "7");
        assert!(
            elapsed < Duration::from_secs(5),
            "{:?} {elapsed:?}",
            server.kind
        );
        println!("{:?}: row cap in {elapsed:?}", server.kind);
    }
}

#[test]
fn an_idle_session_closes_at_the_idle_limit_and_the_next_run_opens_one() {
    for server in servers() {
        let settings = Settings {
            idle_timeout: Some(Duration::from_millis(200)),
            ..Settings::default()
        };
        let mut h = Harness::open(&server, settings);
        h.run_ok(&["SELECT 1"]);
        assert!(h.manager.is_connected(h.connection), "{:?}", server.kind);
        while !matches!(h.next(), ExecEvent::IdleClosed { .. }) {}
        assert!(!h.manager.is_connected(h.connection), "{:?}", server.kind);
        assert_eq!(h.run_ok(&["SELECT 7"]).text(0, 0), "7");
    }
}

/// Without the added `LIMIT`, a transaction reads every row of this result, because a
/// cancellation would end the transaction.
#[test]
fn the_added_limit_ends_a_large_read_in_a_transaction_soon_and_keeps_the_transaction() {
    for server in servers() {
        let settings = Settings {
            row_cap: 100,
            max_connections: 1,
            ..Settings::default()
        };
        let mut h = Harness::open(&server, settings);
        server.prepare_huge_read(&mut h);
        let started = Instant::now();
        let execution = h.start(&[server.huge_read()], true);
        let run = h.collect(execution);
        let elapsed = started.elapsed();
        assert_eq!(
            run.end,
            Some(ExecutionEnd::Completed),
            "{:?}: {run:?}",
            server.kind
        );
        assert_eq!(run.limits, [ReadLimit::RowCap]);
        assert_eq!(run.rows.len(), 100);
        assert_eq!(run.transaction, Some(TransactionState::Open));
        assert!(
            elapsed < Duration::from_secs(5),
            "{:?} {elapsed:?}",
            server.kind
        );
        assert_eq!(
            h.control(TransactionCommand::Rollback),
            TransactionState::None
        );
        println!("{:?}: added limit in {elapsed:?}", server.kind);
    }
}

#[test]
fn the_row_cap_counts_rows_at_each_edge() {
    for server in servers() {
        let settings = Settings {
            row_cap: 3,
            ..Settings::default()
        };
        let mut h = Harness::open(&server, settings);
        let rows = |count: usize| {
            let values: Vec<String> = (0..count)
                .map(|index| format!("SELECT {index} AS x"))
                .collect();
            values.join(" UNION ALL ")
        };
        assert_eq!(h.run_ok(&[&rows(2)]).limits, [ReadLimit::None]);
        assert_eq!(h.run_ok(&[&rows(3)]).limits, [ReadLimit::None]);
        let above = h.run_ok(&[&rows(4)]);
        assert_eq!(above.limits, [ReadLimit::RowCap], "{:?}", server.kind);
        assert_eq!(above.rows.len(), 3);
    }
}

#[test]
fn an_open_transaction_consumes_the_rows_above_the_cap() {
    for server in servers() {
        let settings = Settings {
            row_cap: 10,
            ..Settings::default()
        };
        let mut h = Harness::open(&server, settings);
        server.prepare_huge_read(&mut h);
        h.run_ok(&[
            "DROP TABLE IF EXISTS t_cap_tx",
            "CREATE TABLE t_cap_tx (a int)",
        ]);
        // The read must outlast a cancel request, so that a wrong request has an effect.
        let sql = match server.kind {
            Kind::Postgres => "SELECT generate_series(1, 2000000)",
            Kind::MySql => "SELECT a.x FROM t_huge a, t_huge b",
        };
        let run = h.run_ok(&[
            "BEGIN",
            "INSERT INTO t_cap_tx VALUES (1)",
            sql,
            "INSERT INTO t_cap_tx VALUES (2)",
        ]);
        assert_eq!(run.limits[2], ReadLimit::RowCap, "{:?}", server.kind);
        assert_eq!(run.transaction, Some(TransactionState::Open));
        assert_eq!(
            h.control(TransactionCommand::Commit),
            TransactionState::None
        );
        assert_eq!(h.count("t_cap_tx"), "2", "{:?}", server.kind);
        h.run_ok(&["DROP TABLE t_cap_tx"]);
    }
}

#[test]
fn the_row_cap_does_not_stop_a_change_that_returns_rows() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let settings = Settings {
        row_cap: 10,
        ..Settings::default()
    };
    let mut h = Harness::open(&server, settings);
    let run = h.run_ok(&[
        "DROP TABLE IF EXISTS t_returning",
        "CREATE TABLE t_returning (a int)",
        "INSERT INTO t_returning SELECT generate_series(1, 5000) RETURNING a",
    ]);
    assert_eq!(run.limits[2], ReadLimit::RowCap);
    assert_eq!(h.count("t_returning"), "5000");
    h.run_ok(&["DROP TABLE t_returning"]);
}

#[test]
fn the_row_cap_does_not_stop_a_function_that_writes() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let settings = Settings {
        row_cap: 10,
        ..Settings::default()
    };
    let mut h = Harness::open(&server, settings);
    let run = h.run_ok(&[
        "DROP TABLE IF EXISTS t_function CASCADE",
        "CREATE TABLE t_function (a int)",
        "CREATE OR REPLACE FUNCTION t_function_write(v int) RETURNS int LANGUAGE sql AS \
         $$ INSERT INTO t_function VALUES (v) RETURNING a $$",
        "SELECT t_function_write(g) FROM generate_series(1, 3000) g",
    ]);
    assert_eq!(run.limits[3], ReadLimit::RowCap);
    assert_eq!(h.count("t_function"), "3000");
    h.run_ok(&["DROP FUNCTION t_function_write", "DROP TABLE t_function"]);
}

#[test]
fn stop_reaches_a_statement_in_progress_and_the_session_stays_usable() {
    for server in servers() {
        let mut h = Harness::open(&server, sessions(1));
        let id = h.run_ok(&[server.backend_id()]).text(0, 0);
        let execution = h.start(&[&server.sleep(30), "SELECT 'not executed'"], false);
        wait_for_session(&server, &mut Harness::open(&server, sessions(1)), &id);
        let started = Instant::now();
        h.manager.stop(h.console);
        let run = h.collect(execution);
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "{:?}",
            server.kind
        );
        assert_eq!(
            run.end,
            Some(ExecutionEnd::Stopped),
            "{:?}: {run:?}",
            server.kind
        );
        assert_eq!(run.statuses[1], StatementStatus::NotExecuted);
        assert_eq!(h.run_ok(&["SELECT 5"]).text(0, 0), "5", "{:?}", server.kind);
    }
}

#[test]
fn stop_in_a_large_read_keeps_the_loaded_rows() {
    for server in servers() {
        // This test is about the rows, not the time. A test build with a busy processor
        // can read for 14 s the rows on their way, and an optimized build needs 0.4 s.
        let settings = Settings {
            row_cap: usize::MAX,
            stop_grace: Duration::from_secs(50),
            ..sessions(1)
        };
        let mut h = Harness::open(&server, settings);
        server.prepare_huge_read(&mut h);
        let used_before = h.budget.used();
        let execution = h.start(&[server.huge_read()], false);
        let mut run = Run::default();
        while run.rows.len() < 500 {
            if let ExecEvent::Sink(SinkEvent::Rows { rows, bytes, .. }) = h.next() {
                run.rows.extend(rows);
                run.bytes += bytes;
            }
        }
        h.manager.stop(h.console);
        let rest = h.collect(execution);
        assert_eq!(
            rest.end,
            Some(ExecutionEnd::Stopped),
            "{:?}: {:?}",
            server.kind,
            rest.statuses
        );
        assert_eq!(
            h.budget.used(),
            used_before + run.bytes + rest.bytes,
            "{:?}",
            server.kind
        );
        assert_eq!(h.run_ok(&["SELECT 5"]).text(0, 0), "5", "{:?}", server.kind);
    }
}

#[test]
fn the_time_limit_stops_a_statement() {
    for server in servers() {
        let settings = Settings {
            sql_timeout: Some(Duration::from_millis(200)),
            ..sessions(1)
        };
        let mut h = Harness::open(&server, settings);
        let started = Instant::now();
        let run = h.run(&[&server.sleep(30)]);
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "{:?}",
            server.kind
        );
        assert_eq!(
            run.end,
            Some(ExecutionEnd::TimedOut),
            "{:?}: {run:?}",
            server.kind
        );
    }
}

#[test]
fn call_shows_a_result_for_each_set_in_mysql() {
    let Some(server) = only(Kind::MySql) else {
        return;
    };
    let settings = Settings {
        row_cap: 2,
        ..Settings::default()
    };
    let mut h = Harness::open(&server, settings);
    let run = h.run_ok(&[
        "DROP PROCEDURE IF EXISTS p_sets",
        "CREATE PROCEDURE p_sets() BEGIN \
           SELECT 1 AS a UNION ALL SELECT 2 UNION ALL SELECT 3; \
           SELECT 'x' AS b; \
         END",
        "CALL p_sets()",
        "SELECT 9 AS after_call",
    ]);
    assert_eq!(run.columns, [["a"], ["b"], ["after_call"]]);
    assert_eq!(
        run.results,
        [
            (2, ReadLimit::RowCap),
            (1, ReadLimit::None),
            (1, ReadLimit::None)
        ]
    );
    assert_eq!(run.limits[2], ReadLimit::RowCap);
    h.run_ok(&["DROP PROCEDURE p_sets"]);
}

#[test]
fn copy_to_stdout_gives_one_row_for_each_line_in_the_data_column() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let mut h = Harness::open(&server, sessions(1));
    h.run_ok(&[
        "DROP TABLE IF EXISTS t_copy_out",
        "CREATE TABLE t_copy_out (a int, b text)",
        "INSERT INTO t_copy_out VALUES (1, 'x'), (2, NULL)",
    ]);
    let run = h.run_ok(&["COPY t_copy_out TO STDOUT"]);
    assert_eq!(run.columns, [["data"]]);
    assert_eq!(run.grid(), [["1\tx"], ["2\t\\N"]]);
    let run = h.run_ok(&["COPY t_copy_out TO STDOUT (FORMAT csv, HEADER)"]);
    assert_eq!(run.grid(), [["a,b"], ["1,x"], ["2,"]]);
    assert_eq!(h.run_ok(&["SELECT 5"]).text(0, 0), "5");
    h.run_ok(&["DROP TABLE t_copy_out"]);
}

#[test]
fn copy_to_stdout_stops_at_the_row_cap_and_keeps_the_session() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let mut h = Harness::open(
        &server,
        Settings {
            row_cap: 3,
            ..sessions(1)
        },
    );
    let run = h.run_ok(&["COPY (SELECT generate_series(1, 100000)) TO STDOUT"]);
    assert_eq!(run.rows.len(), 3, "{run:?}");
    assert_eq!(h.run_ok(&["SELECT 5"]).text(0, 0), "5");
}

#[test]
fn copy_to_stdout_in_the_binary_format_is_refused_with_the_next_action() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let mut h = Harness::open(&server, sessions(1));
    let run = h.run(&["COPY (SELECT 1) TO STDOUT (FORMAT binary)"]);
    assert_eq!(run.end, Some(ExecutionEnd::Failed));
    assert!(run.error().contains("binary"), "{run:?}");
    assert_eq!(h.run_ok(&["SELECT 5"]).text(0, 0), "5");
}

#[test]
fn copy_from_stdin_reads_the_file_that_the_user_chose() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let mut h = Harness::open(&server, sessions(1));
    h.run_ok(&[
        "DROP TABLE IF EXISTS t_copy_in",
        "CREATE TABLE t_copy_in (a int, b text)",
    ]);
    let folder = sqln_testkit::TempDir::new("copy-in");
    let file = folder.join("rows.csv");
    // More than one block of the transfer.
    let rows: String = (0..20_000).map(|n| format!("{n},line {n}\n")).collect();
    std::fs::write(&file, rows).unwrap();
    let run = h.run_copy_from("COPY t_copy_in FROM STDIN (FORMAT csv)", Some(&file));
    assert_eq!(run.end, Some(ExecutionEnd::Completed), "{run:?}");
    assert_eq!(h.count("t_copy_in"), "20000");
    assert_eq!(
        h.run_ok(&["SELECT b FROM t_copy_in WHERE a = 19999"])
            .text(0, 0),
        "line 19999"
    );
    h.run_ok(&["DROP TABLE t_copy_in"]);
}

#[test]
fn copy_from_stdin_without_a_file_or_with_a_bad_file_fails_and_the_session_stays_usable() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let mut h = Harness::open(&server, sessions(1));
    h.run_ok(&[
        "DROP TABLE IF EXISTS t_copy_bad",
        "CREATE TABLE t_copy_bad (a int)",
    ]);
    let run = h.run_copy_from("COPY t_copy_bad FROM STDIN", None);
    assert_eq!(run.end, Some(ExecutionEnd::Failed));
    assert!(run.error().contains("needs a file"), "{run:?}");
    let folder = sqln_testkit::TempDir::new("copy-bad");
    let run = h.run_copy_from("COPY t_copy_bad FROM STDIN", Some(&folder.join("none.csv")));
    assert_eq!(run.end, Some(ExecutionEnd::Failed));
    assert!(run.error().contains("cannot read the file"), "{run:?}");
    // A row that the table refuses undoes the copy and keeps the session.
    let file = folder.join("bad.txt");
    std::fs::write(&file, "1\nnot a number\n").unwrap();
    let run = h.run_copy_from("COPY t_copy_bad FROM STDIN", Some(&file));
    assert_eq!(run.end, Some(ExecutionEnd::Failed));
    assert_eq!(h.count("t_copy_bad"), "0");
    h.run_ok(&["DROP TABLE t_copy_bad"]);
}

#[test]
fn explain_uses_the_common_grid() {
    for server in servers() {
        let mut h = Harness::open(&server, Settings::default());
        let run = h.run_ok(&["EXPLAIN SELECT 1"]);
        assert!(!run.columns[0].is_empty(), "{:?}", server.kind);
        assert!(!run.rows.is_empty());
    }
}

#[test]
fn an_error_during_the_read_keeps_the_rows_and_their_budget_entry() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let mut h = Harness::open(
        &server,
        Settings {
            row_cap: usize::MAX,
            ..Settings::default()
        },
    );
    let run = h.run(&["SELECT 1 / (450 - g) FROM generate_series(1, 1000) g"]);
    assert_eq!(run.end, Some(ExecutionEnd::Failed));
    assert!(run.error().contains("22012"), "{run:?}");
    assert_eq!(run.rows.len(), 449);
    assert_eq!(run.results, [(449, ReadLimit::None)]);
    assert_eq!(h.budget.used(), run.bytes);
}

#[test]
fn a_transfer_from_postgres_to_mysql_writes_booleans_and_offsets_that_mysql_reads() {
    let (Some(postgres), Some(mysql)) = (only(Kind::Postgres), only(Kind::MySql)) else {
        return;
    };
    let mut source = Harness::open(&postgres, Settings::default());
    let run = source.run_ok(&[
        "SELECT 1 AS \"ID\", true AS flag, '2024-01-02 03:04:05.5+00'::timestamptz AS at",
    ]);
    let mut target = Harness::open(&mysql, Settings::default());
    target.run_ok(&[
        "DROP TABLE IF EXISTS t_transfer_types",
        "CREATE TABLE t_transfer_types (id int PRIMARY KEY, flag tinyint(1), at datetime(6))",
    ]);
    let table = Table {
        name: "t_transfer_types".to_owned(),
        columns: [("id", "int"), ("flag", "tinyint(1)"), ("at", "datetime(6)")]
            .into_iter()
            .map(|(name, ty)| sqln::compare::schema::Column {
                name: name.to_owned(),
                ty: ty.to_owned(),
                ..Default::default()
            })
            .collect(),
        primary: vec!["id".to_owned()],
        ..Table::default()
    };
    let plan = sqln::transfer::plan(
        &run.columns[0],
        &table,
        sqln::transfer::Mode::Insert,
        &[],
        Dialect::MySql,
    )
    .unwrap();
    let relation = RelationRef {
        schema: String::new(),
        relation: "t_transfer_types".to_owned(),
    };
    let script = sqln::transfer::script_plan(&relation, &plan, &run.rows, Dialect::MySql).unwrap();
    let statements: Vec<&str> = script.statements.iter().map(String::as_str).collect();
    target.run_ok(&statements);
    let check = target.run_ok(&["SELECT id, flag, at FROM t_transfer_types"]);
    assert_eq!(check.text(0, 0), "1");
    assert_eq!(check.text(0, 1), "1");
    assert!(check.text(0, 2).starts_with("2024-01-0"), "{check:?}");
    target.run_ok(&["DROP TABLE t_transfer_types"]);
}

#[test]
fn a_mysql_upsert_by_a_chosen_key_updates_the_row_with_the_version_form() {
    let Some(mysql) = only(Kind::MySql) else {
        return;
    };
    let mut target = Harness::open(&mysql, Settings::default());
    target.run_ok(&[
        "DROP TABLE IF EXISTS t_transfer_key",
        "CREATE TABLE t_transfer_key (id int AUTO_INCREMENT PRIMARY KEY, code varchar(10) UNIQUE, note text)",
        "INSERT INTO t_transfer_key (code, note) VALUES ('a', 'old')",
    ]);
    let version = target.run_ok(&["SELECT VERSION()"]).text(0, 0).to_owned();
    let table = Table {
        name: "t_transfer_key".to_owned(),
        columns: [("id", "int"), ("code", "varchar(10)"), ("note", "text")]
            .into_iter()
            .map(|(name, ty)| sqln::compare::schema::Column {
                name: name.to_owned(),
                ty: ty.to_owned(),
                ..Default::default()
            })
            .collect(),
        primary: vec!["id".to_owned()],
        ..Table::default()
    };
    let source = vec!["code".to_owned(), "note".to_owned()];
    let plan = sqln::transfer::plan(
        &source,
        &table,
        sqln::transfer::Mode::Upsert,
        &["CODE".to_owned()],
        Dialect::MySql,
    )
    .unwrap();
    let plan = sqln::transfer::Plan {
        row_alias: sqln::transfer::reads_row_alias(&version),
        ..plan
    };
    let rows = target.run_ok(&["SELECT 'a', 'new'"]).rows;
    let relation = RelationRef {
        schema: String::new(),
        relation: "t_transfer_key".to_owned(),
    };
    let script = sqln::transfer::script_plan(&relation, &plan, &rows, Dialect::MySql).unwrap();
    let statements: Vec<&str> = script.statements.iter().map(String::as_str).collect();
    target.run_ok(&statements);
    let check = target.run_ok(&["SELECT count(*), max(note) FROM t_transfer_key"]);
    assert_eq!(check.text(0, 0), "1", "{version}");
    assert_eq!(check.text(0, 1), "new", "{version}");
    target.run_ok(&["DROP TABLE t_transfer_key"]);
}

#[test]
fn the_transfer_read_of_the_target_lists_its_unique_indexes_and_the_server_version() {
    for server in servers() {
        let dialect = server.dialect();
        let mut target = Harness::open(&server, Settings::default());
        target.run_ok(&[
            "DROP TABLE IF EXISTS t_transfer_unique",
            "CREATE TABLE t_transfer_unique (id int PRIMARY KEY, code varchar(10), region varchar(10), note varchar(10), \
             UNIQUE (region, code))",
            "CREATE UNIQUE INDEX t_transfer_unique_code ON t_transfer_unique (code)",
            "CREATE INDEX t_transfer_unique_note ON t_transfer_unique (note)",
        ]);
        if server.kind == Kind::Postgres {
            // An `INCLUDE` column is not part of the key that `ON CONFLICT` matches.
            target.run_ok(&[
                "CREATE UNIQUE INDEX t_transfer_unique_id_note ON t_transfer_unique (id) INCLUDE (note)",
            ]);
        }
        let schema = match server.kind {
            Kind::Postgres => "public".to_owned(),
            Kind::MySql => target.run_ok(&["SELECT DATABASE()"]).text(0, 0).to_owned(),
        };
        let sql = sqln::compare::sql::transfer_columns_sql(dialect, &schema, "t_transfer_unique")
            .unwrap();
        let options = RunOptions {
            schema: Some(schema.clone()),
            only_schema: true,
            row_cap: Some(usize::MAX),
            ..RunOptions::default()
        };
        let execution = target.manager.run(target.console, vec![sql], options);
        let run = target.collect(execution);
        assert_eq!(run.end, Some(ExecutionEnd::Completed), "{run:?}");
        let mut unique = sqln::transfer::unique_keys(&run.rows);
        unique.sort();
        let names = |list: &[&str]| {
            list.iter()
                .map(|name| (*name).to_owned())
                .collect::<Vec<_>>()
        };
        // The primary key may be in the list too; the plan accepts it anyway. On
        // PostgreSQL the index on `id` with `INCLUDE (note)` is the key `id` too.
        unique.retain(|key| key != &names(&["id"]));
        assert_eq!(
            unique,
            vec![names(&["code"]), names(&["code", "region"])],
            "{:?}",
            server.kind
        );
        let version = run.rows.first().and_then(|row| row.text(10));
        assert_eq!(version.is_some(), server.kind == Kind::MySql, "{version:?}");
        target.run_ok(&["DROP TABLE t_transfer_unique"]);
    }
}
