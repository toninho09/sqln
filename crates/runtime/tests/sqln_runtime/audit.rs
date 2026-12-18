// The audit hook of the console task: one record for each statement that reaches the
// database, with its source and its end, and none when the settings carry no sink.

use std::sync::Arc;
use std::time::{Duration, Instant};

use sqln_connector::connector::sqlite::SqliteConnector;
use sqln_core::grid::Budget;
use sqln_runtime::exec::{ExecEvent, Manager, RunOptions, Settings, StatementStatus};
use sqln_session::connector::sqlite::SqliteTarget;
use sqln_store::store::Root;
use sqln_store::store::audit::{self, AuditWriter, Record, Source, Status};
use sqln_testkit::{Run, temp_db, temp_dir, wait_event};

struct Setup {
    manager: Manager,
    events: tokio::sync::mpsc::Receiver<ExecEvent>,
    console: sqln_runtime::exec::ConsoleId,
}

impl Setup {
    fn new(name: &str, audit: Option<audit::AuditSink>) -> Self {
        let mut target = SqliteTarget::new(temp_db!(name));
        target.allow_create = true;
        let budget = Arc::new(Budget::new(Settings::default().budget_bytes));
        let (mut manager, events) = Manager::new(budget).unwrap();
        let settings = Settings {
            audit,
            ..Settings::default()
        };
        let connection = manager.add_connection(Arc::new(SqliteConnector::new(target)), settings);
        let console = manager.open_console(connection).unwrap();
        Self {
            manager,
            events,
            console,
        }
    }

    fn run(&mut self, statements: &[&str], options: RunOptions) -> Run {
        let statements = statements.iter().map(|sql| (*sql).to_owned()).collect();
        let execution = self.manager.run(self.console, statements, options);
        let deadline = Instant::now() + Duration::from_secs(30);
        Run::collect(execution, || wait_event(&mut self.events, deadline, Some))
    }
}

fn recorded(root: &Root, writer: &AuditWriter) -> Vec<Record> {
    writer.flush();
    audit::load(root)
}

#[test]
fn each_statement_of_a_script_leaves_a_record_with_its_end() {
    let root = Root::global(temp_dir!("audit-script"));
    let writer = AuditWriter::start(&root);
    let mut setup = Setup::new("audit-script", Some(writer.sink().for_connection("prod")));
    let run = setup.run(
        &[
            "CREATE TABLE t (a INTEGER)",
            "INSERT INTO t VALUES (1), (2), (3)",
            "SELECT a FROM t",
            "SELECT * FROM missing",
        ],
        RunOptions {
            continue_on_error: true,
            ..RunOptions::default()
        },
    );
    assert!(matches!(
        run.statuses.last(),
        Some(StatementStatus::Error(_))
    ));
    let records = recorded(&root, &writer);
    let ends: Vec<_> = records
        .iter()
        .map(|record| (record.sql.as_str(), record.status, record.rows))
        .collect();
    assert_eq!(
        ends,
        [
            ("CREATE TABLE t (a INTEGER)", Status::Ok, Some(0)),
            ("INSERT INTO t VALUES (1), (2), (3)", Status::Ok, Some(3)),
            ("SELECT a FROM t", Status::Ok, Some(3)),
            ("SELECT * FROM missing", Status::Error, None),
        ]
    );
    assert!(records.iter().all(|record| record.connection == "prod"));
    assert!(
        records
            .iter()
            .all(|record| record.source == Source::Interface)
    );
}

#[test]
fn the_record_of_a_failed_statement_has_no_text_of_the_error() {
    let root = Root::global(temp_dir!("audit-no-error"));
    let writer = AuditWriter::start(&root);
    let mut setup = Setup::new("audit-no-error", Some(writer.sink().for_connection("prod")));
    setup.run(&["SELECT * FROM missing"], RunOptions::default());
    writer.flush();
    let text = std::fs::read_to_string(root.audit_file()).unwrap();
    assert!(!text.contains("no such table"), "{text}");
}

#[test]
fn a_batch_run_names_the_source_of_the_sink() {
    let root = Root::global(temp_dir!("audit-batch"));
    let writer = AuditWriter::start(&root);
    let sink = writer
        .sink()
        .for_connection("prod")
        .for_batch(Source::Watch);
    let mut setup = Setup::new("audit-batch", Some(sink));
    setup.run(
        &["SELECT 1"],
        RunOptions {
            stream: true,
            ..RunOptions::default()
        },
    );
    let records = recorded(&root, &writer);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].source, Source::Watch);
}

#[test]
fn settings_without_a_sink_write_nothing() {
    let root = Root::global(temp_dir!("audit-none"));
    let writer = AuditWriter::start(&root);
    let mut setup = Setup::new("audit-none", None);
    setup.run(&["SELECT 1"], RunOptions::default());
    assert!(recorded(&root, &writer).is_empty());
}

#[test]
fn a_run_with_skip_audit_writes_nothing() {
    let root = Root::global(temp_dir!("audit-skip"));
    let writer = AuditWriter::start(&root);
    let mut setup = Setup::new("audit-skip", Some(writer.sink().for_connection("prod")));
    setup.run(
        &["EXPLAIN QUERY PLAN SELECT 1"],
        RunOptions {
            skip_audit: true,
            copy_input: None,
            row_limit: None,
            row_limit_unattended: false,
            ..RunOptions::default()
        },
    );
    assert!(recorded(&root, &writer).is_empty());
}

#[test]
fn manual_commit_and_rollback_leave_audit_records() {
    use sqln_session::connector::{TransactionCommand, TransactionState};

    let root = Root::global(temp_dir!("audit-tx"));
    let writer = AuditWriter::start(&root);
    let mut setup = Setup::new("audit-tx", Some(writer.sink().for_connection("prod")));
    setup.run(&["CREATE TABLE t (a INTEGER)"], RunOptions::default());
    setup.run(
        &["INSERT INTO t VALUES (1)"],
        RunOptions {
            manual: true,
            ..RunOptions::default()
        },
    );
    setup
        .manager
        .transaction(setup.console, TransactionCommand::Commit);
    let deadline = Instant::now() + Duration::from_secs(30);
    wait_event(&mut setup.events, deadline, |event| {
        matches!(
            event,
            ExecEvent::TransactionChanged {
                state: TransactionState::None,
                ..
            }
        )
        .then_some(())
    });

    setup.run(
        &["INSERT INTO t VALUES (2)"],
        RunOptions {
            manual: true,
            ..RunOptions::default()
        },
    );
    setup
        .manager
        .transaction(setup.console, TransactionCommand::Rollback);
    wait_event(&mut setup.events, deadline, |event| {
        matches!(
            event,
            ExecEvent::TransactionChanged {
                state: TransactionState::None,
                ..
            }
        )
        .then_some(())
    });

    let records = recorded(&root, &writer);
    let summary: Vec<_> = records
        .iter()
        .map(|record| (record.sql.as_str(), record.source, record.status))
        .collect();
    assert_eq!(
        summary,
        [
            ("CREATE TABLE t (a INTEGER)", Source::Interface, Status::Ok),
            ("INSERT INTO t VALUES (1)", Source::Interface, Status::Ok),
            ("COMMIT", Source::Interface, Status::Ok),
            ("INSERT INTO t VALUES (2)", Source::Interface, Status::Ok),
            ("ROLLBACK", Source::Interface, Status::Ok),
        ]
    );
}
