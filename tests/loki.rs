#![cfg(feature = "loki")]

use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

use crossterm::event::{Event, KeyCode};
use sqln::{
    app::{App, Options},
    clipboard::MemoryClipboard,
    connection::{Definition, Source},
    connector::target::parse_uri,
    editor::KeyboardMode,
    ui::theme::Theme,
};
use sqln_testkit::{
    ctrl,
    http::{HttpServer, request_line},
    key,
};

fn wait(app: &mut App, done: impl Fn(&App) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(app) {
        app.drain_events();
        assert!(Instant::now() < deadline, "the result did not appear");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn reruns_a_loki_range_with_the_new_limit() {
    let server = HttpServer::start(
        |request| {
            let body: &[u8] = match request_line(request).1 {
            "/loki/api/v1/status/buildinfo" => br#"{"version":"3.5.1"}"#,
            "/loki/api/v1/query_range" => br#"{"status":"success","data":{"resultType":"streams","result":[{"stream":{"job":"api"},"values":[["1700000000000000000","error"]]}]}}"#,
            _ => br#"{"status":"success","data":[]}"#,
        };
            (200, body.to_vec())
        },
        Duration::ZERO,
    );
    let target = parse_uri(&format!("loki://127.0.0.1:{}", server.port)).unwrap();
    let mut app = App::new(
        Options {
            keyboard: KeyboardMode::Conventional,
            connections: vec![Definition::new("logs", Source::Network(target))],
            ..Options::default()
        },
        Rc::new(RefCell::new(MemoryClipboard::default())),
        Theme::plain(),
    );
    let original = r#"{job="api"} OVER 1h LIMIT 1"#;
    app.on_event(Event::Paste(original.into()));
    app.on_event(Event::Key(key(KeyCode::F(5))));
    wait(&mut app, |app| {
        !app.console().is_busy() && app.console().results.len() == 1
    });
    assert_eq!(app.console().results[0].table.rows.len(), 1);
    app.on_event(Event::Key(ctrl('w')));
    for code in [
        KeyCode::Char('j'),
        KeyCode::Char('f'),
        KeyCode::Tab,
        KeyCode::Tab,
        KeyCode::Backspace,
        KeyCode::Char('2'),
        KeyCode::Enter,
    ] {
        app.on_event(Event::Key(key(code)));
    }
    wait(&mut app, |app| {
        !app.console().is_busy() && app.console().results[0].source.sql.ends_with("LIMIT 2")
    });
    assert_eq!(app.console().editor.text(), original);
}

#[test]
fn the_binary_prints_the_loki_guide() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_sqln"))
        .args(["help", "loki"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("LogQL") && text.contains("TAIL"));
}

#[test]
fn a_production_loki_connection_runs_read_rest_without_confirmation() {
    let server = HttpServer::start(
        |request| {
            let body: &[u8] = match request_line(request).1 {
                "/loki/api/v1/status/buildinfo" => br#"{"version":"3.5.1"}"#,
                _ => br#"{"status":"success","data":["job"]}"#,
            };
            (200, body.to_vec())
        },
        Duration::ZERO,
    );
    let target = parse_uri(&format!("loki://127.0.0.1:{}", server.port)).unwrap();
    let mut definition = Definition::new("logs", Source::Network(target));
    definition.production = true;
    let mut app = App::new(
        Options {
            keyboard: KeyboardMode::Conventional,
            connections: vec![definition],
            ..Options::default()
        },
        Rc::new(RefCell::new(MemoryClipboard::default())),
        Theme::plain(),
    );
    app.on_event(Event::Paste("GET /loki/api/v1/labels".into()));
    app.on_event(Event::Key(key(KeyCode::F(5))));
    wait(&mut app, |app| {
        !app.console().is_busy() && app.console().results.len() == 1
    });
    assert_eq!(app.console().results[0].table.rows.len(), 1);
    assert!(app.console().results[0].range.is_none());
}
