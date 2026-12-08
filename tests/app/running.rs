//! Running statements, the margin, and the main loop.

use super::*;

#[test]
fn f5_runs_the_statement_at_the_cursor_and_the_grid_shows_it() {
    let mut f = Fixture::with(
        "run",
        KeyboardMode::Conventional,
        Settings::default(),
        "CREATE TABLE users(id, name); INSERT INTO users VALUES (1, 'Ana'), (2, 'Bruno');",
    );
    f.write("SELECT 1;\nSELECT id, name FROM users ORDER BY id;\nSELECT 3;");
    f.app.console_mut().editor.set_cursor(Index2::new(1, 4));
    f.press(key(KeyCode::F(5)));
    f.idle();

    f.assert_sees("id");
    f.assert_sees("name");
    f.assert_sees("Ana");
    f.assert_sees("Bruno");
    f.assert_sees("2 rows");
    assert_eq!(
        f.app.console_mut().results.len(),
        1,
        "only one statement ran"
    );
}

#[test]
fn ctrl_enter_runs_and_shift_f5_runs_the_script() {
    let mut f = Fixture::new("run-keys");
    f.write("SELECT 1;\nSELECT 2;");
    f.press(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL));
    f.idle();
    assert_eq!(f.app.console_mut().results.len(), 1);
    f.press(shift(KeyCode::F(5)));
    f.idle();
    assert_eq!(f.app.console_mut().results.len(), 2);
}

#[test]
fn the_prefix_runs_too() {
    let mut f = Fixture::new("run-prefix");
    f.write("SELECT 1;\nSELECT 2;");
    f.prefix('e');
    f.idle();
    assert_eq!(f.app.console_mut().results.len(), 1);
    f.prefix('s');
    f.idle();
    assert_eq!(f.app.console_mut().results.len(), 2);
}

#[test]
fn a_selection_has_priority_over_the_statement() {
    let mut f = Fixture::new("run-selection");
    f.write("SELECT 1, 2;");
    f.app.console_mut().editor.set_cursor(Index2::new(0, 0));
    for _ in 0..8 {
        f.press(shift(KeyCode::Right));
    }
    f.press(key(KeyCode::F(5)));
    f.idle();
    assert_eq!(f.app.console_mut().results[0].table.columns, ["1"]);
}

#[test]
fn a_cursor_outside_a_statement_runs_nothing_and_keeps_the_results() {
    let mut f = Fixture::new("outside");
    f.write("SELECT 1;\n\nSELECT 2;");
    f.app.console_mut().editor.set_cursor(Index2::new(0, 3));
    f.press(key(KeyCode::F(5)));
    f.idle();
    assert_eq!(f.app.console_mut().results.len(), 1);

    f.app.console_mut().editor.set_cursor(Index2::new(1, 0));
    f.press(key(KeyCode::F(5)));
    f.assert_sees("outside a statement");
    assert_eq!(
        f.app.console_mut().results.len(),
        1,
        "the refusal keeps the results"
    );
}

#[test]
fn an_empty_script_reports_that_it_has_no_statement() {
    let mut f = Fixture::new("empty-script");
    f.write("-- only a comment");
    f.press(KeyEvent::new(KeyCode::F(5), KeyModifiers::SHIFT));
    f.assert_sees("no statement");
}

#[test]
fn the_margin_shows_each_statement_state_and_the_error_message() {
    let mut f = Fixture::new("marks");
    f.run_script("SELECT 1;\nSELECT * FROM missing;\nSELECT 3;");
    let screen = f.screen();
    assert!(screen.contains("1 ✓ SELECT 1;"), "{screen}");
    assert!(screen.contains("2 ✗ SELECT * FROM missing;"), "{screen}");
    assert!(screen.contains("3 — SELECT 3;"), "{screen}");
    f.assert_sees("Error · no such table: missing");
    assert!(f.app.console_mut().showing_messages());
}

#[test]
fn an_edit_removes_the_mark_of_that_statement_only() {
    let mut f = Fixture::new("mark-edit");
    f.run_script("SELECT 1;\nSELECT 2;");
    f.app.console_mut().editor.set_cursor(Index2::new(1, 7));
    f.type_text("9");
    let screen = f.screen();
    assert!(screen.contains("1 ✓ SELECT 1;"), "{screen}");
    assert!(screen.contains("2   SELECT 9"), "{screen}");
    assert!(!screen.contains("2 ✓"), "{screen}");
}

#[test]
fn a_new_row_above_moves_the_mark_with_its_statement() {
    let mut f = Fixture::new("mark-move");
    f.run_script("SELECT 1;");
    f.app.console_mut().editor.set_cursor(Index2::new(0, 0));
    f.press(key(KeyCode::Enter));
    let screen = f.screen();
    assert!(screen.contains("2 ✓ SELECT 1;"), "{screen}");
}

#[test]
fn the_main_loop_waits_for_a_key_only_when_no_event_arrives() {
    let mut f = Fixture::new("key-wait");
    let waits = |app: &sqln::app::App| {
        let now = Instant::now();
        app.next_wakeup(now) > now
    };
    assert!(waits(&f.app));
    f.app.on_event(Event::Paste("SELECT 1;\n".repeat(2_000)));
    f.press(KeyEvent::new(KeyCode::F(5), KeyModifiers::SHIFT));
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut flowed = false;
    while f.app.console_mut().is_busy() {
        f.app.drain_events();
        flowed |= !waits(&f.app);
        assert!(Instant::now() < deadline, "the run did not end");
    }
    assert!(flowed);
    f.app.drain_events();
    f.app.drain_events();
    assert!(waits(&f.app));
}

#[test]
fn an_idle_main_loop_sleeps_up_to_its_limit() {
    let mut f = Fixture::new("idle-sleep");
    f.app.drain_events();
    let now = Instant::now();
    let next = f.app.next_wakeup(now);
    assert!(next > now, "{:?}", next - now);
    assert!(next <= now + Duration::from_millis(250), "{:?}", next - now);
}

#[test]
fn a_run_wakes_the_main_loop_and_redraws_its_clock() {
    let mut f = Fixture::new("run-wake");
    let (wake, woken) = std::sync::mpsc::sync_channel(64);
    f.app.wake().install(move || {
        let _ = wake.try_send(());
    });
    f.app.on_event(Event::Paste("SELECT 1;".into()));
    f.press(key(KeyCode::F(5)));
    assert!(f.app.console_mut().is_busy());
    // The clock of the run moves without a key.
    let now = Instant::now();
    assert!(f.app.next_wakeup(now) <= now + Duration::from_millis(100));
    // The events of the run wake the loop without a poll.
    assert!(woken.recv_timeout(Duration::from_secs(10)).is_ok());
    let deadline = Instant::now() + Duration::from_secs(10);
    while f.app.console_mut().is_busy() {
        let _ = woken.recv_timeout(Duration::from_millis(250));
        f.app.drain_events();
        assert!(Instant::now() < deadline, "the run did not end");
    }
}
