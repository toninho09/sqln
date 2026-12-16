//! The tabs of tables.

use super::*;

#[test]
fn enter_on_a_table_opens_a_tab_and_loads_the_first_page() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 250,
        ..Recorder::default()
    });
    f.open_table("users");
    assert_eq!(f.app.tables().len(), 1);
    assert!(f.app.table().is_some());
    assert_eq!(f.rows_loaded(), 100);
    assert_eq!(
        recorder.statements(),
        ["SELECT * FROM \"public\".\"users\"\nLIMIT 101 OFFSET 0"]
    );
    f.assert_sees("users (table)");
    f.assert_sees("server · public.users · table");
    f.assert_sees("100 rows loaded · more rows available");
    f.assert_sees("name0");
    f.assert_not_sees("name100");
}

#[test]
fn the_tabs_of_consoles_and_tables_share_one_row() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    let screen = f.screen();
    let tabs = screen.lines().next().unwrap();
    assert!(
        tabs.contains("console-1") && tabs.contains("users (table)"),
        "{tabs}"
    );
    // `Ctrl+W p` and `Ctrl+W n` cycle through both kinds.
    f.prefix('p');
    assert!(f.app.table().is_none());
    f.prefix('n');
    assert!(f.app.table().is_some());
    f.prefix('n');
    assert!(f.app.table().is_none());
}

#[test]
fn a_click_on_a_tab_switches_between_a_console_and_a_table() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.click_text("console-1");
    assert!(f.app.table().is_none());
    f.click_text("users (table)");
    assert!(f.app.table().is_some());
}

#[test]
fn a_view_opens_with_a_label_that_names_it() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 3,
        ..Recorder::default()
    });
    f.open_table("active_users");
    f.assert_sees("active_users (view)");
    f.assert_sees("server · public.active_users · view");
    assert!(recorder.statements()[0].contains("\"active_users\""));
}

#[test]
fn opening_an_open_table_selects_its_tab() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.prefix('p');
    assert!(f.app.table().is_none());
    f.open_table_of(0, "users");
    assert!(f.app.table().is_some());
    assert_eq!(f.app.tables().len(), 1, "no second tab");
    assert_eq!(recorder.count(), 1, "no second query");
    assert!(!f.app.navigator_focused());
}

#[test]
fn tables_with_the_same_name_in_two_connections_are_two_tabs() {
    let mut f = Fixture::two_files("same-one", "same-two", &numbered(3));
    f.open_table_of(0, "t");
    f.loaded();
    f.open_table_of(1, "t");
    f.loaded();
    assert_eq!(f.app.tables().len(), 2);
    assert_ne!(f.app.tables()[0].connection, f.app.tables()[1].connection);
}

#[test]
fn a_double_click_opens_a_table_and_one_click_does_not() {
    let mut f = Fixture::sqlite("double-click", &numbered(3), Settings::default());
    f.prefix('h');
    f.code(KeyCode::Right);
    f.pump_until(|f| f.app.connections()[0].catalog().is_some());
    f.code(KeyCode::Down);
    f.code(KeyCode::Down);
    f.code(KeyCode::Right);
    f.assert_sees("▸ t");
    // The mark of a row opens its columns, so the clicks hit the name.
    let screen = f.screen();
    let (row, line) = screen
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains("▸ t"))
        .unwrap();
    let column = line.chars().position(|c| c == '▸').unwrap() as u16 + 3;
    f.click(column, row as u16);
    assert!(f.app.tables().is_empty(), "one click only selects");
    f.click(column, row as u16);
    assert_eq!(f.app.tables().len(), 1, "the second click opens the table");
}

#[test]
fn right_still_opens_the_columns_of_a_table_in_the_navigator() {
    let mut f = Fixture::sqlite("columns", &numbered(3), Settings::default());
    f.prefix('h');
    f.code(KeyCode::Right);
    f.pump_until(|f| f.app.connections()[0].catalog().is_some());
    f.code(KeyCode::Down);
    f.code(KeyCode::Down);
    f.code(KeyCode::Right);
    f.code(KeyCode::Down);
    f.code(KeyCode::Right);
    f.pump_until(|f| f.sees_text("name"));
    assert!(f.app.tables().is_empty());
}

#[test]
fn removing_a_connection_closes_its_tables() {
    let mut f = Fixture::sqlite("real-remove", &numbered(3), Settings::default());
    f.open_table("t");
    f.assert_sees("Data 1/256 MiB");
    f.prefix('h');
    for _ in 0..4 {
        f.code(KeyCode::Up);
    }
    f.code(KeyCode::Delete);
    f.click_text("[Remove]");
    assert!(f.app.tables().is_empty());
    assert!(f.app.table().is_none());
    f.assert_sees("Data 0/256 MiB");
}

#[test]
fn closing_the_last_console_while_a_table_is_open_keeps_the_table() {
    let mut f = Fixture::sqlite("real-last", &numbered(3), Settings::default());
    f.open_table("t");
    f.prefix('p');
    assert!(f.app.table().is_none());
    f.prefix('c');
    assert!(!f.app.should_quit());
    assert!(f.app.table().is_some(), "the table is on screen");
    f.assert_not_sees("console-");
    // The close of the last tab shows the home screen.
    f.prefix('c');
    assert!(f.app.home());
    assert!(!f.app.should_quit());
}

#[test]
fn a_new_console_takes_the_place_after_the_tables_that_opened_before_it() {
    let mut f = Fixture::sqlite("real-order", &numbered(3), Settings::default());
    f.open_table("t");
    f.prefix('p');
    f.prefix('c');
    f.assert_not_sees("console-");
    f.prefix('h');
    f.code(KeyCode::Up);
    f.code(KeyCode::Up);
    f.code(KeyCode::Up);
    f.code(KeyCode::Char('n'));
    assert!(f.app.table().is_none(), "the new console is on screen");
    let screen = f.screen();
    let tabs = screen
        .lines()
        .find(|line| line.contains("console-"))
        .unwrap();
    assert!(
        tabs.find("(table)").unwrap() < tabs.find("console-").unwrap(),
        "{tabs}"
    );
    f.prefix('c');
    assert!(!f.app.should_quit(), "the table stays open");
}

#[test]
fn the_tab_row_keeps_the_order_of_opening_with_consoles_and_tables_mixed() {
    let mut f = Fixture::sqlite("real-mix", &numbered(3), Settings::default());
    f.open_table("t");
    f.prefix('p');
    f.prefix('h');
    f.code(KeyCode::Up);
    f.code(KeyCode::Up);
    f.code(KeyCode::Up);
    f.code(KeyCode::Char('n'));
    let screen = f.screen();
    let tabs = screen
        .lines()
        .find(|line| line.contains("console-1"))
        .unwrap();
    let (first, table, second) = (
        tabs.find("console-1").unwrap(),
        tabs.find(" t").unwrap(),
        tabs.find("console-2").unwrap(),
    );
    assert!(first < table && table < second, "{tabs}");
    // The next tab follows the row, not the kind of the tab.
    f.prefix('p');
    assert!(f.app.table().is_some(), "the table is between the consoles");
    f.prefix('p');
    assert_eq!(f.app.console().name, "console-1");
}

#[test]
fn load_more_waits_for_a_free_connection_when_the_pool_is_full() {
    let settings = Settings {
        max_connections: 1,
        ..Settings::default()
    };
    let mut f = Fixture::sqlite("real-pool", &numbered(150), settings);
    f.open_table("t");
    f.assert_sees("Pool 0/1");
    // The console holds the only session with an open transaction.
    f.prefix('p');
    f.prefix('m');
    f.press(KeyEvent::new(KeyCode::F(5), KeyModifiers::SHIFT));
    f.app.on_event(Event::Paste("SELECT 1;".to_owned()));
    f.press(KeyEvent::new(KeyCode::F(5), KeyModifiers::SHIFT));
    f.pump_until(|f| !f.app.console().is_busy() && f.app.console().in_transaction());
    f.prefix('n');
    f.grid();
    f.code(KeyCode::Char('m'));
    f.pump_until(|f| f.sees_text("waiting for a connection"));
    assert_eq!(
        f.rows_loaded(),
        100,
        "the first page stays while the next one waits"
    );
    f.assert_sees("Pool 1/1");
    // A rollback frees the session, and the page loads.
    f.prefix('p');
    f.prefix('R');
    f.pump_until(|f| !f.app.console().in_transaction());
    f.prefix('n');
    f.loaded();
    assert_eq!(f.rows_loaded(), 150);
}

#[test]
fn a_catalog_that_changes_while_a_table_is_open_keeps_its_rows() {
    let mut f = Fixture::sqlite("real-refresh", &numbered(3), Settings::default());
    f.open_table("t");
    f.prefix('h');
    f.code(KeyCode::Char('r'));
    f.pump_until(|f| f.app.connections()[0].catalog().is_some());
    assert_eq!(f.app.tables().len(), 1);
    assert_eq!(f.rows_loaded(), 3);
}

impl Fixture {
    /// Clicks the close mark of a tab.
    pub(super) fn close_tab(&mut self, name: &str) {
        let screen = self.screen();
        let tabs = screen.lines().next().unwrap();
        let start = tabs[..tabs.find(name).unwrap()].chars().count();
        let column = start + name.chars().count() + 1;
        assert_eq!(tabs.chars().nth(column), Some('X'), "{tabs}");
        self.click(column as u16, 0);
    }
}

#[test]
fn the_close_mark_closes_the_table_on_screen() {
    let mut f = Fixture::sqlite("close-table", &numbered(3), Settings::default());
    f.open_table("t");
    f.close_tab("t (table)");
    assert!(f.app.tables().is_empty());
    assert!(f.app.table().is_none());
    assert_eq!(f.app.console().name, "console-1");
    assert!(!f.app.should_quit());
}

#[test]
fn the_close_mark_closes_a_table_that_is_not_on_screen() {
    let mut f = Fixture::sqlite("close-hidden-table", &numbered(3), Settings::default());
    f.open_table("t");
    f.click_text("console-1");
    assert!(f.app.table().is_none());
    f.close_tab("t (table)");
    assert!(f.app.tables().is_empty());
    assert_eq!(f.app.console().name, "console-1");
}

#[test]
fn the_close_mark_of_a_console_keeps_the_table_on_screen() {
    let mut f = Fixture::sqlite("close-console-of-table", &numbered(3), Settings::default());
    f.open_table("t");
    f.close_tab("console-1");
    assert_eq!(f.app.tables().len(), 1);
    assert!(f.app.table().is_some());
    assert!(!f.app.should_quit());
    let screen = f.screen();
    assert!(
        !screen.lines().next().unwrap().contains("console-"),
        "{screen}"
    );
}

#[test]
fn the_close_mark_of_the_last_table_shows_the_home_screen() {
    let mut f = Fixture::sqlite("close-last-table", &numbered(3), Settings::default());
    f.open_table("t");
    f.close_tab("console-1");
    f.close_tab("t (table)");
    assert!(f.app.home());
    assert!(!f.app.should_quit());
}

#[test]
fn closing_the_table_on_screen_shows_the_tab_at_its_place_in_the_row() {
    let setup = format!("{} CREATE TABLE u(id INTEGER);", numbered(3));
    let mut f = Fixture::sqlite("close-place", &setup, Settings::default());
    f.open_table("t");
    // A second console stands between the two tables in the tab row.
    f.prefix('h');
    for _ in 0..20 {
        f.code(KeyCode::Up);
    }
    f.code(KeyCode::Char('n'));
    f.code(KeyCode::Enter);
    assert_eq!(f.app.console().name, "console-2");
    f.open_table("u");
    f.click_text("t (table)");
    assert_eq!(f.app.table().unwrap().relation.relation, "t");
    f.close_tab("t (table)");
    assert!(
        f.app.table().is_none(),
        "the console at the place of t takes the screen"
    );
    assert_eq!(f.app.console().name, "console-2");
}
