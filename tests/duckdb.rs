// Tests of the DuckDB connector. DuckDB is embedded, so these tests always run.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use std::cell::RefCell;
use std::rc::Rc;

use crossterm::event::{Event, KeyCode};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use sqln::app::{App, Options};
use sqln::catalog::RelationRef;
use sqln::clipboard::MemoryClipboard;
use sqln::connection::{Definition, Source};
use sqln::connector::duckdb::{DuckdbConnector, DuckdbSource, DuckdbTarget, Extension};
use sqln::connector::target::Secret;
use sqln::form::{ConnectionForm, Field, Kind};
use sqln::store::config::CredentialName;
use sqln::ui::theme::Theme;
use sqln_testkit::http::HttpServer;

use crate::common::{ctrl, key};
use sqln::connector::{Connector, SessionContext, TransactionCommand, TransactionState};
use sqln::exec::{
    ConnectionId, ConsoleId, ExecEvent, ExecutionEnd, Manager, ResultSink, RunOptions, Settings,
    StatementStatus,
};
use sqln::grid::{Budget, Row, Value};
use sqln_testkit::Run;
use sqln_testkit::wait_event;
use tokio::sync::mpsc::Receiver;

/// Returns the path of a DuckDB file of one test. The file does not exist.
fn temp_duckdb(name: &str) -> PathBuf {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(env!("CARGO_CRATE_NAME"))
        .join(name);
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("test.duckdb");
    for suffix in ["", ".wal", ".tmp"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
    path
}

struct Harness {
    manager: Manager,
    events: Receiver<ExecEvent>,
    #[allow(dead_code)]
    budget: Arc<Budget>,
    connection: ConnectionId,
    console: ConsoleId,
}

impl Harness {
    fn with_target(target: DuckdbTarget, settings: Settings) -> Self {
        let budget = Arc::new(Budget::new(settings.budget_bytes));
        let connector = Arc::new(DuckdbConnector::new(target));
        let (mut manager, events) = Manager::new(budget.clone()).unwrap();
        let connection = manager.add_connection(connector, settings);
        let console = manager.open_console(connection).unwrap();
        Self {
            manager,
            events,
            budget,
            connection,
            console,
        }
    }

    fn open(name: &str, settings: Settings) -> Self {
        let mut target = DuckdbTarget::new(temp_duckdb(name));
        target.allow_create = true;
        Self::with_target(target, settings)
    }

    fn memory() -> Self {
        Self::with_target(DuckdbTarget::in_memory(), Settings::default())
    }

    fn next(&mut self) -> ExecEvent {
        self.wait_event(Some)
    }

    /// Reads events until `wanted` returns a value.
    fn wait_event<R>(&mut self, wanted: impl FnMut(ExecEvent) -> Option<R>) -> R {
        let deadline = Instant::now() + Duration::from_secs(60);
        wait_event(&mut self.events, deadline, wanted)
    }

    fn collect(&mut self, execution: u64) -> Run {
        Run::collect(execution, || self.next())
    }

    fn run_on(&mut self, console: ConsoleId, statements: &[&str], manual: bool) -> Run {
        let statements = statements.iter().map(|sql| (*sql).to_owned()).collect();
        let execution = self.manager.run(
            console,
            statements,
            RunOptions {
                manual,
                ..RunOptions::default()
            },
        );
        self.collect(execution)
    }

    fn run(&mut self, statements: &[&str]) -> Run {
        self.run_on(self.console, statements, false)
    }

    fn cell(&mut self, sql: &str) -> Row {
        let run = self.run(&[sql]);
        run.rows.into_iter().next().expect("one row")
    }

    fn second_console(&mut self) -> ConsoleId {
        self.manager.open_console(self.connection).unwrap()
    }

    /// Reads the catalog of the connection through the manager.
    fn catalog(&mut self) -> sqln::catalog::Catalog {
        self.manager.load_catalog(self.connection, 1, Vec::new());
        self.wait_event(|event| match event {
            ExecEvent::CatalogLoaded { catalog, .. } => {
                Some(catalog.expect("the catalog of the connection"))
            }
            _ => None,
        })
    }
}

/// A sink that keeps the row cap of the tests away.
fn sink() -> ResultSink {
    let (events, inbox) = tokio::sync::mpsc::channel::<ExecEvent>(1024);
    std::mem::forget(inbox);
    let key = sqln::exec::StatementKey {
        console: 1,
        execution: 1,
        index: 0,
    };
    ResultSink::new(key, events, Arc::new(Budget::new(1 << 30)), 1000)
}

fn success(count: usize) -> Vec<StatementStatus> {
    vec![StatementStatus::Success; count]
}

fn number(text: &str) -> Value<'_> {
    Value::Number(text)
}

#[test]
fn a_query_delivers_columns_and_rows_as_database_text() {
    let mut h = Harness::open("rows", Settings::default());
    let run = h.run(&["SELECT 1 AS a, 1.5 AS b, 'ação' AS c, NULL AS d, 1e20 AS f"]);
    assert_eq!(run.columns, [["a", "b", "c", "d", "f"]]);
    assert_eq!(run.statuses, success(1));
    assert_eq!(run.end, Some(ExecutionEnd::Completed));
    assert_eq!(run.rows[0].get(0).unwrap(), number("1"));
    assert_eq!(run.rows[0].get(1).unwrap(), number("1.5"));
    assert_eq!(run.rows[0].get(2).unwrap(), Value::Text("ação"));
    assert_eq!(run.rows[0].get(3).unwrap(), Value::Null);
    assert_eq!(run.rows[0].get(4).unwrap(), number("1e20"));
}

#[test]
fn a_blob_keeps_its_bytes() {
    let mut h = Harness::open("blob", Settings::default());
    let row = h.cell("SELECT '\\x00\\xFF'::BLOB AS v");
    assert_eq!(row.get(0).unwrap(), Value::binary(&[0x00, 0xFF]));
}

#[test]
fn a_list_and_a_date_keep_the_text_of_duckdb() {
    let mut h = Harness::open("types", Settings::default());
    let row = h.cell("SELECT [1, 2, 3] AS list, DATE '2024-02-29' AS day");
    assert_eq!(row.get(0).unwrap(), Value::Text("[1, 2, 3]"));
    assert_eq!(row.get(1).unwrap(), Value::Text("2024-02-29"));
}

#[test]
fn a_result_without_rows_keeps_its_columns() {
    let mut h = Harness::open("empty", Settings::default());
    let run = h.run(&["SELECT 1 AS a, 2 AS b WHERE 0"]);
    assert_eq!(run.columns, [["a", "b"]]);
    assert!(run.rows.is_empty());
    assert_eq!(run.statuses, success(1));
}

#[test]
fn changes_report_their_row_count() {
    let mut h = Harness::open("changes", Settings::default());
    let run = h.run(&[
        "CREATE TABLE t(a INTEGER)",
        "INSERT INTO t VALUES (1), (2), (3)",
        "DELETE FROM t WHERE a > 1",
    ]);
    assert_eq!(run.statuses, success(3));
    assert_eq!(run.changed, [None, Some(3), Some(2)]);
}

#[test]
fn an_error_stops_the_script() {
    let mut h = Harness::open("error", Settings::default());
    let run = h.run(&["SELECT 1", "SELECT * FROM missing", "SELECT 2"]);
    assert_eq!(run.statuses[0], StatementStatus::Success);
    assert!(matches!(run.statuses[1], StatementStatus::Error(_)));
    assert_eq!(run.statuses[2], StatementStatus::NotExecuted);
    assert_eq!(run.end, Some(ExecutionEnd::Failed));
}

#[test]
fn a_parameter_keeps_its_type() {
    use sqln::sql::parameters::{Kind, Parameter};

    let mut h = Harness::open("parameters", Settings::default());
    let cases = [
        (
            Parameter {
                name: "a".to_owned(),
                kind: Kind::Number,
                value: "1234567890123456789".to_owned(),
            },
            Value::Number("1234567890123456789"),
        ),
        (
            Parameter {
                name: "a".to_owned(),
                kind: Kind::Text,
                value: "'; SELECT 999; -- 雪".to_owned(),
            },
            Value::Text("'; SELECT 999; -- 雪"),
        ),
        (
            Parameter {
                name: "a".to_owned(),
                kind: Kind::Null,
                value: String::new(),
            },
            Value::Null,
        ),
    ];
    for (parameter, expected) in cases {
        let execution = h.manager.run(
            h.console,
            vec!["SELECT :a AS value".to_owned()],
            RunOptions {
                parameters: vec![parameter.clone()],
                ..RunOptions::default()
            },
        );
        let run = h.collect(execution);
        assert_eq!(run.end, Some(ExecutionEnd::Completed), "{parameter:?}");
        assert_eq!(run.rows[0].get(0), Some(expected), "{parameter:?}");
    }
    // The value never becomes SQL text.
    let run = h.run(&["SELECT count(*) AS count FROM duckdb_tables()"]);
    assert_eq!(run.statuses, success(1));
}

#[test]
fn a_decimal_parameter_keeps_its_digits() {
    use sqln::sql::parameters::{Kind, Parameter};

    let mut h = Harness::memory();
    h.run(&["CREATE TABLE prices (price DECIMAL(10,2))"]);
    // A literal rounds half away from zero. A float would store 1.00 for the first value.
    for value in ["1.005", "-0.005", "2.5e1"] {
        let parameter = Parameter {
            name: "p".to_owned(),
            kind: Kind::Number,
            value: value.to_owned(),
        };
        let execution = h.manager.run(
            h.console,
            vec!["INSERT INTO prices (price) VALUES (:p)".to_owned()],
            RunOptions {
                parameters: vec![parameter],
                ..RunOptions::default()
            },
        );
        let run = h.collect(execution);
        assert_eq!(run.end, Some(ExecutionEnd::Completed), "{value}");
    }
    let run = h.run(&["SELECT price FROM prices ORDER BY price"]);
    let prices: Vec<_> = run.rows.iter().map(|row| row.get(0)).collect();
    assert_eq!(
        prices,
        [
            Some(Value::Number("-0.01")),
            Some(Value::Number("1.01")),
            Some(Value::Number("25.00")),
        ],
        "{run:?}"
    );
}

#[test]
fn a_missing_file_without_permission_to_create_it_fails() {
    let path = temp_duckdb("missing");
    let target = DuckdbTarget::new(&path);
    let connector = DuckdbConnector::new(target);
    let error = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(connector.connect())
        .err()
        .expect("the connection must fail");
    assert!(error.message.contains("does not exist"), "{error:?}");
}

#[test]
fn an_in_memory_database_keeps_its_tables_in_one_session() {
    let mut h = Harness::memory();
    h.run(&["CREATE TABLE t(a INTEGER)", "INSERT INTO t VALUES (7)"]);
    let run = h.run(&["SELECT a FROM t"]);
    assert_eq!(run.rows[0].get(0).unwrap(), number("7"));
}

#[test]
fn an_error_inside_a_transaction_aborts_it() {
    let mut h = Harness::open("transaction", Settings::default());
    h.run(&["CREATE TABLE t(a INTEGER)"]);
    // DuckDB aborts the transaction, as PostgreSQL does: it stays open and refuses every
    // statement except `ROLLBACK`.
    let run = h.run(&["BEGIN", "INSERT INTO t VALUES (1)", "SELECT * FROM missing"]);
    assert_eq!(run.end, Some(ExecutionEnd::Failed));
    assert_eq!(run.transaction, Some(TransactionState::Failed));

    let run = h.run(&["INSERT INTO t VALUES (2)"]);
    assert!(
        matches!(run.statuses[0], StatementStatus::Error(_)),
        "an aborted transaction refuses a statement"
    );

    h.run(&["ROLLBACK"]);
    assert_eq!(
        h.cell("SELECT count(*) FROM t").get(0).unwrap(),
        number("0"),
        "the rollback discards the insert of the aborted transaction"
    );
}

#[test]
fn manual_mode_opens_a_transaction_and_commit_confirms_it() {
    let mut h = Harness::open("manual", Settings::default());
    h.run(&["CREATE TABLE t(a INTEGER)"]);
    let run = h.run_on(h.console, &["INSERT INTO t VALUES (1)"], true);
    assert_eq!(run.transaction, Some(TransactionState::Open));

    let console = h.console;
    h.manager.transaction(console, TransactionCommand::Rollback);
    assert!(matches!(
        h.next(),
        ExecEvent::TransactionChanged {
            state: TransactionState::None,
            ..
        }
    ));
    assert_eq!(
        h.cell("SELECT count(*) FROM t").get(0).unwrap(),
        number("0")
    );

    h.run_on(console, &["INSERT INTO t VALUES (2)"], true);
    h.manager.transaction(console, TransactionCommand::Commit);
    assert!(matches!(
        h.next(),
        ExecEvent::TransactionChanged {
            state: TransactionState::None,
            ..
        }
    ));
    assert_eq!(
        h.cell("SELECT count(*) FROM t").get(0).unwrap(),
        number("1")
    );
}

#[test]
fn two_consoles_keep_separate_transactions() {
    let mut h = Harness::open("two", Settings::default());
    h.run(&["CREATE TABLE t(a INTEGER)"]);
    let second = h.second_console();
    let first = h.run_on(h.console, &["INSERT INTO t VALUES (1)"], true);
    assert_eq!(first.transaction, Some(TransactionState::Open));
    let other = h.run_on(second, &["SELECT count(*) AS count FROM t"], false);
    assert_eq!(
        other.transaction, None,
        "another session has no transaction"
    );
    // The row of the open transaction is not visible to the other session.
    assert_eq!(other.rows[0].get(0).unwrap(), number("0"));
    h.manager
        .transaction(h.console, TransactionCommand::Rollback);
    assert!(matches!(
        h.next(),
        ExecEvent::TransactionChanged {
            state: TransactionState::None,
            ..
        }
    ));
}

#[test]
fn a_read_only_connection_refuses_a_write() {
    let path = temp_duckdb("read-only");
    // Seed the file with the driver itself: a session of the manager keeps the write mode
    // on its own thread, and a read-only open must not wait for that thread.
    {
        let conn = duckdb::Connection::open(&path).expect("a writable file");
        conn.execute_batch("CREATE TABLE t(a INTEGER)")
            .expect("the table");
    }
    let mut h = Harness::with_target(
        DuckdbTarget {
            source: DuckdbSource::File(path),
            allow_create: false,
            read_only: true,
            storage: None,
        },
        Settings::default(),
    );
    let run = h.run(&["INSERT INTO t VALUES (1)"]);
    assert!(
        matches!(run.statuses[0], StatementStatus::Error(_)),
        "{:?}",
        run.statuses
    );
    let run = h.run(&["SELECT count(*) AS count FROM t"]);
    assert_eq!(run.statuses, success(1));
    assert_eq!(run.rows[0].get(0).unwrap(), number("0"));
}

#[test]
fn the_catalog_lists_the_schemas_and_the_relations() {
    use sqln::catalog::RelationKind;

    let mut h = Harness::open("catalog", Settings::default());
    h.run(&[
        "CREATE TABLE people(id INTEGER PRIMARY KEY, name VARCHAR)",
        "CREATE VIEW named AS SELECT name FROM people",
        "CREATE SCHEMA extra",
        "CREATE TABLE extra.other(a INTEGER)",
    ]);

    h.manager.load_catalog(h.connection, 0, Vec::new());
    let catalog = h.wait_event(|event| match event {
        ExecEvent::CatalogLoaded { catalog, .. } => Some(catalog.unwrap()),
        _ => None,
    });
    let names: Vec<&str> = catalog
        .schemas
        .iter()
        .map(|schema| schema.name.as_str())
        .collect();
    assert!(names.contains(&"main"), "{names:?}");
    assert!(names.contains(&"extra"), "{names:?}");
    assert_eq!(catalog.current_schema.as_deref(), Some("main"));

    let main = catalog.schema("main").unwrap();
    let people = main
        .relations
        .iter()
        .find(|relation| relation.name == "people")
        .expect("the table");
    assert_eq!(people.kind, RelationKind::Table);
    let named = main
        .relations
        .iter()
        .find(|relation| relation.name == "named")
        .expect("the view");
    assert_eq!(named.kind, RelationKind::View);

    let relation = RelationRef {
        schema: "main".to_owned(),
        relation: "people".to_owned(),
    };
    h.manager.load_columns(h.connection, relation.clone());
    h.wait_event(|event| match event {
        ExecEvent::ColumnsLoaded {
            relation: loaded,
            columns,
            ..
        } => {
            assert_eq!(loaded, relation);
            assert_eq!(columns.unwrap(), ["id", "name"]);
            Some(())
        }
        _ => None,
    });
}

#[test]
fn a_file_session_is_discarded_after_a_run_and_memory_stays() {
    let mut h = Harness::open("reuse", Settings::default());
    h.run(&["CREATE TEMPORARY TABLE temp_only(a INTEGER)"]);
    let run = h.run(&["SELECT count(*) AS count FROM temp_only"]);
    assert!(
        matches!(run.statuses[0], StatementStatus::Error(_)),
        "a new session must not keep the temporary table"
    );

    let mut memory = Harness::memory();
    memory.run(&["CREATE TEMPORARY TABLE temp_only(a INTEGER)"]);
    let run = memory.run(&["SELECT count(*) AS count FROM temp_only"]);
    assert_eq!(run.statuses, success(1));
}

#[test]
fn a_definition_round_trips_through_the_configuration() {
    let path = temp_duckdb("definition");
    let folder = path.parent().unwrap().to_path_buf();
    let mut definition = Definition::new(
        "local",
        Source::Duckdb(DuckdbTarget {
            source: DuckdbSource::File(path.clone()),
            allow_create: true,
            read_only: false,
            storage: None,
        }),
    );
    definition.read_only = true;
    let entry = sqln::store::config::to_entry("id", &definition);
    assert_eq!(entry.kind, sqln::store::config::KindName::Duckdb);
    assert!(entry.read_only);
    assert_eq!(entry.file.as_deref(), Some(path.to_string_lossy().as_ref()));
    let back = sqln::store::config::to_definition(&entry, folder);
    let Source::Duckdb(target) = back.source else {
        panic!("expected a DuckDB source");
    };
    assert_eq!(target.source, DuckdbSource::File(path));
    assert!(target.read_only);
}

#[test]
fn a_relative_base_folder_resolves_the_file() {
    let definition = Definition {
        base: Some(PathBuf::from("/tmp/base")),
        ..Definition::new(
            "relative",
            Source::Duckdb(DuckdbTarget {
                source: DuckdbSource::File(PathBuf::from("data/app.duckdb")),
                allow_create: false,
                read_only: false,
                storage: None,
            }),
        )
    };
    let Source::Duckdb(target) = definition.resolved_source() else {
        panic!("expected a DuckDB source");
    };
    assert_eq!(
        target.source,
        DuckdbSource::File(PathBuf::from("/tmp/base/data/app.duckdb"))
    );
}

#[test]
fn the_cli_opens_a_duckdb_target_from_its_scheme() {
    use sqln::connector::target::{OpenTarget, open_target};

    assert_eq!(
        open_target("duckdb:data/app.duckdb"),
        Ok(OpenTarget::Duckdb("data/app.duckdb".to_owned()))
    );
    assert_eq!(
        open_target("duckdb:"),
        Ok(OpenTarget::Duckdb(String::new()))
    );
    assert_eq!(
        open_target("duckdb::memory:"),
        Ok(OpenTarget::Duckdb(":memory:".to_owned()))
    );
    // A text without the scheme stays a SQLite file.
    assert_eq!(
        open_target("data/app.db"),
        Ok(OpenTarget::File(PathBuf::from("data/app.db")))
    );
}

#[test]
fn the_form_creates_a_duckdb_definition_with_read_only_and_memory() {
    use sqln::form::{ConnectionForm, Kind};

    let mut form = ConnectionForm::new();
    form.kind = Kind::Duckdb;
    form.focus_on(sqln::form::Field::Name);
    form.on_paste("local");
    form.focus_on(sqln::form::Field::File);
    form.on_paste("data/app.duckdb");
    let definition = form.definition().expect("a definition");
    let Source::Duckdb(target) = definition.source else {
        panic!("expected a DuckDB source");
    };
    assert!(!target.read_only);
    assert!(!target.is_memory());

    // `:memory:` needs no file and lives in one session.
    let mut form = ConnectionForm::new();
    form.kind = Kind::Duckdb;
    form.focus_on(sqln::form::Field::Name);
    form.on_paste("scratch");
    form.focus_on(sqln::form::Field::File);
    form.on_paste(":memory:");
    let definition = form.definition().expect("a definition");
    assert_eq!(definition.settings(&Settings::default()).max_connections, 1);
    let Source::Duckdb(target) = definition.source else {
        panic!("expected a DuckDB source");
    };
    assert!(target.is_memory());
}

#[test]
fn a_pragma_and_a_call_deliver_their_rows() {
    let mut h = Harness::open("pragma", Settings::default());
    h.run(&["CREATE TABLE t(a INTEGER, b VARCHAR)"]);

    let run = h.run(&["PRAGMA table_info('t')"]);
    assert_eq!(run.statuses, success(1));
    assert_eq!(run.rows.len(), 2, "one row per column");
    assert_eq!(run.columns[0][1], "name");
    assert_eq!(run.rows[0].get(1).unwrap(), Value::Text("a"));

    let run = h.run(&["CALL duckdb_settings()"]);
    // The settings of this DuckDB version carry a `Variant` column, and the Arrow reader
    // of the crate refuses that type. The error reaches the user instead of a silent row.
    match &run.statuses[0] {
        StatementStatus::Success => assert!(!run.rows.is_empty()),
        StatementStatus::Error(message) => assert!(message.contains("Variant"), "{message}"),
        other => panic!("unexpected status: {other:?}"),
    }
}

#[test]
fn a_statement_with_returning_delivers_its_rows() {
    let mut h = Harness::open("returning", Settings::default());
    h.run(&["CREATE TABLE t(a INTEGER)"]);
    let run = h.run(&["INSERT INTO t VALUES (1), (2) RETURNING a"]);
    assert_eq!(run.statuses, success(1));
    assert_eq!(run.rows.len(), 2);
    // The changed count belongs to a statement without a result of its own.
    assert_eq!(run.changed, [None]);
    assert_eq!(
        h.cell("SELECT count(*) FROM t").get(0).unwrap(),
        number("2")
    );
}

#[test]
fn the_form_keeps_the_visible_schemas_of_a_duckdb_connection() {
    use sqln::form::{ConnectionForm, Field, Kind};

    let mut form = ConnectionForm::new();
    form.kind = Kind::Duckdb;
    form.focus_on(Field::Name);
    form.on_paste("local");
    form.focus_on(Field::File);
    form.on_paste("app.duckdb");
    form.focus_on(Field::Schemas);
    form.on_paste("main, analytics");
    let definition = form.definition().expect("a definition");
    assert_eq!(definition.schemas, ["main", "analytics"]);
}

#[test]
fn a_write_of_one_session_reaches_another_one() {
    let mut h = Harness::open("shared-instance", Settings::default());
    h.run(&["CREATE TABLE t(a INTEGER)"]);
    let second = h.second_console();

    h.run(&["INSERT INTO t VALUES (1)"]);
    let run = h.run_on(second, &["SELECT count(*) AS count FROM t"], false);
    assert_eq!(
        run.rows[0].get(0).unwrap(),
        number("1"),
        "the other session sees the row"
    );

    h.run_on(second, &["INSERT INTO t VALUES (2)"], false);
    let run = h.run(&["SELECT count(*) AS count FROM t"]);
    assert_eq!(run.rows[0].get(0).unwrap(), number("2"));

    // A table that one session creates is visible to the other, and it stays after a
    // session ends, because the database lives in the connector.
    h.run(&["CREATE TABLE made_later(a INTEGER)"]);
    let run = h.run_on(second, &["SELECT count(*) AS count FROM made_later"], false);
    assert_eq!(run.statuses, success(1));
}

fn data_folder(name: &str) -> PathBuf {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(env!("CARGO_CRATE_NAME"))
        .join(name);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// Opens a data file as the command line does, and reads its view.
fn read_view(path: &Path, view: &str) -> Vec<(String, String)> {
    let mut h = Harness::with_target(DuckdbTarget::new(path), Settings::default());
    let run = h.run(&[&format!("SELECT a, b FROM {view} ORDER BY a")]);
    assert_eq!(run.statuses, success(1), "{view}");
    run.rows
        .iter()
        .map(|row| (row.text(0).unwrap(), row.text(1).unwrap()))
        .collect()
}

#[test]
fn a_data_file_opens_as_a_view_with_the_name_of_the_file() {
    let folder = data_folder("views");
    let expected = [
        ("1".to_owned(), "x".to_owned()),
        ("2".to_owned(), "y".to_owned()),
    ];
    let files = [
        ("it's data.csv", "a,b\n1,x\n2,y\n", "it_s_data"),
        ("2024.tsv", "a\tb\n1\tx\n2\ty\n", "t_2024"),
        ("rows.json", r#"[{"a":1,"b":"x"},{"a":2,"b":"y"}]"#, "rows"),
        (
            "lines.NDJSON",
            "{\"a\":1,\"b\":\"x\"}\n{\"a\":2,\"b\":\"y\"}\n",
            "lines",
        ),
    ];
    for (name, content, view) in files {
        let path = folder.join(name);
        std::fs::write(&path, content).unwrap();
        assert_eq!(read_view(&path, view), expected, "{name}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), content, "{name}");
    }
    let parquet = folder.join("table.parquet");
    let mut h = Harness::memory();
    let copy = format!(
        "COPY (SELECT * FROM (VALUES (1, 'x'), (2, 'y')) AS t(a, b)) TO '{}' (FORMAT parquet)",
        parquet.display()
    );
    assert_eq!(h.run(&[&copy]).statuses, success(1));
    assert_eq!(read_view(&parquet, "\"table\""), expected);
}

fn refused_data_file(path: &Path) -> String {
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(DuckdbConnector::new(DuckdbTarget::new(path)).connect())
        .err()
        .expect("the file must not open")
        .message
}

#[test]
fn a_data_file_that_duckdb_cannot_read_alone_gives_the_reason() {
    let folder = data_folder("refused");
    let message = refused_data_file(&folder.join("none.csv"));
    assert!(message.contains("does not exist"), "{message}");
    assert!(message.contains("none.csv"), "{message}");
    // `a[1].csv` as a pattern reads `a1.csv`.
    std::fs::write(folder.join("a1.csv"), "a,b\n9,z\n").unwrap();
    let pattern = folder.join("a[1].csv");
    std::fs::write(&pattern, "a,b\n1,x\n").unwrap();
    let message = refused_data_file(&pattern);
    assert!(message.contains("as a pattern"), "{message}");
}

#[test]
fn a_read_only_data_file_refuses_a_change() {
    let path = data_folder("read-only").join("data.csv");
    std::fs::write(&path, "a,b\n1,x\n").unwrap();
    let mut target = DuckdbTarget::new(&path);
    target.read_only = true;
    let mut h = Harness::with_target(target, Settings::default());
    assert_eq!(h.run(&["SELECT a FROM data"]).statuses, success(1));
    let run = h.run(&["CREATE TABLE t(a INTEGER)"]);
    assert_ne!(run.statuses, success(1), "{:?}", run.statuses);
}

#[test]
fn a_file_of_another_format_opens_through_its_reader() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(env!("CARGO_CRATE_NAME"))
        .join("external-read");
    std::fs::create_dir_all(&folder).unwrap();
    let csv = folder.join("data.csv");
    std::fs::write(&csv, "a,b\n1,x\n2,y\n").unwrap();

    let mut h = Harness::open("external-read-db", Settings::default());
    let sql = format!("SELECT a, b FROM read_csv('{}') ORDER BY a", csv.display());
    let run = h.run(&[&sql]);
    assert_eq!(run.statuses, success(1));
    assert_eq!(run.columns, [["a", "b"]]);
    assert_eq!(run.rows.len(), 2);
    assert_eq!(run.rows[0].get(0).unwrap(), number("1"));
    assert_eq!(run.rows[0].get(1).unwrap(), Value::Text("x"));
}

#[test]
fn a_cte_insert_reports_its_changed_rows_without_a_count_column() {
    let mut h = Harness::open("cte-change", Settings::default());
    h.run(&["CREATE TABLE t(a INTEGER)"]);
    let run =
        h.run(&["WITH two AS (SELECT 1 AS a UNION ALL SELECT 2) INSERT INTO t SELECT a FROM two"]);
    assert_eq!(run.statuses, success(1));
    assert!(
        run.columns.is_empty(),
        "no result of its own: {:?}",
        run.columns
    );
    assert_eq!(run.changed, [Some(2)]);
    assert_eq!(
        h.cell("SELECT count(*) AS count FROM t").get(0).unwrap(),
        number("2")
    );
}

#[test]
fn concurrent_first_connects_share_one_owner() {
    let mut target = DuckdbTarget::new(temp_duckdb("concurrent-owner"));
    target.allow_create = true;
    let connector = Arc::new(DuckdbConnector::new(target));
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let connects = (0..8).map(|_| {
            let connector = connector.clone();
            tokio::spawn(async move { connector.connect().await.is_ok() })
        });
        for connect in connects {
            assert!(connect.await.unwrap(), "every connect opens one session");
        }
    });
}

#[test]
fn the_catalog_reports_the_schema_of_the_session() {
    let path = temp_duckdb("current-schema");
    {
        let conn = duckdb::Connection::open(&path).expect("a writable file");
        conn.execute_batch("CREATE SCHEMA analytics; CREATE TABLE analytics.t(a INTEGER)")
            .expect("the schema and the table");
    }
    let catalog = tokio::runtime::Runtime::new().unwrap().block_on(async {
        let mut target = DuckdbTarget::new(&path);
        target.allow_create = true;
        let connector = DuckdbConnector::new(target);
        let mut session = connector.connect().await.expect("a session");
        session
            .apply_context(&SessionContext {
                schema: Some("analytics".to_owned()),
                read_only: false,
                only_schema: false,
            })
            .await
            .expect("the schema of the console");
        session.read_catalog().await.expect("the catalog")
    });
    assert_eq!(catalog.current_schema.as_deref(), Some("analytics"));
    assert!(
        catalog
            .schemas
            .iter()
            .any(|schema| schema.name == "analytics"),
        "the schemas: {:?}",
        catalog
            .schemas
            .iter()
            .map(|schema| &schema.name)
            .collect::<Vec<_>>()
    );
}

/// Creates a DuckDB file with a `public.player` table for the tests of an attached
/// database, and returns the path of the file.
fn attached_duckdb(name: &str) -> PathBuf {
    let path = temp_duckdb(name).with_file_name("attached.duckdb");
    for suffix in ["", ".wal", ".tmp"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
    {
        let conn = duckdb::Connection::open(&path).expect("a writable file");
        conn.execute_batch(
            "CREATE SCHEMA public; CREATE TABLE public.player(id INTEGER, name TEXT); \
             INSERT INTO public.player VALUES (1, 'one'), (2, 'two')",
        )
        .expect("the schema and the table");
    }
    path
}

#[test]
fn the_catalog_names_the_schema_of_an_attached_database() {
    let path = attached_duckdb("attach-catalog");
    let mut h = Harness::open("attach-catalog", Settings::default());
    let attach = format!("ATTACH '{}' AS db (READ_ONLY)", path.display());
    h.run(&["CREATE TABLE local(v INTEGER)", &attach]);
    let catalog = h.catalog();
    let names: Vec<&str> = catalog
        .schemas
        .iter()
        .map(|schema| schema.name.as_str())
        .collect();
    assert!(
        names.contains(&"main") && names.contains(&"db.public"),
        "the schemas: {names:?}"
    );
    let own = catalog
        .schema("main")
        .expect("the schema of the connection");
    assert!(
        own.relations
            .iter()
            .any(|relation| relation.name == "local"),
        "the own tables: {:?}",
        own.relations
    );
    let attached = catalog
        .schema("db.public")
        .expect("the schema of the attached database");
    assert!(
        attached
            .relations
            .iter()
            .any(|relation| relation.name == "player"),
        "the attached tables: {:?}",
        attached.relations
    );
}

#[test]
fn a_table_of_an_attached_database_reads() {
    let path = attached_duckdb("attach-read");
    let mut h = Harness::open("attach-read", Settings::default());
    let attach = format!("ATTACH '{}' AS db (READ_ONLY)", path.display());
    h.run(&[&attach]);
    let relation = RelationRef {
        schema: "db.public".to_owned(),
        relation: "player".to_owned(),
    };
    // The query is the one the interface builds to open the table.
    assert_eq!(
        sqln::table::from_clause(&relation, sqln::sql::Dialect::DuckDb),
        "\"db\".\"public\".\"player\""
    );
    let run = h.run(&[&format!(
        "SELECT * FROM {}",
        sqln::table::from_clause(&relation, sqln::sql::Dialect::DuckDb)
    )]);
    assert_eq!(run.statuses, success(1));
    assert_eq!(run.columns, [["id", "name"]]);
    assert_eq!(run.rows.len(), 2);
    assert_eq!(run.rows[0].get(0).unwrap(), number("1"));
    assert_eq!(run.rows[1].get(1).unwrap(), Value::Text("two"));
}

#[test]
fn the_columns_of_an_attached_relation_read() {
    let path = attached_duckdb("attach-columns");
    let columns = tokio::runtime::Runtime::new().unwrap().block_on(async {
        let mut target = DuckdbTarget::new(temp_duckdb("attach-columns"));
        target.allow_create = true;
        let connector = DuckdbConnector::new(target);
        let mut session = connector.connect().await.expect("a session");
        session
            .run(
                &format!("ATTACH '{}' AS db (READ_ONLY)", path.display()),
                sink(),
            )
            .await
            .expect("the attach");
        session
            .read_columns("db.public", "player")
            .await
            .expect("the columns of an attached relation")
    });
    assert_eq!(columns, ["id", "name"]);
}

#[test]
fn a_console_reads_the_schema_of_an_attached_database() {
    let path = attached_duckdb("attach-schema");
    let (current, count) = tokio::runtime::Runtime::new().unwrap().block_on(async {
        let mut target = DuckdbTarget::new(temp_duckdb("attach-schema"));
        target.allow_create = true;
        let connector = DuckdbConnector::new(target);
        let mut session = connector.connect().await.expect("a session");
        session
            .run(
                &format!("ATTACH '{}' AS db (READ_ONLY)", path.display()),
                sink(),
            )
            .await
            .expect("the attach");
        session
            .apply_context(&SessionContext {
                schema: Some("db.public".to_owned()),
                read_only: false,
                only_schema: false,
            })
            .await
            .expect("the schema of the console");
        let catalog = session.read_catalog().await.expect("the catalog");
        let run = session
            .run("SELECT * FROM player", sink())
            .await
            .expect("the unqualified read");
        (catalog.current_schema, run.rows)
    });
    assert_eq!(current.as_deref(), Some("db.public"));
    assert_eq!(count, 2);
}

#[test]
fn results_carry_the_duckdb_column_types() {
    let mut h = Harness::memory();
    let run =
        h.run(&["SELECT 1::INTEGER AS id, 'a'::VARCHAR AS label, 1.5::DECIMAL(5,2) AS amount"]);
    let types: Vec<_> = run.types[0].iter().map(Option::as_deref).collect();
    assert_eq!(
        types,
        [Some("INTEGER"), Some("VARCHAR"), Some("DECIMAL(5,2)")],
        "{run:?}"
    );
}

// A data file on the network: the question of the extension, and the copy of the file.

fn settle(app: &mut App, done: impl Fn(&str) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        app.drain_events();
        let screen = screen(app);
        if done(&screen) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the application did not arrive: {screen}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn screen(app: &mut App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal.draw(|frame| app.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer();
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// An application with one connection that needs a DuckDB extension to read its file.
/// The dialog of the extension is open.
fn url_app(url: &str, extension: Extension) -> App {
    use crate::common::mock::{Connect, MockConnector, RunHandler};
    use sqln::connector::StatementEnd;
    use sqln::sql::Dialect;

    let run: RunHandler = Arc::new(|_, sink| {
        Box::pin(async move {
            sink.finish().await;
            Ok(StatementEnd::default())
        })
    });
    let connector = MockConnector::new(Dialect::DuckDb, run);
    connector.when_connecting(Connect::NeedsExtension(extension, url.to_owned()));
    let options = Options {
        connector: Some(Arc::new(connector)),
        label: Some("files".to_owned()),
        ..Options::default()
    };
    let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
    let mut app = App::new(options, clipboard, Theme::plain());
    // The catalog loads when the user asks for it: the key of the refresh in the explorer.
    app.on_event(Event::Key(ctrl('w')));
    app.on_event(Event::Key(key(KeyCode::Char('h'))));
    app.on_event(Event::Key(key(KeyCode::Char('r'))));
    settle(&mut app, |screen| screen.contains("Network file"));
    app
}

/// Presses the option `index` of the open dialog. The first option has the focus.
fn choose(app: &mut App, index: usize) {
    for _ in 0..index {
        app.on_event(Event::Key(key(KeyCode::Tab)));
    }
    app.on_event(Event::Key(key(KeyCode::Enter)));
}

#[test]
fn a_missing_extension_opens_a_dialog_and_cancel_keeps_the_failure() {
    let mut app = url_app("https://example.test/a.csv", Extension::Httpfs);
    let shown = screen(&mut app);
    assert!(shown.contains("Network file"), "{shown}");
    assert!(
        shown.contains("The connection reads https://example.test/a.csv."),
        "{shown}"
    );
    assert!(shown.contains("extension httpfs"), "{shown}");
    assert!(shown.contains("Download"), "{shown}");
    assert!(shown.contains("Copy the file"), "{shown}");
    assert!(shown.contains("does not inform the size"), "{shown}");

    // Cancel keeps the failure of the connection. The reason stays in the status until
    // the next key, and the row of the explorer shows the failure.
    choose(&mut app, 0);
    let shown = screen(&mut app);
    assert!(!shown.contains("Network file"), "{shown}");
    assert!(shown.contains("(failed)"), "{shown}");
    assert!(shown.contains("is not installed"), "{shown}");
}

#[test]
fn the_copy_option_copies_the_file_and_clears_the_status() {
    let server = HttpServer::start(|_| (200, b"id,name\n1,a\n".to_vec()), Duration::ZERO);
    let mut app = url_app(&format!("{}/a.csv", server.url), Extension::Httpfs);
    let shown = screen(&mut app);
    assert!(shown.contains("Size of the file: 12"), "{shown}");

    // The third option is the copy. A file of a known size under the limit needs no
    // second question.
    choose(&mut app, 2);
    settle(&mut app, |screen| {
        !screen.contains("Network file") && !screen.contains("Copying the file")
    });
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.len(), 2, "a HEAD and a GET: {requests:?}");
    assert!(requests[0].starts_with("HEAD "));
    assert!(requests[1].starts_with("GET "));
}

#[test]
fn the_size_of_a_url_with_a_user_uses_its_credentials() {
    // The server tells the size only to a request with the credentials of the URL.
    let server = HttpServer::start(
        |request| {
            if request.contains("Authorization: Basic dXNlcjpwYXNz")
                || request.contains("authorization: Basic dXNlcjpwYXNz")
            {
                (200, b"id,name\n1,a\n".to_vec())
            } else {
                (401, Vec::new())
            }
        },
        Duration::ZERO,
    );
    let place = server.url.trim_start_matches("http://");
    let mut app = url_app(
        &format!("http://user:pass@{place}/a.csv"),
        Extension::Httpfs,
    );
    let shown = screen(&mut app);
    assert!(shown.contains("Size of the file: 12"), "{shown}");
    assert!(!shown.contains("pass@"), "{shown}");
}

#[test]
fn stop_cancels_the_copy_and_removes_the_part_of_the_file() {
    let server = HttpServer::start(|_| (200, vec![b'x'; 4096]), Duration::from_millis(1500));
    let mut app = url_app(&format!("{}/stopped.csv", server.url), Extension::Httpfs);
    choose(&mut app, 2);
    settle(&mut app, |screen| screen.contains("Copying the file"));
    app.on_event(Event::Key(ctrl('w')));
    app.on_event(Event::Key(key(KeyCode::Char('x'))));
    app.on_event(Event::Key(ctrl('w')));
    app.on_event(Event::Key(key(KeyCode::Char('l'))));
    settle(&mut app, |screen| screen.contains("the user stopped it"));
    let left: Vec<_> = std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("sqln-copy-")
        })
        .filter(|entry| entry.path().join("stopped.csv").exists())
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

/// Writes a value in a field: a path field takes the choice of the file browser, and
/// another field takes a paste.
fn fill(form: &mut ConnectionForm, field: Field, text: &str) {
    form.focus_on(field);
    if field.is_path() {
        form.set_focused_path(text);
    } else {
        form.on_paste(text);
    }
}

#[test]
fn the_form_accepts_a_url_and_the_keys_of_a_bucket() {
    let mut form = ConnectionForm::new();
    form.kind = Kind::Duckdb;
    fill(&mut form, Field::Name, "files");
    form.focus_on(Field::File);
    form.on_paste("duckdb:https://user:pass@example.test/a.csv.gz");
    assert_eq!(
        form.text(Field::File),
        "https://user:pass@example.test/a.csv.gz"
    );
    let definition = form.definition().expect("a definition");
    assert_eq!(definition.name, "files");
    let Source::Duckdb(target) = &definition.source else {
        panic!("Expected a DuckDB target")
    };
    let DuckdbSource::DataUrl(url) = &target.source else {
        panic!("Expected a data URL")
    };
    assert_eq!(url.url, "https://example.test/a.csv.gz");
    assert_eq!(url.text(), "https://user:pass@example.test/a.csv.gz");
    assert_eq!(url.stem(), "a");
    assert!(target.storage.is_none());
    for field in [Field::StorageKey, Field::StorageSecret, Field::Credential] {
        assert!(!form.fields().contains(&field), "{field:?}");
    }

    // A bucket shows its keys.
    fill(&mut form, Field::File, "s3://bucket.example/vendas.parquet");
    for field in [
        Field::StorageRegion,
        Field::StorageEndpoint,
        Field::StorageKey,
        Field::StorageSecret,
        Field::Credential,
    ] {
        assert!(form.fields().contains(&field), "{field:?}");
    }
    let definition = form.definition().expect("a public bucket");
    let Source::Duckdb(target) = &definition.source else {
        panic!("Expected a DuckDB target")
    };
    assert!(target.storage.is_none());

    fill(&mut form, Field::StorageRegion, "us-east-1");
    let Err(invalid) = form.definition() else {
        panic!("Expected a missing access key")
    };
    assert_eq!(invalid.field, Field::StorageKey);
    fill(&mut form, Field::StorageKey, "KEY");
    fill(&mut form, Field::StorageSecret, "SECRET");
    fill(&mut form, Field::StorageEndpoint, "https://minio.local");
    let definition = form.definition().expect("a definition");
    let Source::Duckdb(target) = &definition.source else {
        panic!("Expected a DuckDB target")
    };
    let storage = target.storage.as_ref().expect("the keys of the bucket");
    assert_eq!(storage.access_key, "KEY");
    assert_eq!(storage.secret.as_ref().map(Secret::expose), Some("SECRET"));
    assert_eq!(storage.region.as_deref(), Some("us-east-1"));
    assert_eq!(storage.endpoint.as_deref(), Some("https://minio.local"));
    assert_eq!(form.credential, CredentialName::Vault);

    // An access key in the URL fills the field, and the edit of a saved connection
    // shows each key again.
    fill(
        &mut form,
        Field::File,
        "gs://KEY@bucket.example/vendas.parquet",
    );
    let definition = form.definition().expect("a definition");
    let again = ConnectionForm::editing(7, &definition, false);
    assert_eq!(again.text(Field::StorageKey), "KEY");
    assert_eq!(again.text(Field::StorageSecret), "SECRET");
    assert_eq!(again.text(Field::StorageRegion), "us-east-1");
    assert_eq!(again.text(Field::StorageEndpoint), "https://minio.local");
    // The access key left the address for its own field.
    assert_eq!(
        again.text(Field::File),
        "gs://bucket.example/vendas.parquet"
    );

    // A scheme that reads no data file, and an address without a suffix, are refused in
    // the field of the file.
    for (text, reason) in [
        ("ftp://example.test/a.csv", "does not read a data file"),
        ("https://example.test/a", "has no data suffix"),
        ("s3://KEY:SECRET@bucket.example/a.csv", "access key only"),
        ("https://example.test/a*.csv", "as a pattern"),
    ] {
        fill(&mut form, Field::File, text);
        let Err(invalid) = form.definition() else {
            panic!("{text} must be refused")
        };
        assert_eq!(invalid.field, Field::File, "{text}");
        assert!(
            invalid.message.contains(reason),
            "{text}: {}",
            invalid.message
        );
    }
    fill(&mut form, Field::File, "sales.csv.gz");
    let definition = form.definition().expect("a definition");
    let Source::Duckdb(target) = &definition.source else {
        panic!("Expected a DuckDB target")
    };
    assert!(matches!(&target.source, DuckdbSource::Data(path) if path.ends_with("sales.csv.gz")));
}
