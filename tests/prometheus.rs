// A Prometheus console in the application: the range bar of a PromQL result, and the
// lists of the catalog. The connector tests are in `sqln-prometheus`.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crossterm::event::{Event, KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use sqln::app::{App, Options};
use sqln::clipboard::MemoryClipboard;
use sqln::connection::{Definition, Source};
use sqln::connector::target::parse_uri;
use sqln::editor::KeyboardMode;
use sqln::result::RangeFocus;
use sqln::ui::theme::Theme;
use sqln_testkit::http::{HttpServer, request_line};
use sqln_testkit::{ctrl, key};

use crate::common;

/// Answers the version, the lists, and a range with three samples for each step.
fn server() -> HttpServer {
    HttpServer::start(
        |request| {
            let (method, path) = request_line(request);
            let answer: &[u8] = match (method, path.split('?').next().unwrap_or("")) {
                ("GET", "/api/v1/status/buildinfo") => {
                    br#"{"status":"success","data":{"version":"3.13.5"}}"#
                }
                ("GET", "/api/v1/label/__name__/values") => {
                    br#"{"status":"success","data":["up"]}"#
                }
                ("GET", "/api/v1/labels") => {
                    br#"{"status":"success","data":["__name__","job","instance"]}"#
                }
                ("GET", "/api/v1/targets") => {
                    br#"{"status":"success","data":{"activeTargets":[]}}"#
                }
                ("GET", "/api/v1/rules") => br#"{"status":"success","data":{"groups":[]}}"#,
                ("GET", "/api/v1/alerts") => br#"{"status":"success","data":{"alerts":[]}}"#,
                ("POST", "/api/v1/query_range") => {
                    br#"{"status":"success","data":{"resultType":"matrix","result":[{"metric":{"__name__":"up","job":"demo"},"values":[[1700000000,"1"],[1700000060,"1"],[1700000120,"1"]]}]}}"#
                }
                ("POST", "/api/v1/query") => {
                    br#"{"status":"success","data":{"resultType":"vector","result":[{"metric":{"__name__":"up"},"value":[1700000000,"1"]}]}}"#
                }
                _ => br#"{"status":"error","errorType":"bad_data","error":"unknown"}"#,
            };
            (200, answer.to_vec())
        },
        Duration::ZERO,
    )
}

fn app(server: &HttpServer) -> App {
    let target = parse_uri(&format!("prometheus://127.0.0.1:{}", server.port)).unwrap();
    let options = Options {
        keyboard: KeyboardMode::Conventional,
        connections: vec![Definition::new("metrics", Source::Network(target))],
        ..Options::default()
    };
    App::new(
        options,
        Rc::new(RefCell::new(MemoryClipboard::default())),
        Theme::plain(),
    )
}

fn wait(app: &mut App, test: impl Fn(&App) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !test(app) {
        app.drain_events();
        assert!(
            Instant::now() < deadline,
            "the expected state did not appear"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Returns the text of the screen of a terminal of 100×30.
fn screen(app: &mut App) -> String {
    screen_at(app, 100, 30)
}

fn screen_at(app: &mut App, width: u16, height: u16) -> String {
    let mut terminal =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| app.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer();
    (0..buffer.area.height)
        .map(|y| {
            let row: String = (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect();
            row.trim_end().to_owned() + "\n"
        })
        .collect()
}

fn press(app: &mut App, code: KeyCode) {
    app.on_event(Event::Key(key(code)));
}

/// Writes the text in the editor, runs it, and waits for `count` results.
fn run(app: &mut App, text: &str, count: usize) {
    app.on_event(Event::Paste(text.to_owned()));
    app.on_event(Event::Key(key(KeyCode::F(5))));
    wait(app, |app| {
        !app.console().is_busy() && app.console().results.len() == count
    });
}

/// Moves the focus to the results with the key of the focus down command.
fn focus_results(app: &mut App) {
    app.on_event(Event::Key(ctrl('w')));
    press(app, KeyCode::Char('j'));
    assert!(app.console().focus == sqln::console::Focus::Results);
}

#[test]
fn a_promql_result_has_a_range_bar_that_runs_the_expression_again() {
    let server = server();
    let mut app = app(&server);
    run(&mut app, "up OVER 1h STEP 1m", 1);
    let marks = app.console_mut().editor.marks().to_vec();
    assert_eq!(marks.len(), 1);
    {
        let result = &app.console().results[0];
        let bar = result.range.as_ref().expect("the bar of a PromQL result");
        assert_eq!(bar.range, "1h");
        assert_eq!(bar.step, "1m");
        assert!(
            result.summary.contains("over 1h · step 1m"),
            "{}",
            result.summary
        );
        assert_eq!(result.table.rows.len(), 3);
    }
    focus_results(&mut app);
    press(&mut app, KeyCode::Char('f'));
    {
        let result = &app.console().results[0];
        assert!(result.range_focused());
        assert_eq!(
            result.range.as_ref().map(|bar| bar.focus),
            Some(RangeFocus::Range)
        );
    }
    // The keys go to the field, so the grid does not see them.
    for c in "30m".chars() {
        press(&mut app, KeyCode::Char(c));
    }
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Backspace);
    press(&mut app, KeyCode::Backspace);
    for c in "5m".chars() {
        press(&mut app, KeyCode::Char(c));
    }
    assert_eq!(app.console().results[0].table.rows.len(), 3);
    press(&mut app, KeyCode::Enter);
    wait(&mut app, |app| {
        !app.console().is_busy() && app.console().results[0].source.sql == "up OVER 1h30m STEP 5m"
    });
    let result = &app.console().results[0];
    assert_eq!(
        result.range.as_ref().map(|bar| bar.step.as_str()),
        Some("5m")
    );
    assert!(!result.range_focused());
    assert!(
        result.summary.contains("over 1h30m · step 5m"),
        "{}",
        result.summary
    );
    let requests = server.requests.lock().unwrap();
    let range = requests
        .iter()
        .filter(|line| line.contains("query_range"))
        .count();
    assert_eq!(range, 2);
    // The text of the editor keeps the clause that the user wrote.
    let editor = app.console().editor.text();
    assert_eq!(editor.trim(), "up OVER 1h STEP 1m");
    assert_eq!(app.console_mut().editor.marks(), marks);
}

#[test]
fn the_chart_view_offers_the_range_focus_in_its_hints() {
    let server = server();
    let mut app = app(&server);
    run(&mut app, "up OVER 1h STEP 1m", 1);
    assert!(
        app.console().results[0].chart.is_some(),
        "a range result opens as a chart"
    );
    focus_results(&mut app);
    let screen = screen(&mut app);
    assert!(screen.contains("f range"), "{screen}");
    assert!(screen.contains("o step"), "{screen}");
}

#[test]
fn a_long_range_leaves_step_visible_and_clickable_in_a_narrow_terminal() {
    let server = server();
    let mut app = app(&server);
    run(
        &mut app,
        "up OVER 2026-12-01T00:00:00.123+01:00..2026-12-02T00:00:00.456+01:00 STEP 1m",
        1,
    );
    focus_results(&mut app);
    press(&mut app, KeyCode::Char('f'));

    let drawn = screen_at(&mut app, 80, 24);
    assert!(drawn.contains("+01:00_"), "{drawn}");
    let (row, column) = drawn
        .lines()
        .enumerate()
        .find_map(|(row, line)| {
            line.find("Step: 1m")
                .map(|start| (row, line[..start].chars().count() + 7))
        })
        .unwrap();
    app.on_event(Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: column.try_into().unwrap(),
        row: row.try_into().unwrap(),
        modifiers: KeyModifiers::NONE,
    }));
    let bar = app.console().results[0].range.as_ref().unwrap();
    assert_eq!(bar.focus, RangeFocus::Step);
    assert!(screen_at(&mut app, 80, 24).contains("Step: 1m_"));
}

#[test]
fn f1_opens_the_key_guide_from_either_range_field() {
    let server = server();
    let mut app = app(&server);
    run(&mut app, "up", 1);
    focus_results(&mut app);
    for shortcut in ['f', 'o'] {
        press(&mut app, KeyCode::Char(shortcut));
        assert!(app.console().range_focused());
        press(&mut app, KeyCode::F(1));
        assert!(screen(&mut app).contains("Help ·"));
        press(&mut app, KeyCode::Esc);
        assert!(app.console().range_focused());
        press(&mut app, KeyCode::Esc);
        assert!(!app.console().range_focused());
    }
}

#[test]
fn clicking_the_editor_returns_keys_and_paste_to_the_editor() {
    let server = server();
    let mut app = app(&server);
    run(&mut app, "up # editor text", 1);
    focus_results(&mut app);
    press(&mut app, KeyCode::Char('f'));
    assert!(app.console().range_focused());

    let drawn = screen(&mut app);
    let (row, line) = drawn
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains("up # editor text"))
        .unwrap();
    let column = line
        .split_once("up # editor text")
        .unwrap()
        .0
        .chars()
        .count();
    app.on_event(Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: column.try_into().unwrap(),
        row: row.try_into().unwrap(),
        modifiers: KeyModifiers::NONE,
    }));
    assert!(app.console().focus == sqln::console::Focus::Editor);
    assert!(!app.console().range_focused());
    press(&mut app, KeyCode::Char('x'));
    app.on_event(Event::Paste("y".to_owned()));
    assert!(app.console().editor.text().contains("xy"));
    assert!(
        app.console().results[0]
            .range
            .as_ref()
            .unwrap()
            .range
            .is_empty()
    );
}

#[test]
fn clicking_the_grid_returns_keys_to_the_grid() {
    let server = server();
    let mut app = app(&server);
    run(&mut app, "up", 1);
    focus_results(&mut app);
    press(&mut app, KeyCode::Char('f'));
    assert!(app.console().range_focused());

    let drawn = screen(&mut app);
    let (row, column) = drawn
        .lines()
        .enumerate()
        .find_map(|(row, line)| {
            line.find("__name__")
                .map(|start| (row + 1, line[..start].chars().count()))
        })
        .unwrap();
    app.on_event(Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: column.try_into().unwrap(),
        row: row.try_into().unwrap(),
        modifiers: KeyModifiers::NONE,
    }));
    assert!(!app.console().range_focused());
    press(&mut app, KeyCode::Enter);
    assert!(!app.console().is_busy());
}

#[test]
fn clicking_the_range_field_sends_paste_to_it_even_with_grid_search_open() {
    let server = server();
    let mut app = app(&server);
    run(&mut app, "up", 1);
    focus_results(&mut app);
    app.on_event(Event::Key(ctrl('f')));
    assert!(app.console().results[0].search.is_some());

    let drawn = screen(&mut app);
    let (row, column) = drawn
        .lines()
        .enumerate()
        .find_map(|(row, line)| {
            line.find("Range: ")
                .map(|start| (row, line[..start].chars().count() + 7))
        })
        .unwrap();
    app.on_event(Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: column.try_into().unwrap(),
        row: row.try_into().unwrap(),
        modifiers: KeyModifiers::NONE,
    }));
    assert!(app.console().range_focused());
    app.on_event(Event::Paste("30m".to_owned()));
    let result = &app.console().results[0];
    assert_eq!(result.range.as_ref().unwrap().range, "30m");
    assert!(result.search.is_some());
}

#[test]
fn a_bad_range_shows_its_reason_and_runs_nothing() {
    let server = server();
    let mut app = app(&server);
    run(&mut app, "up OVER 1h", 1);
    focus_results(&mut app);
    press(&mut app, KeyCode::Char('f'));
    press(&mut app, KeyCode::Char('x'));
    press(&mut app, KeyCode::Enter);
    assert!(
        screen(&mut app).contains("OVER needs a duration or A..B."),
        "{}",
        screen(&mut app)
    );
    assert!(!app.console().is_busy());
    assert_eq!(app.console().results.len(), 1);
    assert_eq!(app.console().results[0].source.sql, "up OVER 1h");
    // `Esc` leaves the bar and gives the keys back to the grid.
    press(&mut app, KeyCode::Esc);
    assert!(!app.console().results[0].range_focused());
}

#[test]
fn a_request_result_has_no_range_bar() {
    let server = server();
    let mut app = app(&server);
    run(
        &mut app,
        "# Show the server version\nGET /api/v1/status/buildinfo",
        1,
    );
    assert!(app.console().results[0].range.is_none());
    focus_results(&mut app);
    press(&mut app, KeyCode::Char('f'));
    assert!(!app.console().results[0].range_focused());
}

#[test]
fn the_explorer_hides_the_labels_schema_and_lists_the_others() {
    let server = server();
    let mut app = app(&server);
    run(&mut app, "up", 1);
    // `select_row` opens the connection and waits for its catalog.
    common::select_row(&mut app, 0, &[sqln::navigator::RowKind::Schema], "metrics");
    let names: Vec<String> = app
        .navigator()
        .rows(app.connections())
        .iter()
        .filter(|row| row.kind == sqln::navigator::RowKind::Schema)
        .map(|row| row.name(app.connections()).to_owned())
        .collect();
    assert_eq!(names, ["metrics", "targets", "rules", "alerts"]);
}
