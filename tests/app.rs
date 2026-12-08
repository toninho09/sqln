// End-to-end tests: keys enter the application, SQL runs in a real SQLite file,
// and the screen shows the result.

mod cell_search;
mod cell_selection;
mod errors;
mod export;
mod grid;
mod grid_search;
mod json_colors;
mod messages;
mod open_file;
mod result_tabs;
mod results;
mod running;
mod screens;
mod stop;
mod transactions;
mod value_window;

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

const JSON_FORMATTED: &str = "{\n  \"b\": 1,\n  \"a\": [\n    2\n  ]\n}";
