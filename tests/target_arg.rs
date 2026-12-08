// The target of the command line: a file or a URI that lasts for one session.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::common::{key, temp_db, temp_dir};
use crossterm::event::{Event, KeyCode};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use sqln::app::{App, Options};
use sqln::clipboard::MemoryClipboard;
use sqln::connection::{Definition, Source};
use sqln::connector::target::{
    ConnectionOptions, Engine, OpenTarget, OptionName, open_target, parse_uri,
};
use sqln::sql::Dialect;
use sqln::store::workspace::{self, OpenTab, OpenTabs};
use sqln::store::{Root, Scope, Store};
use sqln::ui::text;
use sqln::ui::theme::Theme;

fn sqln(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sqln"))
        .args(args)
        .output()
        .unwrap()
}

fn stderr_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// The text of `--help`.
fn help_text() -> String {
    let output = sqln(&["--help"]);
    assert_eq!(output.status.code(), Some(0));
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// The flags of each option line of the help. An option line starts with two spaces and
/// `-`; a line of a long option with a short one, such as `-h, --help`, lists both.
fn help_flags(help: &str) -> Vec<&str> {
    let mut flags = Vec::new();
    for line in help.lines() {
        if !line.starts_with("  -") {
            continue;
        }
        let mut words = line.split_whitespace();
        let first = words.next().unwrap();
        flags.push(first.trim_end_matches(','));
        if first.ends_with(',') {
            flags.push(words.next().unwrap());
        }
    }
    flags
}

fn app_with(options: Options) -> App {
    let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
    App::new(options, clipboard, Theme::plain())
}

fn press(app: &mut App, code: KeyCode) {
    app.on_event(Event::Key(key(code)));
}

fn screen(app: &mut App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal.draw(|frame| app.draw(frame)).unwrap();
    let rows = terminal.backend().buffer().content().chunks(100);
    rows.map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// A global folder whose configuration names one saved SQLite connection.
fn store_with_saved_connection(name: &str, saved: &Path) -> (Store, Root) {
    let base = temp_dir!(name);
    let global = Root::global(base.join("global"));
    fs::create_dir_all(&global.dir).unwrap();
    let text = format!(
        r#"{{"version":1,"preferences":{{}},"connections":[{{"id":"saved","name":"saved","kind":"sqlite","file":"{}"}}]}}"#,
        saved.display()
    );
    fs::write(global.config_file(), text).unwrap();
    let root = global.clone();
    (
        Store {
            global,
            project: None,
        },
        root,
    )
}

fn run_until_idle(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while app.console().is_busy() {
        app.drain_events();
        assert!(Instant::now() < deadline, "the run did not end");
        std::thread::sleep(Duration::from_millis(1));
    }
    app.drain_events();
}

#[test]
fn a_text_without_a_scheme_is_a_file() {
    assert_eq!(
        open_target("data/app.db"),
        Ok(OpenTarget::File(PathBuf::from("data/app.db")))
    );
}

#[test]
fn a_data_file_is_a_duckdb_target() {
    for name in [
        "sales.csv",
        "sales.TSV",
        "a.parquet",
        "a.json",
        "a.jsonl",
        "a.ndjson",
    ] {
        assert_eq!(
            open_target(name),
            Ok(OpenTarget::Duckdb(name.to_owned())),
            "{name}"
        );
    }
    assert_eq!(
        open_target("sales.sqlite"),
        Ok(OpenTarget::File(PathBuf::from("sales.sqlite")))
    );
}

#[test]
fn a_text_with_a_scheme_is_a_uri() {
    let Ok(OpenTarget::Network { target, options }) = open_target("postgres://ana@db.example/app")
    else {
        panic!("expected a network target");
    };
    assert_eq!(target.engine, Engine::Postgres);
    assert_eq!(target.user, "ana");
    assert_eq!(target.password, None);
    assert!(options.is_empty());
}

#[test]
fn a_uri_with_an_unknown_scheme_stops_the_start() {
    let output = sqln(&["oracle://host/name"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = stderr_of(&output);
    assert!(stderr.contains("The scheme must be"));
    // Every scheme the target parser accepts must appear in the error, or the
    // user cannot learn that `prometheus://` and `loki://` are valid.
    assert!(stderr.contains("cassandra, scylladb, prometheus, or loki"));
}

#[test]
fn a_second_target_is_refused() {
    let output = sqln(&["a.db", "b.db"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr_of(&output).contains("Give one file or one URI."));
}

#[test]
fn an_unknown_option_is_still_an_error() {
    let output = sqln(&["--nothing"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr_of(&output).contains("Unknown option: --nothing"));
}

#[test]
fn the_help_names_the_target() {
    let output = sqln(&["--help"]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("Usage: sqln [options] [target]"));
}

/// The help and the parser of the binary share `OPTIONS` and `OptionName`, so the help
/// lists each option that the command line takes, and no other.
#[test]
fn the_help_lists_each_option_of_the_command_line_and_no_other() {
    let help = help_text();
    let mut listed = help_flags(&help);
    let mut options = text::OPTIONS.to_vec();
    options.extend(OptionName::ALL.map(OptionName::flag));
    listed.sort_unstable();
    options.sort_unstable();
    assert_eq!(listed, options);
}

/// `--dialect` accepts the name of each `Dialect::ALL`, so the help names each one.
#[test]
fn the_help_lists_each_dialect_of_the_command_line() {
    let help = help_text();
    let entry = help
        .split("--dialect <name>")
        .nth(1)
        .and_then(|rest| rest.split("\n\n").next())
        .unwrap();
    let words: Vec<&str> = entry.split_whitespace().collect();
    let start = words.iter().position(|word| *word == "Use").unwrap() + 1;
    let end = words[start..]
        .iter()
        .position(|word| *word == "for")
        .unwrap()
        + start;
    let listed: Vec<&str> = words[start..end]
        .iter()
        .filter(|word| **word != "or")
        .map(|word| word.trim_end_matches(','))
        .collect();
    let dialects: Vec<&str> = Dialect::ALL.map(Dialect::name).into_iter().collect();
    assert_eq!(listed, dialects);
}

#[test]
fn the_first_console_uses_the_target_and_not_the_saved_connection() {
    let saved = temp_db!("target-saved.db");
    let target = temp_db!("target-file.db");
    fs::write(&saved, "").unwrap();
    fs::write(&target, "").unwrap();
    let (store, _) = store_with_saved_connection("target-first", &saved);
    let app = app_with(Options {
        database: Some(target),
        session_target: true,
        store: Some(store),
        ..Options::default()
    });
    let id = app.console().connection.unwrap();
    assert_eq!(app.connections()[0].id, id);
    assert_eq!(app.connections()[0].key, None);
    assert_eq!(app.connections().len(), 2);
}

#[test]
fn a_network_target_needs_no_saved_definition() {
    let target = parse_uri("postgres://ana@127.0.0.1:1/app").unwrap();
    let definition = Definition::new(target.label(), Source::Network(target));
    let app = app_with(Options {
        connections: vec![definition],
        session_target: true,
        ..Options::default()
    });
    assert_eq!(app.connections()[0].name, "127.0.0.1:1/app");
    assert!(app.console().connection.is_some());
}

#[test]
fn a_session_target_writes_no_file_of_the_configuration() {
    let saved = temp_db!("target-keep-saved.db");
    let target = temp_db!("target-keep-file.db");
    fs::write(&saved, "").unwrap();
    fs::write(&target, "").unwrap();
    let (store, global) = store_with_saved_connection("target-keep", &saved);
    let config = fs::read(global.config_file()).unwrap();
    let tabs = OpenTabs {
        tabs: vec![OpenTab::Console {
            scope: Scope::Global,
            id: "old".to_owned(),
        }],
        active: Some(0),
    };
    let saved_tabs = tabs.clone();
    workspace::update(&global, |workspace| workspace.open_tabs = Some(saved_tabs)).unwrap();

    let mut app = app_with(Options {
        database: Some(target),
        session_target: true,
        store: Some(store),
        ..Options::default()
    });
    app.on_event(Event::Paste("SELECT 1;".to_owned()));
    press(&mut app, KeyCode::F(5));
    run_until_idle(&mut app);
    app.shutdown();

    assert_eq!(fs::read(global.config_file()).unwrap(), config);
    assert_eq!(workspace::load(&global).open_tabs, Some(tabs));
    assert!(!global.consoles_dir().exists());
}

#[test]
fn a_session_target_offers_no_project() {
    let target = temp_db!("target-offer.db");
    fs::write(&target, "").unwrap();
    let base = temp_dir!("target-offer");
    let mut app = app_with(Options {
        database: Some(target),
        session_target: true,
        offer_project: Some(base.clone()),
        store: Some(Store {
            global: Root::global(base.join("global")),
            project: None,
        }),
        ..Options::default()
    });
    assert!(!screen(&mut app).contains("Create project"));
}

#[test]
fn a_missing_file_asks_first_and_then_binds_the_console() {
    let saved = temp_db!("target-missing-saved.db");
    fs::write(&saved, "").unwrap();
    let target = temp_dir!("target-missing").join("new.db");
    let (store, _) = store_with_saved_connection("target-missing-store", &saved);
    let mut app = app_with(Options {
        database: Some(target.clone()),
        session_target: true,
        store: Some(store),
        ..Options::default()
    });
    assert_eq!(app.console().connection, None);
    assert!(screen(&mut app).contains("Create database"));

    // The first option is Cancel, and the second one creates the file.
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Enter);

    let id = app.console().connection.unwrap();
    let connection = app.connections().iter().find(|c| c.id == id).unwrap();
    assert_eq!(connection.key, None);
    assert!(connection.name.contains("new.db"));
}

#[test]
fn a_memory_target_keeps_one_database_across_statements() {
    let mut app = app_with(Options {
        database: Some(PathBuf::from(":memory:")),
        session_target: true,
        ..Options::default()
    });
    assert!(app.console().connection.is_some());
    let connection = &app.connections()[0];
    assert_eq!(connection.name, ":memory:");
    assert!(connection.capabilities.single_session);
    app.on_event(Event::Paste(
        "CREATE TABLE demo (id INTEGER PRIMARY KEY, value TEXT); INSERT INTO demo VALUES (1, 'kept');"
            .to_owned(),
    ));
    press(&mut app, KeyCode::F(5));
    run_until_idle(&mut app);
    // The second execution reads what the first wrote: one session holds the database.
    app.on_event(Event::Paste("SELECT value FROM demo".to_owned()));
    press(&mut app, KeyCode::F(5));
    run_until_idle(&mut app);
    assert!(screen(&mut app).contains("kept"));
}

#[test]
fn a_uri_of_the_command_line_carries_its_connection_options() {
    let Ok(OpenTarget::Network { options, .. }) = open_target("postgres://ana@h/app?pool=2") else {
        panic!("expected a network target");
    };
    assert_eq!(options.pool, Some(2));
}

#[test]
fn connection_options_without_a_target_are_refused() {
    for args in [
        vec!["--read-only"],
        vec![
            "--execute",
            "SELECT 1",
            "--connection",
            "saved",
            "--pool",
            "2",
        ],
    ] {
        let output = sqln(&args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(
            stderr_of(&output).contains("Connection options need a target."),
            "{args:?}: {}",
            stderr_of(&output)
        );
    }
}

#[test]
fn a_connection_option_without_its_value_is_refused() {
    let output = sqln(&["a.db", "--pool"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr_of(&output).contains("--pool needs a value."));
    let output = sqln(&["a.db", "--pool", "0"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr_of(&output).contains("--pool needs a number greater than 0."));
}

#[test]
fn an_option_in_the_uri_and_in_its_flag_stops_the_start() {
    let output = sqln(&["postgres://ana@127.0.0.1:1/app?pool=2", "--pool", "3"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr_of(&output).contains("Set pool in the URI or in --pool, not both."));
}

#[test]
fn an_option_of_another_source_stops_the_start() {
    let dir = temp_dir!("target-option-source");
    let file = dir.join("a.db");
    let output = sqln(&[file.to_str().unwrap(), "--max-scan", "5"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr_of(&output).contains("Max scan is valid only for Kafka."));
    assert!(!file.exists());
}

#[test]
fn the_connection_options_of_the_help_stay_within_80_columns() {
    let text = help_text();
    let section = text
        .lines()
        .skip_while(|line| !line.starts_with("Connection options"))
        .take_while(|line| !line.is_empty());
    for line in section {
        assert!(line.chars().count() <= 80, "{line}");
    }
}

fn target_options(pairs: &[(OptionName, &str)]) -> ConnectionOptions {
    let mut options = ConnectionOptions::default();
    for (name, value) in pairs {
        options.set(*name, value, name.flag()).unwrap();
    }
    options
}

#[test]
fn the_options_of_the_command_line_apply_to_the_sqlite_file() {
    let target = temp_db!("target-options.db");
    fs::write(&target, "").unwrap();
    let app = app_with(Options {
        database: Some(target),
        target_options: target_options(&[
            (OptionName::ReadOnly, "true"),
            (OptionName::Production, "true"),
            (OptionName::Pool, "2"),
            (OptionName::BusyTimeout, "9"),
        ]),
        session_target: true,
        ..Options::default()
    });
    let definition = app.connections()[0].definition.as_ref().unwrap();
    assert!(definition.read_only);
    assert!(definition.production);
    assert_eq!(definition.max_connections, 2);
    let Source::Sqlite(sqlite) = &definition.source else {
        panic!("expected SQLite");
    };
    assert_eq!(sqlite.busy_timeout, Duration::from_secs(9));
}

#[test]
fn a_read_only_target_does_not_offer_to_create_a_missing_file() {
    let target = temp_dir!("target-read-only-missing").join("new.db");
    let mut app = app_with(Options {
        database: Some(target.clone()),
        target_options: target_options(&[(OptionName::ReadOnly, "true")]),
        session_target: true,
        ..Options::default()
    });
    let text = screen(&mut app);
    assert!(!text.contains("Create database"));
    assert!(
        text.contains("read-only connection cannot create it"),
        "{text}"
    );
    assert!(app.connections().is_empty());
    assert!(!target.exists());
}
