//! Failures and the memory budget.

use super::*;

#[test]
fn a_failure_on_a_later_page_keeps_the_rows_and_lets_the_user_try_again() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 250,
        ..Recorder::default()
    });
    f.open_table("users");
    *recorder.fail_when.lock().unwrap() = Some("OFFSET 100".to_owned());
    f.grid();
    f.code(KeyCode::Char('m'));
    f.loaded();
    assert_eq!(f.rows_loaded(), 100, "the first page stays");
    f.assert_sees("syntax error near the filter");
    f.assert_sees("name0");
    assert!(f.app.table().unwrap().has_more);
    *recorder.fail_when.lock().unwrap() = None;
    f.code(KeyCode::Char('m'));
    f.loaded();
    assert_eq!(f.rows_loaded(), 200);
    f.assert_not_sees("syntax error");
}

#[test]
fn the_time_limit_ends_a_page_and_says_so() {
    let settings = Settings {
        sql_timeout: Some(Duration::from_millis(50)),
        ..Settings::default()
    };
    let (mut f, recorder) = Fixture::recorded_with(
        Recorder {
            rows: 5,
            ..Recorder::default()
        },
        settings,
    );
    recorder.hold.store(true, Ordering::SeqCst);
    f.open_table_of(0, "users");
    f.loaded();
    assert_eq!(f.rows_loaded(), 0);
    f.assert_sees("The time limit ended");
}

#[test]
fn a_refused_connection_shows_its_error_in_the_table() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.prefix('h');
    f.code(KeyCode::Right);
    f.pump_until(|f| f.app.connections()[0].catalog().is_some());
    // The catalog read left an idle session, so the test closes it first.
    f.code(KeyCode::Char('D'));
    f.pump_until(|f| f.sees_text("Disconnected."));
    recorder.refuse_connect.store(true, Ordering::SeqCst);
    f.open_table_of(0, "users");
    f.loaded();
    f.assert_sees("connection refused by the test");
    assert_eq!(f.rows_loaded(), 0);
    // The fields stay available, and a new try works when the connection works.
    recorder.refuse_connect.store(false, Ordering::SeqCst);
    f.focus_filter();
    f.apply();
    assert_eq!(f.rows_loaded(), 5);
}

#[test]
fn closing_a_table_during_a_load_frees_the_rows_that_arrive_later() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 50,
        ..Recorder::default()
    });
    recorder.hold.store(true, Ordering::SeqCst);
    f.open_table_of(0, "users");
    f.pump_until(|_| recorder.count() == 1);
    f.prefix('c');
    assert!(f.app.tables().is_empty());
    recorder.hold.store(false, Ordering::SeqCst);
    recorder.release.notify_one();
    for _ in 0..50 {
        f.app.drain_events();
        std::thread::sleep(Duration::from_millis(2));
    }
    f.assert_sees("Data 0/256 MiB");
}

#[test]
fn a_load_in_progress_blocks_disconnect_and_removal() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    recorder.hold.store(true, Ordering::SeqCst);
    f.open_table_of(0, "users");
    f.pump_until(|_| recorder.count() == 1);
    f.prefix('h');
    f.code(KeyCode::Char('D'));
    f.assert_sees("users (table) has an execution or a transaction");
    f.code(KeyCode::Delete);
    f.assert_not_sees("[Remove]");
    assert_eq!(f.app.connections().len(), 1);
    recorder.release.notify_one();
    f.loaded();
    f.code(KeyCode::Delete);
    f.assert_sees("[Remove]");
}

#[test]
fn the_extra_row_of_a_page_leaves_the_budget_with_the_exact_cost() {
    use sqln::exec::{ExecEvent, ExecutionEnd, SinkEvent, StatementKey};
    use sqln::grid::Budget;
    use sqln::table::TableTab;

    let budget = Budget::new(1 << 20);
    let mut tab = TableTab::new(7, 1, relation(), false, Dialect::Postgres, 2);
    tab.started(5, true, None);
    let key = StatementKey {
        console: 7,
        execution: 5,
        index: 0,
    };
    let row = |n: &str| -> Row { vec![Value::Text(n)].into_iter().collect() };
    let rows = vec![row("a"), row("b"), row("c")];
    let cost: usize = rows
        .iter()
        .map(|row| budget.reserve(row))
        .map(|r| match r {
            sqln::grid::Reservation::Accepted(bytes) => bytes,
            other => panic!("{other:?}"),
        })
        .sum();
    tab.on_event(
        ExecEvent::Sink(SinkEvent::Columns {
            key,
            columns: vec!["v".to_owned()],
            types: Vec::new(),
            live: None,
            progress: None,
            chart: None,
            masked: 0,
        }),
        &budget,
    );
    tab.on_event(
        ExecEvent::Sink(SinkEvent::Rows {
            key,
            rows,
            bytes: cost,
        }),
        &budget,
    );
    tab.on_event(
        ExecEvent::Sink(SinkEvent::ResultDone {
            key,
            rows: 3,
            limit: ReadLimit::None,
        }),
        &budget,
    );
    assert_eq!(tab.loaded(), 2, "the page keeps two rows");
    assert!(tab.has_more, "the third row proves a next page");
    assert_eq!(
        budget.used(),
        tab.result.table.bytes,
        "the extra row left the budget"
    );
    let one = sqln::grid::row_cost(&row("a"));
    assert_eq!(budget.used(), 2 * one);
    tab.on_event(
        ExecEvent::ExecutionFinished {
            fix: None,
            console: 7,
            execution: 5,
            end: ExecutionEnd::Completed,
            message: None,
        },
        &budget,
    );
    // Rows of an old execution never reach the grid.
    let stale = StatementKey {
        execution: 4,
        ..key
    };
    let reserved = match budget.reserve(&row("z")) {
        sqln::grid::Reservation::Accepted(bytes) => bytes,
        other => panic!("{other:?}"),
    };
    tab.on_event(
        ExecEvent::Sink(SinkEvent::Rows {
            key: stale,
            rows: vec![row("z")],
            bytes: reserved,
        }),
        &budget,
    );
    assert_eq!(tab.loaded(), 2);
    assert_eq!(budget.used(), 2 * one, "the stale rows left the budget");
}

#[test]
fn the_list_of_a_sqlite_table_waits_for_its_columns_and_then_shows_them() {
    let mut f = Fixture::sqlite("real-list", &numbered(3), Settings::default());
    f.open_table("t");
    f.type_filter("na");
    f.pump_until(|f| f.app.table().unwrap().list.is_some());
    f.assert_sees("name");
    f.code(KeyCode::Tab);
    assert_eq!(f.app.table().unwrap().filter.text(), "name");
}

// ---------------------------------------------------------------------------
// The data budget.

#[test]
fn the_budget_stops_a_page_and_refuses_load_more_until_space_is_free() {
    let settings = Settings {
        // A page of 8 rows takes about 210 bytes.
        budget_bytes: 350,
        page_size: 8,
        ..Settings::default()
    };
    let (mut f, recorder) = Fixture::recorded_with(
        Recorder {
            rows: 100,
            ..Recorder::default()
        },
        settings,
    );
    f.open_table("orders");
    let first = f.rows_loaded();
    assert_eq!(first, 8, "the first table fits");
    f.open_table("users");
    let loaded = f.rows_loaded();
    assert!(
        loaded > 0 && loaded < 8,
        "the budget stopped the page at {loaded} rows"
    );
    f.assert_sees("data budget reached");
    let queries = recorder.count();
    f.grid();
    f.code(KeyCode::Char('m'));
    f.assert_sees("data budget is full");
    assert_eq!(recorder.count(), queries, "a refused load asks nothing");
    assert_eq!(f.rows_loaded(), loaded, "the rows stay");

    // Closing the other tab frees space, and then the key loads the next page.
    f.prefix('p');
    f.prefix('c');
    assert_eq!(
        f.app.table().unwrap().relation.relation,
        "users",
        "the tab on the right is on screen"
    );
    f.code(KeyCode::Char('m'));
    f.loaded();
    assert!(f.rows_loaded() > loaded);
    assert!(
        recorder
            .statements()
            .last()
            .unwrap()
            .contains(&format!("OFFSET {loaded}"))
    );
}

#[test]
fn freed_space_loads_nothing_until_the_user_asks() {
    let settings = Settings {
        // A page of 8 rows takes about 210 bytes.
        budget_bytes: 350,
        page_size: 8,
        ..Settings::default()
    };
    let (mut f, recorder) = Fixture::recorded_with(
        Recorder {
            rows: 100,
            ..Recorder::default()
        },
        settings,
    );
    f.open_table("orders");
    f.open_table("users");
    f.assert_sees("data budget reached");
    let queries = recorder.count();
    f.prefix('p');
    f.prefix('c');
    f.loaded();
    f.app.drain_events();
    assert_eq!(recorder.count(), queries);
}

#[test]
fn a_value_larger_than_the_budget_says_so_and_never_loads() {
    let settings = Settings {
        budget_bytes: 100,
        ..Settings::default()
    };
    let recorder = Recorder {
        rows: 5,
        value_size: 500,
        ..Recorder::default()
    };
    let (mut f, recorder) = Fixture::recorded_with(recorder, settings);
    f.open_table("users");
    f.assert_sees("a value is larger than the data budget");
    assert_eq!(f.rows_loaded(), 0);
    let queries = recorder.count();
    f.grid();
    f.code(KeyCode::Char('m'));
    assert_eq!(recorder.count(), queries);
}
