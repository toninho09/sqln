//! The ghost text of an AI answer: buttons, edits, runs, and several requests.

use super::*;

#[test]
fn user_accepts_a_preview_without_executing_sql() {
    let server = Server::new("42", Duration::ZERO);
    let mut app = app("ai-insert", server.provider());
    app.on_event(Event::Paste("SELECT ".into()));
    request(&mut app);
    approve(&mut app);
    let shown = pump(&mut app, ghost);
    // The ghost text stands at the cursor, and the text does not change before Tab.
    assert!(shown.contains("SELECT 42"), "{shown}");
    assert_eq!(app.console().editor.text(), "SELECT ");
    assert!(app.console().results.is_empty());
    // The arrows keep the ghost text, and the cursor stays.
    let cursor = app.console().editor.cursor();
    for code in [KeyCode::Left, KeyCode::Right, KeyCode::Up, KeyCode::Down] {
        app.on_event(Event::Key(key(code)));
        assert!(ghost(&screen(&mut app)), "{code:?}");
    }
    assert_eq!(app.console().editor.cursor(), cursor);
    app.on_event(Event::Key(key(KeyCode::Tab)));
    assert_eq!(app.console().editor.text(), "SELECT 42");
    assert!(!ghost(&screen(&mut app)));
    assert!(app.console().results.is_empty());
    app.on_event(Event::Key(ctrl('z')));
    assert_eq!(app.console().editor.text(), "SELECT ");
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].contains("active_users"));
    assert!(requests[0].contains("nullable"));
}

#[test]
fn the_ghost_buttons_sit_after_the_text_without_a_bar() {
    let server = Server::new("42", Duration::ZERO);
    let mut app = app("ai-buttons", server.provider());
    ghost_at_first_line(&mut app, "SELECT ");
    let shown = screen(&mut app);
    let rows = &shown;
    // The buttons share the row after the ghost text, and no bar takes the last row.
    let accept = rows.lines().position(|line| line.contains("[Tab Accept]"));
    let ghost_row = rows.lines().position(|line| line.contains("SELECT 42"));
    assert_eq!(accept, ghost_row.map(|row| row + 1), "{rows}");
    assert!(shown.contains("[Esc Reject]"), "{rows}");
}

#[test]
fn a_click_moves_the_cursor_and_keeps_the_ghost() {
    let server = Server::new("42", Duration::ZERO);
    let mut app = app("ai-click", server.provider());
    ghost_at_first_line(&mut app, "SELECT \nFROM t");
    click_at(&mut app, "FROM t");
    assert_eq!(app.console().editor.cursor().row, 1);
    assert!(app.console().editor.has_ghosts());
    // Tab decides the ghost at the line of the cursor: a cursor on another line
    // refuses it, and the cursor on the anchor line accepts at the anchor.
    app.on_event(Event::Key(key(KeyCode::Tab)));
    assert_eq!(app.console().editor.text(), "SELECT \nFROM t");
    app.on_event(Event::Key(key(KeyCode::Up)));
    app.on_event(Event::Key(key(KeyCode::Tab)));
    assert_eq!(app.console().editor.text(), "SELECT 42\nFROM t");
}

#[test]
fn edits_and_undo_decide_the_ghost() {
    let server = Server::new("42", Duration::ZERO);
    let mut app = app("ai-edit", server.provider());
    ghost_at_first_line(&mut app, "SELECT \nFROM t");
    // Typing on another line keeps the ghost, and the cursor moves with the arrows.
    app.on_event(Event::Key(key(KeyCode::Down)));
    assert!(app.console().editor.has_ghosts());
    assert_eq!(app.console().editor.cursor().row, 1);
    app.on_event(Event::Key(key(KeyCode::Char('x'))));
    assert!(app.console().editor.has_ghosts());
    assert_eq!(app.console().editor.text(), "SELECT \nFROM tx");
    // Any undo discards the ghost, in silence.
    app.on_event(Event::Key(ctrl('z')));
    assert!(!app.console().editor.has_ghosts());
    assert_eq!(app.console().editor.text(), "SELECT \nFROM t");
}

#[test]
fn an_edit_on_the_anchor_line_discards_the_ghost() {
    let server = Server::new("42", Duration::ZERO);
    let mut app = app("ai-anchor", server.provider());
    ghost_at_first_line(&mut app, "SELECT ");
    app.on_event(Event::Key(key(KeyCode::Backspace)));
    assert!(!app.console().editor.has_ghosts());
    assert_eq!(app.console().editor.text(), "SELECT");
}

#[test]
fn run_executes_without_the_ghost_and_keeps_it() {
    let server = Server::new("42", Duration::ZERO);
    let mut app = app("ai-run", server.provider());
    ghost_at_first_line(&mut app, "SELECT 1;");
    app.on_event(Event::Key(key(KeyCode::F(5))));
    let deadline = Instant::now() + Duration::from_secs(10);
    while app.console().is_busy() {
        assert!(Instant::now() < deadline);
        app.drain_events();
        std::thread::sleep(Duration::from_millis(2));
    }
    // The statement runs without the ghost text, and the ghost still waits.
    assert_eq!(app.console().editor.text(), "SELECT 1;");
    assert!(!app.console().results.is_empty());
    assert!(app.console().editor.has_ghosts());
}

#[test]
fn a_new_request_on_a_line_without_a_ghost_adds_one() {
    let server = Server::new("42", Duration::ZERO);
    let mut app = app("ai-replace", server.provider());
    ghost_at_first_line(&mut app, "SELECT \nFROM t");
    app.on_event(Event::Key(key(KeyCode::Down)));
    request(&mut app);
    pump(&mut app, |s| s.contains("FROM t42"));
    assert_eq!(server.requests.lock().unwrap().len(), 2);
    assert_eq!(app.console().editor.ghosts().len(), 2);
    // Tab decides the ghost at the line of the cursor, and the other ghost waits.
    app.on_event(Event::Key(key(KeyCode::Tab)));
    assert_eq!(app.console().editor.text(), "SELECT \nFROM t42");
    assert_eq!(app.console().editor.ghosts().len(), 1);
}

#[test]
fn a_new_request_on_the_line_of_a_ghost_replaces_it() {
    let server = Server::new("7", Duration::ZERO);
    let mut app = app("ai-replace-line", server.provider());
    ghost_at_first_line(&mut app, "SELECT ");
    request(&mut app);
    pump(&mut app, |s| s.contains("SELECT 7"));
    assert_eq!(app.console().editor.ghosts().len(), 1);
    app.on_event(Event::Key(key(KeyCode::Tab)));
    assert_eq!(app.console().editor.text(), "SELECT 7");
}

#[test]
fn the_tab_mark_shows_a_pending_ghost() {
    let server = Server::new("42", Duration::ZERO);
    let mut app = app("ai-mark", server.provider());
    ghost_at_first_line(&mut app, "SELECT ");
    assert!(screen(&mut app).contains("console-1\u{b1}1"));
    app.on_event(Event::Key(key(KeyCode::Tab)));
    assert!(!screen(&mut app).contains("console-1\u{b1}1"));
}

/// Clicks the `nth` occurrence of a label on the screen with the left button.
fn click_nth(app: &mut App, label: &str, nth: usize) {
    let shown = screen(app);
    let places: Vec<_> = shown
        .lines()
        .enumerate()
        .flat_map(|(y, line)| {
            line.match_indices(label)
                .map(move |(byte, _)| (y, byte))
                .collect::<Vec<_>>()
        })
        .collect();
    let &(y, byte) = places
        .get(nth)
        .unwrap_or_else(|| panic!("Missing {label} #{nth}:\n{shown}"));
    let x = UnicodeWidthStr::width(&shown.lines().nth(y).unwrap()[..byte]) + 1;
    app.on_event(Event::Mouse(crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column: x as u16,
        row: y as u16,
        modifiers: KeyModifiers::NONE,
    }));
}

#[test]
fn the_anchor_of_a_running_request_shows_in_the_gutter() {
    let server = Server::new("42", Duration::from_millis(600));
    let mut app = app("ai-anchor-mark", server.provider());
    app.on_event(Event::Paste("SELECT \nFROM t".into()));
    app.console_mut().editor.set_cursor(Index2::new(0, 7));
    request(&mut app);
    approve(&mut app);
    pump(&mut app, |s| s.contains("AI thinking"));
    // The requested line shows the running mark while the user edits another line.
    app.console_mut().editor.set_cursor(Index2::new(1, 6));
    app.on_event(Event::Key(key(KeyCode::Char('x'))));
    let shown = screen(&mut app);
    let anchor = shown
        .lines()
        .find(|line| line.contains("SELECT"))
        .expect("anchor line");
    assert!(
        ["|1", "/1", "-1", "\\1"]
            .iter()
            .any(|mark| anchor.contains(mark)),
        "{shown}"
    );
    // The ghost replaces the mark when the answer shows.
    let shown = pump(&mut app, ghost);
    let line = shown
        .lines()
        .find(|line| line.contains("SELECT 42"))
        .expect("ghost line");
    assert!(
        !["|1", "/1", "-1", "\\1"]
            .iter()
            .any(|mark| line.contains(mark)),
        "{shown}"
    );
}

#[test]
fn typing_during_a_request_discards_the_late_response() {
    let server = Server::new("42", Duration::from_millis(600));
    let mut app = app("ai-stale", server.provider());
    app.on_event(Event::Paste("SELECT ".into()));
    request(&mut app);
    approve(&mut app);
    pump(&mut app, |s| s.contains("AI thinking"));
    app.on_event(Event::Paste("1".into()));
    // The request ends in the same event; it does not wait for the answer.
    let shown = screen(&mut app);
    assert!(!shown.contains("AI thinking"), "{shown}");
    std::thread::sleep(Duration::from_millis(700));
    for _ in 0..8 {
        app.drain_events();
    }
    assert!(!ghost(&screen(&mut app)));
    assert_eq!(app.console().editor.text(), "SELECT 1");
}

#[test]
fn an_edit_above_keeps_the_request_and_moves_the_answer() {
    let server = Server::new("42", Duration::from_millis(200));
    let mut app = app("ai-move", server.provider());
    app.on_event(Event::Paste("SELECT \nFROM t".into()));
    app.console_mut().editor.set_cursor(Index2::new(0, 7));
    request(&mut app);
    approve(&mut app);
    pump(&mut app, |s| s.contains("AI thinking"));
    // An edit on another line moves the requested line; the answer follows it.
    app.on_event(Event::Key(key(KeyCode::Home)));
    app.on_event(Event::Key(key(KeyCode::Enter)));
    let shown = pump(&mut app, ghost);
    assert!(shown.contains("2   SELECT 42"), "{shown}");
}

#[test]
fn the_limit_of_simultaneous_answers_blocks_new_requests() {
    let server = Server::new("42", Duration::ZERO);
    let mut app = app("ai-limit", server.provider());
    app.on_event(Event::Paste("a\nb\nc\nd".into()));
    for (row, letter) in [(0, 'a'), (1, 'b'), (2, 'c')] {
        app.console_mut().editor.set_cursor(Index2::new(row, 1));
        request(&mut app);
        if row == 0 {
            approve(&mut app);
        }
        let answer = format!("{letter}42");
        pump(&mut app, |s| s.contains(&answer));
    }
    assert_eq!(app.console().editor.ghosts().len(), 3);
    // The fourth request on a free line hits the default limit of three.
    app.console_mut().editor.set_cursor(Index2::new(3, 1));
    request(&mut app);
    let shown = screen(&mut app);
    assert!(shown.contains("limit reached (3)"), "{shown}");
    // A request on a line with a ghost replaces it, so the limit does not block it.
    // The waiting bar of the request leaves the screen when its answer lands.
    app.console_mut().editor.set_cursor(Index2::new(0, 1));
    request(&mut app);
    pump(&mut app, |s| !s.contains("Esc: Cancel"));
    assert_eq!(app.console().editor.ghosts().len(), 3);
    // A decision frees a place, and a new line can ask again.
    app.console_mut().editor.set_cursor(Index2::new(1, 1));
    app.on_event(Event::Key(key(KeyCode::Tab)));
    assert_eq!(app.console().editor.ghosts().len(), 2);
    app.console_mut().editor.set_cursor(Index2::new(3, 1));
    request(&mut app);
    pump(&mut app, |s| !s.contains("Esc: Cancel"));
    assert_eq!(app.console().editor.ghosts().len(), 3);
}

#[test]
fn esc_ends_only_the_run_at_the_line_of_the_cursor() {
    let server = Server::new("42", Duration::from_millis(600));
    let mut app = app("ai-esc", server.provider());
    app.on_event(Event::Paste("SELECT \nFROM t".into()));
    app.console_mut().editor.set_cursor(Index2::new(0, 7));
    request(&mut app);
    approve(&mut app);
    // The first request reaches the server before the second one: its approval
    // covers the same destination, so the second request asks no consent again.
    pump(&mut app, |s| s.contains("AI thinking"));
    app.console_mut().editor.set_cursor(Index2::new(1, 6));
    request(&mut app);
    pump(&mut app, |s| s.contains("×2"));
    // Esc ends only the run of the cursor line, so that answer never shows.
    app.on_event(Event::Key(key(KeyCode::Esc)));
    let shown = screen(&mut app);
    assert!(!shown.contains("×2"), "{shown}");
    pump(&mut app, |s| s.contains("SELECT 42"));
    assert_eq!(app.console().editor.ghosts().len(), 1);
    assert_eq!(app.console().editor.text(), "SELECT \nFROM t");
}

#[test]
fn the_tab_mark_counts_the_ghosts_that_wait() {
    let server = Server::new("42", Duration::ZERO);
    let mut app = app("ai-mark-count", server.provider());
    app.on_event(Event::Paste("SELECT \nFROM t".into()));
    app.console_mut().editor.set_cursor(Index2::new(0, 7));
    request(&mut app);
    approve(&mut app);
    pump(&mut app, ghost);
    app.console_mut().editor.set_cursor(Index2::new(1, 6));
    request(&mut app);
    pump(&mut app, |s| s.contains("FROM t42"));
    assert!(screen(&mut app).contains("console-1\u{b1}2"));
}

#[test]
fn each_ghost_keeps_its_own_buttons() {
    let server = Server::new("42", Duration::ZERO);
    let mut app = app("ai-two-buttons", server.provider());
    app.on_event(Event::Paste("SELECT \nFROM t".into()));
    app.console_mut().editor.set_cursor(Index2::new(0, 7));
    request(&mut app);
    approve(&mut app);
    pump(&mut app, ghost);
    app.console_mut().editor.set_cursor(Index2::new(1, 6));
    request(&mut app);
    let shown = pump(&mut app, |s| s.contains("FROM t42"));
    assert_eq!(shown.matches("[Tab Accept]").count(), 2, "{shown}");
    // The reject button of the second ghost decides only that ghost.
    click_nth(&mut app, "[Esc Reject]", 1);
    assert_eq!(app.console().editor.ghosts().len(), 1);
    assert_eq!(app.console().editor.text(), "SELECT \nFROM t");
}
