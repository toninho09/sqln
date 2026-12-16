//! Command discovery, panel pages, and width-dependent hints.

mod editor;
mod palette;
mod run;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::common::Drive as _;
use crate::common::{ctrl, key, mouse, palette_offers_command, shift};
use crossterm::event::{Event, KeyCode, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;
use sqln::app::{App, Options};
use sqln::clipboard::MemoryClipboard;
use sqln::compare::form::Field;
use sqln::connector::{StatementEnd, TransactionState};
use sqln::editor::KeyboardMode;
use sqln::grid::Value;
use sqln::input::{Action, Chord, Keymap, Region};
use sqln::navigator::RowKind;
use sqln::store::{Root, Store};
use sqln::ui::text;
use sqln::ui::theme::Theme;

#[test]
fn run_discovery_and_mouse_execution_use_the_selected_scope_in_both_modes() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut s = Screen::new("run-scope", mode, &[("run", &["f8", "ctrl+w e"])]);
        s.paste("SELECT 1 AS first;\nSELECT 2 AS second;");
        s.app
            .console_mut()
            .editor
            .set_cursor(edtui::Index2::new(0, 0));
        if mode == KeyboardMode::Conventional {
            s.app.on_event(Event::Key(shift(KeyCode::Down)));
        } else {
            s.code(KeyCode::Char('v'));
            s.code(KeyCode::Char('$'));
        }
        let selected = s.app.console().editor.selection_range();
        let shown = s.draw(80, 24);
        for part in [
            "[Run selection]",
            "Selection: Line 1",
            "Script: whole script",
            "F8 run selection",
        ] {
            assert!(shown.contains(part), "{part}:\n{shown}");
        }
        let menu = s.app.prefix_menu();
        assert!(
            menu.iter()
                .flat_map(|group| &group.keys)
                .any(|(_, label)| *label == "Run selection")
        );
        let palette = s.palette("run");
        assert!(palette.contains("Run selection"), "{palette}");
        assert!(palette.contains("Run script"), "{palette}");
        assert!(palette.contains("F8"), "{palette}");
        s.code(KeyCode::Esc);
        assert_eq!(s.app.console().editor.selection_range(), selected);
        let shown = s.draw(80, 24);
        let (row, line) = shown
            .lines()
            .enumerate()
            .find(|(_, line)| line.contains("[Run selection]"))
            .unwrap();
        let column = line[..line.find("[Run selection]").unwrap()]
            .chars()
            .count();
        s.app.on_event(mouse(
            crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column as u16,
            row as u16,
        ));
        s.wait(|app| !app.console().is_busy());
        assert_eq!(s.app.console().results.len(), 1);
        assert_eq!(s.app.console().results[0].table.columns[0], "first");
    }
}

#[test]
fn the_right_button_in_the_selection_keeps_it_for_the_commands_in_both_modes() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut s = Screen::new("right-selection", mode, &[]);
        s.paste("SELECT 1 AS first;\nSELECT 2 AS second;");
        s.app
            .console_mut()
            .editor
            .set_cursor(edtui::Index2::new(0, 0));
        if mode == KeyboardMode::Conventional {
            s.app.on_event(Event::Key(shift(KeyCode::End)));
        } else {
            s.code(KeyCode::Char('v'));
            s.code(KeyCode::Char('$'));
        }
        let selected = s.app.console().editor.selection_range();
        assert!(selected.is_some());
        let shown = s.draw(80, 24);
        let (row, line) = shown
            .lines()
            .enumerate()
            .find(|(_, line)| line.contains("SELECT 1"))
            .unwrap();
        let column = line[..line.find("1 AS").unwrap()].chars().count() as u16;
        let right = crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Right);
        s.app.on_event(mouse(right, column, row as u16));
        assert_eq!(
            s.app.console().editor.selection_range(),
            selected,
            "{mode:?}"
        );
        let shown = s.draw(80, 24);
        let (menu_row, menu_line) = shown
            .lines()
            .enumerate()
            .find(|(_, line)| line.contains("│ Run selection"))
            .unwrap_or_else(|| panic!("{shown}"));
        let menu_column = menu_line[..menu_line.find("│ Run selection").unwrap()]
            .chars()
            .count() as u16
            + 1;
        s.app.on_event(mouse(
            crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            menu_column,
            menu_row as u16,
        ));
        s.wait(|app| !app.console().is_busy());
        assert_eq!(s.app.console().results.len(), 1, "{mode:?}");
        assert_eq!(s.app.console().results[0].table.columns[0], "first");
        // Outside the selection, the right button moves the cursor and drops it.
        s.code(KeyCode::Esc);
        let shown = s.draw(80, 24);
        let (row, line) = shown
            .lines()
            .enumerate()
            .find(|(_, line)| line.contains("SELECT 2"))
            .unwrap();
        let column = line[..line.find("2 AS").unwrap()].chars().count() as u16;
        s.app.on_event(mouse(right, column, row as u16));
        assert_eq!(s.app.console().editor.selection_range(), None, "{mode:?}");
        assert_eq!(s.app.console().editor.cursor().row, 1);
    }
}

#[test]
fn a_click_on_the_filter_of_the_palette_puts_the_cursor_under_the_pointer() {
    let mut s = Screen::new("palette-filter-click", KeyboardMode::Conventional, &[]);
    let shown = s.palette("日本abc");
    let (row, line) = shown
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains("> 日 本 abc"))
        .unwrap_or_else(|| panic!("{shown}"));
    // The screen text gives each wide character two cells, so the column of `a` is
    // its count of characters.
    let byte = line.find("abc").unwrap();
    let column = line[..byte].chars().count() as u16;
    s.app.on_event(mouse(
        crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column,
        row as u16,
    ));
    s.app.on_event(Event::Paste("X".to_owned()));
    let shown = s.draw(120, 30);
    assert!(shown.contains("> 日 本 Xabc"), "{shown}");
}

#[test]
fn the_right_button_on_the_buttons_of_a_console_lists_the_commands_of_the_editor() {
    let mut s = Screen::new("right-buttons", KeyboardMode::Conventional, &[]);
    s.paste("SELECT 1;");
    let shown = s.draw(80, 24);
    let (row, line) = shown
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains("[Run script]"))
        .unwrap_or_else(|| panic!("{shown}"));
    let column = line[..line.find("[Run script]").unwrap()].chars().count() as u16;
    let cursor = s.app.console().editor.cursor();
    s.app.on_event(mouse(
        crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Right),
        column,
        row as u16,
    ));
    let shown = s.draw(80, 24);
    assert!(shown.contains("╭ Editor · console-1"), "{shown}");
    assert!(shown.contains("│ Run statement"), "{shown}");
    assert_eq!(s.app.console().editor.cursor(), cursor, "the cursor stays");
}

struct Screen {
    app: App,
    clipboard: Rc<RefCell<MemoryClipboard>>,
}

impl Screen {
    fn new(name: &str, mode: KeyboardMode, overrides: &[(&str, &[&str])]) -> Self {
        let path = crate::common::temp_db!(&format!("commands-{name}"));
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch(
                "CREATE TABLE items(id INTEGER PRIMARY KEY, label TEXT);
             INSERT INTO items VALUES (1, 'one'), (2, 'two');",
            )
            .unwrap();
        let overrides = overrides
            .iter()
            .map(|(name, keys)| {
                (
                    (*name).to_owned(),
                    keys.iter().map(|key| (*key).to_owned()).collect(),
                )
            })
            .collect::<HashMap<_, _>>();
        let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
        let app = App::new(
            Options {
                database: Some(path),
                keyboard: mode,
                keymap: Some(Keymap::with_overrides(mode, &overrides).unwrap()),
                ..Options::default()
            },
            clipboard.clone(),
            Theme::plain(),
        );
        Self { app, clipboard }
    }

    fn control(&mut self, c: char) {
        self.app.on_event(Event::Key(ctrl(c)));
    }
    fn prefix(&mut self, c: char) {
        self.control('w');
        self.code(KeyCode::Char(c));
    }

    fn draw(&mut self, width: u16, height: u16) -> String {
        crate::common::screen_at(&mut self.app, width, height)
    }

    fn wait(&mut self, done: impl Fn(&App) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            self.app.drain_events();
            if done(&self.app) {
                break;
            }
            assert!(Instant::now() < deadline, "{}", self.draw(120, 30));
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn results(&mut self, sql: &str) {
        self.paste(sql);
        self.code(KeyCode::F(5));
        self.wait(|app| !app.console().is_busy());
        self.prefix('j');
    }

    fn palette(&mut self, query: &str) -> String {
        self.control('p');
        self.paste(query);
        self.draw(120, 30)
    }

    fn choose(&mut self, query: &str) {
        let screen = self.palette(query);
        assert!(palette_offers_command(&screen), "{screen}");
        self.code(KeyCode::Enter);
    }
}

/// Commands that need a state outside the SQLite walk. The tests of the assistant, its
/// review, and the AI provider hold their own fixtures; this file covers the rest.
const OTHER_FIXTURES: &[Action] = &[
    Action::AgentSessions,
    Action::AgentReview,
    Action::AgentStop,
    Action::AgentSqlToConsole,
    Action::AgentSqlClear,
    Action::AgentSession,
    Action::AgentTasks,
    Action::ReviewAccept,
    Action::ReviewReject,
    Action::ReviewAcceptAll,
    Action::ReviewRejectAll,
    Action::ReviewNext,
    Action::ReviewPrevious,
    Action::ReviewClose,
    Action::EditorAiComplete,
    Action::EditorAiCompleteRequest,
    Action::EditorAiAccept,
    Action::EditorAiReject,
    Action::EditorAiCancel,
    // The AI explanations need a configured provider and an error or a plan:
    // `tests/ai.rs`.
    Action::AiExplainError,
    Action::AiExplainPlan,
    // The count chart of a Loki log result: `tests/loki.rs`
    // `counts_the_log_lines_on_the_server_in_a_new_chart_tab`.
    Action::ChartServerCount,
    // A network connection with a saved password: `tests/auth.rs`
    // `the_palette_offers_the_command_that_deletes_the_saved_password`.
    Action::NavigatorDeletePassword,
    // A source with sessions and an analyze plan: `the_palette_offers_the_commands_of_a_session_source`.
    Action::ExplainAnalyze,
    Action::OpenSessions,
    Action::OpenLocks,
    Action::OpenQueries,
    Action::OpenTableSizes,
    Action::OpenUnusedIndexes,
    Action::OpenStatements,
    Action::ChooseSchema,
    Action::NavigatorDisconnect,
    Action::NavigatorSessions,
    Action::NavigatorLocks,
    Action::NavigatorQueries,
    Action::NavigatorTableSizes,
    Action::NavigatorUnusedIndexes,
    Action::NavigatorStatements,
    Action::GridCancelQuery,
    Action::GridEndSession,
];

/// Walks the states of one application and asks the palette for every command.
struct States {
    app: App,
}

impl States {
    fn press(&mut self, c: char) {
        self.code(KeyCode::Char(c));
    }

    /// Opens two saved SQLite connections: `source` with rows to read and to edit,
    /// and `target` with a table that differs, for a compare.
    fn new(name: &str) -> Self {
        let base = crate::common::temp_dir!(&format!("palette-{name}"));
        let global = Root::global(base.join("global"));
        std::fs::create_dir_all(&global.dir).unwrap();
        let source = "\
            CREATE TABLE items(id INTEGER PRIMARY KEY, label TEXT);\
            INSERT INTO items VALUES (1, 'one'), (2, 'two');\
            CREATE TABLE big(id INTEGER PRIMARY KEY, label TEXT);\
            WITH RECURSIVE seq(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM seq LIMIT 101)\
            INSERT INTO big SELECT x, 'row ' || x FROM seq;\
            CREATE TABLE child(id INTEGER PRIMARY KEY, item INTEGER REFERENCES items(id), label TEXT);";
        let target = "CREATE TABLE items(id INTEGER PRIMARY KEY, label TEXT NOT NULL);";
        let files = [("source", source), ("target", target)].map(|(file, sql)| {
            let path = base.join(format!("{file}.db"));
            rusqlite::Connection::open(&path)
                .unwrap()
                .execute_batch(sql)
                .unwrap();
            path
        });
        let entry = |id: &str, path: &std::path::Path| {
            format!(
                r#"{{"id":"{id}","name":"{id}","kind":"sqlite","file":"{}"}}"#,
                path.display()
            )
        };
        let config = format!(
            r#"{{"version":1,"preferences":{{}},"connections":[{},{}]}}"#,
            entry("source", &files[0]),
            entry("target", &files[1])
        );
        std::fs::write(global.config_file(), config).unwrap();
        let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
        let app = App::new(
            Options {
                store: Some(Store {
                    global,
                    project: None,
                }),
                ..Options::default()
            },
            clipboard,
            Theme::plain(),
        );
        Self { app }
    }

    fn control(&mut self, c: char) {
        self.app.on_event(Event::Key(ctrl(c)));
    }
    fn prefix(&mut self, c: char) {
        self.control('w');
        self.code(KeyCode::Char(c));
    }
    fn set_sql(&mut self, sql: &str) {
        self.control('a');
        self.paste(sql);
    }

    fn draw(&mut self) -> String {
        crate::common::screen_at(&mut self.app, 120, 30)
    }

    fn wait(&mut self, done: impl Fn(&App) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            self.app.drain_events();
            if done(&self.app) {
                break;
            }
            assert!(Instant::now() < deadline, "{}", self.draw());
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn wait_screen(&mut self, needle: &str) {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            self.app.drain_events();
            if self.draw().contains(needle) {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "{needle} missing: {}",
                self.draw()
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Asks the open palette for the technical name of the action.
    fn offered(&mut self, action: Action) -> bool {
        self.control('p');
        self.app.on_event(Event::Paste(action.name().to_owned()));
        let screen = self.draw();
        self.code(KeyCode::Esc);
        palette_offers_command(&screen)
    }

    /// Drops the commands that this state offers from the list of the missing ones.
    fn keep_offered(&mut self, missing: &mut Vec<Action>) {
        let mut left = Vec::new();
        for action in missing.drain(..) {
            if !self.offered(action) {
                left.push(action);
            }
        }
        *missing = left;
    }

    /// Opens the compare of two tables and waits for its tab.
    fn compare(&mut self) {
        crate::common::select_row(&mut self.app, 0, &[RowKind::Table], "items");
        self.press('c');
        self.wait(|app| {
            app.compare_form()
                .is_some_and(|form| form.sides.iter().all(|side| side.schemas.is_some()))
        });
        for _ in 0..Field::ALL.len() {
            if self
                .app
                .compare_form()
                .is_some_and(|form| form.focus == Field::Compare)
            {
                break;
            }
            self.code(KeyCode::Tab);
        }
        self.code(KeyCode::Enter);
        self.wait(|app| {
            app.compare_form().is_none() && app.compare().is_some_and(|tab| !tab.is_busy())
        });
    }
}

impl crate::common::Drive for Screen {
    fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }
}

impl crate::common::Drive for States {
    fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }
}
