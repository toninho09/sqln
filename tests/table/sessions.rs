//! Sessions and lock waits.

use super::*;

impl Fixture {
    fn open_sessions(&mut self) {
        crate::common::select_row(&mut self.app, 0, &[RowKind::Schema], "public");
        self.press(shift(KeyCode::Char('S')));
        self.loaded();
    }

    /// Answers the question with its second option.
    fn confirm(&mut self) {
        self.code(KeyCode::Right);
        self.code(KeyCode::Enter);
    }
}

fn signals(recorder: &Recorder) -> Vec<String> {
    let statements = recorder.statements();
    statements
        .into_iter()
        .filter(|sql| sql.contains("_backend(") && !sql.contains("pg_stat_activity"))
        .collect()
}

#[test]
fn the_key_opens_a_tab_with_the_sessions_of_the_server() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    f.open_sessions();
    assert_eq!(session_reads(&recorder), 1);
    let screen = f.screen();
    assert!(screen.contains("server (sessions)"), "{screen}");
    assert!(screen.contains("name1"), "{screen}");
}

#[test]
fn a_second_key_gives_the_focus_to_the_open_tab() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    f.open_sessions();
    f.open_sessions();
    assert_eq!(f.app.tables().len(), 1);
    assert_eq!(session_reads(&recorder), 1);
}

#[test]
fn a_source_without_sessions_refuses_with_a_reason() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        redis: true,
        ..Recorder::default()
    });
    crate::common::select_row(&mut f.app, 0, &[RowKind::Schema], "public");
    f.press(shift(KeyCode::Char('S')));
    assert!(f.app.tables().is_empty());
    assert_eq!(recorder.count(), 0);
    f.assert_sees(sqln::ui::text::SESSIONS_REFUSED);
}

#[test]
fn sqlite_refuses_the_sessions_with_a_reason() {
    let mut f = Fixture::sqlite(
        "sessions-sqlite.db",
        "CREATE TABLE users (id INT);",
        Settings::default(),
    );
    f.press(ctrl('w'));
    f.code(KeyCode::Char('h'));
    f.press(shift(KeyCode::Char('S')));
    assert!(f.app.tables().is_empty());
    f.assert_sees(sqln::ui::text::SESSIONS_REFUSED);
}

#[test]
fn a_cancel_asks_first_and_then_reads_the_sessions_again() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    f.open_sessions();
    f.code(KeyCode::Char('q'));
    let screen = f.screen();
    assert!(screen.contains("Session 0 of name0."), "{screen}");
    assert!(screen.contains("The query stops"), "{screen}");
    assert!(signals(&recorder).is_empty(), "the question comes first");

    f.confirm();
    f.loaded();
    assert_eq!(
        signals(&recorder),
        ["SELECT pg_catalog.pg_cancel_backend(0)"]
    );
    assert_eq!(session_reads(&recorder), 2);
    f.assert_sees(sqln::ui::text::SESSION_SIGNAL_SENT);
}

#[test]
fn the_end_of_a_session_uses_the_row_of_the_cursor() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    f.open_sessions();
    f.code(KeyCode::Down);
    f.press(shift(KeyCode::Char('K')));
    let screen = f.screen();
    assert!(screen.contains("Session 1 of name1."), "{screen}");
    assert!(screen.contains("The session closes"), "{screen}");
    f.confirm();
    f.loaded();
    assert_eq!(
        signals(&recorder),
        ["SELECT pg_catalog.pg_terminate_backend(1)"]
    );
}

// ---------------------------------------------------------------------------
// The lock waits of a server.

fn lock_reads(recorder: &Recorder) -> usize {
    let statements = recorder.statements();
    statements
        .iter()
        .filter(|sql| sql.contains("pg_blocking_pids"))
        .count()
}

impl Fixture {
    fn open_locks(&mut self) {
        crate::common::select_row(&mut self.app, 0, &[RowKind::Schema], "public");
        self.press(shift(KeyCode::Char('L')));
        self.loaded();
    }
}

#[test]
fn the_key_opens_a_tab_with_the_lock_waits_of_the_server() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    f.open_locks();
    assert_eq!(lock_reads(&recorder), 1);
    assert_eq!(recorder.count(), 1, "{:?}", recorder.statements());
    let screen = f.screen();
    assert!(screen.contains("server (locks)"), "{screen}");
    assert!(screen.contains("server · lock waits"), "{screen}");
    assert!(screen.contains("name1"), "{screen}");
    f.open_locks();
    assert_eq!(f.app.tables().len(), 1);
    assert_eq!(lock_reads(&recorder), 1);
}

#[test]
fn the_question_names_the_chain_of_waits_only_for_a_session_in_a_line() {
    use sqln::ui::text::session_signal_body;
    let end = sqln::structure::SessionSignal::EndSession;
    let line = session_signal_body(end, 7, "ana", "UPDATE t", true, Some("5 > 7 > 9"));
    assert!(
        line.contains("It is in the chain of waits 5 > 7 > 9."),
        "{line}"
    );
    let pair = session_signal_body(end, 5, "ana", "UPDATE t", true, Some("5 > 7"));
    assert!(!pair.contains("chain of waits"), "{pair}");
    let none = session_signal_body(end, 5, "ana", "UPDATE t", true, None);
    assert!(!none.contains("chain of waits"), "{none}");
}

#[test]
fn the_end_of_a_blocking_session_names_it_and_reads_the_waits_again() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    f.open_locks();
    f.code(KeyCode::Down);
    f.press(shift(KeyCode::Char('K')));
    let screen = f.screen();
    assert!(screen.contains("Blocking session 1 of name1."), "{screen}");
    assert!(signals(&recorder).is_empty(), "the question comes first");
    f.confirm();
    f.loaded();
    assert_eq!(
        signals(&recorder),
        ["SELECT pg_catalog.pg_terminate_backend(1)"]
    );
    assert_eq!(lock_reads(&recorder), 2);
    f.assert_sees(sqln::ui::text::SESSION_SIGNAL_SENT);
}

#[test]
fn the_lock_waits_fit_the_smallest_terminal() {
    let (mut f, _) = Fixture::recorded(two_sessions());
    f.open_locks();
    let screen = f.screen_at(80, 24);
    assert!(screen.contains("(locks)"), "{screen}");
}

#[test]
fn sqlite_refuses_the_lock_waits_with_a_reason() {
    let mut f = Fixture::sqlite(
        "locks-sqlite.db",
        "CREATE TABLE users (id INT);",
        Settings::default(),
    );
    f.press(ctrl('w'));
    f.code(KeyCode::Char('h'));
    f.press(shift(KeyCode::Char('L')));
    assert!(f.app.tables().is_empty());
    f.assert_sees(sqln::ui::text::LOCKS_REFUSED);
}

#[test]
fn the_palette_opens_the_lock_waits_of_the_connection() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    crate::common::select_row(&mut f.app, 0, &[RowKind::Schema], "public");
    f.press(ctrl('p'));
    f.type_text("lock waits");
    f.code(KeyCode::Enter);
    f.loaded();
    assert_eq!(lock_reads(&recorder), 1);
    assert!(f.app.table().is_some_and(|tab| tab.shows_locks()));
}

#[test]
fn the_cancel_option_of_the_question_sends_nothing() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    f.open_sessions();
    f.press(shift(KeyCode::Char('K')));
    f.code(KeyCode::Enter);
    f.loaded();
    assert!(signals(&recorder).is_empty());
    assert_eq!(session_reads(&recorder), 1);
}

#[test]
fn a_session_that_ended_first_gives_a_note() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 1,
        signal_answer: Some("f"),
        ..Recorder::default()
    });
    f.open_sessions();
    f.press(shift(KeyCode::Char('K')));
    f.confirm();
    f.loaded();
    assert_eq!(signals(&recorder).len(), 1);
    assert_eq!(session_reads(&recorder), 2);
    f.assert_sees(sqln::ui::text::SESSION_GONE);
}

#[test]
fn a_refused_signal_shows_the_error_and_keeps_the_rows() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    f.open_sessions();
    *recorder.fail_when.lock().unwrap() = Some("pg_terminate_backend(".to_owned());
    f.press(shift(KeyCode::Char('K')));
    f.confirm();
    f.loaded();
    assert_eq!(session_reads(&recorder), 1, "an error reads nothing");
    let screen = f.screen();
    assert!(screen.contains("syntax error near the filter"), "{screen}");
    assert!(screen.contains("name1"), "{screen}");
}

#[test]
fn a_failed_list_of_statements_says_what_the_server_needs() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    *recorder.fail_when.lock().unwrap() = Some("pg_stat_statements".to_owned());
    f.press(ctrl('w'));
    f.press(shift(KeyCode::Char('W')));
    f.loaded();
    let screen = f.screen_at(100, 40);
    assert!(screen.contains("shared_preload_libraries"), "{screen}");
    assert!(screen.contains("syntax error near the filter"), "{screen}");
}

#[test]
fn a_failed_list_of_statements_without_the_source_adds_no_setup() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    *recorder.fail_when.lock().unwrap() = Some("LIMIT 200".to_owned());
    f.press(ctrl('w'));
    f.press(shift(KeyCode::Char('W')));
    f.loaded();
    let screen = f.screen_at(100, 40);
    assert!(screen.contains("syntax error near the filter"), "{screen}");
    assert!(!screen.contains("shared_preload_libraries"), "{screen}");
}

#[test]
fn a_busy_tab_refuses_a_signal_before_the_question() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    f.open_sessions();
    recorder.hold.store(true, Ordering::SeqCst);
    f.press(shift(KeyCode::Char('R')));
    f.press(shift(KeyCode::Char('K')));
    f.assert_not_sees("Session 0");
    f.assert_sees(sqln::ui::text::TABLE_BUSY);
    recorder.hold.store(false, Ordering::SeqCst);
    recorder.release.notify_one();
    f.loaded();
    assert!(signals(&recorder).is_empty());
}

#[test]
fn a_tab_out_of_sight_reads_the_sessions_when_it_comes_back() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    f.open_sessions();
    recorder.hold.store(true, Ordering::SeqCst);
    f.press(shift(KeyCode::Char('K')));
    f.confirm();
    f.prefix('n');
    recorder.hold.store(false, Ordering::SeqCst);
    recorder.release.notify_one();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !f.app.tables()[0].pending {
        f.app.drain_events();
        assert!(Instant::now() < deadline, "the signal did not end");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(session_reads(&recorder), 1);
    f.prefix('n');
    f.loaded();
    assert_eq!(session_reads(&recorder), 2);
}

#[test]
fn a_read_only_connection_refuses_the_signals() {
    let settings = Settings {
        read_only: true,
        ..Settings::default()
    };
    let (mut f, recorder) = Fixture::recorded_with(two_sessions(), settings);
    f.open_sessions();
    let screen = f.screen();
    assert!(!screen.contains("end session"), "{screen}");
    f.press(shift(KeyCode::Char('K')));
    f.code(KeyCode::Char('q'));
    assert!(signals(&recorder).is_empty());
    f.assert_sees(sqln::ui::text::SESSIONS_READ_ONLY);
}

#[test]
fn the_keys_of_a_session_do_nothing_in_a_table() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    f.open_table("users");
    f.press(shift(KeyCode::Char('K')));
    f.code(KeyCode::Char('q'));
    f.assert_not_sees("Session 0");
    assert!(signals(&recorder).is_empty());
}

#[test]
fn the_hints_of_a_sessions_tab_name_its_keys() {
    let (mut f, _) = Fixture::recorded(two_sessions());
    f.open_sessions();
    let hint = f.app.hint();
    assert!(hint.contains("cancel query"), "{hint}");
    assert!(hint.contains("end session"), "{hint}");
    assert!(hint.contains("reload"), "{hint}");
    assert!(!hint.contains("struct"), "{hint}");
}

#[test]
fn the_reload_key_reads_a_tab_without_a_filter_again() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    f.open_sessions();
    f.press(shift(KeyCode::Char('R')));
    f.loaded();
    assert_eq!(session_reads(&recorder), 2);
}

#[test]
fn the_reload_key_does_nothing_in_a_table_with_a_filter() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    f.open_table("users");
    let before = recorder.count();
    f.press(shift(KeyCode::Char('R')));
    f.loaded();
    assert_eq!(recorder.count(), before);
    assert!(!f.app.hint().contains("reload"));
}

// ---------------------------------------------------------------------------
// The monitor lists: running queries, table sizes, and unused indexes.

fn reads(recorder: &Recorder, word: &str) -> usize {
    let statements = recorder.statements();
    statements.iter().filter(|sql| sql.contains(word)).count()
}

impl Fixture {
    /// Runs a command of the palette in the connection of the schema row.
    fn palette(&mut self, text: &str) {
        crate::common::select_row(&mut self.app, 0, &[RowKind::Schema], "public");
        self.press(ctrl('p'));
        self.type_text(text);
        self.code(KeyCode::Enter);
        self.loaded();
    }
}

#[test]
fn the_chords_open_each_monitor_list_once() {
    for (key, word, title, kind) in [
        (
            'Q',
            "a.state = 'active'",
            "server · running queries",
            "(queries)",
        ),
        (
            'Z',
            "pg_total_relation_size",
            "server · table sizes",
            "(sizes)",
        ),
        (
            'U',
            "idx_scan = 0",
            "server · unused indexes",
            "(unused indexes)",
        ),
        (
            'W',
            "pg_stat_statements",
            "server · slowest statements",
            "(statements)",
        ),
    ] {
        let (mut f, recorder) = Fixture::recorded(two_sessions());
        crate::common::select_row(&mut f.app, 0, &[RowKind::Schema], "public");
        for _ in 0..2 {
            f.press(ctrl('w'));
            f.press(shift(KeyCode::Char(key)));
            f.loaded();
        }
        assert_eq!(f.app.tables().len(), 1, "{key}");
        assert_eq!(
            reads(&recorder, word),
            1,
            "{key} {:?}",
            recorder.statements()
        );
        let screen = f.screen();
        assert!(screen.contains(title), "{key}\n{screen}");
        assert!(screen.contains(kind), "{key}\n{screen}");
    }
}

#[test]
fn the_palette_opens_the_running_queries_and_they_take_a_signal() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    f.palette("running queries");
    assert_eq!(reads(&recorder, "a.state = 'active'"), 1);
    assert!(f.app.table().is_some_and(|tab| tab.takes_signals()));
    f.code(KeyCode::Char('q'));
    let screen = f.screen();
    assert!(screen.contains("Session 0 of name0."), "{screen}");
    f.confirm();
    f.loaded();
    assert_eq!(
        signals(&recorder),
        ["SELECT pg_catalog.pg_cancel_backend(0)"]
    );
    assert_eq!(reads(&recorder, "a.state = 'active'"), 2);
}

#[test]
fn the_sizes_and_the_unused_indexes_take_no_signal() {
    for text in ["table sizes", "unused indexes", "statements"] {
        let (mut f, recorder) = Fixture::recorded(two_sessions());
        f.palette(text);
        assert!(
            f.app.table().is_some_and(|tab| !tab.takes_signals()),
            "{text}"
        );
        f.code(KeyCode::Char('q'));
        assert!(signals(&recorder).is_empty(), "{text}");
    }
}

#[test]
fn the_monitor_lists_fit_the_smallest_terminal() {
    let (mut f, _) = Fixture::recorded(two_sessions());
    f.palette("table sizes");
    let screen = f.screen_at(80, 24);
    assert!(screen.contains("(sizes)"), "{screen}");
}

#[test]
fn sqlite_refuses_each_monitor_list_with_a_reason() {
    for (key, reason) in [
        ('Q', sqln::ui::text::QUERIES_REFUSED),
        ('Z', sqln::ui::text::TABLE_SIZES_REFUSED),
        ('U', sqln::ui::text::UNUSED_INDEXES_REFUSED),
        ('W', sqln::ui::text::STATEMENTS_REFUSED),
    ] {
        let mut f = Fixture::sqlite(
            "monitor-sqlite.db",
            "CREATE TABLE users (id INT);",
            Settings::default(),
        );
        f.press(ctrl('w'));
        f.code(KeyCode::Char('h'));
        f.press(ctrl('w'));
        f.press(shift(KeyCode::Char(key)));
        assert!(f.app.tables().is_empty(), "{key}");
        f.assert_sees(reason);
    }
}

#[test]
fn the_keys_of_the_explorer_open_each_monitor_list_once() {
    for (key, word, kind) in [
        ('Q', "a.state = 'active'", "(queries)"),
        ('Z', "pg_total_relation_size", "(sizes)"),
        ('U', "idx_scan = 0", "(unused indexes)"),
        ('W', "pg_stat_statements", "(statements)"),
    ] {
        let (mut f, recorder) = Fixture::recorded(two_sessions());
        crate::common::select_row(&mut f.app, 0, &[RowKind::Schema], "public");
        for _ in 0..2 {
            f.press(shift(KeyCode::Char(key)));
            f.loaded();
        }
        assert_eq!(f.app.tables().len(), 1, "{key}");
        assert_eq!(reads(&recorder, word), 1, "{key}");
        let screen = f.screen();
        assert!(screen.contains(kind), "{key}\n{screen}");
    }
}

#[test]
fn sqlite_refuses_the_keys_of_the_explorer_with_a_reason() {
    for (key, reason) in [
        ('Q', sqln::ui::text::QUERIES_REFUSED),
        ('Z', sqln::ui::text::TABLE_SIZES_REFUSED),
        ('U', sqln::ui::text::UNUSED_INDEXES_REFUSED),
        ('W', sqln::ui::text::STATEMENTS_REFUSED),
    ] {
        let mut f = Fixture::sqlite(
            "monitor-keys-sqlite.db",
            "CREATE TABLE users (id INT);",
            Settings::default(),
        );
        f.press(ctrl('w'));
        f.code(KeyCode::Char('h'));
        f.press(shift(KeyCode::Char(key)));
        assert!(f.app.tables().is_empty(), "{key}");
        f.assert_sees(reason);
    }
}
