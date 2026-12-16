//! Result analysis commands use input events and the shared terminal widgets.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::common::Drive as _;
use crate::common::{cell_of, ctrl, key, mouse, open_table, temp_db};
use crossterm::event::{Event, KeyCode, MouseButton, MouseEventKind};
use sqln::app::{App, Options};
use sqln::clipboard::MemoryClipboard;
use sqln::editor::KeyboardMode;
use sqln::exec::Settings;
use sqln::input::Keymap;
use sqln::text;
use sqln::ui::theme::Theme;

struct Screen {
    app: App,
    clipboard: Rc<RefCell<MemoryClipboard>>,
    path: std::path::PathBuf,
}

impl Screen {
    fn press(&mut self, code: KeyCode) {
        self.app.on_event(Event::Key(key(code)));
    }

    fn new(
        name: &str,
        mode: KeyboardMode,
        settings: Settings,
        overrides: &[(&str, &[&str])],
    ) -> Self {
        let path = temp_db!(&format!("analysis-{name}"));
        rusqlite::Connection::open(&path).unwrap();
        let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
        let overrides = overrides
            .iter()
            .map(|(name, keys)| {
                (
                    (*name).to_owned(),
                    keys.iter().map(|key| (*key).to_owned()).collect(),
                )
            })
            .collect::<HashMap<_, _>>();
        let app = App::new(
            Options {
                database: Some(path.clone()),
                keyboard: mode,
                settings,
                keymap: Some(Keymap::with_overrides(mode, &overrides).unwrap()),
                ..Options::default()
            },
            clipboard.clone(),
            Theme::plain(),
        );
        Self {
            app,
            clipboard,
            path,
        }
    }

    fn control(&mut self, c: char) {
        self.app.on_event(Event::Key(ctrl(c)));
    }
    fn prefix(&mut self, c: char) {
        self.control('w');
        self.press(KeyCode::Char(c));
    }

    fn run(&mut self, sql: &str) {
        self.prefix('k');
        self.control('a');
        self.paste(sql);
        self.app
            .on_event(Event::Key(crate::common::shift(KeyCode::F(5))));
        self.wait();
        assert!(
            !self.app.console().editor.is_blank(),
            "{}",
            self.draw(120, 30)
        );
        assert!(
            !self.app.console().results.is_empty() || sql.contains("no_such_table"),
            "{}",
            self.draw(120, 30)
        );
        self.prefix('j');
    }

    fn wait(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            self.app.drain_events();
            if !self.app.console().is_busy()
                && self.app.table().is_none_or(|tab| !tab.is_busy())
                && !self.app.has_work()
            {
                break;
            }
            assert!(Instant::now() < deadline, "{}", self.draw(120, 30));
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn draw(&mut self, width: u16, height: u16) -> String {
        crate::common::screen_at(&mut self.app, width, height)
    }

    fn copy_report(&mut self) -> String {
        self.wait();
        self.control('c');
        self.clipboard.borrow().text.clone()
    }

    fn chart(&mut self, line: bool) {
        self.press(KeyCode::Char('b'));
        if line {
            self.press(KeyCode::Down);
        }
        self.press(KeyCode::Enter);
        self.press(KeyCode::Enter);
        self.press(KeyCode::Down);
        self.press(KeyCode::Enter);
    }
}

#[test]
fn profile_and_charts_work_in_both_modes_without_changing_sql_or_grid() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut s = Screen::new("modes", mode, Settings::default(), &[]);
        let sql = "SELECT 3 AS x, -2 AS y UNION ALL SELECT 1, 4 UNION ALL SELECT 3, 7;";
        s.run(sql);
        let generation = s.app.console().results[0].table.generation;
        s.press(KeyCode::Char('p'));
        let profile = s.copy_report();
        assert!(profile.contains("Distinct (without NULL): 2"), "{profile}");
        assert!(s.draw(80, 24).contains("Column profile"));
        s.press(KeyCode::Esc);
        for line in [false, true] {
            s.chart(line);
            let chart = s.copy_report();
            assert!(chart.contains("X=3 Y=-2"), "{chart}");
            assert!(chart.contains("X=1 Y=4"));
            assert!(chart.contains("X=3 Y=7"));
            let small = s.draw(80, 24);
            assert!(small.contains("Text chart"), "{small}");
            assert!(s.draw(110, 35).contains("Text chart"));
            s.press(KeyCode::Esc);
        }
        assert_eq!(s.app.console().editor.text(), sql);
        assert_eq!(s.app.console().results[0].table.generation, generation);
    }
}

#[test]
fn palette_and_panel_menu_show_analysis_with_effective_shortcuts() {
    let mut s = Screen::new(
        "keys",
        KeyboardMode::Conventional,
        Settings::default(),
        &[("gridProfile", &["z"])],
    );
    s.run("SELECT 1 AS x, 2 AS y;");
    let commands = s.app.context_menu();
    assert!(
        commands
            .iter()
            .flat_map(|group| &group.keys)
            .any(|(key, label)| key == "z" && *label == "Column profile")
    );
    s.prefix(' ');
    let screen = s.draw(80, 24);
    assert!(screen.contains("Column profile"), "{screen}");
    assert!(screen.contains("Text chart"), "{screen}");
    s.press(KeyCode::Char('z'));
    assert!(s.copy_report().contains("Column: x"));
    s.press(KeyCode::Esc);
    s.control('p');
    s.paste("histogram");
    assert!(s.draw(80, 24).contains("column profile"));
    s.press(KeyCode::Enter);
    assert!(s.copy_report().contains("Column: x"));
}

#[test]
fn comparison_uses_another_result_tab_and_the_selected_key() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut s = Screen::new("compare", mode, Settings::default(), &[]);
        s.run(
            "SELECT 1 AS id, 'before' AS v UNION ALL SELECT 2, 'removed';\n\
             SELECT 3 AS id, 'added' AS v UNION ALL SELECT 1, 'after';",
        );
        let screen = s.draw(100, 30);
        let labels: Vec<_> = s.app.console().results.iter().map(|r| r.label()).collect();
        assert_eq!(labels, ["#1", "#2"], "{screen}");
        assert_eq!(s.app.console().active, 1);
        s.press(KeyCode::Char('D'));
        let screen = s.draw(80, 24);
        assert!(screen.contains("Compare with result"), "{screen}");
        s.press(KeyCode::Enter);
        s.press(KeyCode::Down);
        s.press(KeyCode::Enter);
        s.press(KeyCode::Up);
        s.press(KeyCode::Enter);
        s.wait();
        let console = s.app.console();
        let labels: Vec<_> = console.results.iter().map(|r| r.label()).collect();
        assert_eq!(labels, ["#1", "#2", "Diff #2.2"]);
        assert_eq!(console.active, 2);
        let diff = &console.results[2];
        assert!(diff.diff);
        assert_eq!(diff.table.columns, ["Change", "id", "v"]);
        assert_eq!(diff.summary, "#1 -> #2: 1 added, 1 removed, 1 changed");
        let screen = s.draw(80, 24);
        for expected in ["~ before", "~ after", "+ added", "- removed", "Diff #2.2"] {
            assert!(screen.contains(expected), "{expected}\n{screen}");
        }
        // The changed cell has a mark, and the rows of an added or removed key have none.
        let marked = |label: &str| {
            screen
                .lines()
                .find(|line| line.contains(label))
                .is_some_and(|line| line.contains('*'))
        };
        assert!(marked("~ before") && marked("~ after"), "{screen}");
        assert!(!marked("+ added") && !marked("- removed"), "{screen}");
        // The result of the statement keeps its rows, and the diff has no analysis.
        assert_eq!(s.app.console().results[1].table.rows.len(), 2);
        s.press(KeyCode::Char('p'));
        assert!(s.draw(80, 24).contains("Analysis unavailable"));
        s.press(KeyCode::Esc);
    }
}

#[test]
fn comparison_needs_another_complete_tab_with_the_same_columns() {
    for sql in [
        "SELECT 1 AS id;",
        "SELECT 1 AS id; SELECT 2 AS other;",
        "SELECT 1 AS id UNION ALL SELECT 2; SELECT 3 AS id;",
    ] {
        let mut s = Screen::new(
            "refusal",
            KeyboardMode::Conventional,
            Settings {
                row_cap: 1,
                cap_in_sql: false,
                ..Settings::default()
            },
            &[],
        );
        s.run(sql);
        s.press(KeyCode::Char('D'));
        let screen = s.draw(120, 30);
        assert!(!screen.contains("Compare with result"), "{sql}\n{screen}");
        assert!(screen.contains("Analysis unavailable"), "{sql}\n{screen}");
    }
}

#[test]
fn a_full_budget_refuses_a_new_statement_and_allows_its_replacement() {
    let mut s = Screen::new(
        "budget",
        KeyboardMode::Conventional,
        Settings {
            budget_bytes: 20_000,
            ..Settings::default()
        },
        &[],
    );
    let fill = "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c LIMIT 100000) \
                SELECT x, 'some padding text' AS pad FROM c;";
    s.run(fill);
    assert_eq!(s.app.console().results.len(), 1);
    // The second statement has no tab to replace, so it finds no room.
    s.prefix('k');
    s.control('a');
    s.paste(&format!("{fill}\nSELECT 2 AS two;"));
    s.press(KeyCode::F(5));
    s.wait();
    let screen = s.draw(120, 30);
    assert!(screen.contains("data budget is full"), "{screen}");
    assert_eq!(s.app.console().results.len(), 1);
    // The same statement frees its old tab, so it runs.
    s.run(fill);
    assert_eq!(s.app.console().results.len(), 1);
}

#[test]
fn dialogs_block_sql_execution_and_cancel_keeps_text_cursor_and_grid() {
    let mut s = Screen::new(
        "cancel",
        KeyboardMode::Conventional,
        Settings::default(),
        &[],
    );
    s.run("SELECT 1 AS x, 2 AS y;");
    let generation = s.app.console().results[0].table.generation;
    let cursor = s.app.console().results[0].view;
    s.press(KeyCode::Char('b'));
    s.press(KeyCode::F(5));
    s.paste("DELETE FROM anything;");
    assert!(!s.app.console().is_busy());
    s.press(KeyCode::Esc);
    s.press(KeyCode::Char('p'));
    assert!(s.app.has_work());
    s.press(KeyCode::Esc);
    assert!(!s.app.has_work());
    assert_eq!(s.app.console().editor.text(), "SELECT 1 AS x, 2 AS y;");
    assert_eq!(s.app.console().results[0].table.generation, generation);
    assert_eq!(s.app.console().results[0].view.row, cursor.row);
    assert_eq!(s.app.console().results[0].view.col, cursor.col);
}

#[test]
fn a_large_column_profile_yields_to_cancel_in_both_modes() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut s = Screen::new("large-profile-cancel", mode, Settings::default(), &[]);
        s.run("SELECT hex(zeroblob(1024 * 1024)) AS value;");
        let generation = s.app.console().results[0].table.generation;
        s.press(KeyCode::Char('p'));
        s.app.drain_events();
        assert!(s.app.has_work());
        assert!(s.draw(80, 24).contains("Calculating loaded rows"));
        s.press(KeyCode::Esc);
        assert!(!s.app.has_work());
        assert_eq!(s.app.console().results[0].table.generation, generation);
        assert!(!s.app.console().is_busy());
    }
}

#[test]
fn mouse_can_choose_chart_type_and_columns() {
    let mut s = Screen::new(
        "mouse",
        KeyboardMode::Conventional,
        Settings::default(),
        &[],
    );
    s.run("SELECT 1 AS x, 2 AS y;");
    s.press(KeyCode::Char('b'));
    let screen = s.draw(80, 24);
    let rows: Vec<_> = screen.lines().collect();
    let row = rows.iter().position(|line| line.contains("Bar")).unwrap();
    let column = rows[row].find("Bar").unwrap();
    s.app.on_event(mouse(
        MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column as u16,
        row as u16,
    ));
    assert!(s.draw(80, 24).contains("numeric X"));
    s.press(KeyCode::Enter);
    s.press(KeyCode::Down);
    s.press(KeyCode::Enter);
    assert!(s.copy_report().contains("X=1 Y=2"));
}

#[test]
fn empty_results_have_a_profile_but_no_chart() {
    let mut s = Screen::new(
        "empty",
        KeyboardMode::Conventional,
        Settings::default(),
        &[],
    );
    s.run("SELECT 1 AS x, 2 AS y WHERE 0;");
    s.press(KeyCode::Char('p'));
    assert!(s.copy_report().contains("Rows: 0"));
    s.press(KeyCode::Esc);
    assert!(
        !s.app
            .context_menu()
            .iter()
            .flat_map(|group| &group.keys)
            .any(|(_, label)| *label == "Text chart")
    );
}

#[test]
fn table_profiles_label_partial_pages_and_refuse_pending_edits() {
    let mut s = Screen::new(
        "table",
        KeyboardMode::Conventional,
        Settings {
            page_size: 1,
            ..Settings::default()
        },
        &[],
    );
    s.run("CREATE TABLE demo(id INTEGER PRIMARY KEY, value INT); INSERT INTO demo VALUES(1, 3), (2, 4); SELECT id, value FROM demo;");
    open_table(&mut s.app, 0, "demo");
    s.wait();
    s.press(KeyCode::Char('p'));
    let profile = s.copy_report();
    assert!(profile.contains("incomplete result"), "{profile}");
    assert!(profile.contains("Rows: 1"));
    s.press(KeyCode::Esc);
    s.press(KeyCode::Char('n'));
    s.wait();
    assert!(!s.app.table().unwrap().result.edits.is_empty());
    assert!(
        !s.app
            .context_menu()
            .iter()
            .flat_map(|group| &group.keys)
            .any(|(_, label)| *label == "Column profile" || *label == "Text chart")
    );
}

#[test]
fn analysis_does_not_reread_the_database() {
    let mut s = Screen::new(
        "loaded-only",
        KeyboardMode::Conventional,
        Settings::default(),
        &[],
    );
    s.run("CREATE TABLE demo(x INT, y INT); INSERT INTO demo VALUES(1, 2); SELECT x, y FROM demo;");
    rusqlite::Connection::open(&s.path)
        .unwrap()
        .execute_batch("DROP TABLE demo;")
        .unwrap();
    s.press(KeyCode::Char('p'));
    assert!(s.copy_report().contains("Rows: 1"));
    s.press(KeyCode::Esc);
    s.chart(false);
    assert!(s.copy_report().contains("X=1 Y=2"));
}

#[test]
fn long_reports_scroll_with_the_mouse_and_keep_the_grid_cursor() {
    let mut s = Screen::new(
        "scroll",
        KeyboardMode::Conventional,
        Settings::default(),
        &[],
    );
    s.run("WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM n WHERE x<100) SELECT x, x AS y FROM n;");
    s.chart(false);
    s.wait();
    let first = s.draw(80, 24);
    s.app.on_event(mouse(MouseEventKind::ScrollDown, 40, 15));
    let next = s.draw(80, 24);
    assert_ne!(first, next);
    assert_eq!(s.app.console().results[0].view.row, 0);
    s.press(KeyCode::Esc);
}

#[test]
fn the_chart_view_replaces_the_grid_in_both_modes_without_running_sql() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut s = Screen::new("chart-view", mode, Settings::default(), &[]);
        let sql = "SELECT '2026-12-01 10:00:00' AS day, 5 AS sales \
                   UNION ALL SELECT '2026-12-02 10:00:00', 8 \
                   UNION ALL SELECT '2026-12-03 10:00:00', 3;";
        s.run(sql);
        let generation = s.app.console().results[0].table.generation;
        s.press(KeyCode::Char('V'));
        s.wait();
        let screen = s.draw(80, 24);
        assert!(screen.contains("■1 sales"), "{screen}");
        assert!(screen.contains("1 series"), "{screen}");
        // The cursor shows the point under it in text.
        s.press(KeyCode::Right);
        let screen = s.draw(80, 24);
        assert!(screen.contains("2026-12-01 10:00:00"), "{screen}");
        s.control('c');
        assert!(s.clipboard.borrow().text.contains("sales"));
        s.press(KeyCode::Char('V'));
        let screen = s.draw(80, 24);
        assert!(!screen.contains("■1 sales"), "{screen}");
        assert_eq!(s.app.console().editor.text(), sql);
        assert_eq!(s.app.console().results[0].table.generation, generation);
    }
}

#[test]
fn the_chart_columns_list_draws_one_bar_per_row() {
    let mut s = Screen::new(
        "chart-columns",
        KeyboardMode::Conventional,
        Settings::default(),
        &[],
    );
    s.run("SELECT 'north' AS region, 10 AS sales UNION ALL SELECT 'south', 4;");
    s.press(KeyCode::Char('B'));
    let screen = s.draw(80, 24);
    assert!(screen.contains(text::CHART_PICK_KIND), "{screen}");
    // Bars, with the region on the X axis.
    s.press(KeyCode::Down);
    s.press(KeyCode::Down);
    s.press(KeyCode::Enter);
    // The list starts on the columns in use: the region names the bars.
    assert!(s.draw(80, 24).contains(text::CHART_PICK_X));
    s.press(KeyCode::Enter);
    // The sales column is checked already; the first row goes on.
    let screen = s.draw(80, 24);
    assert!(screen.contains("[x] 2: sales"), "{screen}");
    s.press(KeyCode::Enter);
    s.press(KeyCode::Enter);
    s.wait();
    let screen = s.draw(80, 24);
    assert!(screen.contains("north"), "{screen}");
    assert!(screen.contains("█"), "{screen}");
    assert!(screen.contains("2 bars"), "{screen}");
}

#[test]
fn the_mouse_moves_the_cursor_of_the_chart_and_leaves_the_hidden_grid() {
    let mut s = Screen::new(
        "chart-mouse",
        KeyboardMode::Conventional,
        Settings::default(),
        &[],
    );
    s.run("SELECT 'north' AS region, 10 AS sales UNION ALL SELECT 'south', 4;");
    s.press(KeyCode::Char('B'));
    for code in [KeyCode::Down, KeyCode::Down, KeyCode::Enter] {
        s.press(code);
    }
    for _ in 0..3 {
        s.press(KeyCode::Enter);
    }
    s.wait();
    let screen = s.draw(80, 24);
    let width = |s: &Screen| s.app.console().results[0].table.width(0);
    let widths = width(&s);
    let (x, y) = cell_of(&screen, "south");
    // A click on a bar puts the cursor on it, and the hidden grid stays as it was.
    s.mouse(MouseEventKind::Down(MouseButton::Left), x, y);
    s.mouse(MouseEventKind::Drag(MouseButton::Left), x + 6, y);
    s.mouse(MouseEventKind::Up(MouseButton::Left), x + 6, y);
    let result = &s.app.console().results[0];
    assert_eq!(result.chart.as_ref().unwrap().cursor, Some(1), "{screen}");
    assert_eq!((result.view.row, result.view.col), (0, 0));
    assert!(result.view.selection().is_none());
    assert_eq!(width(&s), widths);
    // The wheel moves the cursor one bar at a time.
    s.mouse(MouseEventKind::ScrollUp, x, y);
    let result = &s.app.console().results[0];
    assert_eq!(result.chart.as_ref().unwrap().cursor, Some(0));
    assert_eq!(result.view.top, 0);
    s.mouse(MouseEventKind::ScrollDown, x, y);
    assert_eq!(
        s.app.console().results[0].chart.as_ref().unwrap().cursor,
        Some(1)
    );
}

#[test]
fn a_click_on_the_legend_of_the_chart_selects_its_series() {
    let mut s = Screen::new(
        "chart-legend-click",
        KeyboardMode::Conventional,
        Settings::default(),
        &[],
    );
    s.run(
        "SELECT '2026-12-01 10:00:00' AS day, 5 AS sales, 1 AS returns \
         UNION ALL SELECT '2026-12-02 10:00:00', 8, 2;",
    );
    s.press(KeyCode::Char('V'));
    s.wait();
    let screen = s.draw(80, 24);
    let (x, y) = cell_of(&screen, "■2 returns");
    s.mouse(MouseEventKind::Down(MouseButton::Left), x + 3, y);
    assert_eq!(
        s.app.console().results[0].chart.as_ref().unwrap().selected,
        1
    );
}

#[test]
fn a_click_on_the_rename_prompt_moves_its_cursor_by_display_columns() {
    let mut s = Screen::new(
        "rename-click",
        KeyboardMode::Conventional,
        Settings::default(),
        &[],
    );
    s.control('p');
    s.app
        .on_event(Event::Paste("Rename the console".to_owned()));
    s.press(KeyCode::Enter);
    s.press(KeyCode::End);
    for _ in 0..40 {
        s.press(KeyCode::Backspace);
    }
    s.app.on_event(Event::Paste("日本ab".to_owned()));
    let screen = s.draw(80, 24);
    let (x, y) = cell_of(&screen, "日 本 ab");
    // The wide characters take two columns each: the click on `a` lands before it.
    s.mouse(MouseEventKind::Down(MouseButton::Left), x + 4, y);
    s.app.on_event(Event::Paste("Z".to_owned()));
    // The second half of a wide character puts the cursor before it.
    s.mouse(MouseEventKind::Down(MouseButton::Left), x + 1, y);
    s.app.on_event(Event::Paste("Y".to_owned()));
    s.press(KeyCode::Enter);
    assert_eq!(s.app.console().name, "Y日本Zab");
}

#[test]
fn the_wheel_changes_the_scale_of_the_chart_picture() {
    let mut s = Screen::new(
        "chart-save-wheel",
        KeyboardMode::Conventional,
        Settings::default(),
        &[],
    );
    s.run("SELECT 'north' AS region, 10 AS sales UNION ALL SELECT 'south', 4;");
    s.press(KeyCode::Char('V'));
    s.wait();
    s.press(KeyCode::Char('e'));
    let screen = s.draw(80, 24);
    assert!(screen.contains("Scale: 1x"), "{screen}");
    let (x, y) = cell_of(&screen, "Scale: 1x");
    s.mouse(MouseEventKind::ScrollDown, x, y);
    s.mouse(MouseEventKind::ScrollDown, x, y);
    s.mouse(MouseEventKind::ScrollUp, x, y);
    let screen = s.draw(80, 24);
    assert!(screen.contains("Scale: 2x"), "{screen}");
    // A click at the start of the file name puts the cursor there.
    let (x, y) = cell_of(&screen, "console-1-chart.svg");
    s.mouse(MouseEventKind::Down(MouseButton::Left), x, y);
    s.app.on_event(Event::Paste("my-".to_owned()));
    assert!(s.draw(80, 24).contains("my-console-1-chart.svg"));
}

#[test]
fn the_chart_commands_show_their_shortcuts_and_custom_keys() {
    let mut s = Screen::new(
        "chart-keys",
        KeyboardMode::Conventional,
        Settings::default(),
        &[("gridView", &["z"])],
    );
    s.run("SELECT 1 AS x, 2 AS y;");
    let commands = s.app.context_menu();
    assert!(
        commands
            .iter()
            .flat_map(|group| &group.keys)
            .any(|(key, label)| key == "z" && *label == "Grid or chart")
    );
    s.control('p');
    s.paste("prometheus time series");
    assert!(s.draw(80, 24).contains("grid and the chart"));
    s.press(KeyCode::Enter);
    s.wait();
    assert!(s.app.console().results[0].chart.is_some());
}

#[test]
fn a_result_without_numbers_explains_that_no_chart_fits() {
    let mut s = Screen::new(
        "chart-text",
        KeyboardMode::Conventional,
        Settings::default(),
        &[],
    );
    s.run("SELECT 'a' AS name;");
    s.press(KeyCode::Char('V'));
    s.wait();
    let screen = s.draw(80, 24);
    assert!(
        screen.contains("No chart: the result has no numeric"),
        "{screen}"
    );
}

impl crate::common::Drive for Screen {
    fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }
}
