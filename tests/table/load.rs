//! Stop and progress of a load.

use super::*;

#[test]
fn stop_ends_a_page_and_keeps_the_rows_that_were_loaded() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 250,
        ..Recorder::default()
    });
    f.open_table("users");
    recorder.hold.store(true, Ordering::SeqCst);
    f.grid();
    f.code(KeyCode::Char('m'));
    f.pump_until(|_| recorder.count() == 2);
    assert!(f.app.table().unwrap().is_busy());
    f.assert_sees("loading");
    f.prefix('x');
    f.loaded();
    assert_eq!(f.rows_loaded(), 100, "the first page stays");
    f.assert_sees("The load stopped");
    // The next page can continue after the rows that stayed.
    recorder.hold.store(false, Ordering::SeqCst);
    f.code(KeyCode::Char('m'));
    f.loaded();
    assert_eq!(f.rows_loaded(), 200);
    assert!(
        recorder
            .statements()
            .last()
            .unwrap()
            .ends_with("OFFSET 100")
    );
}

#[test]
fn a_stop_in_the_middle_of_the_first_page_keeps_the_rows_and_the_next_page_continues() {
    // The sink sends a batch at 200 rows, so the page must be larger than that.
    let settings = Settings {
        page_size: 300,
        ..Settings::default()
    };
    let recorder = Recorder {
        rows: 1_000,
        mid_rows: 250,
        ..Recorder::default()
    };
    let (mut f, recorder) = Fixture::recorded_with(recorder, settings);
    recorder.mid_hold.store(true, Ordering::SeqCst);
    f.open_table_of(0, "users");
    f.pump_until(|f| f.app.table().is_some_and(|tab| tab.loaded() == 200));
    f.prefix('x');
    f.loaded();
    assert_eq!(f.rows_loaded(), 200, "the sent batch stays");
    assert!(
        f.app.table().unwrap().has_more,
        "the page ended early, so more rows can exist"
    );
    recorder.mid_hold.store(false, Ordering::SeqCst);
    f.grid();
    f.code(KeyCode::Char('m'));
    f.loaded();
    assert!(
        recorder
            .statements()
            .last()
            .unwrap()
            .ends_with("LIMIT 301 OFFSET 200")
    );
    assert_eq!(f.rows_loaded(), 500);
}

#[test]
fn the_counts_of_a_read_show_in_the_summary_while_the_page_loads() {
    // The sink sends a batch at 200 rows, so the page must be larger than that.
    let settings = Settings {
        page_size: 300,
        ..Settings::default()
    };
    let progress = Arc::new(ReadProgress::new(true));
    let recorder = Recorder {
        rows: 1_000,
        mid_rows: 250,
        progress: Some(progress.clone()),
        ..Recorder::default()
    };
    let (mut f, recorder) = Fixture::recorded_with(recorder, settings);
    recorder.mid_hold.store(true, Ordering::SeqCst);
    f.open_table_of(0, "users");
    f.pump_until(|f| f.app.table().is_some_and(|tab| tab.loaded() == 200));
    for _ in 0..3 {
        progress.add_scanned(1024);
    }
    progress.add_matched();
    let start = Instant::now();
    f.app.tick_at(start);
    for _ in 0..250 {
        progress.add_scanned(1024);
    }
    f.app.tick_at(start + Duration::from_secs(1));
    for (width, height) in [(80, 24), (120, 35)] {
        let text = f.screen_at(width, height);
        assert!(text.contains("loading · 253 messages scanned"), "{text}");
    }
    let wide = f.screen_at(120, 35);
    assert!(
        wide.contains("253 messages scanned · 1 matched · 250 msg/s · 253.0 KiB"),
        "{wide}"
    );
    recorder.mid_hold.store(false, Ordering::SeqCst);
    recorder.release.notify_one();
    f.loaded();
    let text = f.screen_at(120, 35);
    assert!(!text.contains("messages scanned"), "{text}");
    assert!(text.contains("300 rows loaded"), "{text}");
}

#[test]
fn a_page_can_be_larger_than_the_row_cap_of_the_consoles() {
    let settings = Settings {
        page_size: 1_500,
        row_cap: 1_000,
        ..Settings::default()
    };
    let (mut f, _) = Fixture::recorded_with(
        Recorder {
            rows: 2_000,
            ..Recorder::default()
        },
        settings,
    );
    f.open_table("users");
    assert_eq!(f.rows_loaded(), 1_500);
    assert!(f.app.table().unwrap().has_more);
}

#[test]
fn the_stop_button_works_too() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    recorder.hold.store(true, Ordering::SeqCst);
    f.open_table_of(0, "users");
    f.pump_until(|_| recorder.count() == 1);
    f.click_text("[Stop]");
    f.loaded();
    assert_eq!(f.rows_loaded(), 0);
    f.assert_sees("The load stopped");
}

#[test]
fn a_stopped_first_page_leaves_the_table_ready_for_a_new_apply() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    recorder.hold.store(true, Ordering::SeqCst);
    f.open_table_of(0, "users");
    f.pump_until(|_| recorder.count() == 1);
    f.prefix('x');
    f.loaded();
    recorder.hold.store(false, Ordering::SeqCst);
    f.focus_filter();
    f.apply();
    assert_eq!(f.rows_loaded(), 5);
}

#[test]
fn closing_a_table_tab_frees_its_rows_and_drops_its_filters() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 50,
        ..Recorder::default()
    });
    f.open_table("users");
    f.type_filter("a = 1");
    f.type_order("id");
    f.apply();
    f.assert_sees("Data 1/256 MiB");
    f.prefix('c');
    assert!(f.app.tables().is_empty());
    assert!(f.app.table().is_none());
    f.assert_sees("Data 0/256 MiB");
    // Reopening starts without filters or an order.
    f.open_table("users");
    let tab = f.app.table().unwrap();
    assert_eq!((tab.filter.text(), tab.order.text()), ("", ""));
    assert_eq!(
        recorder.statements().last().unwrap(),
        "SELECT * FROM \"public\".\"users\"\nLIMIT 101 OFFSET 0"
    );
}

#[test]
fn the_fields_stay_while_the_tab_stays_open() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.type_filter("a = 1");
    f.apply();
    f.prefix('p');
    f.prefix('n');
    let tab = f.app.table().unwrap();
    assert_eq!(tab.filter.text(), "a = 1");
    assert_eq!(tab.applied_filter(), "a = 1");
}
