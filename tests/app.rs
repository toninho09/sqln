// End-to-end tests: keys enter the application, SQL runs in a real SQLite file,
// and the screen shows the result.

#[path = "cell_search.rs"]
mod cell_search;
#[path = "cell_selection.rs"]
mod cell_selection;
#[path = "json_colors.rs"]
mod json_colors;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::common::{ctrl, key, shift, temp_db};
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use edtui::Index2;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use sqln::app::{App, Options};
use sqln::clipboard::MemoryClipboard;
use sqln::console::Focus;
use sqln::editor::KeyboardMode;
use sqln::exec::Settings;
use sqln::ui::theme::Theme;

const LONG: &str = "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 1000000000) SELECT count(*) FROM c;";

struct Fixture {
    app: App,
    clipboard: Rc<RefCell<MemoryClipboard>>,
    path: PathBuf,
}

impl Fixture {
    fn at(path: &Path, keyboard: KeyboardMode, settings: Settings) -> Self {
        let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
        let options = Options {
            keyboard,
            database: Some(path.to_owned()),
            settings,
            ..Options::default()
        };
        let app = App::new(options, clipboard.clone(), Theme::plain());
        Self {
            app,
            clipboard,
            path: path.to_owned(),
        }
    }

    /// Opens a database that exists and that holds the text of `setup`.
    fn with(name: &str, keyboard: KeyboardMode, settings: Settings, setup: &str) -> Self {
        let path = temp_db!(name);
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch(setup)
            .unwrap();
        Self::at(&path, keyboard, settings)
    }

    fn new(name: &str) -> Self {
        Self::with(name, KeyboardMode::Conventional, Settings::default(), "")
    }

    fn press(&mut self, event: KeyEvent) {
        self.app.on_event(Event::Key(event));
    }

    fn wheel(&mut self, kind: MouseEventKind, column: u16, row: u16) {
        self.app.on_event(Event::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }));
    }

    fn message_history(name: &str) -> Self {
        let mut fixture = Self::new(name);
        fixture.prefix('b');
        fixture.run_script(&"CREATE TEMP TABLE IF NOT EXISTS t(a);\n".repeat(40));
        fixture.buffer();
        fixture
    }

    fn prefix(&mut self, c: char) {
        self.press(ctrl('w'));
        self.press(key(KeyCode::Char(c)));
    }

    fn write(&mut self, text: &str) {
        self.app.on_event(Event::Paste(text.to_owned()));
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.press(key(KeyCode::Char(c)));
        }
    }

    fn pump_until(&mut self, condition: impl Fn(&mut Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            self.app.drain_events();
            if condition(self) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "the condition did not happen:\n{}",
                self.screen()
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn idle(&mut self) {
        self.pump_until(|f| !f.app.console_mut().is_busy());
        self.app.drain_events();
    }

    /// Runs the whole text of the editor.
    fn run_script(&mut self, sql: &str) {
        self.select_all_and_write(sql);
        self.press(KeyEvent::new(KeyCode::F(5), KeyModifiers::SHIFT));
        self.idle();
    }

    fn select_all_and_write(&mut self, sql: &str) {
        self.app.console_mut().focus = Focus::Editor;
        self.press(ctrl('a'));
        self.press(key(KeyCode::Delete));
        self.write(sql);
    }

    fn buffer(&mut self) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        terminal.draw(|frame| self.app.draw(frame)).unwrap();
        terminal.backend().buffer().clone()
    }

    fn screen(&mut self) -> String {
        let buffer = self.buffer();
        (0..buffer.area.height)
            .map(|y| {
                let row: String = (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect();
                row.trim_end().to_owned() + "\n"
            })
            .collect()
    }

    fn sees(&mut self, text: &str) -> bool {
        self.screen().contains(text)
    }

    fn assert_sees(&mut self, text: &str) {
        let screen = self.screen();
        assert!(
            screen.contains(text),
            "{text:?} is not on the screen:\n{screen}"
        );
    }

    fn file_query(&self, sql: &str) -> i64 {
        let conn = rusqlite::Connection::open(&self.path).unwrap();
        conn.query_row(sql, [], |row| row.get(0)).unwrap()
    }
}

#[test]
fn a_missing_file_asks_first_and_cancel_is_the_default() {
    let path = temp_db!("create-cancel");
    let mut f = Fixture::at(&path, KeyboardMode::Conventional, Settings::default());
    f.assert_sees("Create it?");
    f.press(key(KeyCode::Enter));
    assert!(!path.exists());
    f.write("SELECT 1;");
    f.press(key(KeyCode::F(5)));
    f.assert_sees("No database");
}

#[test]
fn escape_also_keeps_the_file_absent() {
    let path = temp_db!("create-escape");
    let mut f = Fixture::at(&path, KeyboardMode::Conventional, Settings::default());
    f.press(key(KeyCode::Esc));
    assert!(!path.exists());
}

#[test]
fn an_explicit_choice_creates_the_file() {
    let path = temp_db!("create-yes");
    let mut f = Fixture::at(&path, KeyboardMode::Conventional, Settings::default());
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Enter));
    f.run_script("CREATE TABLE t(a);");
    assert!(path.exists());
    assert_eq!(f.file_query("SELECT count(*) FROM sqlite_schema"), 1);
}

#[test]
fn a_memory_path_opens_one_in_memory_database() {
    let mut f = Fixture::at(
        Path::new(":memory:"),
        KeyboardMode::Conventional,
        Settings::default(),
    );
    f.assert_sees(":memory:");
    // The pool holds exactly one place, because a second session starts empty.
    f.assert_sees("Pool 0/1");
    f.run_script("CREATE TABLE demo (id INTEGER PRIMARY KEY, value TEXT);");
    f.run_script("INSERT INTO demo VALUES (1, 'kept');");
    f.run_script("SELECT value FROM demo;");
    f.assert_sees("kept");
}

#[test]
fn the_start_opens_no_connection() {
    let mut f = Fixture::new("no-connection");
    f.assert_sees("Pool 0/5");
}

#[test]
fn a_long_file_name_leaves_the_state_visible() {
    let name =
        "a-very-long-database-file-name-that-does-not-fit-on-the-top-row-of-the-screen-at-all";
    let mut f = Fixture::new(name);
    let screen = f.screen();
    let status = screen.lines().rev().nth(1).unwrap();
    assert!(status.contains('…'), "{status}");
    assert!(status.contains("Auto · No transaction · Idle"), "{status}");
    assert!(status.contains("Pool 0/5"), "{status}");
}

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

#[test]
fn the_scroll_of_messages_reaches_the_rows_past_the_first_screen() {
    let mut f = Fixture::new("messages-scroll");
    let script = (1..=100)
        .map(|index| format!("CREATE TEMP TABLE IF NOT EXISTS t{index}(a);\n"))
        .collect::<String>();
    f.run_script(&script);
    let console = f.app.console_mut();
    console.active = console.results.len();
    console.messages_scroll = 90;
    let screen = f.screen();
    let messages = screen.split("Messages").nth(1).unwrap();
    assert!(messages.contains("t16(a)"), "{screen}");
    assert!(!messages.contains("t100(a)"), "{screen}");
    f.app.console_mut().messages_scroll = usize::MAX;
    let screen = f.screen();
    let messages = screen.split("Messages").nth(1).unwrap();
    assert!(messages.contains("t100(a)"), "{screen}");
    assert!(!messages.contains("t16(a)"), "{screen}");
}

#[test]
fn messages_keep_the_commands_and_row_counts_of_previous_runs() {
    let mut f = Fixture::new("command-history");
    f.run_script("SELECT 123 AS first_value;");
    f.run_script("SELECT 456 AS next_value;");
    let messages = f
        .app
        .console()
        .messages
        .iter()
        .map(|message| message.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        messages.contains("SELECT 123 AS first_value\nLIMIT 1001"),
        "{messages}"
    );
    assert!(
        messages.contains("SELECT 456 AS next_value\nLIMIT 1001"),
        "{messages}"
    );
    assert!(messages.contains("Statement 1: 1 row"), "{messages}");
    assert_eq!(f.app.console().results.len(), 1);
}

#[test]
fn each_command_of_the_messages_names_its_connection() {
    let mut f = Fixture::new("command-history-name");
    f.run_script("SELECT 1;");
    f.run_script("SELECT 2;");
    let connection = &f.app.connections()[0];
    let header = format!("· {} [{}] ·", connection.name, connection.id);
    let headers = f
        .app
        .console()
        .messages
        .iter()
        .filter(|message| message.text.contains(&header))
        .count();
    assert!(headers >= 2, "{header}");
}

#[test]
fn messages_do_not_claim_that_a_skipped_command_reaches_the_database() {
    let mut f = Fixture::new("command-history-error");
    f.run_script("SELECT 123; SELECT * FROM no_such_history_table; SELECT 987;");
    let messages = f
        .app
        .console()
        .messages
        .iter()
        .map(|message| message.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(messages.contains("SELECT * FROM no_such_history_table"));
    assert!(messages.contains("no such table"));
    assert!(!messages.contains("SELECT 987"));
}

#[test]
fn a_new_execution_replaces_only_the_tabs_of_its_statements_and_frees_the_budget() {
    let settings = Settings::default();
    let mut f = Fixture::with("clear", KeyboardMode::Conventional, settings, "");
    f.run_script("SELECT 'a'; SELECT 'b'; SELECT 'c';");
    assert_eq!(f.app.console_mut().results.len(), 3);
    f.run_script("SELECT 'z';");
    let labels: Vec<_> = f
        .app
        .console_mut()
        .results
        .iter()
        .map(|r| r.label())
        .collect();
    assert_eq!(labels, ["#1", "#2", "#3"]);
    f.assert_sees("'z'");
    // A statement without a grid removes the old tab of its number.
    f.run_script("CREATE TABLE t(a);");
    let labels: Vec<_> = f
        .app
        .console_mut()
        .results
        .iter()
        .map(|r| r.label())
        .collect();
    assert_eq!(labels, ["#2", "#3"]);
    f.prefix('j');
    f.app.console_mut().active = 0;
    f.press(key(KeyCode::Char('x')));
    f.press(key(KeyCode::Char('x')));
    assert!(f.app.console_mut().results.is_empty());
    f.assert_sees("Data 0/256 MiB");
}

#[test]
fn a_result_without_rows_shows_columns_and_zero_rows() {
    let mut f = Fixture::new("zero");
    f.run_script("SELECT 1 AS first_column WHERE 0;");
    f.assert_sees("first_column");
    f.assert_sees("0 rows");
}

#[test]
fn the_row_cap_shows_its_message() {
    let settings = Settings {
        row_cap: 5,
        ..Settings::default()
    };
    let mut f = Fixture::with("cap", KeyboardMode::Conventional, settings, "");
    f.run_script("WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 100) SELECT x FROM c;");
    f.assert_sees("5 rows read. Row cap reached. The result can have more rows.");
    assert!(f.screen().contains("1 ⋯"), "{}", f.screen());
}

#[test]
fn changes_report_rows_in_messages() {
    let mut f = Fixture::new("changes");
    f.run_script("CREATE TABLE t(a);\nINSERT INTO t VALUES (1), (2);");
    f.assert_sees("Completed · 2 rows changed");
    assert_eq!(f.file_query("SELECT count(*) FROM t"), 2);
}

#[test]
fn a_second_run_during_an_execution_keeps_everything() {
    let mut f = Fixture::new("busy");
    f.write(LONG);
    f.press(key(KeyCode::F(5)));
    f.pump_until(|f| f.sees("Running"));
    f.press(key(KeyCode::F(5)));
    f.assert_sees("in progress");
    f.prefix('x');
    f.idle();
}

#[test]
fn the_editor_accepts_text_during_an_execution() {
    let mut f = Fixture::new("edit-running");
    f.write(LONG);
    f.press(key(KeyCode::F(5)));
    f.pump_until(|f| f.sees("Running"));
    f.press(ctrl('a'));
    f.type_text("x");
    assert_eq!(f.app.console_mut().editor.text(), "x");
    f.prefix('x');
    f.idle();
}

#[test]
fn a_stop_interrupts_and_shows_the_state() {
    let mut f = Fixture::new("stop");
    f.write(LONG);
    f.press(key(KeyCode::F(5)));
    f.pump_until(|f| f.sees(" 1 ●"));
    f.prefix('x');
    f.idle();
    f.assert_sees("Stopped");
    assert!(f.screen().contains("1 ■"), "{}", f.screen());
}

#[test]
fn the_time_limit_shows_its_state() {
    let settings = Settings {
        sql_timeout: Some(Duration::from_millis(50)),
        ..Settings::default()
    };
    let mut f = Fixture::with("timeout", KeyboardMode::Conventional, settings, "");
    f.run_script(LONG);
    f.assert_sees("the time limit ended");
    assert!(f.screen().contains("1 ◷"), "{}", f.screen());
}

#[test]
fn read_only_refuses_a_change() {
    let settings = Settings {
        read_only: true,
        ..Settings::default()
    };
    let mut f = Fixture::with(
        "read-only",
        KeyboardMode::Conventional,
        settings,
        "CREATE TABLE t(a);",
    );
    f.run_script("INSERT INTO t VALUES (1);");
    f.assert_sees("readonly");
    assert_eq!(f.file_query("SELECT count(*) FROM t"), 0);
}

/// Returns the rows of the screen from the row with `text` and the next `count` rows.
fn rows_after(screen: &str, text: &str, count: usize) -> Vec<String> {
    let lines: Vec<&str> = screen.lines().collect();
    let first = lines
        .iter()
        .position(|line| line.contains(text))
        .unwrap_or_else(|| panic!("{text:?} is not on the screen:\n{screen}"));
    lines[first..]
        .iter()
        .take(count + 1)
        .map(|line| (*line).to_owned())
        .collect()
}

#[test]
fn a_read_only_refusal_shows_its_fix_on_the_next_line() {
    for keyboard in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let settings = Settings {
            read_only: true,
            ..Settings::default()
        };
        let name = format!("read-only-hint-{keyboard:?}");
        let mut f = Fixture::with(&name, keyboard, settings, "CREATE TABLE t(a);");
        f.run_script("INSERT INTO t VALUES (1);");
        let screen = f.screen();
        let rows = rows_after(&screen, "readonly", 2);
        assert!(
            rows[1..]
                .iter()
                .any(|row| row.contains("Hint: this connection is read only.")),
            "{keyboard:?}:\n{screen}"
        );
    }
}

#[test]
fn the_time_limit_shows_its_fix() {
    let settings = Settings {
        sql_timeout: Some(Duration::from_millis(50)),
        ..Settings::default()
    };
    let mut f = Fixture::with("timeout-hint", KeyboardMode::Conventional, settings, "");
    f.run_script(LONG);
    let screen = f.screen();
    let rows = rows_after(&screen, "the time limit ended", 2);
    assert!(
        rows[1..].iter().any(|row| row.contains("Hint: increase")),
        "{screen}"
    );
}

#[test]
fn an_error_without_a_known_cause_shows_no_hint() {
    let mut f = Fixture::new("no-hint");
    f.run_script("SELECT * FROM missing;");
    f.assert_sees("no such table");
    assert!(!f.screen().contains("Hint:"), "{}", f.screen());
}

#[test]
fn grid_keys_move_select_and_copy_tsv() {
    let mut f = Fixture::new("grid");
    f.run_script(
        "SELECT 1 AS a, 'x' AS b UNION ALL SELECT 2, NULL UNION ALL SELECT 3, 'tab\there';",
    );
    f.prefix('j');
    assert_eq!(f.app.console_mut().focus, Focus::Results);

    f.press(key(KeyCode::Down));
    f.press(ctrl('c'));
    assert_eq!(
        f.clipboard.borrow().text,
        "2\n",
        "the cursor cell counts as the target"
    );

    f.press(shift(KeyCode::Right));
    f.press(shift(KeyCode::Down));
    f.press(ctrl('c'));
    assert_eq!(f.clipboard.borrow().text, "2\t\n3\t\"tab\there\"\n");

    f.press(ctrl('a'));
    f.press(ctrl('c'));
    assert_eq!(f.clipboard.borrow().text, "1\tx\n2\t\n3\t\"tab\there\"\n");
    f.assert_sees("Copied.");
}

#[test]
fn alt_arrows_reach_the_limits_of_the_grid() {
    let mut f = Fixture::new("grid-limits");
    f.run_script("SELECT 1 AS a, 2 AS b UNION ALL SELECT 3, 4;");
    f.prefix('j');
    f.press(crate::common::alt(KeyCode::Down));
    f.press(crate::common::alt(KeyCode::Right));
    let view = f.app.console_mut().results[0].view;
    assert_eq!((view.row, view.col), (1, 1));
    f.press(crate::common::alt(KeyCode::Up));
    f.press(crate::common::alt(KeyCode::Left));
    let view = f.app.console_mut().results[0].view;
    assert_eq!((view.row, view.col), (0, 0));
}

#[test]
fn vim_keys_work_in_the_grid() {
    let mut f = Fixture::with("grid-vim", KeyboardMode::Vim, Settings::default(), "");
    f.write("SELECT 1 AS a, 2 AS b UNION ALL SELECT 3, 4 UNION ALL SELECT 5, 6;");
    f.press(KeyEvent::new(KeyCode::F(5), KeyModifiers::SHIFT));
    f.idle();
    f.prefix('j');
    f.type_text("Gl");
    let view = f.app.console_mut().results[0].view;
    assert_eq!((view.row, view.col), (2, 1));
    f.type_text("gg0");
    let view = f.app.console_mut().results[0].view;
    assert_eq!((view.row, view.col), (0, 0));
    f.type_text("vjy");
    assert_eq!(f.clipboard.borrow().text, "1\n3\n");
}

#[test]
fn brackets_switch_between_results_and_messages() {
    let mut f = Fixture::new("tabs");
    f.run_script("SELECT 'one' AS a; SELECT 'two' AS b;");
    f.assert_sees("two");
    f.prefix('j');
    f.press(key(KeyCode::Char('[')));
    f.assert_sees("one");
    f.press(key(KeyCode::Char('[')));
    assert!(f.app.console_mut().showing_messages());
    f.press(key(KeyCode::Char(']')));
    f.assert_sees("one");
}

#[test]
fn enter_opens_the_complete_value_and_esc_closes_it() {
    let long = "x".repeat(300);
    let mut f = Fixture::new("detail");
    f.run_script(&format!("SELECT 'line one\nline two {long}' AS bio;"));
    f.prefix('j');
    f.press(key(KeyCode::Enter));
    f.assert_sees("bio · row 1");
    f.assert_sees("line two");
    f.assert_sees("318 characters · text");
    f.press(ctrl('c'));
    assert!(f.clipboard.borrow().text.starts_with("line one\nline two"));
    f.press(key(KeyCode::Esc));
    assert!(!f.sees("characters"));
}

#[test]
fn data_cannot_send_terminal_sequences() {
    let mut f = Fixture::new("escape");
    f.run_script(
        "SELECT char(27) || '[31mred' || char(10) || 'next' || char(7) AS \"na\u{1b}me\";",
    );
    let buffer = f.buffer();
    for cell in buffer.content() {
        assert!(!cell.symbol().chars().any(char::is_control), "{cell:?}");
    }
    f.assert_sees("[31mred↵next");
    f.prefix('j');
    f.press(key(KeyCode::Enter));
    let buffer = f.buffer();
    for cell in buffer.content() {
        assert!(!cell.symbol().chars().any(char::is_control), "{cell:?}");
    }
}

#[test]
fn database_errors_cannot_send_terminal_sequences() {
    let mut f = Fixture::new("escape-error");
    f.run_script("SELECT * FROM \"a\u{1b}[31mb\";");
    let buffer = f.buffer();
    for cell in buffer.content() {
        assert!(!cell.symbol().chars().any(char::is_control), "{cell:?}");
    }
}

#[test]
fn a_click_selects_a_cell_and_a_tab() {
    let mut f = Fixture::new("mouse-grid");
    f.prefix('b');
    f.run_script("SELECT 1 AS a, 2 AS b UNION ALL SELECT 3, 4; SELECT 9 AS c;");
    f.buffer();
    let press = |column, row, kind| {
        Event::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })
    };
    let left = MouseEventKind::Down(MouseButton::Left);

    // The tabs row sits below the editor. "#1" starts after a rule and a space.
    let tabs_row = (0..30).find(|y| {
        let buffer = f.buffer();
        (2..4)
            .map(|x| buffer[(x, *y)].symbol().to_owned())
            .collect::<String>()
            == "#1"
    });
    let tabs_row = tabs_row.expect("the tab row is on the screen");
    f.app.on_event(press(1, tabs_row, left));
    assert_eq!(f.app.console_mut().active, 0);

    f.buffer();
    f.app.on_event(press(12, tabs_row + 3, left));
    assert_eq!(f.app.console_mut().focus, Focus::Results);
    let view = f.app.console_mut().results[0].view;
    assert_eq!((view.row, view.col), (1, 1));
}

#[test]
fn clicking_a_result_row_number_selects_and_copies_the_whole_row() {
    for keyboard in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut f = Fixture::with(
            &format!("result-row-number-{keyboard:?}"),
            keyboard,
            Settings::default(),
            "",
        );
        f.run_script(
            "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 40)
             SELECT x AS id, printf('%040d', x) AS wide, x * 10 AS amount FROM c;",
        );
        f.prefix('b');
        f.prefix('k');
        for (width, height) in [(80, 24), (100, 30)] {
            let result = &mut f.app.console_mut().results[0];
            result.table.set_width(1, 80);
            result.view.move_to(20, 1, &result.table, false);
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| f.app.draw(frame)).unwrap();
            let buffer = terminal.backend().buffer();
            let (column, row) = (0..height)
                .flat_map(|y| (0..width.saturating_sub(5)).map(move |x| (x, y)))
                .find(|(x, y)| {
                    (0..5)
                        .map(|offset| buffer[(*x + offset, *y)].symbol())
                        .collect::<String>()
                        == "21 │ "
                })
                .expect("row 21 is visible");
            assert!(f.app.console().results[0].view.top > 0);
            f.wheel(MouseEventKind::Down(MouseButton::Left), column, row);
            let result = &f.app.console().results[0];
            let range = result.view.selection().expect("the row is selected");
            assert_eq!(
                (range.top, range.bottom, range.left, range.right),
                (20, 20, 0, 2)
            );
            assert_eq!(f.app.console().focus, Focus::Results);
            terminal.draw(|frame| f.app.draw(frame)).unwrap();
            f.press(ctrl('c'));
            assert_eq!(f.clipboard.borrow().text, format!("21\t{:040}\t210\n", 21));
            f.press(key(KeyCode::Esc));
            assert!(f.app.console().results[0].view.selection().is_none());
        }
    }
}

#[test]
fn the_wheel_scrolls_messages_under_the_pointer_without_moving_the_editor() {
    let mut f = Fixture::message_history("messages-wheel");
    let before = f.app.console().messages_scroll;
    let editor_scroll = f.app.console().editor.scroll();
    assert!(before > 3);
    assert_eq!(f.app.console().focus, Focus::Editor);
    f.wheel(MouseEventKind::ScrollUp, 3, 25);
    f.buffer();
    assert_eq!(f.app.console().messages_scroll, before - 3);
    assert_eq!(f.app.console().editor.scroll(), editor_scroll);
    assert_eq!(f.app.console().focus, Focus::Editor);
    f.wheel(MouseEventKind::ScrollDown, 3, 25);
    f.buffer();
    assert_eq!(f.app.console().messages_scroll, before);
}

#[test]
fn message_wheel_bursts_stop_at_the_edges_without_delaying_the_reverse_direction() {
    let mut f = Fixture::message_history("messages-wheel-edges");
    let end = f.app.console().messages_scroll;
    for _ in 0..100 {
        f.wheel(MouseEventKind::ScrollDown, 3, 25);
    }
    f.wheel(MouseEventKind::ScrollUp, 3, 25);
    f.buffer();
    assert_eq!(f.app.console().messages_scroll, end - 3);
    for _ in 0..100 {
        f.wheel(MouseEventKind::ScrollUp, 3, 25);
    }
    f.buffer();
    assert_eq!(f.app.console().messages_scroll, 0);
    f.wheel(MouseEventKind::ScrollDown, 3, 25);
    f.buffer();
    assert_eq!(f.app.console().messages_scroll, 3);
}

#[test]
fn the_horizontal_wheel_moves_the_view_of_the_editor() {
    let mut f = Fixture::new("editor-wheel-side");
    f.prefix('b');
    f.write(&format!("-- {}", "0123456789".repeat(30)));
    f.press(key(KeyCode::Home));
    f.buffer();
    assert_eq!(f.app.console().editor.scroll().0, 0);
    f.wheel(MouseEventKind::ScrollRight, 10, 5);
    assert_eq!(f.app.console().editor.scroll().0, 1);
    // The view stops at the end of the row of the cursor.
    for _ in 0..400 {
        f.wheel(MouseEventKind::ScrollRight, 10, 5);
    }
    assert_eq!(f.app.console().editor.scroll().0, 303);
    f.wheel(MouseEventKind::ScrollLeft, 10, 5);
    assert_eq!(f.app.console().editor.scroll().0, 302);
}

#[test]
fn wheels_over_the_editor_or_outside_messages_do_not_scroll_the_message_history() {
    let mut f = Fixture::message_history("messages-wheel-regions");
    let before = f.app.console().messages_scroll;
    let editor_top = f.app.console().editor.scroll().1;
    assert!(editor_top > 0);
    f.wheel(MouseEventKind::ScrollUp, 10, 5);
    assert_eq!(f.app.console().editor.scroll().1, editor_top - 1);
    assert_eq!(f.app.console().messages_scroll, before);
    for kind in [MouseEventKind::ScrollLeft, MouseEventKind::ScrollRight] {
        f.wheel(kind, 3, 25);
    }
    f.wheel(MouseEventKind::ScrollUp, 3, 29);
    assert_eq!(f.app.console().messages_scroll, before);
}

#[test]
fn scrolling_messages_pauses_following_and_returning_to_the_end_resumes_it() {
    let mut f = Fixture::message_history("messages-wheel-follow");
    f.wheel(MouseEventKind::ScrollUp, 3, 25);
    f.buffer();
    let older = f.app.console().messages_scroll;
    f.run_script("CREATE TEMP TABLE next_command(a);");
    f.buffer();
    assert_eq!(f.app.console().messages_scroll, older);
    for _ in 0..100 {
        f.wheel(MouseEventKind::ScrollDown, 3, 25);
    }
    f.buffer();
    let end = f.app.console().messages_scroll;
    assert!(end > older);
    f.run_script("CREATE TEMP TABLE last_command(a);");
    f.buffer();
    assert!(f.app.console().messages_scroll > end);
}

#[test]
fn the_wheel_moves_the_grid() {
    let mut f = Fixture::new("mouse-wheel");
    f.prefix('b');
    f.run_script("WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 50) SELECT x FROM c;");
    f.buffer();
    let results_row = 25;
    let wheel = Event::Mouse(MouseEvent {
        kind: MouseEventKind::ScrollDown,
        column: 3,
        row: results_row,
        modifiers: KeyModifiers::NONE,
    });
    f.app.on_event(wheel);
    assert_eq!(f.app.console_mut().results[0].view.row, 3);
}

#[test]
fn a_transaction_by_sql_shows_its_state_and_the_close_asks() {
    let mut f = Fixture::with(
        "tx-close",
        KeyboardMode::Conventional,
        Settings::default(),
        "CREATE TABLE t(a);",
    );
    f.run_script("BEGIN;\nINSERT INTO t VALUES (1);");
    f.assert_sees("Transaction open");
    f.assert_sees("The transaction is not committed.");
    assert_eq!(f.file_query("SELECT count(*) FROM t"), 0);

    f.prefix('c');
    f.assert_sees("[Commit and close]");
    f.assert_sees("[Rollback and close]");
    f.press(key(KeyCode::Enter));
    assert!(!f.app.home(), "the default option cancels the close");

    f.prefix('c');
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Enter));
    f.pump_until(|f| f.app.home());
    assert_eq!(f.file_query("SELECT count(*) FROM t"), 1);
}

#[test]
fn rollback_and_close_discards_the_change() {
    let mut f = Fixture::with(
        "tx-rollback",
        KeyboardMode::Conventional,
        Settings::default(),
        "CREATE TABLE t(a);",
    );
    f.run_script("BEGIN;\nINSERT INTO t VALUES (1);");
    f.prefix('c');
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Enter));
    f.pump_until(|f| f.app.home());
    assert_eq!(f.file_query("SELECT count(*) FROM t"), 0);
}

#[test]
fn a_failed_commit_at_the_close_keeps_the_console_open_and_offers_a_retry() {
    let setup = "CREATE TABLE p(id PRIMARY KEY); CREATE TABLE c(p REFERENCES p(id) DEFERRABLE INITIALLY DEFERRED);";
    let mut f = Fixture::with(
        "tx-fail",
        KeyboardMode::Conventional,
        Settings::default(),
        setup,
    );
    f.run_script("PRAGMA foreign_keys = ON;\nBEGIN;\nINSERT INTO c VALUES (1);");
    f.prefix('c');
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Enter));
    f.pump_until(|f| f.sees("[Try again]"));
    assert!(!f.app.home());
    f.assert_sees("FOREIGN KEY");
    f.assert_sees("Transaction open");

    f.press(key(KeyCode::Esc));
    assert!(!f.app.home());
    f.prefix('R');
    f.pump_until(|f| f.sees("No transaction"));
    f.prefix('c');
    assert!(f.app.home());
}

/// PostgreSQL ends the transaction when a `COMMIT` fails with a serialization failure
/// or a deferred constraint. The end of the transaction must not close the console as
/// a successful commit would.
#[test]
fn a_commit_that_fails_and_ends_the_transaction_keeps_the_console_and_its_error() {
    use crate::common::mock::{MockConnector, RunHandler};
    use sqln::connector::StatementEnd;
    use sqln::sql::Dialect;
    use std::sync::Arc;

    let run: RunHandler = Arc::new(|_, sink| {
        Box::pin(async move {
            sink.finish().await;
            Ok(StatementEnd::default())
        })
    });
    let connector = Arc::new(MockConnector::new(Dialect::Postgres, run));
    connector.fail_commit("could not serialize access");
    let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
    let options = Options {
        connector: Some(connector),
        label: Some("fake".to_owned()),
        ..Options::default()
    };
    let app = App::new(options, clipboard.clone(), Theme::plain());
    let mut f = Fixture {
        app,
        clipboard,
        path: PathBuf::new(),
    };
    f.prefix('m');
    f.run_script("INSERT INTO t VALUES (1);");
    f.assert_sees("Transaction open");

    f.prefix('c');
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Enter));
    f.pump_until(|f| f.sees("could not serialize access"));
    assert!(!f.app.home(), "a failed commit does not close the console");
    // The transaction ended, so the question offers no new commit.
    f.assert_sees("Transaction ended");
    f.assert_sees("The database ended the transaction.");
    assert!(!f.sees("[Try again]"));
    f.assert_sees("No transaction");

    f.press(key(KeyCode::Enter));
    f.prefix('c');
    assert!(f.app.home(), "the next close needs no question");
}

#[test]
fn the_close_during_an_execution_asks_and_stops_first() {
    let mut f = Fixture::new("close-busy");
    f.write(LONG);
    f.press(key(KeyCode::F(5)));
    f.pump_until(|f| f.sees("Running"));

    f.prefix('c');
    f.assert_sees("[Stop and close]");
    f.press(key(KeyCode::Esc));
    assert!(f.sees("Running"), "a canceled close requests no stop");

    f.prefix('c');
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Enter));
    f.pump_until(|f| f.app.home());
}

#[test]
fn manual_mode_needs_a_commit() {
    let mut f = Fixture::with(
        "manual",
        KeyboardMode::Conventional,
        Settings::default(),
        "CREATE TABLE t(a);",
    );
    f.prefix('m');
    f.assert_sees("Manual");
    f.run_script("INSERT INTO t VALUES (1);");
    f.assert_sees("Transaction open");
    assert_eq!(f.file_query("SELECT count(*) FROM t"), 0);

    f.prefix('C');
    f.pump_until(|f| f.sees("No transaction"));
    assert_eq!(f.file_query("SELECT count(*) FROM t"), 1);

    f.run_script("INSERT INTO t VALUES (2);");
    f.prefix('R');
    f.pump_until(|f| f.sees("No transaction"));
    assert_eq!(f.file_query("SELECT count(*) FROM t"), 1);
}

/// Returns the first column of the **Quit** button in the row of the main tabs.
fn quit_column(f: &mut Fixture) -> u16 {
    let screen = f.screen();
    let row = screen.lines().next().unwrap();
    let byte = row
        .find("[Quit]")
        .unwrap_or_else(|| panic!("no button: {row}"));
    u16::try_from(row[..byte].chars().count()).unwrap()
}

fn click(f: &mut Fixture, column: u16, row: u16) {
    f.wheel(MouseEventKind::Down(MouseButton::Left), column, row);
}

#[test]
fn the_quit_button_quits_as_ctrl_w_q() {
    let mut f = Fixture::new("quit-button");
    let column = quit_column(&mut f);
    assert!(f.screen().lines().next().unwrap().ends_with("[Quit]"));
    // The column before the button does nothing.
    click(&mut f, column - 1, 0);
    assert!(!f.app.should_quit());
    click(&mut f, column + 5, 0);
    assert!(f.app.should_quit());
}

#[test]
fn the_quit_button_asks_first_with_an_open_transaction() {
    let mut f = Fixture::with(
        "quit-button-transaction",
        KeyboardMode::Conventional,
        Settings::default(),
        "CREATE TABLE t(a);",
    );
    f.prefix('m');
    f.run_script("INSERT INTO t VALUES (1);");
    f.assert_sees("Transaction open");
    let column = quit_column(&mut f);
    click(&mut f, column, 0);
    assert!(!f.app.should_quit());
    f.assert_sees("Open transaction");
}

#[test]
fn the_change_to_autocommit_asks_with_an_open_transaction() {
    let mut f = Fixture::with(
        "mode-change",
        KeyboardMode::Conventional,
        Settings::default(),
        "CREATE TABLE t(a);",
    );
    f.prefix('m');
    f.run_script("INSERT INTO t VALUES (1);");

    f.prefix('m');
    f.assert_sees("[Commit and use autocommit]");
    f.press(key(KeyCode::Esc));
    f.assert_sees("Manual");
    f.assert_sees("Transaction open");

    f.prefix('m');
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Tab));
    f.press(key(KeyCode::Enter));
    f.pump_until(|f| f.sees("Auto ·"));
    f.assert_sees("No transaction");
    assert_eq!(f.file_query("SELECT count(*) FROM t"), 1);
}

#[test]
fn commit_and_mode_are_blocked_during_an_execution() {
    let mut f = Fixture::new("blocked");
    f.write(LONG);
    f.press(key(KeyCode::F(5)));
    f.pump_until(|f| f.sees("Running"));
    f.prefix('C');
    f.assert_sees("in progress");
    f.prefix('m');
    f.assert_sees("in progress");
    f.assert_sees("Auto");
    f.prefix('x');
    f.idle();
}

#[test]
fn commit_without_a_transaction_reports_it() {
    let mut f = Fixture::new("no-commit");
    f.prefix('C');
    f.assert_sees("No transaction is open.");
}

#[test]
fn suggestions_use_the_real_catalog_and_load_columns_on_demand() {
    let setup =
        "CREATE TABLE users(id, full_name); CREATE VIEW names AS SELECT full_name FROM users;";
    let mut f = Fixture::with(
        "catalog",
        KeyboardMode::Conventional,
        Settings::default(),
        setup,
    );
    f.type_text("SELECT * FROM us");
    f.pump_until(|f| f.sees("tbl users"));

    f.press(key(KeyCode::Tab));
    assert_eq!(f.app.console_mut().editor.text(), "SELECT * FROM users");

    f.type_text(" u WHERE u.");
    f.pump_until(|f| f.sees("col full_name"));
    f.assert_sees("col id");
}

#[test]
fn ddl_in_the_application_updates_the_catalog() {
    let mut f = Fixture::with(
        "catalog-ddl",
        KeyboardMode::Conventional,
        Settings::default(),
        "CREATE TABLE first_table(a);",
    );
    f.type_text("SELECT * FROM fir");
    f.pump_until(|f| f.sees("tbl first_table"));
    f.run_script("CREATE TABLE second_table(a);");
    f.select_all_and_write("SELECT * FROM ");
    f.type_text("sec");
    f.pump_until(|f| f.sees("tbl second_table"));
}

#[test]
fn the_keys_screen_opens_and_closes() {
    let mut f = Fixture::new("keys");
    f.press(key(KeyCode::F(1)));
    for _ in sqln::ui::text::GUIDE {
        f.press(key(KeyCode::Tab));
    }
    f.assert_sees("Run the selection");
    f.press(key(KeyCode::Esc));
    assert!(!f.sees("Run the selection"));
    f.prefix('?');
    for _ in sqln::ui::text::GUIDE {
        f.press(key(KeyCode::Tab));
    }
    f.assert_sees("Run the selection");
}

#[test]
fn the_plain_theme_has_no_color_on_the_full_screen() {
    use ratatui::style::Color;
    let mut f = Fixture::new("plain");
    f.run_script("SELECT 1, 'a', NULL; SELECT * FROM missing;");
    for cell in f.buffer().content() {
        assert_eq!((cell.fg, cell.bg), (Color::Reset, Color::Reset), "{cell:?}");
    }
}

fn mouse(kind: MouseEventKind, column: u16, row: u16) -> Event {
    Event::Mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

fn grid_of(f: &mut Fixture, sql: &str) {
    f.run_script(sql);
    f.prefix('j');
}

const WORDS: &str = "SELECT * FROM (VALUES ('alpha', 'one'), ('Beta', 'two'), ('gamma', 'beta'));";

#[test]
fn ctrl_f_finds_text_in_the_loaded_rows_and_moves_the_cursor() {
    let mut f = Fixture::new("grid-find");
    grid_of(&mut f, WORDS);
    f.press(ctrl('f'));
    f.assert_sees("Enter next");
    f.type_text("BETA");
    f.pump_until(|f| f.sees("1 of 2"));
    let result = &f.app.console_mut().results[0];
    assert_eq!((result.view.row, result.view.col), (1, 0));

    f.press(key(KeyCode::Enter));
    f.assert_sees("2 of 2");
    let result = &f.app.console_mut().results[0];
    assert_eq!((result.view.row, result.view.col), (2, 1));
    f.press(key(KeyCode::Up));
    f.assert_sees("1 of 2");
    f.press(key(KeyCode::Down));
    f.assert_sees("2 of 2");
}

#[test]
fn the_grid_search_reports_a_miss_and_escape_closes_the_bar() {
    let mut f = Fixture::new("grid-find-miss");
    grid_of(&mut f, WORDS);
    f.press(ctrl('f'));
    f.type_text("zz");
    f.pump_until(|f| f.sees("no matches"));
    f.press(key(KeyCode::Backspace));
    f.press(key(KeyCode::Backspace));
    assert!(!f.sees("no matches"));
    f.press(key(KeyCode::Esc));
    assert!(!f.app.console_mut().search_is_open());
    f.assert_sees("3 rows");
}

#[test]
fn slash_opens_the_grid_search_in_vim() {
    let mut f = Fixture::with("grid-find-vim", KeyboardMode::Vim, Settings::default(), "");
    f.select_all_and_write(WORDS);
    f.press(KeyEvent::new(KeyCode::F(5), KeyModifiers::SHIFT));
    f.idle();
    f.prefix('j');
    f.press(key(KeyCode::Char('/')));
    f.type_text("two");
    f.pump_until(|f| f.sees("1 of 1"));
}

#[test]
fn the_grid_search_bar_takes_each_character_as_text() {
    let mut f = Fixture::new("grid-find-text");
    grid_of(&mut f, "SELECT 'a]x[', 'b'; SELECT 2;");
    f.app.console_mut().active = 0;
    f.press(ctrl('f'));
    f.type_text("]x[");
    f.pump_until(|f| f.sees("1 of 1"));
    assert_eq!(f.app.console_mut().active, 0);
}

#[test]
fn a_paste_enters_the_grid_search_bar_and_keeps_the_editor() {
    let mut f = Fixture::new("grid-find-paste");
    grid_of(&mut f, WORDS);
    let before = f.app.console_mut().editor.text();
    f.press(ctrl('f'));
    f.app.on_event(Event::Paste("gam".to_owned()));
    f.pump_until(|f| f.sees("1 of 1"));
    assert_eq!(f.app.console_mut().editor.text(), before);
    assert_eq!(f.app.console_mut().focus, Focus::Results);
}

#[test]
fn x_closes_a_result_and_frees_its_budget() {
    let mut f = Fixture::new("grid-close");
    grid_of(&mut f, "SELECT 'first'; SELECT 'second'; SELECT 'third';");
    f.app.console_mut().active = 0;
    let before = f.app.console_mut().results[0].table.bytes;
    assert!(before > 0);
    f.press(key(KeyCode::Char('x')));
    assert_eq!(f.app.console_mut().results.len(), 2);
    f.assert_sees(" #2 ");
    assert!(!f.sees(" #1 "));
    f.assert_sees("'second'");

    f.press(key(KeyCode::Delete));
    f.assert_sees(" #3 ");
    f.assert_sees("'third'");
    f.press(key(KeyCode::Char('x')));
    assert!(f.app.console_mut().results.is_empty());
    assert!(f.app.console_mut().showing_messages());
    f.press(key(KeyCode::Char('x')));
    f.assert_sees("Messages");
    assert!(!f.app.should_quit());
}

#[test]
fn a_new_execution_names_its_tab_by_the_statement_number() {
    let mut f = Fixture::new("grid-numbers");
    grid_of(&mut f, "SELECT 1; SELECT 2;");
    f.app.console_mut().active = 0;
    f.press(key(KeyCode::Char('x')));
    f.run_script("SELECT 3;");
    f.assert_sees(" #1 ");
    f.assert_sees(" #2 ");
    assert_eq!(f.app.console_mut().results.len(), 2);
}

#[test]
fn a_result_that_receives_rows_stays_open() {
    let settings = Settings {
        row_cap: usize::MAX,
        ..Settings::default()
    };
    let mut f = Fixture::with(
        "grid-close-reading",
        KeyboardMode::Conventional,
        settings,
        "",
    );
    f.write("WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 1000000000) SELECT x FROM c;");
    f.press(key(KeyCode::F(5)));
    f.pump_until(|f| {
        f.app
            .console_mut()
            .results
            .first()
            .is_some_and(|r| !r.table.rows.is_empty())
    });
    f.prefix('j');
    f.press(key(KeyCode::Char('x')));
    assert_eq!(f.app.console_mut().results.len(), 1);
    f.assert_sees("Ctrl+W x stops the script");
    f.prefix('x');
    f.idle();
    f.app.console_mut().active = 0;
    f.press(key(KeyCode::Char('x')));
    assert!(f.app.console_mut().results.is_empty());
}

#[test]
fn angle_keys_change_the_width_and_equals_resets_it() {
    let mut f = Fixture::new("grid-width");
    grid_of(&mut f, "SELECT 'a value' AS one, 'b' AS two;");
    assert_eq!(f.app.console_mut().results[0].table.width(0), 7);
    f.press(key(KeyCode::Char('<')));
    f.press(key(KeyCode::Char('<')));
    assert_eq!(f.app.console_mut().results[0].table.width(0), 5);
    f.assert_sees("a val │ b");
    f.press(key(KeyCode::Char('>')));
    assert_eq!(f.app.console_mut().results[0].table.width(0), 6);
    f.press(key(KeyCode::Char('=')));
    assert_eq!(f.app.console_mut().results[0].table.width(0), 7);
    f.assert_sees("a value │ b");
}

#[test]
fn a_drag_on_the_edge_of_a_header_changes_the_width() {
    let mut f = Fixture::new("grid-drag");
    f.prefix('b');
    grid_of(&mut f, "SELECT 'a value' AS one, 'b' AS two;");
    f.screen();
    let buffer = f.buffer();
    let header = (0..buffer.area.height)
        .find(|y| (4..7).map(|x| buffer[(x, *y)].symbol()).collect::<String>() == "one")
        .unwrap();
    // The first column starts after the row number. Its width is 7, so its edge is at 11.
    f.app
        .on_event(mouse(MouseEventKind::Down(MouseButton::Left), 11, header));
    f.app
        .on_event(mouse(MouseEventKind::Drag(MouseButton::Left), 16, header));
    f.app
        .on_event(mouse(MouseEventKind::Up(MouseButton::Left), 16, header));
    assert_eq!(f.app.console_mut().results[0].table.width(0), 12);
    assert_eq!(f.app.console_mut().results[0].view.anchor, None);
    f.screen();
    f.app
        .on_event(mouse(MouseEventKind::Drag(MouseButton::Left), 24, header));
    assert_eq!(f.app.console_mut().results[0].table.width(0), 12);
}

#[test]
fn a_frame_with_a_large_value_stays_fast() {
    let mut f = Fixture::new("grid-large");
    f.run_script("SELECT replace(hex(zeroblob(20000000)), '0', 'x') AS big;");
    f.prefix('j');
    assert!(f.app.console_mut().results[0].table.bytes >= 40_000_000);
    let started = Instant::now();
    for _ in 0..10 {
        f.screen();
    }
    let frame = started.elapsed() / 10;
    assert!(frame < Duration::from_millis(50), "{frame:?}");
}

fn underlined(f: &mut Fixture, text: &str) -> bool {
    use ratatui::style::Modifier;
    let buffer = f.buffer();
    let width = text.chars().count() as u16;
    (0..buffer.area.height).any(|y| {
        (0..buffer.area.width.saturating_sub(width)).any(|x| {
            text.chars().enumerate().all(|(index, c)| {
                let cell = &buffer[(x + index as u16, y)];
                cell.symbol() == c.to_string() && cell.modifier.contains(Modifier::UNDERLINED)
            })
        })
    })
}

#[test]
fn the_editor_marks_the_token_of_a_database_error() {
    let mut f = Fixture::new("error-spot");
    f.run_script("SELECT 1;\nSELECT * FROMM t;\nSELECT 3;");
    f.assert_sees("FROMM");
    assert!(underlined(&mut f, "FROMM"), "{}", f.screen());
    assert!(!underlined(&mut f, "SELECT"));
}

#[test]
fn an_edit_removes_the_mark_of_a_database_error() {
    let mut f = Fixture::new("error-spot-edit");
    f.run_script("SELECT * FROMM t;");
    assert!(underlined(&mut f, "FROMM"));
    f.app.console_mut().focus = Focus::Editor;
    f.press(key(KeyCode::Char('x')));
    assert!(!underlined(&mut f, "FROMM"));
}

#[test]
fn an_edit_during_the_execution_leaves_no_mark() {
    let mut f = Fixture::new("error-spot-running");
    f.write("SELECT * FROMM t;");
    f.press(key(KeyCode::F(5)));
    f.press(key(KeyCode::Char(' ')));
    f.idle();
    assert!(!underlined(&mut f, "FROMM"));
}

#[test]
fn a_new_execution_removes_the_mark_of_a_database_error() {
    let mut f = Fixture::new("error-spot-new");
    f.run_script("SELECT * FROMM t;");
    assert!(underlined(&mut f, "FROMM"));
    f.press(key(KeyCode::F(5)));
    f.idle();
    assert!(
        underlined(&mut f, "FROMM"),
        "the same error marks the token again"
    );
    f.run_script("SELECT 2;");
    assert!(!underlined(&mut f, "SELECT"));
}

#[test]
fn an_error_during_the_read_keeps_the_budget_exact() {
    let settings = Settings {
        row_cap: usize::MAX,
        ..Settings::default()
    };
    let mut f = Fixture::with(
        "read-error-budget",
        KeyboardMode::Conventional,
        settings,
        "",
    );
    f.run_script(
        "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 1000) \
         SELECT CASE WHEN x > 300 THEN abs(-9223372036854775807 - 1) ELSE x END FROM c;",
    );
    assert_eq!(f.app.console_mut().results[0].table.rows.len(), 300);
    f.prefix('j');
    f.app.console_mut().active = 0;
    f.assert_sees("300 rows");
    f.press(key(KeyCode::Char('x')));
    f.assert_sees("Data 0/256 MiB");
}

#[test]
fn the_detail_window_of_a_large_value_stays_fast() {
    let mut f = Fixture::new("detail-large");
    f.run_script("SELECT replace(hex(zeroblob(20000000)), '0', 'x') AS big;");
    f.prefix('j');
    f.press(key(KeyCode::Enter));
    f.assert_sees("40,000,000 characters");
    let started = Instant::now();
    for _ in 0..5 {
        f.press(key(KeyCode::Down));
        f.screen();
    }
    let frame = started.elapsed() / 5;
    println!("detail frame {frame:?}");
    assert!(frame < Duration::from_millis(50), "{frame:?}");
}

#[test]
fn the_detail_window_scrolls_to_the_end_and_keeps_the_text_complete() {
    let mut f = Fixture::new("detail-scroll");
    f.run_script("SELECT 'first row' || char(10) || 'second row' AS value;");
    f.prefix('j');
    f.press(key(KeyCode::Enter));
    // The editor behind the window also shows this text, so the test counts it.
    let shown = |f: &mut Fixture| f.screen().matches("first row").count();
    let at_the_top = shown(&mut f);
    f.assert_sees("second row");
    for _ in 0..5 {
        f.press(key(KeyCode::Down));
    }
    assert_eq!(shown(&mut f), at_the_top - 1);
    f.assert_sees("second row");
    f.press(key(KeyCode::Up));
    assert_eq!(shown(&mut f), at_the_top, "the view starts at the last row");
    f.screen();
    f.press(ctrl('c'));
    assert_eq!(f.clipboard.borrow().text, "first row\nsecond row");
}

fn finish_with_stop(f: &mut Fixture, statuses: Vec<sqln::exec::StatementStatus>) {
    use sqln::editor::RunScope;
    use sqln::exec::{ExecEvent, ExecutionEnd, StatementKey};
    use sqln::grid::Budget;

    let budget = Budget::new(1024);
    let plan = f
        .app
        .console_mut()
        .editor
        .plan_run(RunScope::Script)
        .unwrap();
    let console = f.app.console_mut().id;
    f.app.console_mut().begin_execution(7, &plan, &budget);
    for (index, status) in statuses.into_iter().enumerate() {
        let key = StatementKey {
            console,
            execution: 7,
            index,
        };
        let end = Some(Default::default());
        let event = ExecEvent::StatementFinished {
            fix: None,
            key,
            status,
            end,
            error_offset: None,
        };
        f.app.console_mut().on_event(event, &budget);
    }
    let event = ExecEvent::ExecutionFinished {
        fix: None,
        console,
        execution: 7,
        end: ExecutionEnd::Stopped,
        message: None,
    };
    f.app.console_mut().on_event(event, &budget);
}

#[test]
fn a_refused_execution_returns_the_console_to_idle() {
    use sqln::editor::RunScope;
    use sqln::exec::{ExecEvent, ExecutionEnd, StatementStatus};
    use sqln::grid::Budget;

    let mut f = Fixture::new("refused-run");
    f.write("SELECT 1;");
    let budget = Budget::new(1024);
    let plan = f
        .app
        .console_mut()
        .editor
        .plan_run(RunScope::Script)
        .unwrap();
    let console = f.app.console_mut().id;
    f.app.console_mut().begin_execution(7, &plan, &budget);
    assert!(f.app.console().is_busy());
    let event = ExecEvent::ExecutionFinished {
        fix: None,
        console,
        execution: 7,
        end: ExecutionEnd::Refused,
        message: Some("The console already has an execution.".to_owned()),
    };
    f.app.console_mut().on_event(event, &budget);
    assert!(
        !f.app.console().is_busy(),
        "a refused execution leaves no wait for an end"
    );
    f.assert_sees("The console already has an execution.");
    // The console accepts a new execution after the refusal.
    f.app.console_mut().begin_execution(8, &plan, &budget);
    assert!(f.app.console().is_busy());
    let key = sqln::exec::StatementKey {
        console,
        execution: 8,
        index: 0,
    };
    let event = ExecEvent::StatementFinished {
        fix: None,
        key,
        status: StatementStatus::Success,
        end: Some(Default::default()),
        error_offset: None,
    };
    f.app.console_mut().on_event(event, &budget);
    let event = ExecEvent::ExecutionFinished {
        fix: None,
        console,
        execution: 8,
        end: ExecutionEnd::Completed,
        message: None,
    };
    f.app.console_mut().on_event(event, &budget);
    assert!(!f.app.console().is_busy());
}

#[test]
fn a_stop_between_statements_explains_the_end() {
    use sqln::exec::StatementStatus;
    let mut f = Fixture::new("stop-between");
    f.write("SELECT 1; SELECT 2; SELECT 3;");
    let statuses = vec![
        StatementStatus::Success,
        StatementStatus::NotExecuted,
        StatementStatus::NotExecuted,
    ];
    finish_with_stop(&mut f, statuses);
    f.assert_sees("Stopped before statement 2. The database did not receive it.");
}

#[test]
fn a_statement_that_ends_after_the_stop_request_explains_the_end() {
    let mut f = Fixture::new("stop-success");
    f.write("SELECT 1;");
    finish_with_stop(&mut f, vec![sqln::exec::StatementStatus::Success]);
    f.assert_sees("The last statement ended before the stop request.");
}

#[test]
fn a_stopped_statement_needs_no_second_message() {
    let mut f = Fixture::new("stop-once");
    f.write("SELECT 1; SELECT 2;");
    use sqln::exec::StatementStatus;
    finish_with_stop(
        &mut f,
        vec![StatementStatus::Stopped, StatementStatus::NotExecuted],
    );
    f.assert_sees("Statement 1: stopped.");
    assert!(!f.sees("Stopped before"));
}

/// A read of plain rows that does not end by itself. The form of the `WITH` passes
/// `is_plain_read`, which refuses `c(x)` as an unknown function.
const ENDLESS_ROWS: &str = "WITH RECURSIVE c AS (SELECT 1 AS x UNION ALL SELECT x + 1 FROM c WHERE x < 1000000000) SELECT x FROM c;";
const TEN_ROWS: &str = "CREATE TABLE t (v INTEGER); INSERT INTO t VALUES (1), (2), (3), (4), (5), (6), (7), (8), (9), (10);";

fn export_dir(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

/// Counts the temporary files of an export in a folder. Every temporary name
/// ends in `.tmp`, and no final file of an export does.
fn temporaries(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "tmp"))
                .count()
        })
        .unwrap_or(0)
}

fn capped(rows: usize) -> Settings {
    Settings {
        row_cap: rows,
        ..Settings::default()
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

impl Fixture {
    fn capped(name: &str, rows: usize) -> Self {
        Self::with(name, KeyboardMode::Conventional, capped(rows), TEN_ROWS)
    }

    fn open_export(&mut self) {
        self.prefix('j');
        self.press(key(KeyCode::Char('e')));
    }

    /// Replaces the path of the dialog. The focus starts on the sidebar.
    fn set_export_path(&mut self, path: &Path) {
        self.press(key(KeyCode::Tab));
        self.press(key(KeyCode::Tab));
        for _ in 0..100 {
            self.press(key(KeyCode::Backspace));
        }
        self.write(&path.display().to_string());
    }

    fn export_to(&mut self, path: &Path) {
        self.open_export();
        self.set_export_path(path);
        self.press_export();
    }

    /// Presses the button of the dialog. `Enter` works only with the focus on it.
    fn press_export(&mut self) {
        self.click_text("[Export]");
    }

    /// Waits for rows in the file of an export that does not end by itself.
    fn wait_for_rows(&mut self) {
        self.pump_until(|f| f.sees("rows written") && !f.sees("Export: 0 rows"));
    }

    fn wait_for_table(&mut self) {
        self.pump_until(|f| f.app.table().is_some_and(|tab| !tab.is_busy()));
    }

    fn click_text(&mut self, text: &str) {
        let screen = self.screen();
        let (y, row) = screen
            .lines()
            .enumerate()
            .find(|(_, row)| row.contains(text))
            .unwrap_or_else(|| panic!("{text:?} is not on the screen:\n{screen}"));
        let byte = row.find(text).unwrap();
        self.app.on_event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: row[..byte].chars().count() as u16,
            row: y as u16,
            modifiers: KeyModifiers::NONE,
        }));
    }
}

#[test]
fn the_file_browser_chooses_the_folder_of_an_export() {
    let dir = export_dir("export-browse");
    let folder = dir.join("reports");
    std::fs::create_dir(&folder).unwrap();
    let mut f = Fixture::new("export-browse");
    f.run_script("SELECT 1 AS a;");
    f.open_export();
    f.set_export_path(&dir.join("out.csv"));
    assert!(f.app.hint().contains("Ctrl+O browse"), "{}", f.app.hint());

    f.press(ctrl('o'));
    assert!(f.sees("Choose a file"));
    assert!(f.app.hint().contains("Write to filter"), "{}", f.app.hint());
    f.press(key(KeyCode::Down));
    f.press(key(KeyCode::Down));
    f.press(key(KeyCode::Enter));
    f.press(key(KeyCode::Enter));
    assert!(!f.sees("Choose a file"));

    f.press_export();
    f.pump_until(|f| f.sees("1 rows") || f.sees("1 row"));
    let path = folder.canonicalize().unwrap().join("out.csv");
    assert_eq!(read(&path), "a\n1\n");
}

#[test]
fn a_wide_screen_shows_more_of_the_path_of_an_export() {
    let dir = export_dir("export-wide");
    let path = dir.join("a-very-long-name-of-a-report-for-the-wide-dialog-of-an-export.csv");
    let mut f = Fixture::new("export-wide");
    f.run_script("SELECT 1 AS a;");
    f.open_export();
    f.set_export_path(&path);
    f.press(key(KeyCode::Tab));
    let name = path.file_name().unwrap().to_str().unwrap().to_owned();
    let mut draw = |width| {
        let mut terminal = Terminal::new(TestBackend::new(width, 40)).unwrap();
        terminal.draw(|frame| f.app.draw(frame)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        let cells = buffer.content().chunks(usize::from(width));
        cells
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(!draw(80).contains(&name));
    assert!(draw(160).contains(&name));
}

#[test]
fn escape_leaves_the_path_of_an_export() {
    let dir = export_dir("export-browse-escape");
    let path = dir.join("out.csv");
    let mut f = Fixture::new("export-browse-escape");
    f.run_script("SELECT 1 AS a;");
    f.open_export();
    f.set_export_path(&path);
    f.click_text("[...]");
    assert!(f.sees("Choose a file"));
    f.press(key(KeyCode::Esc));
    assert!(!f.sees("Choose a file"));
    assert!(f.sees("[Export]"));
    f.press_export();
    f.pump_until(|_| path.exists());
}

#[test]
fn a_double_click_opens_a_row_of_the_file_browser() {
    let dir = export_dir("export-browse-mouse");
    std::fs::create_dir(dir.join("inner")).unwrap();
    std::fs::write(dir.join("inner/old.csv"), "").unwrap();
    let mut f = Fixture::new("export-browse-mouse");
    f.run_script("SELECT 1 AS a;");
    f.open_export();
    f.set_export_path(&dir.join("out.csv"));
    f.click_text("[...]");

    f.click_text(" inner/");
    assert!(f.sees(" inner/"), "one click only moves the cursor");
    f.click_text(" inner/");
    assert!(f.sees(" old.csv"));
    f.click_text(" old.csv");
    assert!(f.sees("Choose a file"));
    f.click_text(" old.csv");
    assert!(!f.sees("Choose a file"));
    assert!(f.sees("old.csv"), "the field shows the chosen file");
}

#[test]
fn the_wheel_moves_the_cursor_of_the_file_browser() {
    let dir = export_dir("export-browse-wheel");
    for folder in ["a", "b", "c", "d", "e"] {
        std::fs::create_dir(dir.join(folder)).unwrap();
        std::fs::write(dir.join(folder).join(format!("in-{folder}.csv")), "").unwrap();
    }
    let mut f = Fixture::new("export-browse-wheel");
    f.run_script("SELECT 1 AS a;");
    f.open_export();
    f.set_export_path(&dir.join("out.csv"));
    f.press(ctrl('o'));

    // Each step moves three rows. The folder `a` follows `Use this folder` and `../`, so
    // two steps down and one step up stop on the folder `b`.
    f.app.on_event(mouse(MouseEventKind::ScrollDown, 0, 0));
    f.app.on_event(mouse(MouseEventKind::ScrollDown, 0, 0));
    f.app.on_event(mouse(MouseEventKind::ScrollUp, 0, 0));
    f.press(key(KeyCode::Enter));
    f.assert_sees("in-b.csv");
}

#[test]
fn an_export_writes_the_rows_of_the_grid() {
    let dir = export_dir("export-grid");
    let path = dir.join("out.csv");
    let mut f = Fixture::new("export-grid");
    f.run_script("SELECT 1 AS a, 'x' AS b UNION ALL SELECT 2, NULL;");
    f.open_export();
    f.assert_sees("Loaded rows (2)");
    assert!(!f.sees("All rows"), "the grid already holds each row");
    f.set_export_path(&path);
    f.press_export();
    f.idle();
    assert_eq!(read(&path), "a,b\n1,x\n2,\n");
    f.assert_sees("Exported 2 rows");
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn an_export_does_not_replace_a_file_created_after_confirmation() {
    let dir = export_dir("export-new-file");
    let path = dir.join("out.csv");
    let mut f = Fixture::new("export-new-file");
    f.run_script("SELECT 1 AS a;");
    f.export_to(&path);
    assert_eq!(temporaries(&dir), 1);

    std::fs::write(&path, "external data").unwrap();
    f.idle();

    assert_eq!(read(&path), "external data");
    assert_eq!(temporaries(&dir), 1);
    f.assert_sees(sqln::text::TITLE_EXPORT_NOT_SAVED);
}

#[test]
fn all_rows_reads_past_the_row_cap_and_the_grid_stays() {
    let dir = export_dir("export-all");
    let path = dir.join("out.csv");
    let mut f = Fixture::capped("export-all", 3);
    f.run_script("SELECT v FROM t;");
    f.open_export();
    f.assert_sees("All rows");
    f.set_export_path(&path);
    f.press_export();
    f.idle();
    assert_eq!(read(&path).lines().count(), 11);
    let console = f.app.console_mut();
    assert_eq!(console.results.len(), 1);
    assert_eq!(console.results[0].table.rows.len(), 3);
    f.assert_sees("Exported 10 rows");
}

#[test]
fn a_statement_that_writes_does_not_run_again() {
    let dir = export_dir("export-write");
    let path = dir.join("out.csv");
    let mut f = Fixture::capped("export-write", 2);
    f.run_script("INSERT INTO t VALUES (11), (12), (13) RETURNING v;");
    let before = f.file_query("SELECT count(*) FROM t");
    f.open_export();
    f.assert_sees("Loaded rows (2)");
    f.assert_sees("needs a plain read");
    f.set_export_path(&path);
    f.press_export();
    f.idle();
    assert_eq!(read(&path), "v\n11\n12\n");
    assert_eq!(f.file_query("SELECT count(*) FROM t"), before);
}

#[test]
fn a_statement_of_a_script_does_not_run_alone() {
    let mut f = Fixture::capped("export-script", 3);
    f.run_script("SELECT 1 AS a; SELECT v FROM t;");
    f.open_export();
    f.assert_sees("Loaded rows (3)");
    f.assert_sees("needs one statement");
}

#[test]
fn an_open_transaction_lets_a_script_read_again_on_its_session() {
    let dir = export_dir("export-transaction");
    let path = dir.join("out.csv");
    let mut f = Fixture::capped("export-transaction", 3);
    f.prefix('m');
    f.run_script("INSERT INTO t VALUES (11); SELECT v FROM t;");
    f.open_export();
    f.assert_sees("All rows");
    f.set_export_path(&path);
    f.press_export();
    f.idle();
    assert_eq!(
        read(&path).lines().count(),
        12,
        "the read sees the row of the transaction"
    );
    assert_eq!(f.file_query("SELECT count(*) FROM t"), 10);
}

#[test]
fn a_selection_writes_its_rows_and_its_columns() {
    let dir = export_dir("export-selection");
    let path = dir.join("out.csv");
    let mut f = Fixture::new("export-selection");
    f.run_script(
        "SELECT 1 AS a, 2 AS b, 3 AS c UNION ALL SELECT 4, 5, 6 UNION ALL SELECT 7, 8, 9;",
    );
    f.prefix('j');
    f.press(key(KeyCode::Down));
    f.press(key(KeyCode::Right));
    f.press(shift(KeyCode::Down));
    f.press(shift(KeyCode::Right));
    f.press(key(KeyCode::Char('e')));
    f.assert_sees("Selection (2 × 2)");
    f.set_export_path(&path);
    f.press_export();
    f.idle();
    assert_eq!(read(&path), "b,c\n5,6\n8,9\n");
}

#[test]
fn an_existing_file_asks_first_and_cancel_returns_to_the_dialog() {
    let dir = export_dir("export-exists");
    let path = dir.join("out.csv");
    std::fs::write(&path, "old").unwrap();
    let mut f = Fixture::new("export-exists");
    f.run_script("SELECT 1 AS a;");
    f.export_to(&path);
    f.assert_sees("File exists");
    f.press(key(KeyCode::Esc));
    f.idle();
    assert_eq!(read(&path), "old");
    f.assert_sees("Loaded rows (1)");
    f.press(key(KeyCode::Enter));
    f.assert_sees("File exists");
    f.press(key(KeyCode::Right));
    f.press(key(KeyCode::Enter));
    f.idle();
    assert_eq!(read(&path), "a\n1\n");
}

#[test]
fn stop_asks_and_delete_leaves_no_file() {
    let dir = export_dir("export-delete");
    let path = dir.join("out.csv");
    let mut f = Fixture::capped("export-delete", 2);
    f.run_script(ENDLESS_ROWS);
    f.export_to(&path);
    f.wait_for_rows();
    assert_eq!(temporaries(&dir), 1);
    f.assert_sees("Ctrl+W x stops.");
    f.prefix('x');
    f.idle();
    f.assert_sees("Incomplete export");
    // Delete is the second option.
    f.press(key(KeyCode::Right));
    f.press(key(KeyCode::Enter));
    assert!(!path.exists());
    assert_eq!(temporaries(&dir), 0);
    f.assert_sees("The incomplete file is deleted.");
}

#[test]
fn keep_closes_the_format_of_the_part() {
    let dir = export_dir("export-keep");
    let path = dir.join("out.json");
    let mut f = Fixture::capped("export-keep", 2);
    f.run_script(ENDLESS_ROWS);
    f.open_export();
    f.press(key(KeyCode::Down));
    f.press(key(KeyCode::Down));
    f.set_export_path(&path);
    f.press_export();
    f.wait_for_rows();
    f.prefix('x');
    f.idle();
    // Keep is the first option.
    f.press(key(KeyCode::Enter));
    let rows: serde_json::Value = serde_json::from_str(&read(&path)).unwrap();
    assert!(!rows.as_array().unwrap().is_empty());
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn escape_on_an_incomplete_export_keeps_the_file() {
    let dir = export_dir("export-part-escape");
    let path = dir.join("out.csv");
    let mut f = Fixture::capped("export-part-escape", 2);
    f.run_script(ENDLESS_ROWS);
    f.export_to(&path);
    f.wait_for_rows();
    f.prefix('x');
    f.pump_until(|f| f.sees(sqln::text::TITLE_EXPORT_PART));
    // The first option changes nothing on the disk.
    f.press(key(KeyCode::Esc));
    f.idle();
    assert!(!f.sees(sqln::text::TITLE_EXPORT_PART));
    assert!(read(&path).lines().count() > 1, "the rows stay");
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn keep_after_a_stop_does_not_replace_a_file_that_appeared_during_the_export() {
    // Regression: the question read the destination again, so Keep replaced a file that
    // another program wrote during the export.
    let dir = export_dir("export-part-appeared");
    let path = dir.join("out.csv");
    let mut f = Fixture::capped("export-part-appeared", 2);
    f.run_script(ENDLESS_ROWS);
    f.export_to(&path);
    f.wait_for_rows();
    std::fs::write(&path, "other").unwrap();
    f.prefix('x');
    f.pump_until(|f| f.sees(sqln::text::TITLE_EXPORT_PART));
    f.press(key(KeyCode::Esc));
    f.idle();
    assert_eq!(read(&path), "other");
    // Regression: the rows were deleted. Now a question keeps them, and `Esc` tries again.
    f.assert_sees(sqln::text::TITLE_EXPORT_NOT_SAVED);
    assert_eq!(temporaries(&dir), 1);
    f.press(key(KeyCode::Esc));
    f.idle();
    f.assert_sees(sqln::text::TITLE_EXPORT_NOT_SAVED);
    assert_eq!(read(&path), "other");
    // Replace is the second option.
    f.press(key(KeyCode::Right));
    f.press(key(KeyCode::Enter));
    f.idle();
    assert_ne!(read(&path), "other");
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn delete_after_a_failed_name_removes_the_rows() {
    let dir = export_dir("export-appeared-delete");
    let path = dir.join("out.csv");
    let mut f = Fixture::capped("export-appeared-delete", 2);
    f.run_script(ENDLESS_ROWS);
    f.export_to(&path);
    f.wait_for_rows();
    std::fs::write(&path, "other").unwrap();
    f.prefix('x');
    f.pump_until(|f| f.sees(sqln::text::TITLE_EXPORT_PART));
    f.press(key(KeyCode::Esc));
    f.pump_until(|f| f.sees(sqln::text::TITLE_EXPORT_NOT_SAVED));
    // Delete is the third option.
    f.press(key(KeyCode::Left));
    f.press(key(KeyCode::Enter));
    f.idle();
    assert_eq!(read(&path), "other");
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn stop_before_the_first_row_deletes_the_file_without_a_question() {
    let dir = export_dir("export-early-stop");
    let path = dir.join("out.csv");
    let mut f = Fixture::new("export-early-stop");
    f.run_script("SELECT 1 AS a;");
    f.export_to(&path);
    f.prefix('x');
    f.idle();
    f.assert_sees("The export stopped before the first row.");
    assert!(!f.sees("Incomplete export"));
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn a_result_without_rows_writes_a_file() {
    let dir = export_dir("export-empty");
    let path = dir.join("out.csv");
    let mut f = Fixture::new("export-empty");
    f.run_script("SELECT 1 AS a WHERE 0;");
    f.export_to(&path);
    f.idle();
    assert_eq!(read(&path), "a\n");
}

#[test]
fn a_path_that_cannot_exist_shows_the_failure() {
    let dir = export_dir("export-bad-path");
    let blocker = dir.join("file");
    std::fs::write(&blocker, "").unwrap();
    let mut f = Fixture::new("export-bad-path");
    f.run_script("SELECT 1 AS a;");
    f.export_to(&blocker.join("out.csv"));
    f.idle();
    f.assert_sees("The export failed");
}

#[test]
fn the_dialog_refuses_a_folder_and_an_empty_path() {
    let dir = export_dir("export-folder");
    let mut f = Fixture::new("export-folder");
    f.run_script("SELECT 1 AS a;");
    f.export_to(&dir);
    f.assert_sees("This path is a folder.");
    f.click_text("File");
    for _ in 0..100 {
        f.press(key(KeyCode::Backspace));
    }
    f.press_export();
    f.assert_sees("Write the path of the file.");
}

#[test]
fn a_console_insert_needs_a_table_name() {
    let dir = export_dir("export-table");
    let path = dir.join("out.sql");
    let mut f = Fixture::new("export-table");
    f.run_script("SELECT 1 AS a, 'x' AS b;");
    f.open_export();
    for _ in 0..4 {
        f.press(key(KeyCode::Down));
    }
    f.set_export_path(&path);
    f.press_export();
    f.assert_sees("Write the table");
    f.click_text("Table");
    f.write("target");
    f.press_export();
    f.idle();
    assert_eq!(
        read(&path),
        "INSERT INTO target (\"a\", \"b\") VALUES (1, 'x');\n"
    );
}

#[test]
fn a_table_writes_its_filter_and_its_name() {
    let dir = export_dir("export-tab");
    let path = dir.join("out.sql");
    let settings = Settings {
        page_size: 2,
        ..Settings::default()
    };
    let mut f = Fixture::with("export-tab", KeyboardMode::Conventional, settings, TEN_ROWS);
    crate::common::open_table(&mut f.app, 0, "t");
    f.wait_for_table();
    f.prefix('k');
    f.type_text("v > 7");
    f.press(key(KeyCode::Enter));
    f.wait_for_table();
    f.prefix('j');
    f.press(key(KeyCode::Char('e')));
    f.assert_sees("All rows");
    for _ in 0..4 {
        f.press(key(KeyCode::Down));
    }
    f.set_export_path(&path);
    f.press_export();
    f.wait_for_table();
    f.pump_until(|_| path.exists());
    assert_eq!(
        read(&path),
        "INSERT INTO \"main\".\"t\" (\"v\") VALUES (8);\n\
         INSERT INTO \"main\".\"t\" (\"v\") VALUES (9);\n\
         INSERT INTO \"main\".\"t\" (\"v\") VALUES (10);\n"
    );
    assert_eq!(f.app.table().unwrap().loaded(), 2, "the grid stays");
}

#[test]
fn two_tabs_can_export_and_one_destination_is_refused() {
    let dir = export_dir("export-tabs");
    let path = dir.join("out.csv");
    let mut f = Fixture::capped("export-tabs", 2);
    f.run_script(ENDLESS_ROWS);
    f.export_to(&path);
    f.wait_for_rows();

    crate::common::open_table(&mut f.app, 0, "t");
    f.wait_for_table();
    f.prefix('j');
    f.press(key(KeyCode::Char('e')));
    f.set_export_path(&path);
    f.press_export();
    f.assert_sees("Another export writes to this file.");

    let other = dir.join("other.csv");
    f.click_text("File");
    for _ in 0..100 {
        f.press(key(KeyCode::Backspace));
    }
    f.write(&other.display().to_string());
    f.press_export();
    f.pump_until(|_| other.exists());
    assert_eq!(read(&other).lines().count(), 11);

    f.prefix('c');
    f.prefix('x');
    f.idle();
    f.press(key(KeyCode::Esc));
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn closing_a_table_removes_the_file_of_its_export() {
    let dir = export_dir("export-close");
    let path = dir.join("out.csv");
    let settings = Settings {
        page_size: 2,
        ..Settings::default()
    };
    let setup = "CREATE TABLE t (x INTEGER); WITH RECURSIVE c AS (SELECT 1 AS x UNION ALL SELECT x + 1 FROM c WHERE x < 200000) INSERT INTO t SELECT x FROM c;";
    let mut f = Fixture::with("export-close", KeyboardMode::Conventional, settings, setup);
    crate::common::open_table(&mut f.app, 0, "t");
    f.wait_for_table();
    f.prefix('j');
    f.press(key(KeyCode::Char('e')));
    f.set_export_path(&path);
    f.press_export();
    // The close asks first, and the first option keeps the tab and the export.
    f.prefix('c');
    f.assert_sees(sqln::text::TITLE_RUNNING);
    f.press(key(KeyCode::Esc));
    assert!(f.app.table().is_some());
    f.prefix('c');
    f.click_text(sqln::text::OPTION_STOP_CLOSE);
    assert!(f.app.table().is_none());
    assert_eq!(temporaries(&dir), 0);
    assert!(!path.exists());
}

#[test]
fn a_close_after_the_end_of_an_export_keeps_the_rows_for_their_question() {
    // Regression: the close question was older than the end of the export, so its answer
    // deleted the rows that the next question offered to keep.
    let dir = export_dir("export-close-late");
    let path = dir.join("out.csv");
    let setup = "CREATE TABLE t (x INTEGER); WITH RECURSIVE c AS (SELECT 1 AS x UNION ALL SELECT x + 1 FROM c WHERE x < 200000) INSERT INTO t SELECT x FROM c;";
    let settings = Settings {
        page_size: 2,
        ..Settings::default()
    };
    let mut f = Fixture::with(
        "export-close-late",
        KeyboardMode::Conventional,
        settings,
        setup,
    );
    crate::common::open_table(&mut f.app, 0, "t");
    f.wait_for_table();
    f.prefix('j');
    f.press(key(KeyCode::Char('e')));
    f.set_export_path(&path);
    f.press_export();
    f.prefix('c');
    f.assert_sees(sqln::text::TITLE_RUNNING);
    std::fs::write(&path, "other").unwrap();
    f.pump_until(|f| f.app.table().is_some_and(|tab| !tab.is_busy()));
    f.click_text(sqln::text::OPTION_STOP_CLOSE);
    assert!(f.app.table().is_none());
    f.assert_sees(sqln::text::TITLE_EXPORT_NOT_SAVED);
    assert_eq!(temporaries(&dir), 1);
    f.press(key(KeyCode::Right));
    f.press(key(KeyCode::Enter));
    f.idle();
    assert!(read(&path).starts_with("x\n1\n"));
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn quit_asks_before_it_stops_the_export_of_a_table() {
    // Regression: quit deleted the file of a running table export without the question.
    let dir = export_dir("export-quit");
    let path = dir.join("out.csv");
    let setup = "CREATE TABLE t (x INTEGER); WITH RECURSIVE c AS (SELECT 1 AS x UNION ALL SELECT x + 1 FROM c WHERE x < 200000) INSERT INTO t SELECT x FROM c;";
    let settings = Settings {
        page_size: 2,
        ..Settings::default()
    };
    let mut f = Fixture::with("export-quit", KeyboardMode::Conventional, settings, setup);
    crate::common::open_table(&mut f.app, 0, "t");
    f.wait_for_table();
    f.prefix('j');
    f.press(key(KeyCode::Char('e')));
    f.set_export_path(&path);
    f.press_export();
    let column = quit_column(&mut f);
    click(&mut f, column + 1, 0);
    f.assert_sees(sqln::text::TITLE_RUNNING);
    // The first option stays, and the export goes on.
    f.press(key(KeyCode::Esc));
    assert!(!f.app.should_quit());
    assert!(f.app.table().is_some());
    click(&mut f, column + 1, 0);
    f.click_text(sqln::text::OPTION_STOP_CLOSE);
    assert!(f.app.should_quit());
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn a_quit_waits_for_the_question_of_an_export_and_a_signal_keeps_its_rows() {
    // Regression: the exit deleted the rows that a question offered to keep.
    let dir = export_dir("export-quit-asking");
    let path = dir.join("out.csv");
    let setup = "CREATE TABLE t (x INTEGER); WITH RECURSIVE c AS (SELECT 1 AS x UNION ALL SELECT x + 1 FROM c WHERE x < 200000) INSERT INTO t SELECT x FROM c;";
    let settings = Settings {
        page_size: 2,
        ..Settings::default()
    };
    let mut f = Fixture::with(
        "export-quit-asking",
        KeyboardMode::Conventional,
        settings,
        setup,
    );
    crate::common::open_table(&mut f.app, 0, "t");
    f.wait_for_table();
    f.prefix('j');
    f.press(key(KeyCode::Char('e')));
    f.set_export_path(&path);
    f.press_export();
    let column = quit_column(&mut f);
    click(&mut f, column + 1, 0);
    f.assert_sees(sqln::text::TITLE_RUNNING);
    std::fs::write(&path, "other").unwrap();
    f.pump_until(|f| f.app.table().is_some_and(|tab| !tab.is_busy()));
    f.click_text(sqln::text::OPTION_STOP_CLOSE);
    // The quit waits for the answer.
    assert!(!f.app.should_quit());
    f.assert_sees(sqln::text::TITLE_EXPORT_NOT_SAVED);
    // A signal ends the application without an answer: the rows get a free name.
    std::fs::write(dir.join("out.csv.partial"), "older").unwrap();
    f.app.shutdown();
    assert_eq!(read(&path), "other");
    assert_eq!(read(&dir.join("out.csv.partial")), "older");
    assert!(read(&dir.join("out.csv.partial-2")).starts_with("x\n1\n"));
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn a_quit_goes_on_after_the_answer_of_an_export_question() {
    let dir = export_dir("export-quit-answer");
    let path = dir.join("out.csv");
    let setup = "CREATE TABLE t (x INTEGER); WITH RECURSIVE c AS (SELECT 1 AS x UNION ALL SELECT x + 1 FROM c WHERE x < 200000) INSERT INTO t SELECT x FROM c;";
    let settings = Settings {
        page_size: 2,
        ..Settings::default()
    };
    let mut f = Fixture::with(
        "export-quit-answer",
        KeyboardMode::Conventional,
        settings,
        setup,
    );
    crate::common::open_table(&mut f.app, 0, "t");
    f.wait_for_table();
    f.prefix('j');
    f.press(key(KeyCode::Char('e')));
    f.set_export_path(&path);
    f.press_export();
    let column = quit_column(&mut f);
    click(&mut f, column + 1, 0);
    std::fs::write(&path, "other").unwrap();
    f.pump_until(|f| f.app.table().is_some_and(|tab| !tab.is_busy()));
    f.click_text(sqln::text::OPTION_STOP_CLOSE);
    f.assert_sees(sqln::text::TITLE_EXPORT_NOT_SAVED);
    // Esc tries again, the question stays, and the quit still waits.
    f.press(key(KeyCode::Esc));
    assert!(!f.app.should_quit());
    f.assert_sees(sqln::text::TITLE_EXPORT_NOT_SAVED);
    // Delete is the last option.
    f.press(key(KeyCode::Left));
    f.press(key(KeyCode::Enter));
    assert!(f.app.should_quit());
    assert_eq!(read(&path), "other");
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn the_results_stay_while_an_export_uses_them() {
    let dir = export_dir("export-held");
    let path = dir.join("out.csv");
    let mut f = Fixture::capped("export-held", 2);
    f.run_script(ENDLESS_ROWS);
    f.export_to(&path);
    f.wait_for_rows();
    f.press(key(KeyCode::Char('x')));
    assert_eq!(f.app.console_mut().results.len(), 1);
    f.prefix('x');
    f.idle();
    f.press(key(KeyCode::Esc));
}

#[test]
fn the_key_does_nothing_without_a_result() {
    let mut f = Fixture::new("export-messages");
    f.run_script("CREATE TABLE a (v INTEGER);");
    f.open_export();
    assert!(!f.sees("SQL INSERT"));

    f.run_script("SELECT 1 AS a;");
    f.prefix('j');
    f.press(key(KeyCode::Char(']')));
    assert!(f.app.console_mut().showing_messages());
    f.press(key(KeyCode::Char('e')));
    assert!(!f.sees("SQL INSERT"));
}

#[test]
fn the_palette_opens_the_export_only_with_a_result() {
    let mut f = Fixture::new("export-palette");
    f.press(ctrl('p'));
    f.write("export");
    assert!(!f.sees("Export the result"));
    f.press(key(KeyCode::Esc));

    f.run_script("SELECT 1 AS a;");
    f.press(ctrl('p'));
    f.write("export");
    f.assert_sees("Export the result");
    f.press(key(KeyCode::Enter));
    f.assert_sees("SQL INSERT");
}

#[test]
fn the_mouse_changes_the_format_and_presses_the_buttons() {
    let mut f = Fixture::new("export-mouse");
    f.run_script("SELECT 1 AS a;");
    f.open_export();
    f.click_text("JSON Lines");
    f.assert_sees(".jsonl");
    f.click_text("Cancel");
    assert!(!f.sees("SQL INSERT"));
}

#[test]
fn a_stopped_read_offers_all_rows() {
    let mut f = Fixture::with(
        "export-stopped-read",
        KeyboardMode::Conventional,
        capped(1_000_000),
        "",
    );
    f.select_all_and_write(ENDLESS_ROWS);
    f.press(KeyEvent::new(KeyCode::F(5), KeyModifiers::SHIFT));
    f.pump_until(|f| {
        f.app
            .console_mut()
            .results
            .first()
            .is_some_and(|result| !result.table.rows.is_empty())
    });
    f.prefix('x');
    f.idle();
    f.prefix('j');
    f.press(key(KeyCode::Char('[')));
    assert!(!f.app.console_mut().showing_messages());
    f.press(key(KeyCode::Char('e')));
    f.assert_sees("All rows");
}

#[test]
fn enter_exports_only_from_the_button() {
    let dir = export_dir("export-enter");
    let path = dir.join("out.csv");
    let mut f = Fixture::new("export-enter");
    f.run_script("SELECT 1 AS a;");
    f.open_export();
    f.set_export_path(&path);
    // The fields after File: Header, Delimiter, NULL text, and UTF-8 BOM.
    for _ in 0..5 {
        f.press(key(KeyCode::Enter));
        f.idle();
        assert!(f.sees("[Export]"), "the dialog stays open");
        assert!(!path.exists());
    }
    f.press(key(KeyCode::Enter));
    f.idle();
    assert_eq!(read(&path), "a\n1\n");
    assert!(!f.sees("[Export]"));
}

const JSON_FORMATTED: &str = "{\n  \"b\": 1,\n  \"a\": [\n    2\n  ]\n}";

#[test]
fn a_json_value_opens_formatted_and_f_shows_the_original() {
    let mut f = Fixture::new("json-form");
    f.run_script(r#"SELECT '{"b":1,"a":[2]}' AS doc;"#);
    f.prefix('j');
    f.press(key(KeyCode::Enter));
    f.assert_sees("\"b\": 1,");
    f.assert_sees("15 characters · JSON ");
    assert!(f.app.hint().contains("f switch form"), "{}", f.app.hint());
    f.press(ctrl('c'));
    assert_eq!(f.clipboard.borrow().text, JSON_FORMATTED);

    f.press(key(KeyCode::Char('f')));
    f.assert_sees(r#"{"b":1,"a":[2]}"#);
    f.assert_sees("15 characters · JSON, original");
    f.press(ctrl('c'));
    assert_eq!(f.clipboard.borrow().text, r#"{"b":1,"a":[2]}"#);

    f.press(key(KeyCode::Char('f')));
    f.assert_sees("\"b\": 1,");
}

#[test]
fn a_text_value_has_no_other_form() {
    let mut f = Fixture::new("json-text");
    f.run_script("SELECT '{not json' AS doc;");
    f.prefix('j');
    f.press(key(KeyCode::Enter));
    f.assert_sees("9 characters · text");
    assert!(!f.app.hint().contains("switch form"), "{}", f.app.hint());
    f.press(key(KeyCode::Char('f')));
    f.assert_sees("{not json");
}

#[test]
fn the_row_window_moves_with_the_side_keys_and_takes_the_grid_cursor() {
    let mut f = Fixture::new("row-window");
    f.run_script("SELECT 1 AS id, 'a' AS name UNION ALL SELECT 2, 'b' UNION ALL SELECT 3, NULL;");
    f.prefix('j');
    f.press(key(KeyCode::Char('r')));
    f.assert_sees("row 1 of 3 loaded");
    f.assert_sees("id   : 1");
    f.assert_sees("name : a");
    f.assert_sees("2 columns");
    assert!(f.app.hint().contains("Left/Right row"), "{}", f.app.hint());

    f.press(key(KeyCode::Left));
    f.assert_sees("row 1 of 3 loaded");
    f.press(key(KeyCode::Right));
    f.assert_sees("name : b");
    f.press(key(KeyCode::Char('l')));
    f.assert_sees("row 3 of 3 loaded");
    f.assert_sees("name : NULL");
    f.press(key(KeyCode::Right));
    f.assert_sees("row 3 of 3 loaded");
    f.press(key(KeyCode::Char('h')));
    f.assert_sees("row 2 of 3 loaded");

    f.press(ctrl('c'));
    assert_eq!(f.clipboard.borrow().text, "id   : 2\nname : b");
    f.press(key(KeyCode::Esc));
    assert!(!f.sees("row 2 of 3 loaded"));
    let console = f.app.console_mut();
    assert_eq!(console.results[console.active].view.row, 1);
}

#[test]
fn the_row_key_does_nothing_without_rows() {
    let mut f = Fixture::new("row-empty");
    f.run_script("SELECT 1 AS a WHERE 1 = 0;");
    f.prefix('j');
    f.press(key(KeyCode::Char('r')));
    assert!(!f.sees("columns"));
}

#[test]
fn the_comment_keys_reach_the_editor_and_stay_out_of_a_table() {
    let mut f = Fixture::with(
        "comment-keys",
        KeyboardMode::Conventional,
        Settings::default(),
        "CREATE TABLE t (a INT);",
    );
    f.write("SELECT 1;");
    let text = |f: &mut Fixture| f.app.console_mut().editor.text();
    f.prefix('/');
    assert_eq!(text(&mut f), "-- SELECT 1;");
    f.press(ctrl('7'));
    assert_eq!(text(&mut f), "SELECT 1;");
    f.press(ctrl('/'));
    assert_eq!(text(&mut f), "-- SELECT 1;");

    f.run_script("SELECT 1;");
    crate::common::open_table(&mut f.app, 0, "t");
    f.wait_for_table();
    f.prefix('/');
    assert_eq!(text(&mut f), "SELECT 1;");
}

#[test]
fn a_real_table_counts_its_rows() {
    let mut f = Fixture::with(
        "count-sqlite",
        KeyboardMode::Conventional,
        Settings::default(),
        "CREATE TABLE t (a INT);
         WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM n WHERE x < 150)
         INSERT INTO t SELECT x FROM n;",
    );
    crate::common::open_table(&mut f.app, 0, "t");
    f.wait_for_table();
    f.press(key(KeyCode::Char('c')));
    f.wait_for_table();
    assert_eq!(f.app.table().unwrap().total, Some(150));
    f.assert_sees("100 of 150 rows loaded");
}

#[test]
fn a_server_mode_without_backslash_escapes_changes_how_the_console_splits() {
    use crate::common::mock::{MockConnector, RunHandler};
    use sqln::connector::StatementEnd;
    use sqln::sql::Dialect;
    use std::sync::Arc;

    let run: RunHandler = Arc::new(|_, sink| {
        Box::pin(async move {
            sink.finish().await;
            Ok(StatementEnd::default())
        })
    });
    let connector = MockConnector::new(Dialect::MySql, run);
    let options = Options {
        connector: Some(Arc::new(connector.clone())),
        label: Some("fake".to_owned()),
        ..Options::default()
    };
    let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
    let mut app = App::new(options, clipboard, Theme::plain());
    let script = |app: &mut App, sql: &str| {
        app.on_event(Event::Key(ctrl('a')));
        app.on_event(Event::Paste(sql.to_owned()));
        app.on_event(Event::Key(shift(KeyCode::F(5))));
        let deadline = Instant::now() + Duration::from_secs(10);
        app.drain_events();
        while app.console().is_busy() {
            app.drain_events();
            assert!(Instant::now() < deadline, "the run did not end");
            std::thread::sleep(Duration::from_millis(1));
        }
        app.drain_events();
    };
    let text = "DO 'a\\'; DO 2";
    // With backslash escapes, `\'` does not close the string, so the text is one statement.
    script(&mut app, text);
    assert_eq!(connector.statements(), [text]);

    // The session read the mode from the server. The end of the run gives it to the
    // console, so the next run reads the backslash as a plain character.
    connector.set_dialect(Dialect::MySqlNoBackslash);
    script(&mut app, "DO 1");
    assert_eq!(app.console().editor.dialect(), Dialect::MySqlNoBackslash);
    script(&mut app, text);
    assert_eq!(connector.statements()[2..], ["DO 'a\\'", "DO 2"]);
}
