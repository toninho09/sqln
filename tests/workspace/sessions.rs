//! Terminal sequences, sessions, and old catalog answers.

use super::*;

#[test]
fn a_name_from_the_database_cannot_send_terminal_sequences() {
    let mut f = Fixture::new("tree-escape", "CREATE TABLE \"bad\x1b[31mname\"(a);");
    f.navigator();
    f.code(KeyCode::Right);
    f.pump_tree("main");
    f.code(KeyCode::Down);
    f.code(KeyCode::Down);
    f.code(KeyCode::Right);
    f.pump_sees("bad");
    assert!(!f.screen().contains('\x1b'), "{}", f.screen());
}

#[test]
fn disconnect_closes_the_sessions_and_the_next_run_opens_one() {
    let (mut f, sessions) = kept_sessions(KeyboardMode::Conventional);
    f.navigator();
    f.code(KeyCode::Char('D'));
    f.assert_sees("no open session");
    f.prefix('l');
    f.run("SELECT 1;");
    f.pump_sees("● server");
    // The editor also reads the catalog, so this start can open two sessions.
    f.pump_until(|f| f.app.connections()[0].catalog().is_some());
    let opened = sessions.opened.load(Ordering::SeqCst);

    f.navigator();
    f.code(KeyCode::Char('D'));
    f.pump_sees("Disconnected.");
    f.assert_not_sees("● server");
    f.pump_until(|_| sessions.closed.load(Ordering::SeqCst) == opened);

    f.prefix('l');
    f.run("SELECT 2;");
    f.pump_sees("● server");
    assert!(sessions.opened.load(Ordering::SeqCst) > opened);
}

#[test]
fn an_old_catalog_answer_does_not_end_a_newer_read() {
    let (mut f, sessions) = kept_sessions(KeyboardMode::Conventional);
    hold_a_session_in_a_catalog_read(&mut f, &sessions);
    sessions.newer_catalog.store(true, Ordering::SeqCst);
    f.code(KeyCode::Char('r'));
    f.pump_until(|_| sessions.catalog_reads.load(Ordering::SeqCst) == 2);

    sessions.catalog_release.notify_one();
    std::thread::sleep(Duration::from_millis(100));
    f.app.drain_events();
    assert_eq!(
        f.app.connections()[0].catalog_state(),
        CatalogState::Loading
    );

    sessions.catalog_release.notify_one();
    f.pump_until(|f| f.app.connections()[0].catalog_state() == CatalogState::Loaded);
    assert!(has_new_table(&f));
}

#[test]
fn an_old_catalog_answer_does_not_replace_a_newer_read() {
    let (mut f, sessions) = kept_sessions(KeyboardMode::Conventional);
    hold_a_session_in_a_catalog_read(&mut f, &sessions);
    sessions.newer_catalog.store(true, Ordering::SeqCst);
    sessions.hold_catalog.store(false, Ordering::SeqCst);
    f.code(KeyCode::Char('r'));
    f.pump_until(|f| has_new_table(f));

    sessions.catalog_release.notify_one();
    std::thread::sleep(Duration::from_millis(100));
    f.app.drain_events();
    assert!(has_new_table(&f));
}

#[test]
fn disconnect_waits_for_a_session_in_use() {
    let (mut f, sessions) = kept_sessions(KeyboardMode::Conventional);
    hold_a_session_in_a_catalog_read(&mut f, &sessions);
    f.code(KeyCode::Char('D'));
    std::thread::sleep(Duration::from_millis(100));
    f.app.drain_events();
    f.assert_not_sees("Disconnected.");

    sessions.catalog_release.notify_one();
    f.pump_sees("Disconnected.");
    f.assert_not_sees("● server");
}

#[test]
fn a_session_that_stays_in_use_keeps_the_message_true() {
    let settings = Settings {
        stop_grace: Duration::from_millis(20),
        ..Settings::default()
    };
    let (mut f, sessions) = kept_sessions_with(KeyboardMode::Conventional, settings);
    hold_a_session_in_a_catalog_read(&mut f, &sessions);
    f.code(KeyCode::Char('D'));
    f.pump_sees("A session is still in use.");
    f.assert_not_sees("Disconnected.");

    sessions.catalog_release.notify_one();
    f.pump_until(|f| !f.sees("● server"));
}
