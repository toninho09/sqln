// The diagram tab in the application: the keys, the mouse, the copy, and the read of a
// real SQLite file.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::common::Drive as _;
use crate::common::{ctrl, key, shift, temp_db};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use sqln::app::{App, Options};
use sqln::clipboard::MemoryClipboard;
use sqln::console::Phase;
use sqln::diagram::Focus;
use sqln::exec::{ExecEvent, ExecutionEnd, ReadLimit, SinkEvent, StatementKey};
use sqln::grid::{Budget, Row, Value, row_cost};
use sqln::navigator::RowKind;
use sqln::ui::theme::Theme;

const SETUP: &str = "\
    CREATE TABLE owners(id INTEGER PRIMARY KEY, name TEXT);\
    CREATE TABLE items(\
      id INTEGER PRIMARY KEY,\
      owner INTEGER REFERENCES owners(id),\
      label TEXT NOT NULL);\
    CREATE TABLE notes(id INTEGER PRIMARY KEY, body TEXT);\
    CREATE VIEW labels AS SELECT label FROM items;";

struct Fixture {
    app: App,
    clipboard: Rc<RefCell<MemoryClipboard>>,
    path: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        Self::with(name, "")
    }

    /// Adds tables to the schema of the tests.
    fn with(name: &str, more: &str) -> Self {
        let path = temp_db!(name);
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch(&format!("{SETUP}{more}"))
            .unwrap();
        let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
        let options = Options {
            database: Some(path.clone()),
            ..Options::default()
        };
        Self {
            app: App::new(options, clipboard.clone(), Theme::plain()),
            clipboard,
            path,
        }
    }

    fn mouse(&mut self, kind: MouseEventKind, column: u16, row: u16) {
        self.app.on_event(Event::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }));
    }

    /// Presses `d` on a row of the navigator and waits for the end of the read.
    fn diagram_of(&mut self, kinds: &[RowKind], name: &str) {
        crate::common::select_row(&mut self.app, 0, kinds, name);
        self.code(KeyCode::Char('d'));
        self.idle();
    }

    fn idle(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            self.app.drain_events();
            if self.app.diagram().is_none_or(|tab| !tab.is_busy()) {
                break;
            }
            assert!(Instant::now() < deadline, "the read did not end");
            std::thread::sleep(Duration::from_millis(1));
        }
        self.app.drain_events();
    }

    /// Waits until a diagram is on screen, after a read of the catalog, and then for
    /// the end of its own read.
    fn opened(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while self.app.diagram().is_none() {
            self.app.drain_events();
            assert!(Instant::now() < deadline, "the diagram did not open");
            std::thread::sleep(Duration::from_millis(1));
        }
        self.idle();
    }

    fn selected(&self) -> String {
        let tab = self.app.diagram().unwrap();
        tab.selected_relation().unwrap().relation
    }

    fn screen(&mut self) -> String {
        self.screen_at(120, 30)
    }

    /// Returns the column and the row of a text on the screen.
    fn locate(&mut self, text: &str) -> (u16, u16) {
        let screen = self.screen();
        for (row, line) in screen.lines().enumerate() {
            if let Some(start) = line.find(text) {
                let column = line[..start].chars().count();
                return (column as u16, row as u16);
            }
        }
        panic!("{text:?} is not on the screen:\n{screen}");
    }
}

/// Returns SQL for `count` tables without keys, which make the picture tall.
fn tables(count: usize) -> String {
    (0..count)
        .map(|index| format!("CREATE TABLE loose{index:02}(a TEXT, b TEXT, c TEXT);"))
        .collect()
}

#[test]
fn d_on_a_schema_shows_its_tables_and_their_keys() {
    let mut f = Fixture::new("diagram-schema");
    f.diagram_of(&[RowKind::Schema], "main");
    assert!(!f.app.navigator_focused());
    let tab = f.app.diagram().unwrap();
    assert_eq!(tab.focus, Focus::Schema("main".to_owned()));
    let names: Vec<&str> = tab
        .model
        .entities
        .iter()
        .map(|entity| entity.relation.relation.as_str())
        .collect();
    // The view stays out.
    assert_eq!(names, ["items", "notes", "owners"]);
    let screen = f.screen();
    assert!(screen.contains("main (diagram)"), "{screen}");
    assert!(screen.contains("3 tables · 1 key"), "{screen}");
    // The plain set marks the keys with text, and the arrow points to the parent.
    assert!(screen.contains("PK id"), "{screen}");
    assert!(screen.contains("FK owner"), "{screen}");
    assert!(screen.contains("│<"), "{screen}");
    assert!(screen.contains("DIAGRAM"), "{screen}");
}

#[test]
fn d_on_a_table_shows_the_table_and_its_neighbors() {
    let mut f = Fixture::new("diagram-table");
    f.diagram_of(&[RowKind::Table], "owners");
    let tab = f.app.diagram().unwrap();
    let names: Vec<&str> = tab
        .model
        .entities
        .iter()
        .map(|entity| entity.relation.relation.as_str())
        .collect();
    assert_eq!(names, ["items", "owners"]);
    assert_eq!(f.selected(), "owners");
    let screen = f.screen();
    assert!(screen.contains("owners (diagram)"), "{screen}");
}

#[test]
fn d_on_a_column_shows_the_diagram_of_its_table() {
    let mut f = Fixture::new("diagram-column");
    crate::common::select_row(&mut f.app, 0, &[RowKind::Table], "notes");
    f.code(KeyCode::Right);
    // The columns of a table arrive after its row opens.
    let deadline = Instant::now() + Duration::from_secs(20);
    while f.app.navigator().current(f.app.connections()).unwrap().kind != RowKind::Column {
        f.app.drain_events();
        f.code(KeyCode::Down);
        f.code(KeyCode::Up);
        assert!(Instant::now() < deadline, "the columns did not arrive");
        if f.app.connections()[0]
            .catalog()
            .and_then(|catalog| catalog.relation(Some("main"), "notes"))
            .is_some_and(|(_, relation)| {
                matches!(relation.columns, sqln::catalog::Columns::Loaded(_))
            })
        {
            f.code(KeyCode::Down);
        }
    }
    f.code(KeyCode::Char('d'));
    f.idle();
    let focus = &f.app.diagram().unwrap().focus;
    assert!(matches!(focus, Focus::Table(table) if table.relation == "notes"));
}

#[test]
fn a_view_and_a_second_d_open_no_new_tab() {
    let mut f = Fixture::new("diagram-view");
    f.diagram_of(&[RowKind::View], "labels");
    assert!(f.app.diagrams().is_empty());
    let screen = f.screen();
    assert!(screen.contains("A view has no keys"), "{screen}");

    f.diagram_of(&[RowKind::Schema], "main");
    f.diagram_of(&[RowKind::Schema], "main");
    assert_eq!(f.app.diagrams().len(), 1);
}

#[test]
fn the_explorer_page_lists_the_diagram_except_on_a_view() {
    let mut f = Fixture::new("diagram-page");
    crate::common::select_row(&mut f.app, 0, &[RowKind::Table], "items");
    let page = crate::common::explorer_page(&f.app);
    assert!(page.contains(&"d ER diagram".to_owned()), "{page:?}");
    crate::common::select_row(&mut f.app, 0, &[RowKind::View], "labels");
    let page = crate::common::explorer_page(&f.app);
    assert!(!page.iter().any(|row| row.contains("diagram")), "{page:?}");
}

#[test]
fn arrows_select_the_nearest_table_and_keys_only_hides_the_other_columns() {
    let mut f = Fixture::new("diagram-select");
    f.diagram_of(&[RowKind::Schema], "main");
    // The first box is at the top left, and the parent stands on the left of its child.
    assert_eq!(f.selected(), "owners");
    f.code(KeyCode::Right);
    assert_eq!(f.selected(), "items");
    f.code(KeyCode::Left);
    assert_eq!(f.selected(), "owners");
    f.code(KeyCode::Right);
    // A table without keys stands under the layers.
    f.code(KeyCode::Down);
    assert_eq!(f.selected(), "notes");

    assert!(f.screen().contains("body"));
    f.code(KeyCode::Char('K'));
    let screen = f.screen();
    assert!(!screen.contains("body"), "{screen}");
    assert!(screen.contains("keys only"), "{screen}");
    assert_eq!(f.selected(), "notes");
    f.code(KeyCode::Char('K'));
    assert!(f.screen().contains("body"));
}

#[test]
fn shift_arrows_and_the_wheel_move_the_view() {
    let mut f = Fixture::with("diagram-pan", &tables(30));
    f.diagram_of(&[RowKind::Schema], "main");
    // A small view leaves part of the picture out.
    f.screen_at(80, 24);
    f.press(shift(KeyCode::Down));
    let tab = f.app.diagram().unwrap();
    assert!(tab.top > 0, "the view did not move");
    let top = tab.top;
    f.press(shift(KeyCode::Up));
    assert!(f.app.diagram().unwrap().top < top);
    // The wheel over the picture moves the view, and no grid of the console.
    f.screen_at(80, 24);
    f.mouse(MouseEventKind::ScrollDown, 50, 10);
    assert!(f.app.diagram().unwrap().top > 0);
}

#[test]
fn a_click_selects_a_box_and_a_drag_moves_the_view() {
    let mut f = Fixture::with("diagram-mouse", &tables(30));
    f.diagram_of(&[RowKind::Schema], "main");
    let (column, row) = f.locate(" owners ");
    f.mouse(
        MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column,
        row,
    );
    assert_eq!(f.selected(), "owners");
    f.screen_at(80, 24);
    let (column, row) = (60, 15);
    f.mouse(
        MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column,
        row,
    );
    f.mouse(
        MouseEventKind::Drag(crossterm::event::MouseButton::Left),
        column,
        row - 3,
    );
    f.mouse(
        MouseEventKind::Up(crossterm::event::MouseButton::Left),
        column,
        row - 3,
    );
    assert_eq!(f.app.diagram().unwrap().top, 3);
}

#[test]
fn enter_opens_the_data_and_i_opens_the_structure() {
    let mut f = Fixture::new("diagram-open");
    f.diagram_of(&[RowKind::Schema], "main");
    f.code(KeyCode::Enter);
    assert!(f.app.diagram().is_none());
    assert_eq!(f.app.table().unwrap().relation.relation, "owners");

    f.press(ctrl('w'));
    f.code(KeyCode::Char('p'));
    assert_eq!(f.selected(), "owners");
    f.code(KeyCode::Char('i'));
    let table = f.app.table().unwrap();
    assert!(table.structure.is_some());
    assert_eq!(table.relation.relation, "owners");
}

#[test]
fn y_copies_the_mermaid_text_of_the_boxes() {
    let mut f = Fixture::new("diagram-copy");
    f.diagram_of(&[RowKind::Schema], "main");
    f.code(KeyCode::Char('y'));
    let copied = f.clipboard.borrow().text.clone();
    assert!(copied.starts_with("erDiagram\n"), "{copied}");
    assert!(copied.contains("e3 |o..o{ e1 : \"owner\""), "{copied}");
    assert!(f.screen().contains("Copied."));
}

#[test]
fn r_reads_the_schema_again() {
    let mut f = Fixture::new("diagram-reload");
    f.diagram_of(&[RowKind::Schema], "main");
    rusqlite::Connection::open(&f.path)
        .unwrap()
        .execute_batch("CREATE TABLE tags(id INTEGER PRIMARY KEY, item INT REFERENCES items);")
        .unwrap();
    assert_eq!(f.app.diagram().unwrap().model.entities.len(), 3);
    f.code(KeyCode::Char('R'));
    f.idle();
    let tab = f.app.diagram().unwrap();
    assert_eq!(tab.model.entities.len(), 4);
    assert_eq!(tab.model.links.len(), 2);
    assert_eq!(f.selected(), "owners");
}

#[test]
fn the_hint_row_and_f1_name_the_keys_of_the_diagram() {
    let mut f = Fixture::new("diagram-hint");
    f.diagram_of(&[RowKind::Schema], "main");
    let hint = f.app.hint();
    assert!(
        hint.contains("Enter data")
            && hint.contains("i struct")
            && hint.contains("K keys only")
            && hint.contains("y mermaid"),
        "{hint}"
    );
    f.code(KeyCode::F(1));
    for _ in sqln::ui::text::GUIDE {
        f.code(KeyCode::Tab);
    }
    let screen = f.screen();
    assert!(screen.contains("Diagram"), "{screen}");
    assert!(screen.contains("Select the table above"), "{screen}");
}

#[test]
fn closing_the_diagram_shows_the_tab_at_its_place() {
    let mut f = Fixture::new("diagram-close");
    f.diagram_of(&[RowKind::Schema], "main");
    f.press(ctrl('w'));
    f.code(KeyCode::Char('c'));
    assert!(f.app.diagram().is_none());
    assert!(f.app.diagrams().is_empty());
    assert!(!f.screen().contains("(diagram)"));
}

// The read of a tab, without the application.

fn rows(texts: &[&[&str]]) -> Vec<Row> {
    texts
        .iter()
        .map(|cells| cells.iter().map(|cell| Value::Text(cell)).collect())
        .collect()
}

#[test]
fn a_read_returns_its_rows_to_the_budget_at_the_end_and_at_the_close() {
    use sqln::diagram_tab::DiagramTab;

    let budget = Budget::new(1 << 20);
    let focus = Focus::Schema("main".to_owned());
    // Each row enters the budget, as the sink of a connector does.
    let event = |execution, index, cells: &[&[&str]]| {
        let rows = rows(cells);
        for row in &rows {
            budget.reserve(row);
        }
        let bytes: usize = rows.iter().map(row_cost).sum();
        ExecEvent::Sink(SinkEvent::Rows {
            key: StatementKey {
                console: 7,
                execution,
                index,
            },
            rows,
            bytes,
        })
    };
    let columns: &[&[&str]] = &[&["main", "t", "id", "INTEGER", "no", "1"]];

    let mut tab = DiagramTab::new(7, 1, focus.clone(), 1);
    tab.started(1);
    tab.on_event(event(1, 0, columns), &budget);
    // The rows of an old read leave at once.
    tab.on_event(event(0, 0, columns), &budget);
    tab.on_event(
        ExecEvent::Sink(SinkEvent::ResultDone {
            key: StatementKey {
                console: 7,
                execution: 1,
                index: 0,
            },
            rows: 1,
            limit: ReadLimit::Budget,
        }),
        &budget,
    );
    tab.on_event(
        ExecEvent::ExecutionFinished {
            fix: None,
            console: 7,
            execution: 1,
            end: ExecutionEnd::Completed,
            message: None,
        },
        &budget,
    );
    assert_eq!(budget.used(), 0);
    assert_eq!(tab.phase, Phase::Idle);
    assert!(tab.partial);
    assert_eq!(tab.model.entities.len(), 1);

    let mut tab = DiagramTab::new(8, 1, focus, 2);
    tab.started(2);
    tab.on_event(event(2, 1, columns), &budget);
    assert!(budget.used() > 0);
    tab.release(&budget);
    assert_eq!(budget.used(), 0);
}

#[test]
fn hostile_names_reach_neither_the_screen_nor_the_copy() {
    let evil = "CREATE TABLE \"bad\u{1b}[31m\u{7}\" (\"c\u{1b}]0;x\u{7}\" INT, \"q\"\"\" INT);";
    let mut f = Fixture::with("diagram-evil", evil);
    f.diagram_of(&[RowKind::Schema], "main");
    assert_eq!(f.app.diagram().unwrap().model.entities.len(), 4);
    let mut terminal = Terminal::new(TestBackend::new(160, 40)).unwrap();
    terminal.draw(|frame| f.app.draw(frame)).unwrap();
    for cell in terminal.backend().buffer().content() {
        assert!(!cell.symbol().chars().any(char::is_control), "{cell:?}");
    }
    f.code(KeyCode::Char('y'));
    let copied = f.clipboard.borrow().text.clone();
    assert!(
        !copied.chars().any(|c| c.is_control() && c != '\n'),
        "{copied}"
    );
}

#[test]
fn the_vim_keys_select_the_tables() {
    let path = temp_db!("diagram-vim");
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch(SETUP)
        .unwrap();
    let options = Options {
        database: Some(path.clone()),
        keyboard: sqln::editor::KeyboardMode::Vim,
        ..Options::default()
    };
    let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
    let mut f = Fixture {
        app: App::new(options, clipboard.clone(), Theme::plain()),
        clipboard,
        path,
    };
    f.diagram_of(&[RowKind::Schema], "main");
    assert_eq!(f.selected(), "owners");
    f.code(KeyCode::Char('l'));
    assert_eq!(f.selected(), "items");
    f.code(KeyCode::Char('j'));
    assert_eq!(f.selected(), "notes");
    f.code(KeyCode::Char('k'));
    assert_eq!(f.selected(), "owners");
}

#[test]
fn a_paste_on_a_diagram_does_not_reach_the_console() {
    let mut f = Fixture::new("diagram-paste");
    f.diagram_of(&[RowKind::Schema], "main");
    f.app.on_event(Event::Paste("DROP TABLE items;".to_owned()));
    f.code(KeyCode::Char('x'));
    assert!(f.app.console().editor.is_blank());
}

#[test]
fn ctrl_w_d_opens_the_diagram_of_the_row_the_table_or_the_console() {
    let mut f = Fixture::new("diagram-prefix");
    let menu = |f: &Fixture| crate::common::prefix_page(&f.app);
    // The console of the file shows the current schema.
    assert!(menu(&f).contains(&"D ER diagram".to_owned()));
    f.press(ctrl('w'));
    f.press(KeyEvent::new(KeyCode::Char('D'), KeyModifiers::SHIFT));
    f.opened();
    assert_eq!(
        f.app.diagram().unwrap().focus,
        Focus::Schema("main".to_owned())
    );
    // On a diagram, the row leaves the menu.
    assert!(!menu(&f).contains(&"D ER diagram".to_owned()));

    // A table tab shows the diagram of its table.
    crate::common::open_table(&mut f.app, 0, "items");
    f.press(ctrl('w'));
    f.code(KeyCode::Char('D'));
    f.idle();
    let focus = &f.app.diagram().unwrap().focus;
    assert!(matches!(focus, Focus::Table(table) if table.relation == "items"));

    // In the explorer, the row decides, and a view gives the reason.
    crate::common::select_row(&mut f.app, 0, &[RowKind::View], "labels");
    assert!(!menu(&f).contains(&"D ER diagram".to_owned()));
    crate::common::select_row(&mut f.app, 0, &[RowKind::Table], "notes");
    f.press(ctrl('w'));
    f.code(KeyCode::Char('D'));
    f.idle();
    let focus = &f.app.diagram().unwrap().focus;
    assert!(matches!(focus, Focus::Table(table) if table.relation == "notes"));
    assert_eq!(f.app.diagrams().len(), 3);
}

#[test]
fn d_on_a_connection_reads_its_catalog_and_then_opens_its_schema() {
    let mut f = Fixture::new("diagram-connection");
    f.press(ctrl('w'));
    f.code(KeyCode::Char('h'));
    assert_eq!(
        f.app.navigator().current(f.app.connections()).unwrap().kind,
        RowKind::Connection
    );
    assert!(f.app.connections()[0].catalog().is_none());
    assert!(f.app.hint().contains("d diagram"), "{}", f.app.hint());
    f.code(KeyCode::Char('d'));
    f.opened();
    let tab = f.app.diagram().unwrap();
    assert_eq!(tab.focus, Focus::Schema("main".to_owned()));
    assert_eq!(tab.model.entities.len(), 3);
}

#[test]
fn two_connections_that_wait_for_their_catalogs_open_both_diagrams() {
    use sqln::connection::Definition;
    use sqln::connector::sqlite::SqliteTarget;

    let definitions = ["diagram-wait-a", "diagram-wait-b"].map(|name| {
        let path = temp_db!(name);
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch(SETUP)
            .unwrap();
        Definition::sqlite(SqliteTarget::new(&path))
    });
    let options = Options {
        connections: definitions.to_vec(),
        ..Options::default()
    };
    let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
    let mut app = App::new(options, clipboard, Theme::plain());
    let press = |app: &mut App, event| app.on_event(Event::Key(event));
    press(&mut app, ctrl('w'));
    press(&mut app, key(KeyCode::Char('h')));
    press(&mut app, key(KeyCode::Char('d')));
    press(&mut app, key(KeyCode::Down));
    let row = app.navigator().current(app.connections()).unwrap();
    assert_eq!((row.kind, row.connection), (RowKind::Connection, 1));
    press(&mut app, key(KeyCode::Char('d')));

    let deadline = Instant::now() + Duration::from_secs(20);
    while app.diagrams().len() < 2 {
        app.drain_events();
        assert!(Instant::now() < deadline, "a diagram did not open");
        std::thread::sleep(Duration::from_millis(1));
    }
    let mut opened: Vec<_> = app.diagrams().iter().map(|tab| tab.connection).collect();
    opened.sort();
    opened.dedup();
    assert_eq!(opened.len(), 2);
}

impl crate::common::Drive for Fixture {
    fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }
}

#[test]
fn plus_and_minus_step_the_detail_of_the_boxes() {
    let mut f = Fixture::new("diagram-zoom");
    f.diagram_of(&[RowKind::Schema], "main");
    assert!(f.screen().contains("body"));
    f.code(KeyCode::Char('-'));
    let screen = f.screen();
    assert!(screen.contains("keys only"), "{screen}");
    assert!(!screen.contains("body"), "{screen}");
    f.code(KeyCode::Char('-'));
    let screen = f.screen();
    assert!(screen.contains("names only"), "{screen}");
    assert!(!screen.contains("PK id"), "{screen}");
    assert!(screen.contains("notes"), "{screen}");
    // The bottom level refuses with its reason, and the selection stays.
    f.code(KeyCode::Char('-'));
    assert!(f.screen().contains("already show only the names"));
    f.code(KeyCode::Char('+'));
    f.code(KeyCode::Char('+'));
    let screen = f.screen();
    assert!(screen.contains("body"), "{screen}");
    f.code(KeyCode::Char('+'));
    assert!(f.screen().contains("already show all the columns"));
}

#[test]
fn the_search_finds_tables_and_columns_and_the_keys_step_through_the_matches() {
    let mut f = Fixture::new("diagram-search");
    f.diagram_of(&[RowKind::Schema], "main");
    f.code(KeyCode::Char('/'));
    // The keys are text while the search is typed, so `n` and `K` do not run commands.
    f.type_text("Ow");
    let tab = f.app.diagram().unwrap();
    assert_eq!(
        tab.search.as_ref().unwrap().matches.len(),
        2,
        "owners and items"
    );
    // The search starts at the selected box, and the first box is the parent.
    assert_eq!(f.selected(), "owners");
    let screen = f.screen();
    assert!(screen.contains("[items]"), "{screen}");
    assert!(screen.contains("[owners]"), "{screen}");
    assert!(!screen.contains("[notes]"), "{screen}");
    assert!(screen.contains("/Ow (2/2)"), "{screen}");
    assert!(screen.contains("Enter keep"), "{screen}");
    // Enter keeps the matches and gives the keys back to the diagram.
    f.code(KeyCode::Enter);
    assert!(!f.app.diagram().unwrap().is_searching());
    f.code(KeyCode::Char('n'));
    assert_eq!(f.selected(), "items");
    f.code(KeyCode::Char('n'));
    assert_eq!(f.selected(), "owners");
    f.code(KeyCode::Char('N'));
    assert_eq!(f.selected(), "items");
    // Esc closes the search and the marks.
    f.code(KeyCode::Char('/'));
    f.code(KeyCode::Esc);
    let screen = f.screen();
    assert!(f.app.diagram().unwrap().search.is_none());
    assert!(!screen.contains("[owners]"), "{screen}");
}

#[test]
fn a_search_finds_a_column_name_and_a_missing_name_says_so() {
    let mut f = Fixture::new("diagram-search-column");
    f.diagram_of(&[RowKind::Schema], "main");
    f.code(KeyCode::Char('/'));
    f.type_text("body");
    assert_eq!(f.selected(), "notes");
    f.code(KeyCode::Backspace);
    f.code(KeyCode::Backspace);
    f.code(KeyCode::Backspace);
    f.code(KeyCode::Backspace);
    f.type_text("zzz");
    let screen = f.screen();
    assert!(screen.contains("/zzz (no match)"), "{screen}");
    f.code(KeyCode::Enter);
    f.code(KeyCode::Char('n'));
    assert!(f.screen().contains("no match"));
}

#[test]
fn the_search_works_at_the_smallest_terminal() {
    let mut f = Fixture::new("diagram-search-small");
    f.diagram_of(&[RowKind::Schema], "main");
    f.code(KeyCode::Char('/'));
    f.type_text("notes");
    let screen = f.screen_at(80, 24);
    assert!(screen.contains("/notes (1/1)"), "{screen}");
}

#[test]
fn esc_closes_the_search_that_enter_kept_and_enter_closes_an_empty_search() {
    // Regression: after `Enter` the search had no text field, so `Esc` did nothing, and
    // `Enter` on a search without text kept it open.
    let mut f = Fixture::new("diagram-search-esc");
    f.diagram_of(&[RowKind::Schema], "main");
    f.code(KeyCode::Char('/'));
    f.code(KeyCode::Enter);
    assert!(f.app.diagram().unwrap().search.is_none());
    f.code(KeyCode::Char('/'));
    f.type_text("notes");
    f.code(KeyCode::Enter);
    let kept = f.app.diagram().unwrap().search.is_some();
    assert!(kept);
    f.code(KeyCode::Esc);
    let screen = f.screen();
    assert!(f.app.diagram().unwrap().search.is_none(), "{screen}");
    assert!(!screen.contains("[notes]"), "{screen}");
    assert!(!screen.contains("/notes"), "{screen}");
}

#[test]
fn a_step_of_the_search_without_a_search_says_how_to_open_one() {
    let mut f = Fixture::new("diagram-search-none");
    f.diagram_of(&[RowKind::Schema], "main");
    f.code(KeyCode::Char('n'));
    assert!(f.screen().contains("no search: / opens one"));
    f.code(KeyCode::Char('/'));
    f.type_text("notes");
    f.code(KeyCode::Enter);
    f.code(KeyCode::Char('n'));
    assert_eq!(f.selected(), "notes");
    assert!(!f.screen().contains("no search"));
}

#[test]
fn e_saves_the_diagram_as_a_new_svg_file_and_never_overwrites() {
    let mut f = Fixture::new("diagram-export");
    f.diagram_of(&[RowKind::Schema], "main");
    let folder = crate::common::temp_dir!("diagram-export");
    let path = folder.join("picture.svg");
    f.code(KeyCode::Char('e'));
    let screen = f.screen();
    assert!(screen.contains("Save the diagram as SVG"), "{screen}");
    assert!(screen.contains("main-diagram.svg"), "{screen}");
    for _ in 0..40 {
        f.code(KeyCode::Backspace);
    }
    f.code(KeyCode::Enter);
    assert!(f.screen().contains("Type a file name"));
    f.type_text(&path.display().to_string());
    f.code(KeyCode::Enter);
    let svg = std::fs::read_to_string(&path).unwrap();
    assert!(svg.starts_with("<svg "), "{svg}");
    assert!(svg.contains(">owners<"));
    assert!(f.screen().contains("Saved the diagram in"));

    // A second save to the same name keeps the prompt open and the file as it was.
    std::fs::write(&path, "mine").unwrap();
    f.code(KeyCode::Char('e'));
    for _ in 0..40 {
        f.code(KeyCode::Backspace);
    }
    f.type_text(&path.display().to_string());
    f.code(KeyCode::Enter);
    let screen = f.screen();
    assert!(screen.contains("The file exists"), "{screen}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "mine");
    f.code(KeyCode::Esc);
    assert!(!f.screen().contains("Save the diagram as SVG"));
}

#[test]
fn a_paste_goes_to_the_search_text_only_while_it_is_typed() {
    let mut f = Fixture::new("diagram-search-paste");
    f.diagram_of(&[RowKind::Schema], "main");
    f.paste("notes");
    assert!(f.app.diagram().unwrap().search.is_none());
    f.code(KeyCode::Char('/'));
    f.paste("not\nes");
    assert_eq!(
        f.app.diagram().unwrap().search.as_ref().unwrap().query,
        "notes"
    );
    assert_eq!(f.selected(), "notes");
}
