//! The hints of a table.

use super::*;

#[test]
fn a_table_of_many_rows_keeps_copy_and_find_at_the_minimum_width() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 250,
        ..Recorder::default()
    });
    f.open_table("users");
    let hints = f.hints_at(80);
    assert!(
        hints.starts_with("Ctrl+C copy  Enter value  Ctrl+F find"),
        "{hints}"
    );
    assert!(hints.ends_with("Ctrl+P commands"), "{hints}");
}

impl Fixture {
    pub(super) fn hints_at(&mut self, width: u16) -> String {
        self.screen_at(width, 24)
            .lines()
            .last()
            .unwrap()
            .trim()
            .to_owned()
    }
}

#[test]
fn a_busy_table_puts_the_stop_key_first() {
    let (mut f, recorder) = Fixture::recorded(Recorder::default());
    recorder.hold.store(true, Ordering::SeqCst);
    crate::common::open_table(&mut f.app, 0, "users");
    f.pump_until(|f| f.app.table().is_some_and(|tab| tab.is_busy()));
    let row = f.hints_at(80);
    assert!(row.starts_with("Ctrl+W x stop"), "{row}");
    recorder.hold.store(false, Ordering::SeqCst);
    recorder.release.notify_one();
    f.loaded();
    let row = f.hints_at(100);
    assert!(!row.contains("stop"), "{row}");
}

#[test]
fn a_busy_filter_field_shows_the_stop_key() {
    let (mut f, recorder) = Fixture::recorded(Recorder::default());
    f.open_table("users");
    f.focus_filter();
    recorder.hold.store(true, Ordering::SeqCst);
    f.code(KeyCode::Enter);
    f.pump_until(|f| f.app.table().is_some_and(|tab| tab.is_busy()));
    let row = f.hints_at(80);
    assert!(row.starts_with("Ctrl+W x stop"), "{row}");
    recorder.hold.store(false, Ordering::SeqCst);
    recorder.release.notify_one();
    f.loaded();
}

#[test]
fn a_busy_result_of_a_console_shows_the_stop_key() {
    let (mut f, recorder) = Fixture::recorded(Recorder::default());
    f.app
        .on_event(Event::Paste("SELECT 1 LIMIT 1 OFFSET 0;".to_owned()));
    recorder.hold.store(true, Ordering::SeqCst);
    f.code(KeyCode::F(5));
    f.pump_until(|f| f.app.console_mut().is_busy());
    f.prefix('j');
    let row = f.hints_at(80);
    assert!(row.starts_with("Ctrl+W x stop"), "{row}");
    recorder.hold.store(false, Ordering::SeqCst);
    recorder.release.notify_one();
    f.pump_until(|f| !f.app.console_mut().is_busy());
}

#[test]
fn a_table_without_more_rows_hides_the_commands_of_more_rows() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 3,
        ..Recorder::default()
    });
    f.open_table("users");
    let row = f.hints_at(100);
    assert!(!row.contains("m more"), "{row}");
    assert!(!row.contains("] page"), "{row}");
    assert!(row.contains("i struct"), "{row}");
}

#[test]
fn a_table_with_more_rows_shows_the_commands_of_more_rows() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 250,
        ..Recorder::default()
    });
    f.open_table("users");
    let row = f.hints_at(100);
    assert!(row.contains("m more  ] page"), "{row}");
    assert!(f.hints_at(160).contains("i struct"));
}

#[test]
fn a_table_without_rows_hides_the_commands_of_a_row() {
    let (mut f, _) = Fixture::recorded(Recorder::default());
    f.open_table("users");
    let row = f.hints_at(100);
    assert!(row.contains("f where"), "{row}");
    for command in ["sort", "copy", "value", "find"] {
        assert!(!row.contains(command), "{command}: {row}");
    }
}

#[test]
fn a_table_shows_the_find_key_with_rows() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 3,
        ..Recorder::default()
    });
    f.open_table("users");
    let row = f.hints_at(120);
    assert!(row.contains("Ctrl+F find"), "{row}");
}

#[test]
fn a_structure_tab_hides_the_load_key_without_more_rows() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 3,
        ..Recorder::default()
    });
    f.structure_of_table("users");
    let row = f.hints_at(100);
    assert!(!row.contains("m more"), "{row}");
    assert!(row.starts_with("Ctrl+C copy"), "{row}");
    assert!(row.contains("] section"), "{row}");
}

#[test]
fn a_connection_shows_the_disconnect_key_only_with_sessions() {
    let (mut f, _) = Fixture::recorded(Recorder::default());
    crate::common::select_row(&mut f.app, 0, &[RowKind::Connection], "server");
    let disconnect = "D Disconnect".to_owned();
    assert!(!crate::common::explorer_page(&f.app).contains(&disconnect));
    f.open_table("users");
    crate::common::select_row(&mut f.app, 0, &[RowKind::Connection], "server");
    assert!(crate::common::explorer_page(&f.app).contains(&disconnect));
}

#[test]
fn a_redis_row_hides_the_structure_key() {
    let (mut f, _) = Fixture::recorded(Recorder {
        redis: true,
        ..Recorder::default()
    });
    crate::common::select_row(&mut f.app, 0, &[RowKind::Schema], "public");
    let page = crate::common::explorer_page(&f.app);
    assert!(
        !page.contains(&"i Show the structure".to_owned()),
        "{page:?}"
    );
    assert!(!page.contains(&"S Sessions".to_owned()), "{page:?}");
    assert!(!page.contains(&"d ER diagram".to_owned()), "{page:?}");
    assert!(!f.menu_has("D ER diagram"));
    // The key keeps its action, and the status line gives the reason.
    f.code(KeyCode::Char('d'));
    assert!(f.app.diagrams().is_empty());
    f.assert_sees("This source has no diagram");
}
