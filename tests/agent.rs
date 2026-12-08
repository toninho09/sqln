//! Assistant behavior through the private IPC, input events, and the existing executor.

mod access;
mod agent_tab;
mod cards;
mod cassandra;
mod catalog;
mod edits;
mod execution;
mod full_access;
mod kafka;
mod review_keys;
mod settings;

use crossterm::event::{Event, KeyCode};
use ratatui::{Terminal, backend::TestBackend};
use serde_json::{Value, json};
use sqln::agent::ipc::{Client, Instance};
use sqln::agent::{self, Edit, Operation, Position, Reply};
use sqln::app::{App, Options};
use sqln::clipboard::MemoryClipboard;
use sqln::connection::Definition;
use sqln::connector::sqlite::SqliteTarget;
use sqln::editor::KeyboardMode;
use sqln::input::{Action, Keymap};
use sqln::sql::Dialect;
use sqln::store::config::{AgentAccess, AgentDefault, AgentSettings};
use sqln::ui::theme::Theme;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

fn seeded_db(name: &str) -> PathBuf {
    let path = crate::common::temp_db!(&format!("agent-{name}"));
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("CREATE TABLE things(id INTEGER PRIMARY KEY, name TEXT, data BLOB); INSERT INTO things VALUES(1, 'one', X'00ff'),(2, 'two', NULL);").unwrap();
    path
}

struct Harness {
    app: App,
    runtime: tokio::runtime::Runtime,
    client: Option<Client>,
    directory: PathBuf,
    instance: Instance,
}
impl Harness {
    fn new(name: &str) -> Self {
        Self::mode(name, KeyboardMode::Conventional)
    }
    fn mode(name: &str, mode: KeyboardMode) -> Self {
        let path = seeded_db(name);
        Self::options(
            Options {
                database: Some(path),
                keyboard: mode,
                ..Default::default()
            },
            mode,
        )
    }
    /// Opens SQLN with one SQLite connection that `edit` changes, such as a production mark.
    fn defined(name: &str, edit: impl FnOnce(&mut Definition)) -> Self {
        let mut definition = Definition::sqlite(SqliteTarget::new(seeded_db(name)));
        edit(&mut definition);
        Self::options(
            Options {
                connections: vec![definition],
                ..Default::default()
            },
            KeyboardMode::Conventional,
        )
    }
    fn options(mut options: Options, mode: KeyboardMode) -> Self {
        let overrides = HashMap::from([
            ("agentSessions".into(), vec!["f8".into()]),
            ("agentReview".into(), vec!["f9".into()]),
            ("agentDirect".into(), vec!["f10".into()]),
            ("agentTasks".into(), vec!["f11".into()]),
            ("agentSession".into(), vec!["f12".into()]),
        ]);
        options
            .keymap
            .get_or_insert_with(|| Keymap::with_overrides(mode, &overrides).unwrap());
        let mut app = App::new(
            options,
            Rc::new(RefCell::new(MemoryClipboard::default())),
            Theme::plain(),
        );
        let directory = std::env::temp_dir().join(format!(
            "sn-{}",
            &uuid::Uuid::new_v4().simple().to_string()[..12]
        ));
        let id = app.start_agent_at(directory.clone()).unwrap();
        let instance: Instance =
            serde_json::from_slice(&std::fs::read(directory.join(format!("{id}.json"))).unwrap())
                .unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let client = runtime
            .block_on(Client::connect(&instance, "test agent\u{1b}[31m"))
            .unwrap();
        Self {
            app,
            runtime,
            client: Some(client),
            directory,
            instance,
        }
    }
    fn call(&mut self, op: Operation) -> Reply {
        let client = self.client.as_mut().unwrap();
        let app = &mut self.app;
        self.runtime.block_on(async {
            let request=client.call(&op);tokio::pin!(request);
            let limit=tokio::time::sleep(Duration::from_secs(15));tokio::pin!(limit);
            loop{tokio::select!{result=&mut request=>return result,()=&mut limit=>panic!("assistant request timed out"),()=tokio::time::sleep(Duration::from_millis(1))=>{app.drain_events();}}}
        })
    }
    fn key(&mut self, code: KeyCode) {
        self.app.on_event(Event::Key(crate::common::key(code)));
    }
    /// Sends a tool request with the same arguments as an MCP client.
    fn tool(&mut self, request: Value) -> Reply {
        self.call(op(request))
    }
    fn access(&mut self) -> Value {
        self.tool(json!({"method":"request_access"})).unwrap()
    }
    fn authorize(&mut self) {
        assert_eq!(self.access()["status"], "pending");
        self.key(KeyCode::F(8));
        self.key(KeyCode::Enter);
        self.key(KeyCode::Right);
        self.key(KeyCode::Enter);
        assert_eq!(self.access()["status"], "authorized");
    }
    fn connection(&self) -> String {
        self.app.connections()[0].id.to_string()
    }
    /// Returns the agent console, which the first query opens.
    fn own(&mut self) -> String {
        let job = self.query("SELECT 1");
        self.wait_job(&job)["tab_ids"][0].as_str().unwrap().into()
    }
    /// Submits a query. The first query of a MySQL connection waits for the read of the
    /// server mode, so the agent submits it again, as the reply asks.
    fn query(&mut self, sql: &str) -> String {
        let connection = self.connection();
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            match self.tool(json!({"method":"query","connection_id":connection,"sql":sql})) {
                Ok(reply) => return reply["job_id"].as_str().unwrap().into(),
                Err(error) if error.code == "server_mode_pending" => {
                    assert!(Instant::now() < deadline, "{error:?}");
                    self.app.drain_events();
                    std::thread::sleep(Duration::from_millis(2));
                }
                Err(error) => panic!("{error:?}"),
            }
        }
    }
    fn wait_job(&mut self, id: &str) -> Value {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let job = self.tool(json!({"method":"job","job_id":id})).unwrap();
            if !WAITING.contains(&job["status"].as_str().unwrap()) {
                return job;
            }
            assert!(Instant::now() < deadline, "unfinished job: {job:?}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn draw(&mut self, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| self.app.draw(frame)).unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    fn click_label(&mut self, label: &str) {
        self.click_in_row(label, "");
    }
    /// Clicks the first `label` in a row that also contains `row`.
    fn click_in_row(&mut self, label: &str, row: &str) {
        let screen = self.draw(80, 24);
        let (x, y) = screen
            .lines()
            .enumerate()
            .filter(|(_, line)| line.contains(row))
            .find_map(|(y, line)| {
                line.find(label)
                    .map(|byte| (unicode_width::UnicodeWidthStr::width(&line[..byte]) + 1, y))
            })
            .unwrap_or_else(|| panic!("Missing {label}:\n{screen}"));
        self.app
            .on_event(Event::Mouse(crossterm::event::MouseEvent {
                kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
                column: x as u16,
                row: y as u16,
                modifiers: crossterm::event::KeyModifiers::NONE,
            }));
    }
    fn user_sql(&mut self, sql: &str) {
        self.app
            .console_mut()
            .editor
            .on_command(Action::EditorSelectAll, None);
        self.app.console_mut().editor.on_paste(sql);
        self.key(KeyCode::F(5));
        let deadline = Instant::now() + Duration::from_secs(20);
        while self.app.console().is_busy() {
            self.app.drain_events();
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    fn proposal(&mut self, text: &str) -> String {
        let console = self.app.console();
        let id = console.id.to_string();
        let revision = console.editor.revision();
        let reply = self
            .tool(
                json!({"method":"edit_console","console_id":id,"revision":revision,
                "edits":[insert(text)]}),
            )
            .unwrap();
        assert_eq!(reply["kind"], "proposal");
        reply["job_id"].as_str().unwrap().into()
    }
    fn wait_proposal(&mut self, id: &str) -> Value {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let proposal = self.tool(json!({"method":"job","job_id":id})).unwrap();
            if proposal["status"] != "building" {
                return proposal;
            }
            assert!(Instant::now() < deadline);
        }
    }
    fn job_status(&mut self, id: &str) -> Value {
        self.tool(json!({"method":"job","job_id":id})).unwrap()["status"].clone()
    }
}
/// States that the bridge waits through.
const WAITING: [&str; 8] = [
    "pending",
    "building",
    "validating",
    "ready",
    "waiting_credentials",
    "waiting_confirmation",
    "running",
    "building_artifact",
];
fn op(value: Value) -> Operation {
    serde_json::from_value(value).unwrap()
}
/// An edit that inserts text at the start of the console.
fn insert(text: &str) -> Value {
    json!({"start":{"line":0,"column":0},"end":{"line":0,"column":0},"text":text})
}
impl Drop for Harness {
    fn drop(&mut self) {
        self.client.take();
        self.app.shutdown();
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

impl Harness {
    /// Allows the session with **Allow all**.
    fn authorize_all(&mut self) {
        self.grant(2);
        assert_eq!(self.access()["access"], "direct");
    }
    /// Answers the access request with the option at `index`: 1 Allow, 2 Allow all, 3 Full access.
    fn grant(&mut self, index: usize) {
        self.access();
        self.click_label("[Review]");
        for _ in 0..index {
            self.key(KeyCode::Right);
        }
        self.key(KeyCode::Enter);
        assert_eq!(self.access()["status"], "authorized");
    }
    fn direct(&mut self, text: &str) -> Reply {
        let console = self.app.console().id.to_string();
        let revision = self.app.console().editor.revision();
        self.tool(
            json!({"method":"edit_console","console_id":console,"revision":revision,
            "edits":[insert(text)],"mode":"direct"}),
        )
    }
    fn wait_busy(&mut self, console: &str, busy: bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while h_busy(&self.app, console) != busy {
            self.app.drain_events();
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}
fn h_busy(app: &App, console: &str) -> bool {
    app.consoles()
        .iter()
        .find(|c| c.id.to_string() == console)
        .is_some_and(|c| c.is_busy())
}

impl Harness {
    fn count(&mut self) -> i64 {
        self.sql_value("SELECT count(*) FROM things")
    }
    /// Reads one number from the SQLite file, outside SQLN.
    fn sql_value(&self, sql: &str) -> i64 {
        let path = match &self.app.connections()[0]
            .definition
            .as_ref()
            .unwrap()
            .source
        {
            sqln::connection::Source::Sqlite(target) => target.path().to_path_buf(),
            sqln::connection::Source::Duckdb(_) | sqln::connection::Source::Network(_) => {
                unreachable!()
            }
        };
        rusqlite::Connection::open(path)
            .unwrap()
            .query_row(sql, [], |row| row.get(0))
            .unwrap()
    }
    /// Waits until the task asks the run question.
    fn wait_question(&mut self, job: &str) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.job_status(job) != "waiting_confirmation" {
            assert!(Instant::now() < deadline, "no run question");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// Waits for the card of a task that runs long enough to show it.
fn wait_card(h: &mut Harness) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !h.draw(80, 24).contains("Agent task running") {
        h.app.drain_events();
        assert!(Instant::now() < deadline, "no task card");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Reads the Messages of a console through the assistant protocol.
fn notes(h: &mut Harness, console: &str) -> String {
    h.tool(json!({"method":"read_console","console_id":console,"messages":true}))
        .unwrap()["messages"]
        .to_string()
}

/// A read that runs for some seconds: each join doubles the rows.
fn slow_sql() -> String {
    let joins = (0..40)
        .map(|index| format!("things t{index}"))
        .collect::<Vec<_>>()
        .join(", ");
    format!("SELECT count(*) FROM {joins}")
}

fn close_tab(h: &mut Harness) {
    h.app.on_event(Event::Key(crate::common::ctrl('w')));
    h.key(KeyCode::Char('c'));
}

/// Returns the agent tabs, with their connection.
fn agent_tabs(h: &Harness) -> Vec<(String, bool)> {
    h.app
        .consoles()
        .iter()
        .filter(|console| console.name.starts_with("MCP · "))
        .map(|console| (console.id.to_string(), console.connection.is_some()))
        .collect()
}

/// Opens SQLN with MCP preferences, as the configuration gives them.
fn with_settings(name: &str, agent: AgentSettings) -> Harness {
    Harness::options(
        Options {
            database: Some(seeded_db(name)),
            agent,
            ..Default::default()
        },
        KeyboardMode::Conventional,
    )
}

/// Returns the Messages of the agent tabs, as one text.
fn agent_log(h: &Harness) -> String {
    h.app
        .consoles()
        .iter()
        .filter(|console| console.name.starts_with("MCP · "))
        .flat_map(|console| console.messages.iter().map(|message| message.text.clone()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// An edit that replaces the characters from `column` to `end` on `line`.
fn replace(line: usize, column: usize, end: usize, text: &str) -> Value {
    json!({"start":{"line":line,"column":column},"end":{"line":line,"column":end},"text":text})
}

/// Asks the open palette for the technical name of the action.
fn palette_has(h: &mut Harness, action: Action) -> bool {
    h.app.drain_events();
    h.app.on_event(Event::Key(crate::common::ctrl('p')));
    h.app.on_event(Event::Paste(action.name().to_owned()));
    let screen = h.draw(100, 30);
    h.key(KeyCode::Esc);
    crate::common::palette_offers_command(&screen)
}

/// Reads a describe reply: a small catalog comes at once, a larger one as an artifact.
fn catalog_of(h: &mut Harness, request: Value) -> Reply {
    let reply = h.tool(request)?;
    let Some(job) = reply["job_id"].as_str() else {
        return Ok(reply);
    };
    let job = h.wait_job(job);
    if job["status"] != "completed" {
        return Err(agent::Error::new(
            "failed",
            job["message"].as_str().unwrap_or(""),
        ));
    }
    Ok(serde_json::from_str(job["artifact"]["text"].as_str().unwrap()).unwrap())
}
