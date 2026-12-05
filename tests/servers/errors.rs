//! Errors of statements.

use super::*;

#[test]
fn an_error_stops_the_script_and_reports_the_position() {
    for server in servers() {
        let table = "t_error";
        let mut h = Harness::open(&server, Settings::default());
        h.run_ok(&[
            &format!("DROP TABLE IF EXISTS {table}"),
            &format!("CREATE TABLE {table} (a int)"),
        ]);
        let insert = format!("INSERT INTO {table} VALUES (1)");
        let run = h.run(&[&insert, "SELECT * FROMM nowhere", &insert]);
        assert_eq!(run.end, Some(ExecutionEnd::Failed), "{:?}", server.kind);
        assert_eq!(run.statuses[0], StatementStatus::Success);
        assert!(!run.error().is_empty());
        assert_eq!(run.statuses[2], StatementStatus::NotExecuted);
        assert_eq!(h.count(table), "1", "{:?}", server.kind);
        h.run_ok(&[&format!("DROP TABLE {table}")]);
    }
}

#[test]
fn the_error_offset_points_at_the_statement_text() {
    for server in servers() {
        let connector = connector(&server);
        let runtime = runtime();
        runtime.block_on(async {
            let mut session = connector.connect().await.unwrap();
            let sql = "SELECT 'ação',\n  1 + FROM nowhere";
            let error = session.run(sql, sink()).await.unwrap_err();
            let offset = error.offset.unwrap_or_else(|| panic!("{error:?}"));
            assert_eq!(&sql[offset..offset + 4], "FROM", "{:?}", server.kind);

            let error = session.run("SELECT 1 FROM", sink()).await.unwrap_err();
            assert_eq!(error.offset, Some(13), "{:?}", server.kind);
        });
    }
}

#[test]
fn errors_of_the_database_carry_their_kind() {
    for server in servers() {
        let connector = connector(&server);
        let runtime = runtime();
        runtime.block_on(async {
            let mut session = connector.connect().await.unwrap();
            let kind = server.kind;
            let error = session.run("SELECT * FROMM t", sink()).await.unwrap_err();
            assert_eq!(error.kind, ErrorKind::Syntax, "{kind:?}: {error:?}");
            let error = session
                .run("SELECT * FROM t_no_such_table", sink())
                .await
                .unwrap_err();
            assert_eq!(error.kind, ErrorKind::Syntax, "{kind:?}: {error:?}");
            let read_only = match kind {
                Kind::Postgres => "SET SESSION CHARACTERISTICS AS TRANSACTION READ ONLY",
                Kind::MySql => "SET SESSION TRANSACTION READ ONLY",
            };
            session.run(read_only, sink()).await.unwrap();
            let error = session
                .run("CREATE TABLE t_read_only_kind (a int)", sink())
                .await
                .unwrap_err();
            assert_eq!(error.kind, ErrorKind::Permission, "{kind:?}: {error:?}");
            if kind == Kind::Postgres {
                session
                    .run("SET statement_timeout = 10", sink())
                    .await
                    .unwrap();
                let error = session.run("SELECT pg_sleep(1)", sink()).await.unwrap_err();
                assert_eq!(error.kind, ErrorKind::Canceled, "{error:?}");
            }
        });
    }
}
