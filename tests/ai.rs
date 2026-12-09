mod context;
mod ghost;
mod list;
mod request;
mod settings;

#[path = "ai_explain.rs"]
mod ai_explain;
#[path = "ai_kafka.rs"]
mod ai_kafka;
#[path = "ai_settings.rs"]
mod ai_settings;

use crate::common::{ctrl, key, shift};
use crossterm::event::{Event, KeyCode, KeyModifiers};
use edtui::Index2;
use ratatui::{Terminal, backend::TestBackend};
use serde_json::{Value, json};
use sqln::{
    ai::{self, Context, Credential, Kind, Object, Preferences, Provider, Snapshot},
    app::{App, Options},
    clipboard::MemoryClipboard,
    editor::KeyboardMode,
    grid::Budget,
    input::Action,
    ui::text,
    ui::theme::Theme,
};
use sqln_testkit::http::HttpServer;
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use unicode_width::UnicodeWidthStr;

struct Server {
    url: String,
    requests: Arc<Mutex<Vec<String>>>,
    _http: HttpServer,
}
impl Server {
    fn new(text: &str, delay: Duration) -> Self {
        let body =
            json!({"choices":[{"text":text,"message":{"content":text},"finish_reason":"stop"}]})
                .to_string();
        Self::response(200, body, delay)
    }
    fn response(status: u16, body: String, delay: Duration) -> Self {
        let http = HttpServer::start(move |_| (status, body.clone().into_bytes()), delay);
        Self {
            url: format!("{}/v1", http.url),
            requests: http.requests.clone(),
            _http: http,
        }
    }
    fn provider(&self) -> Provider {
        Provider {
            kind: Kind::Compatible,
            model: "test-model".into(),
            base_url: self.url.clone(),
            ..Provider::default()
        }
    }
}

fn snapshot(objects: Vec<Object>) -> Snapshot {
    Snapshot::new(objects, &Arc::new(Budget::new(64 * 1024 * 1024))).unwrap()
}
fn context() -> Context {
    Context {
        prefix: "SELECT ".into(),
        original: String::new(),
        suffix: " FROM users;".into(),
        dialect: sqln::sql::Dialect::Sqlite,
        schema: Some("main".into()),
        instruction: None,
    }
}
fn screen(app: &mut App) -> String {
    crate::common::screen_at(app, 80, 24)
}
fn pump(app: &mut App, condition: impl Fn(&str) -> bool) -> String {
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        app.drain_events();
        let text = screen(app);
        if condition(&text) {
            return text;
        }
        assert!(Instant::now() < deadline, "screen: {text}");
        std::thread::sleep(Duration::from_millis(2));
    }
}
/// Pumps until the screen matches and the console run has ended. An error or a plan can
/// show before the end of its run, and a command of the finished run waits for that end.
fn pump_idle(app: &mut App, condition: impl Fn(&str) -> bool) -> String {
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        app.drain_events();
        let text = screen(app);
        if condition(&text) && !app.console().is_busy() {
            return text;
        }
        assert!(Instant::now() < deadline, "screen: {text}");
        std::thread::sleep(Duration::from_millis(2));
    }
}
fn app(name: &str, provider: Provider) -> App {
    app_with_options(name, provider, Options::default())
}

fn app_with_options(name: &str, provider: Provider, options: Options) -> App {
    let path = crate::common::temp_db!(name);
    rusqlite::Connection::open(&path).unwrap().execute_batch("CREATE TABLE users(id INTEGER PRIMARY KEY, name TEXT); CREATE VIEW active_users AS SELECT name FROM users;").unwrap();
    App::new(
        Options {
            database: Some(path),
            ai_completion: Preferences {
                enabled: Some(true),
                max_simultaneous: None,
                provider: Some(provider),
            },
            ..options
        },
        Rc::new(RefCell::new(MemoryClipboard::default())),
        Theme::plain(),
    )
}
/// Returns true when the editor shows ghost text with its bar.
fn ghost(screen: &str) -> bool {
    screen.contains("[Tab Accept]")
}
fn request(app: &mut App) {
    app.on_event(Event::Key(ctrl(' ')));
    let list = app.console().editor.suggestions().unwrap();
    if !list.completion.items.is_empty() {
        app.on_event(Event::Key(key(KeyCode::Up)));
    }
    app.on_event(Event::Key(key(KeyCode::Tab)));
}
/// Selects the request row of the suggestion list, which opens the request input.
fn open_request(app: &mut App) {
    app.on_event(Event::Key(ctrl(' ')));
    let list = app.console().editor.suggestions().unwrap();
    let steps = if list.completion.items.is_empty() {
        1
    } else {
        2
    };
    for _ in 0..steps {
        app.on_event(Event::Key(key(KeyCode::Up)));
    }
    app.on_event(Event::Key(key(KeyCode::Tab)));
    pump(app, |screen| {
        screen.contains("Complete with AI with a request")
    });
}
fn approve(app: &mut App) {
    pump(app, |s| s.contains("Send SQL and schema"));
    app.on_event(Event::Key(key(KeyCode::Tab)));
    app.on_event(Event::Key(key(KeyCode::Enter)));
}

/// Clicks a label on the screen with the left button.
fn click_at(app: &mut App, label: &str) {
    let shown = screen(app);
    let (x, y) = shown
        .lines()
        .enumerate()
        .find_map(|(y, line)| {
            line.find(label)
                .map(|byte| (UnicodeWidthStr::width(&line[..byte]) + 1, y))
        })
        .unwrap_or_else(|| panic!("Missing {label}:\n{shown}"));
    app.on_event(Event::Mouse(crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column: x as u16,
        row: y as u16,
        modifiers: KeyModifiers::NONE,
    }));
}

/// Pastes `text`, requests a completion at column 7 of the first line, and waits for
/// its ghost.
fn ghost_at_first_line(app: &mut App, text: &str) {
    app.on_event(Event::Paste(text.into()));
    app.console_mut().editor.set_cursor(Index2::new(0, 7));
    request(app);
    approve(app);
    pump(app, ghost);
}

/// Asks the open palette for the technical name of the action.
fn palette_has(app: &mut App, action: Action) -> bool {
    app.drain_events();
    app.on_event(Event::Key(ctrl('p')));
    app.on_event(Event::Paste(action.name().to_owned()));
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|f| app.draw(f)).unwrap();
    // The palette check reads the screen row by row.
    let shown = terminal
        .backend()
        .buffer()
        .content
        .chunks(80)
        .map(|row| row.iter().map(|c| c.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    let found = crate::common::palette_offers_command(&shown);
    app.on_event(Event::Key(key(KeyCode::Esc)));
    found
}
