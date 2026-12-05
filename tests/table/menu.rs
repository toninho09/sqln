//! The menu and the page of `ctrl+w`.

use super::*;

impl Fixture {
    /// Presses `Ctrl+W Tab`, which opens the explorer page.
    fn open_explorer_page(&mut self) {
        self.press(ctrl('w'));
        self.code(KeyCode::Tab);
    }

    fn session_tabs(&self) -> usize {
        let tabs = self.app.tables().iter();
        tabs.filter(|tab| tab.shows_sessions()).count()
    }

    pub(super) fn menu_has(&self, row: &str) -> bool {
        let rows = crate::common::prefix_page(&self.app);
        rows.iter().any(|item| item == row)
    }
}

/// The rows of the first page that act only on a console.
const CONSOLE_ROWS: &[&str] = &[
    "e Run statement",
    "s Run script",
    "E Show the plan",
    "A Plan with a run",
    "f Format the SQL",
    "/ Comment the rows",
    "N Rename the tab",
    "m Auto or manual",
    "d Schema or database",
    "a Change connection",
];

#[test]
fn the_menu_of_a_console_of_a_server_lists_its_commands() {
    let (mut f, _) = Fixture::recorded(two_sessions());
    f.app.on_event(Event::Paste("SELECT 1;".to_owned()));
    for row in CONSOLE_ROWS.iter().chain(&["S Sessions"]) {
        assert!(f.menu_has(row), "{row}");
    }
}

#[test]
fn the_menu_of_a_table_leaves_out_the_commands_of_a_console() {
    let (mut f, _) = Fixture::recorded(two_sessions());
    f.open_table("users");
    for row in CONSOLE_ROWS {
        assert!(!f.menu_has(row), "{row}");
    }
    for row in [
        "hk Move the focus",
        "n Next tab",
        "c Close the tab",
        "S Sessions",
    ] {
        assert!(f.menu_has(row), "{row}");
    }
    f.press(ctrl('w'));
    f.assert_sees("Application");
    f.assert_not_sees("Transaction");
    f.code(KeyCode::Esc);
    f.focus_filter();
    for row in CONSOLE_ROWS {
        assert!(!f.menu_has(row), "{row}");
    }
    assert!(f.menu_has("hj Move the focus"));
}

#[test]
fn a_tab_without_filters_has_no_key_up_in_the_menu() {
    let (mut f, _) = Fixture::recorded(two_sessions());
    f.press(ctrl('w'));
    f.press(shift(KeyCode::Char('S')));
    f.loaded();
    assert!(f.menu_has("h Move the focus"));
}

#[test]
fn the_menu_of_the_explorer_keeps_the_sessions_of_the_row() {
    let (mut f, _) = Fixture::recorded(two_sessions());
    f.prefix('h');
    assert!(f.menu_has("S Sessions"));
    assert!(!f.menu_has("d Schema or database"));
}

#[test]
fn a_source_without_sessions_has_no_sessions_row() {
    let f = Fixture::sqlite(
        "menu-no-sessions.db",
        "CREATE TABLE users (id INT);",
        Settings::default(),
    );
    assert!(!f.menu_has("S Sessions"));
}

#[test]
fn the_stop_row_needs_a_run_and_replaces_the_run_rows() {
    let (mut f, recorder) = Fixture::recorded(Recorder::default());
    f.app
        .on_event(Event::Paste("SELECT 1 LIMIT 1 OFFSET 0;".to_owned()));
    assert!(!f.menu_has("x Stop"));
    assert!(f.menu_has("e Run statement"));
    recorder.hold.store(true, Ordering::SeqCst);
    f.code(KeyCode::F(5));
    f.pump_until(|f| f.app.console_mut().is_busy());
    assert!(f.menu_has("x Stop"));
    assert!(!f.menu_has("e Run statement"));
    f.prefix('h');
    assert!(f.menu_has("x Stop"), "the session stays occupied");
    recorder.hold.store(false, Ordering::SeqCst);
    recorder.release.notify_one();
    f.pump_until(|f| !f.app.console_mut().is_busy());
}

#[test]
fn ctrl_w_s_opens_the_sessions_of_the_connection_of_the_console() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    f.press(ctrl('w'));
    f.press(shift(KeyCode::Char('S')));
    f.loaded();
    assert_eq!(f.session_tabs(), 1);
    assert_eq!(session_reads(&recorder), 1);
}

#[test]
fn ctrl_w_s_uses_the_connection_of_a_table_tab() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    f.open_table("users");
    f.press(ctrl('w'));
    f.press(shift(KeyCode::Char('S')));
    f.loaded();
    assert_eq!(f.session_tabs(), 1);
    assert_eq!(session_reads(&recorder), 1);
}

#[test]
fn ctrl_w_s_refuses_a_source_without_sessions() {
    let mut f = Fixture::sqlite(
        "menu-sessions-sqlite.db",
        "CREATE TABLE users (id INT);",
        Settings::default(),
    );
    f.press(ctrl('w'));
    f.press(shift(KeyCode::Char('S')));
    assert!(f.app.tables().is_empty());
    f.assert_sees(sqln::ui::text::SESSIONS_REFUSED);
}

#[test]
fn the_page_runs_a_command_from_any_focus_on_the_row_of_the_explorer() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    crate::common::select_row(&mut f.app, 0, &[RowKind::Connection], "server");
    f.prefix('l');
    assert!(!f.app.hint().contains("Ctrl+W commands"), "the focus left");
    f.open_explorer_page();
    f.assert_sees("Ctrl+W · Explorer · server");
    f.press(shift(KeyCode::Char('S')));
    f.loaded();
    assert_eq!(f.session_tabs(), 1);
    assert_eq!(session_reads(&recorder), 1);
}

#[test]
fn the_page_keeps_the_keys_of_the_explorer() {
    let (mut f, _) = Fixture::recorded(two_sessions());
    crate::common::select_row(&mut f.app, 0, &[RowKind::Connection], "server");
    let consoles = f.app.consoles().len();
    f.open_explorer_page();
    f.code(KeyCode::Char('n'));
    f.assert_not_sees("Ctrl+W · Explorer");
    assert_eq!(f.app.consoles().len(), consoles + 1);
}

#[test]
fn the_delete_key_of_the_page_asks_first() {
    let (mut f, _) = Fixture::recorded(two_sessions());
    crate::common::select_row(&mut f.app, 0, &[RowKind::Connection], "server");
    f.open_explorer_page();
    f.code(KeyCode::Delete);
    f.assert_sees("Remove");
    assert_eq!(f.app.connections().len(), 1);
}

#[test]
fn esc_closes_the_page_and_runs_nothing() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    f.open_explorer_page();
    f.assert_sees("Ctrl+W · Explorer");
    f.code(KeyCode::Esc);
    f.assert_not_sees("Ctrl+W · Explorer");
    assert!(f.app.tables().is_empty());
    assert_eq!(recorder.count(), 0);
}

#[test]
fn a_key_without_a_command_on_the_row_closes_the_page() {
    let (mut f, recorder) = Fixture::recorded(two_sessions());
    crate::common::select_row(&mut f.app, 0, &[RowKind::Connection], "server");
    let before = recorder.count();
    f.open_explorer_page();
    // `g` acts only on a table or a view.
    f.code(KeyCode::Char('g'));
    f.assert_not_sees("Ctrl+W · Explorer");
    assert_eq!(recorder.count(), before);
}

#[test]
fn the_next_key_after_the_page_is_a_normal_key() {
    let (mut f, _) = Fixture::recorded(two_sessions());
    f.open_explorer_page();
    f.code(KeyCode::Esc);
    f.press(ctrl('w'));
    f.assert_sees("Tab explorer");
}

#[test]
fn the_keys_of_ctrl_w_keep_their_meaning_with_the_focus_in_the_explorer() {
    let (mut f, _) = Fixture::recorded(two_sessions());
    f.open_table("users");
    crate::common::select_row(&mut f.app, 0, &[RowKind::Connection], "server");
    let consoles = f.app.consoles().len();
    let before = f.app.tables()[0].opened;
    // `Ctrl+W n` is the next tab, and not the new console of the key `n`.
    f.prefix('n');
    f.app.drain_events();
    assert_eq!(f.app.consoles().len(), consoles);
    assert_eq!(f.app.tables()[0].opened, before);
    assert!(f.app.table().is_none(), "the next tab is the console");
}

#[test]
fn the_vim_mode_uses_its_own_key_in_the_page() {
    let (mut f, _) = Fixture::recorded_in(two_sessions(), Settings::default(), KeyboardMode::Vim);
    crate::common::select_row(&mut f.app, 0, &[RowKind::Connection], "server");
    assert!(crate::common::explorer_page(&f.app).contains(&"x Remove connection".to_owned()));
    f.open_explorer_page();
    f.code(KeyCode::Char('x'));
    f.assert_sees("Remove");
}
