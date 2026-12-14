//! The Loki connection form, the structure tab of a list item, and the range bar of
//! a LogQL result.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};
use sqln_core::catalog::RelationRef;
use sqln_core::clipboard::MemoryClipboard;
use sqln_core::grid::Budget;
use sqln_core::text;
use sqln_exec::connection::{Definition, Source};
use sqln_exec::exec::{ExecEvent, SinkEvent, StatementKey};
use sqln_session::connector::target::SourceKind;
use sqln_session::connector::target::{Address, Engine, HttpAuth, NetworkTarget, parse_uri};
use sqln_sql::sql::Dialect;
use sqln_sql::structure::{Scope, Structure};
use sqln_testkit::key;
use sqln_ui::console::Console;
use sqln_ui::editor::{KeyboardMode, RunPlan, SqlEditor};
use sqln_ui::form::{ConnectionForm, Field};
use sqln_ui::result::{RangeBar, RangeFocus};
use sqln_ui::table::TableTab;
use sqln_ui::ui::searchbar::{draw_range_bar, range_field_at};
use sqln_ui::ui::theme::Theme;

fn network(definition: &Definition) -> &NetworkTarget {
    match &definition.source {
        Source::Network(target) => target,
        _ => panic!("the source is a network address"),
    }
}

fn loki_form() -> ConnectionForm {
    let mut form = ConnectionForm::new();
    form.kind = SourceKind::Loki;
    form.focus_on(Field::Name);
    form.on_paste("logs");
    form.focus_on(Field::Host);
    form.on_paste("loki.internal");
    form.focus_on(Field::User);
    form.on_paste("admin");
    form.focus_on(Field::Password);
    form.on_paste("secret");
    form
}

#[test]
fn the_loki_form_reads_the_http_options() {
    let mut form = loki_form();
    let fields = form.fields();
    assert!(fields.contains(&Field::HttpAuth));
    assert!(fields.contains(&Field::User));
    assert!(fields.contains(&Field::Password));
    assert!(fields.contains(&Field::Header));
    assert!(!fields.contains(&Field::Database));
    let definition = form.definition().unwrap();
    assert_eq!(network(&definition).engine, Engine::Loki);
    assert_eq!(network(&definition).http.auth, HttpAuth::Basic);
    assert_eq!(network(&definition).http.header, None);

    // The bearer mode needs no user, and the free header is an option of the target.
    form.http_auth = HttpAuth::Bearer;
    form.focus_on(Field::Header);
    form.on_paste("X-Scope-OrgID: team");
    assert!(!form.fields().contains(&Field::User));
    let definition = form.definition().unwrap();
    assert_eq!(network(&definition).http.auth, HttpAuth::Bearer);
    assert_eq!(
        network(&definition).http.header.as_deref(),
        Some("X-Scope-OrgID: team")
    );
    assert!(matches!(
        network(&definition).address,
        Address::Tcp { port: 3100, .. }
    ));

    // A bad header gives its reason, and the form keeps the text.
    form.focus_on(Field::Header);
    for _ in 0..form.text(Field::Header).len() {
        form.on_key(key(KeyCode::Backspace), false);
    }
    form.on_paste("X-Scope-OrgID team");
    assert!(form.definition().is_err());
    assert_eq!(form.text(Field::Header), "X-Scope-OrgID team");
}

#[test]
fn an_edit_keeps_the_auth_choice_and_the_header_of_the_connection_text() {
    let target =
        parse_uri("loki://:token@logs.example.test?auth=bearer&header=X-Scope-OrgID%3A%20team")
            .unwrap();
    let mut form =
        ConnectionForm::editing(1, &Definition::new("m", Source::Network(target)), false);
    assert_eq!(form.kind, SourceKind::Loki);
    assert!(form.fields().contains(&Field::Header));
    let definition = form.definition().unwrap();
    assert_eq!(network(&definition).http.auth, HttpAuth::Bearer);
    assert_eq!(
        network(&definition).http.header.as_deref(),
        Some("X-Scope-OrgID: team")
    );

    form.focus_on(Field::Header);
    for _ in 0..form.text(Field::Header).len() {
        form.on_key(key(KeyCode::Backspace), false);
    }
    assert!(network(&form.definition().unwrap()).http.header.is_none());
}

#[test]
fn a_uri_with_a_database_is_refused() {
    let error = parse_uri("loki://127.0.0.1:3100/logs").unwrap_err();
    assert_eq!(error, text::LOKI_NO_DATABASE);
}

fn stream_item() -> RelationRef {
    RelationRef {
        schema: "streams".to_owned(),
        relation: "{job=\"api\"}".to_owned(),
    }
}

#[test]
fn an_item_tab_has_no_rows_and_one_structure_request() {
    sqln_testkit::install_languages();
    let budget = Budget::new(1 << 20);
    let mut tab = TableTab::new(7, 1, stream_item(), false, Dialect::Loki, 50);
    assert!(tab.count_request(Dialect::Loki).is_none());
    assert!(tab.apply(Dialect::Loki, &budget).is_none());
    assert_eq!(
        tab.message.as_ref().map(|message| message.text.as_str()),
        Some(text::LOKI_NO_TABLE_TAB)
    );
    tab.structure = Some(Structure::new(Scope::Relation, "{job=\"api\"}".to_owned()));
    let request = tab.reload(Dialect::Loki, &budget).unwrap();
    assert_eq!(
        request.sql,
        "GET /loki/api/v1/series?match[]=%7Bjob%3D%22api%22%7D"
    );
}

#[test]
fn the_type_choice_puts_loki_after_prometheus() {
    let mut form = ConnectionForm::new();
    form.kind = SourceKind::Prometheus;
    form.focus_on(Field::Kind);
    form.on_key(key(KeyCode::Right), false);
    assert_eq!(form.kind, SourceKind::Loki);
}

fn console() -> Console {
    let clipboard = std::rc::Rc::new(std::cell::RefCell::new(MemoryClipboard::default()));
    let editor = SqlEditor::new("", KeyboardMode::Conventional, Dialect::Loki, clipboard);
    Console::new(1, "test".into(), editor)
}

/// Delivers one grid of a statement, then returns the range bar of its result.
fn bar_of(sql: &str) -> Option<RangeBar> {
    let budget = Budget::new(1 << 20);
    let mut console = console();
    let plan = RunPlan {
        statements: vec![sql.to_owned()],
        ordinals: vec![0],
        ..RunPlan::default()
    };
    console.begin_execution(1, &plan, &budget);
    console.on_event(
        ExecEvent::Sink(SinkEvent::Columns {
            key: StatementKey {
                console: 1,
                execution: 1,
                index: 0,
            },
            columns: vec!["line".into()],
            types: Vec::new(),
            live: None,
            progress: None,
            chart: None,
            masked: 0,
        }),
        &budget,
    );
    console.results[0].range.clone()
}

#[test]
fn a_log_result_has_a_range_bar_with_a_limit_field() {
    let bar = bar_of("{job=\"api\"} |= \"error\" OVER 1h LIMIT 100").unwrap();
    assert_eq!(bar.range, "1h");
    assert_eq!(bar.step, "");
    assert_eq!(bar.limit.as_deref(), Some("100"));
    assert_eq!(bar.focus, RangeFocus::None);
    assert_eq!(bar.dialect, Dialect::Loki);
    assert_eq!(bar.summary(), "over 1h · limit 100");

    // An instant query starts with empty fields.
    let bar = bar_of("{job=\"api\"}").unwrap();
    assert_eq!(bar.range, "");
    assert_eq!(bar.limit.as_deref(), Some(""));
    assert_eq!(bar.summary(), "");

    // A request and a live query have no bar.
    assert!(bar_of("GET /loki/api/v1/labels").is_none());
    assert!(bar_of("{job=\"api\"} |= \"error\" TAIL").is_none());
    assert!(bar_of("{job=\"api\"} LIMIT 50 TAIL").is_none());
}

#[test]
fn a_rest_source_has_no_range_statement() {
    let mut tab = sqln_ui::result::ResultTab::new(1, vec![]);
    tab.source.sql = "GET /loki/api/v1/labels".to_owned();
    tab.range = Some(RangeBar {
        range: "1h".to_owned(),
        step: String::new(),
        limit: Some(String::new()),
        focus: RangeFocus::Range,
        dialect: Dialect::Loki,
    });
    assert_eq!(
        tab.range_statement(),
        Err(text::LOKI_RANGE_READ_ONLY.to_owned())
    );
}

#[test]
fn a_limit_only_rerun_keeps_the_limit_outside_the_comment() {
    let mut tab = sqln_ui::result::ResultTab::new(1, vec![]);
    tab.source.sql = "{job=\"api\"} # query comment\nLIMIT 10".to_owned();
    tab.range = Some(RangeBar {
        range: String::new(),
        step: String::new(),
        limit: Some("20".to_owned()),
        focus: RangeFocus::Limit,
        dialect: Dialect::Loki,
    });
    let statement = tab.range_statement().unwrap();
    assert_eq!(statement, "{job=\"api\"} # query comment\nLIMIT 20");
}

#[test]
fn the_range_bar_refuses_clauses_and_comments_in_pasted_fields() {
    let mut tab = sqln_ui::result::ResultTab::new(1, vec![]);
    tab.source.sql = "{job=\"api\"} LIMIT 20".to_owned();
    for pasted in ["20 TAIL", "20# comment"] {
        tab.range = Some(RangeBar {
            range: String::new(),
            step: String::new(),
            limit: Some(String::new()),
            focus: RangeFocus::Limit,
            dialect: Dialect::Loki,
        });
        assert!(tab.paste_in_range(pasted));
        let result = tab.on_range_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(result.is_some_and(|result| result.is_err()), "{pasted}");
    }
}

#[test]
fn a_range_bar_composes_the_log_statement_from_its_texts() {
    let mut tab = sqln_ui::result::ResultTab::new(1, vec![]);
    tab.source.sql = "{job=\"api\"} |= \"error\" OVER 6h STEP 1m LIMIT 100".to_owned();
    tab.range = Some(RangeBar {
        range: "30m".to_owned(),
        step: "15s".to_owned(),
        limit: Some("500".to_owned()),
        focus: RangeFocus::None,
        dialect: Dialect::Loki,
    });
    assert_eq!(
        tab.range_statement(),
        Ok("{job=\"api\"} |= \"error\" OVER 30m STEP 15s LIMIT 500".to_owned())
    );
    // The step and the limit are optional.
    let bar = tab.range.as_mut().unwrap();
    bar.step = String::new();
    bar.limit = Some(String::new());
    assert_eq!(
        tab.range_statement(),
        Ok("{job=\"api\"} |= \"error\" OVER 30m".to_owned())
    );
    // A limit change keeps the original time.
    tab.source.sql = "{job=\"api\"} AT 2026-11-10T00:00:00Z LIMIT 10".to_owned();
    let bar = tab.range.as_mut().unwrap();
    bar.range = String::new();
    bar.limit = Some("20".to_owned());
    assert_eq!(
        tab.range_statement(),
        Ok("{job=\"api\"} AT 2026-11-10T00:00:00Z LIMIT 20".to_owned())
    );
    tab.range.as_mut().unwrap().range = "30m".to_owned();
    assert_eq!(
        tab.range_statement(),
        Ok("{job=\"api\"} OVER 30m LIMIT 20".to_owned())
    );
    tab.range.as_mut().unwrap().range.clear();

    // A bad limit gives its reason.
    tab.range.as_mut().unwrap().limit = Some("many".to_owned());
    assert_eq!(
        tab.range_statement(),
        Err("LIMIT needs a positive integer.".to_owned())
    );
    tab.range.as_mut().unwrap().limit = Some(String::new());
    // `Tab` walks Range, Step, Limit, and back. `Shift+Tab` walks back.
    let bar = tab.range.as_mut().unwrap();
    bar.focus = RangeFocus::Range;
    assert!(
        tab.on_range_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE))
            .is_none()
    );
    assert_eq!(tab.range.as_ref().unwrap().focus, RangeFocus::Step);
    assert!(
        tab.on_range_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE))
            .is_none()
    );
    assert_eq!(tab.range.as_ref().unwrap().focus, RangeFocus::Limit);
    assert!(
        tab.on_range_key(KeyEvent::new(KeyCode::Char('5'), KeyModifiers::NONE))
            .is_none()
    );
    assert_eq!(tab.range.as_ref().unwrap().limit.as_deref(), Some("5"));
    assert!(
        tab.on_range_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE))
            .is_none()
    );
    assert_eq!(tab.range.as_ref().unwrap().focus, RangeFocus::Range);
    assert!(
        tab.on_range_key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT))
            .is_none()
    );
    assert_eq!(tab.range.as_ref().unwrap().focus, RangeFocus::Limit);
    // `Enter` runs the statement with the original time and the new limit.
    let statement = tab.on_range_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(
        statement,
        Some(Ok(
            "{job=\"api\"} AT 2026-11-10T00:00:00Z LIMIT 5".to_owned()
        ))
    );
    // `Esc` leaves the bar.
    assert!(
        tab.on_range_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
            .is_none()
    );
    assert!(!tab.range_focused());
}

#[test]
fn the_prometheus_bar_has_no_limit_field() {
    let mut tab = sqln_ui::result::ResultTab::new(1, vec![]);
    tab.source.sql = "up".to_owned();
    tab.range = Some(RangeBar {
        range: String::new(),
        step: String::new(),
        limit: None,
        focus: RangeFocus::Step,
        dialect: Dialect::Prometheus,
    });
    // `Tab` goes from Step back to Range: the bar has no Limit.
    assert!(
        tab.on_range_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE))
            .is_none()
    );
    assert_eq!(tab.range.as_ref().unwrap().focus, RangeFocus::Range);
}

fn drawn(bar: &RangeBar, width: u16) -> (String, ratatui::layout::Rect) {
    let mut terminal = Terminal::new(TestBackend::new(width, 1)).unwrap();
    let area = ratatui::layout::Rect::new(0, 0, width, 1);
    let theme = Theme::plain();
    terminal
        .draw(|frame| draw_range_bar(frame, area, bar, true, &theme))
        .unwrap();
    let line = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect();
    (line, area)
}

#[test]
fn the_range_bar_draws_three_fields_at_the_minimum_width() {
    let bar = RangeBar {
        range: "1h".to_owned(),
        step: "1m".to_owned(),
        limit: Some("1000".to_owned()),
        focus: RangeFocus::Limit,
        dialect: Dialect::Loki,
    };
    let (line, area) = drawn(&bar, 80);
    assert!(line.contains("Range: 1h"), "{line:?}");
    assert!(line.contains("Step: 1m"), "{line:?}");
    assert!(line.contains("Limit: 1000_"), "{line:?}");
    // A click on each field gives it the focus.
    let range_at = line.find("1h").unwrap();
    let step_at = line.find("1m").unwrap();
    let limit_at = line.find("1000").unwrap();
    for (at, field) in [
        (range_at, RangeFocus::Range),
        (step_at, RangeFocus::Step),
        (limit_at, RangeFocus::Limit),
    ] {
        assert_eq!(
            range_field_at(area, &bar, u16::try_from(at).unwrap()),
            Some(field)
        );
    }
    // A narrow bar keeps the three fields.
    let narrow = RangeBar {
        range: "2026-11-10T00:00:00Z..2026-11-11T00:00:00Z".to_owned(),
        ..bar.clone()
    };
    let (line, _) = drawn(&narrow, 40);
    assert!(
        line.contains("Range") && line.contains("Step") && line.contains("Limit"),
        "{line:?}"
    );
    // A bar without a limit has no Limit field, and a click on its place gives nothing.
    let prometheus = RangeBar {
        limit: None,
        dialect: Dialect::Prometheus,
        ..bar
    };
    let (line, area) = drawn(&prometheus, 80);
    assert!(!line.contains("Limit"), "{line:?}");
    assert_eq!(range_field_at(area, &prometheus, 79), None);
}

#[test]
fn the_hash_starts_a_comment_in_the_editor() {
    let clipboard = std::rc::Rc::new(std::cell::RefCell::new(MemoryClipboard::default()));
    let mut editor = SqlEditor::new(
        "{job=\"api\"}",
        KeyboardMode::Conventional,
        Dialect::Loki,
        clipboard,
    );
    editor.toggle_comment();
    assert_eq!(editor.text(), "# {job=\"api\"}");
}

#[test]
fn a_loki_uri_needs_no_database_and_reads_its_options() {
    let target = parse_uri("loki://127.0.0.1:3100?auth=bearer").unwrap();
    assert_eq!(target.engine, Engine::Loki);
    assert_eq!(target.http.auth, HttpAuth::Bearer);
    assert!(matches!(target.address, Address::Tcp { port: 3100, .. }));
}
