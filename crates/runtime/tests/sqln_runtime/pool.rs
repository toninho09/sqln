use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::FutureExt;
use sqln_core::grid::Budget;
use sqln_runtime::exec::{
    ConnectionId, ConsoleId, ExecEvent, ExecutionEnd, Manager, RunOptions, Settings,
};
use sqln_session::connector::{ErrorKind, ExecError, ResetOutcome, StatementEnd};
use sqln_session::pool::{Lease, Pool};
use sqln_sql::sql::Dialect;
use sqln_testkit::{next_event, wait_event};
use tokio::sync::mpsc::Receiver;
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

use sqln_session::connector::TransactionCommand;
use sqln_testkit::mock;

const SHORT: Duration = Duration::from_millis(50);

type Fake = mock::MockConnector;

/// A connector whose sessions answer the default and keep the transaction states.
fn fake_of(connect: mock::Connect, reset: ResetOutcome) -> Arc<Fake> {
    let run: mock::RunHandler =
        Arc::new(|_sql, _sink| Box::pin(async { Ok(StatementEnd::default()) }));
    let fake = Arc::new(Fake::new(Dialect::Sqlite, run));
    fake.when_connecting(connect);
    fake.on_reset(reset);
    fake
}

fn works() -> Arc<Fake> {
    fake_of(mock::Connect::Works, ResetOutcome::Clean)
}

fn pool(fake: &Arc<Fake>, limit: usize) -> Pool {
    Pool::new(fake.clone(), limit, Duration::from_millis(100))
}

async fn take(pool: &Pool) -> Lease {
    match timeout(Duration::from_secs(5), pool.acquire()).await {
        Ok(Ok(lease)) => lease,
        Ok(Err(error)) => panic!("{error:?}"),
        Err(_) => panic!("no place arrived"),
    }
}

/// Starts a task that waits for a place. The first poll puts the request in the queue,
/// so the request has its position when this function returns.
fn queued(pool: &Pool) -> JoinHandle<Lease> {
    let pool = pool.clone();
    let mut wait = Box::pin(async move { take(&pool).await });
    assert!((&mut wait).now_or_never().is_none(), "the place is in use");
    tokio::spawn(wait)
}

/// Ends the wait of a queued request and returns its place to the pool.
async fn serve(waiting: JoinHandle<Lease>) {
    let lease = timeout(Duration::from_secs(5), waiting)
        .await
        .unwrap()
        .unwrap();
    lease.release().await;
}

#[tokio::test]
async fn a_canceled_wait_returns_the_session_that_reached_it() {
    let fake = works();
    let pool = pool(&fake, 1);
    let lease = take(&pool).await;
    let mut wait = Box::pin(pool.acquire());
    assert!((&mut wait).now_or_never().is_none(), "the place is in use");
    // The release gives the session to the waiter, and the waiter stops before it reads it.
    lease.release().await;
    drop(wait);
    assert_eq!(pool.usage(), (0, 1));
    take(&pool).await.release().await;
    assert_eq!(fake.opened(), 1);
}

#[tokio::test]
async fn a_canceled_wait_closes_a_session_of_an_old_generation() {
    let fake = works();
    let pool = pool(&fake, 1);
    let lease = take(&pool).await;
    let mut wait = Box::pin(pool.acquire());
    assert!((&mut wait).now_or_never().is_none(), "the place is in use");
    lease.release().await;
    pool.close_idle();
    drop(wait);
    assert_eq!(pool.usage(), (0, 1));
    take(&pool).await.release().await;
    assert_eq!(fake.opened(), 2);
}

#[tokio::test]
async fn a_free_session_returns_for_the_next_use() {
    let fake = works();
    let pool = pool(&fake, 2);
    take(&pool).await.release().await;
    take(&pool).await.release().await;
    assert_eq!(fake.opened(), 1);
    assert_eq!(pool.usage(), (0, 2));
}

#[tokio::test]
async fn a_failed_cleanup_discards_the_session() {
    let fake = fake_of(mock::Connect::Works, ResetOutcome::Discard);
    let pool = pool(&fake, 2);
    take(&pool).await.release().await;
    assert_eq!(pool.usage(), (0, 2));
    take(&pool).await.release().await;
    assert_eq!(fake.opened(), 2);
}

#[tokio::test]
async fn a_cleanup_without_an_answer_frees_the_place() {
    let fake = works();
    fake.hang_reset();
    let pool = pool(&fake, 1);
    take(&pool).await.release().await;
    assert_eq!(pool.usage(), (0, 1));
    take(&pool).await;
    assert_eq!(fake.opened(), 2);
}

#[tokio::test]
async fn the_limit_holds_and_the_next_request_waits() {
    let fake = works();
    let pool = pool(&fake, 2);
    let first = take(&pool).await;
    let _second = take(&pool).await;
    assert_eq!(pool.usage(), (2, 2));
    assert!(timeout(SHORT, pool.acquire()).await.is_err());
    assert_eq!(fake.opened(), 2);

    let waiting = queued(&pool);
    first.release().await;
    serve(waiting).await;
    assert_eq!(fake.opened(), 2, "the waiter uses the free session");
}

#[tokio::test]
async fn requests_receive_places_in_order_of_arrival() {
    let fake = works();
    let pool = pool(&fake, 1);
    let first = take(&pool).await;
    let order = Arc::new(Mutex::new(Vec::new()));

    let mut tasks = Vec::new();
    for index in 0..5 {
        let (pool, order) = (pool.clone(), order.clone());
        let mut task = Box::pin(async move {
            let lease = take(&pool).await;
            order.lock().unwrap().push(index);
            lease.release().await;
        });
        assert!((&mut task).now_or_never().is_none(), "the place is in use");
        tasks.push(tokio::spawn(task));
    }
    first.release().await;
    for task in tasks {
        timeout(Duration::from_secs(5), task)
            .await
            .unwrap()
            .unwrap();
    }
    assert_eq!(*order.lock().unwrap(), [0, 1, 2, 3, 4]);
}

#[tokio::test]
async fn a_canceled_wait_leaves_the_queue_and_keeps_the_order() {
    let fake = works();
    let pool = pool(&fake, 1);
    let first = take(&pool).await;

    let canceled = queued(&pool);
    let waiting = queued(&pool);
    canceled.abort();
    // The join returns after the task dropped its request.
    assert!(canceled.await.is_err_and(|error| error.is_cancelled()));

    first.release().await;
    serve(waiting).await;
    assert_eq!(pool.usage(), (0, 1));
}

#[tokio::test]
async fn a_new_request_does_not_pass_the_queue() {
    let fake = fake_of(mock::Connect::Works, ResetOutcome::Discard);
    let pool = pool(&fake, 1);
    let first = take(&pool).await;
    let waiting = queued(&pool);
    first.release().await;
    assert_eq!(pool.usage(), (1, 1), "the waiter holds the place at once");
    assert!(
        timeout(Duration::from_millis(10), pool.acquire())
            .await
            .is_err()
    );
    serve(waiting).await;
}

#[tokio::test]
async fn a_refused_connection_is_a_failure_and_frees_the_place() {
    let fake = fake_of(
        mock::Connect::Refuses("refused".to_owned()),
        ResetOutcome::Clean,
    );
    let pool = pool(&fake, 1);
    let error = timeout(Duration::from_secs(5), pool.acquire())
        .await
        .unwrap()
        .err()
        .unwrap();
    assert_eq!(error.message, "refused");
    assert_eq!(pool.usage(), (0, 1));
}

#[tokio::test]
async fn a_silent_server_ends_at_the_connection_time_limit() {
    let fake = fake_of(mock::Connect::Hangs, ResetOutcome::Clean);
    let pool = pool(&fake, 1);
    let error = timeout(Duration::from_secs(5), pool.acquire())
        .await
        .unwrap()
        .err()
        .unwrap();
    assert!(error.message.contains("time limit"), "{error:?}");
    assert_eq!(pool.usage(), (0, 1));
}

#[tokio::test]
async fn a_canceled_connection_frees_the_place() {
    let fake = fake_of(mock::Connect::Hangs, ResetOutcome::Clean);
    let pool = pool(&fake, 1);
    assert!(
        timeout(Duration::from_millis(10), pool.acquire())
            .await
            .is_err()
    );
    assert_eq!(pool.usage(), (0, 1));
}

#[tokio::test]
async fn a_dropped_lease_frees_the_place_and_wakes_the_queue() {
    let fake = works();
    let pool = pool(&fake, 1);
    let first = take(&pool).await;
    let waiting = queued(&pool);
    drop(first);
    serve(waiting).await;
    assert_eq!(fake.opened(), 2);
}

#[tokio::test]
async fn a_waiter_opens_a_new_session_after_a_failed_opening() {
    let fake = works();
    let pool = pool(&fake, 1);
    let first = take(&pool).await;
    let request = pool.clone();
    let mut wait = Box::pin(async move { request.acquire().await.map(|_| ()) });
    assert!((&mut wait).now_or_never().is_none(), "the place is in use");
    let waiting = tokio::spawn(wait);
    fake.when_connecting(mock::Connect::Refuses("refused".to_owned()));
    drop(first);
    let result = timeout(Duration::from_secs(5), waiting)
        .await
        .unwrap()
        .unwrap();
    assert!(
        result.is_err(),
        "the failure goes to the request, without a retry"
    );
    assert_eq!(pool.usage(), (0, 1));
}

#[tokio::test]
async fn an_idle_session_closes_at_the_idle_limit_and_a_session_in_use_stays() {
    let fake = works();
    let pool = pool(&fake, 2);
    let in_use = take(&pool).await;
    take(&pool).await.release().await;
    let (closed, next) = pool.close_expired(SHORT);
    assert_eq!(closed, 0, "the session is younger than the limit");
    assert!(next > Duration::ZERO && next <= SHORT, "{next:?}");
    sleep(SHORT * 2).await;
    assert_eq!(pool.close_expired(SHORT), (1, SHORT));
    assert_eq!(pool.usage(), (1, 2));
    in_use.release().await;
    assert_eq!(pool.close_expired(SHORT).0, 0);
    assert!(pool.has_sessions());
}

#[tokio::test]
async fn the_older_idle_session_closes_and_the_newer_one_stays() {
    let limit = Duration::from_millis(200);
    let fake = works();
    let pool = pool(&fake, 2);
    let (first, second) = (take(&pool).await, take(&pool).await);
    first.release().await;
    sleep(Duration::from_millis(120)).await;
    second.release().await;
    sleep(Duration::from_millis(120)).await;
    let (closed, next) = pool.close_expired(limit);
    assert_eq!(closed, 1);
    assert!(next < Duration::from_millis(100), "{next:?}");
    // The newer session serves the next use.
    take(&pool).await.release().await;
    assert_eq!(fake.opened(), 2);
}

#[tokio::test]
async fn close_idle_ends_the_idle_sessions_and_a_later_use_opens_one() {
    let fake = works();
    let pool = pool(&fake, 2);
    take(&pool).await.release().await;
    assert!(pool.has_sessions());
    pool.close_idle();
    assert!(!pool.has_sessions());
    take(&pool).await.release().await;
    assert_eq!(fake.opened(), 2);
}

#[tokio::test]
async fn a_session_in_use_during_close_idle_closes_when_it_returns() {
    let fake = works();
    let pool = pool(&fake, 2);
    let lease = take(&pool).await;
    pool.close_idle();
    assert!(
        pool.has_sessions(),
        "the session in use stays until its end"
    );
    lease.release().await;
    assert!(!pool.has_sessions());
    assert_eq!(pool.usage().0, 0);
}

#[tokio::test]
async fn a_session_that_starts_after_close_idle_returns_to_the_pool() {
    let fake = works();
    let pool = pool(&fake, 2);
    pool.close_idle();
    take(&pool).await.release().await;
    assert!(pool.has_sessions());
}

#[tokio::test]
async fn close_idle_gives_the_free_place_to_a_waiter() {
    let fake = works();
    let pool = pool(&fake, 1);
    take(&pool).await.release().await;
    pool.close_idle();
    assert_eq!(pool.usage().0, 0);
    take(&pool).await.release().await;
    assert_eq!(fake.opened(), 2);
}

#[tokio::test]
async fn close_idle_between_the_grant_and_its_read_closes_the_session() {
    let fake = works();
    let pool = pool(&fake, 1);
    let lease = take(&pool).await;
    let waiting = {
        let pool = pool.clone();
        tokio::spawn(async move { take(&pool).await })
    };
    // The waiter enters the queue before the place arrives.
    tokio::task::yield_now().await;
    lease.release().await;
    // The grant is on its way to the waiter, and this close changes the generation.
    pool.close_idle();
    let lease = waiting.await.unwrap();
    lease.release().await;
    assert!(
        !pool.has_sessions(),
        "the session of the old generation closes"
    );
    assert_eq!(pool.usage().0, 0);
}

/// A manager with the fake source. The manager owns a runtime, so these tests are not async.
struct Watched {
    manager: Manager,
    events: Receiver<ExecEvent>,
    connection: ConnectionId,
    console: ConsoleId,
}

impl Watched {
    fn open(idle_timeout: Duration) -> Self {
        Self::with(works(), Some(idle_timeout))
    }

    fn with(fake: Arc<Fake>, idle_timeout: Option<Duration>) -> Self {
        let settings = Settings {
            idle_timeout,
            ..Settings::default()
        };
        let (mut manager, events) = Manager::new(Arc::new(Budget::new(1 << 20))).unwrap();
        let connection = manager.add_connection(fake, settings);
        let console = manager.open_console(connection).unwrap();
        Self {
            manager,
            events,
            connection,
            console,
        }
    }

    /// Waits for an event of the kind, and returns false at the deadline.
    fn wait(&mut self, wanted: fn(&ExecEvent) -> bool, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        while Instant::now() < deadline {
            if let Ok(event) = self.events.try_recv()
                && wanted(&event)
            {
                return true;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        false
    }

    fn run(&mut self, manual: bool) {
        self.run_sql("SELECT 1", manual);
    }

    fn run_sql(&mut self, sql: &str, manual: bool) {
        let options = RunOptions {
            manual,
            ..RunOptions::default()
        };
        self.manager
            .run(self.console, vec![sql.to_owned()], options);
        let finished = |event: &ExecEvent| matches!(event, ExecEvent::ExecutionFinished { .. });
        assert!(
            self.wait(finished, Duration::from_secs(5)),
            "the run did not end"
        );
    }
}

/// A connector whose statement `FAIL` fails with an error of this kind.
fn failing(kind: ErrorKind) -> Arc<Fake> {
    let run: mock::RunHandler = Arc::new(move |sql, _sink| {
        Box::pin(async move {
            if sql == "FAIL" {
                Err(ExecError::with_kind(kind, "failed"))
            } else {
                Ok(StatementEnd::default())
            }
        })
    });
    Arc::new(Fake::new(Dialect::Sqlite, run))
}

#[test]
fn an_error_of_the_connection_closes_the_session() {
    let fake = failing(ErrorKind::Connection);
    let mut w = Watched::with(fake.clone(), None);
    w.run_sql("FAIL", false);
    w.run(false);
    assert_eq!(fake.opened(), 2, "the next run opens a new session");
    w.manager.shutdown();
}

#[test]
fn an_error_of_the_statement_keeps_the_session() {
    let fake = failing(ErrorKind::Syntax);
    let mut w = Watched::with(fake.clone(), None);
    w.run_sql("FAIL", false);
    w.run(false);
    assert_eq!(fake.opened(), 1, "the session returns to the pool");
    w.manager.shutdown();
}

#[test]
fn an_unknown_session_state_stops_the_script_with_a_message() {
    let fake = works();
    fake.lose_transaction_state();
    let mut w = Watched::with(fake.clone(), None);
    let statements = vec!["SELECT 1".to_owned(), "SELECT 2".to_owned()];
    w.manager.run(w.console, statements, RunOptions::default());
    let deadline = Instant::now() + Duration::from_secs(5);
    let (end, message) = wait_event(&mut w.events, deadline, |event| match event {
        ExecEvent::ExecutionFinished { end, message, .. } => Some((end, message)),
        _ => None,
    });
    assert_eq!(end, ExecutionEnd::ConnectionClosed);
    let message = message.expect("the end explains the stop");
    assert!(message.contains("did not run"), "{message}");
    let sent = fake.statements();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].starts_with("SELECT 1"), "{sent:?}");
    w.manager.shutdown();
}

#[test]
fn a_run_after_an_unknown_state_opens_a_transaction_on_the_new_session() {
    let fake = works();
    fake.lose_transaction_state();
    let mut w = Watched::with(fake.clone(), None);
    w.run(true);
    w.run(true);
    assert_eq!(fake.contexts(), 2, "each new session applies the context");
    assert_eq!(
        fake.controls(),
        vec![TransactionCommand::Begin, TransactionCommand::Begin],
        "an unknown state does not hold the transaction of the next run"
    );
    w.manager.shutdown();
}

#[test]
fn a_disconnect_and_a_removal_release_the_connector() {
    let fake = works();
    let mut w = Watched::with(fake.clone(), None);
    w.run(false);
    w.manager.disconnect(w.connection);
    let disconnected = |event: &ExecEvent| matches!(event, ExecEvent::Disconnected { .. });
    assert!(w.wait(disconnected, Duration::from_secs(5)));
    assert_eq!(fake.released(), 1);
    w.manager.remove_connection(w.connection);
    let deadline = Instant::now() + Duration::from_secs(5);
    while fake.released() < 2 {
        assert!(
            Instant::now() < deadline,
            "the removal releases the connector"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    w.manager.shutdown();
}

fn idle_closed(event: &ExecEvent) -> bool {
    matches!(event, ExecEvent::IdleClosed { .. })
}

#[test]
fn the_manager_closes_an_idle_session_at_the_idle_limit_and_the_next_run_opens_one() {
    let mut w = Watched::open(Duration::from_millis(100));
    w.run(false);
    assert!(w.manager.is_connected(w.connection));
    assert!(w.wait(idle_closed, Duration::from_secs(5)));
    assert!(!w.manager.is_connected(w.connection));
    w.run(false);
    assert!(w.manager.is_connected(w.connection));
    w.manager.shutdown();
}

#[test]
fn an_open_transaction_keeps_its_session_after_the_idle_limit() {
    let limit = Duration::from_millis(100);
    let mut w = Watched::open(limit);
    w.run(true);
    assert!(
        !w.wait(idle_closed, limit * 4),
        "the transaction keeps its session"
    );
    assert!(w.manager.is_connected(w.connection));
    // The end of the transaction returns the session, and the idle limit applies.
    w.manager
        .transaction(w.console, TransactionCommand::Rollback);
    assert!(w.wait(idle_closed, Duration::from_secs(5)));
    assert!(!w.manager.is_connected(w.connection));
    w.manager.shutdown();
}

#[tokio::test]
async fn a_single_session_source_holds_one_place_and_no_idle_close() {
    let connector = sqln_connector::connector::sqlite::SqliteConnector::new(
        sqln_session::connector::sqlite::SqliteTarget::in_memory(),
    );
    let pool = Pool::new(
        std::sync::Arc::new(connector),
        5,
        Duration::from_millis(100),
    );
    assert_eq!(pool.usage(), (0, 1));
    let lease = take(&pool).await;
    lease.release().await;
    // The idle session of an in-memory database never closes, or the data is lost.
    let (closed, _) = pool.close_expired(Duration::ZERO);
    assert_eq!(closed, 0);
    assert!(pool.has_sessions());
}

#[test]
fn a_catalog_read_ends_at_the_time_limit_and_closes_its_session() {
    let fake = works();
    fake.hang_catalog();
    let settings = Settings {
        sql_timeout: Some(Duration::from_millis(100)),
        ..Settings::default()
    };
    let (mut manager, mut events) = Manager::new(Arc::new(Budget::new(1 << 20))).unwrap();
    let connection = manager.add_connection(fake.clone(), settings);
    manager.load_catalog(connection, 0, Vec::new());
    let deadline = Instant::now() + Duration::from_secs(5);
    let message = wait_event(&mut events, deadline, |event| match event {
        ExecEvent::CatalogLoaded { catalog, .. } => {
            Some(catalog.expect_err("the read reached the time limit"))
        }
        _ => None,
    });
    assert!(message.contains("time limit"), "{message}");
    // The session in an unknown state does not return to the pool.
    let deadline = Instant::now() + Duration::from_secs(5);
    while manager.is_connected(connection) {
        assert!(Instant::now() < deadline, "the session stayed open");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_kafka_read_without_scan_gets_max_scan_except_a_stream() {
    let run: mock::RunHandler =
        Arc::new(|_sql, _sink| Box::pin(async { Ok(StatementEnd::default()) }));
    let fake = Arc::new(Fake::new(Dialect::Kafka, run));
    let settings = Settings {
        max_scan: 40,
        ..Settings::default()
    };
    let (mut manager, mut events) = Manager::new(Arc::new(Budget::new(1 << 20))).unwrap();
    let connection = manager.add_connection(fake.clone(), settings);
    let console = manager.open_console(connection).unwrap();
    let mut wait = |execution: u64| {
        let mut scans = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match next_event(&mut events, deadline) {
                ExecEvent::ScanAdded { scan, .. } => scans.push(scan),
                ExecEvent::ExecutionFinished {
                    execution: ended, ..
                } if ended == execution => {
                    return scans;
                }
                _ => {}
            }
        }
    };
    let sql = vec!["SELECT * FROM orders".to_owned()];
    let execution = manager.run(console, sql.clone(), RunOptions::default());
    assert_eq!(wait(execution), [40]);
    // A batch streams its rows and reads all messages, as it skips the row cap.
    let stream = RunOptions {
        stream: true,
        ..RunOptions::default()
    };
    let execution = manager.run(console, sql, stream);
    assert!(wait(execution).is_empty());
    assert_eq!(
        fake.statements(),
        ["SELECT * FROM orders SCAN 40", "SELECT * FROM orders"]
    );
}

fn startup_pool(fake: &Arc<Fake>, statements: &[&str]) -> Pool {
    let startup: Arc<[String]> = statements.iter().map(|s| (*s).to_owned()).collect();
    Pool::with_startup(fake.clone(), 2, Duration::from_millis(100), startup)
}

#[tokio::test]
async fn the_startup_sql_runs_on_a_new_session_and_on_one_from_the_idle_list() {
    let fake = works();
    let pool = startup_pool(&fake, &["SET a = 1", "SET b = 2"]);
    take(&pool).await.release().await;
    take(&pool).await.release().await;
    assert_eq!(fake.opened(), 1, "the second lease reuses the idle session");
    assert_eq!(
        fake.setup_log(),
        ["SET a = 1", "SET b = 2", "SET a = 1", "SET b = 2"],
        "the cleanup of a release removes the settings, so each lease runs them again"
    );
}

#[tokio::test]
async fn a_failed_startup_statement_names_it_and_closes_the_session() {
    let fake = works();
    let pool = startup_pool(&fake, &["SET a = 1", "SET fail = 1"]);
    let error = match pool.acquire().await {
        Ok(_) => panic!("the startup failed"),
        Err(error) => error,
    };
    let message = format!("{error:?}");
    assert!(message.contains("Startup statement 2 failed"), "{message}");
    assert_eq!(pool.usage().0, 0, "the place returns to the pool");
}

#[test]
fn the_startup_sql_runs_before_the_context_of_the_console() {
    let fake = works();
    let settings = Settings {
        startup_sql: Some("SET a = 1; SET b = 2;".to_owned()),
        ..Settings::default()
    };
    let (mut manager, events) = Manager::new(Arc::new(Budget::new(1 << 20))).unwrap();
    let connection = manager.add_connection(fake.clone(), settings);
    let console = manager.open_console(connection).unwrap();
    let mut w = Watched {
        manager,
        events,
        connection,
        console,
    };
    w.run(false);
    assert_eq!(fake.setup_log(), ["SET a = 1", "SET b = 2", "<context>"]);
    w.manager.shutdown();
}
