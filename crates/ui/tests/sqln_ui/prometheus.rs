//! The Prometheus connection form, the structure tab of a list item, and the range bar of
//! a PromQL result.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use sqln_core::catalog::RelationRef;
use sqln_core::grid::Budget;
use sqln_core::text;
use sqln_exec::connection::{Definition, Source};
use sqln_session::connector::target::SourceKind;
use sqln_session::connector::target::{
    Address, Engine, HttpAuth, HttpOptions, NetworkTarget, parse_uri,
};
use sqln_sql::sql::Dialect;
use sqln_sql::structure::{Scope, Structure};
use sqln_testkit::key;
use sqln_ui::form::{ConnectionForm, Field};
use sqln_ui::result::{RangeBar, RangeFocus, ResultTab};
use sqln_ui::table::TableTab;

fn network(definition: &Definition) -> &NetworkTarget {
    match &definition.source {
        Source::Network(target) => target,
        _ => panic!("the source is a network address"),
    }
}

fn prometheus_form() -> ConnectionForm {
    let mut form = ConnectionForm::new();
    form.kind = SourceKind::Prometheus;
    form.focus_on(Field::Name);
    form.on_paste("metrics");
    form.focus_on(Field::Host);
    form.on_paste("127.0.0.1");
    form
}

fn target_item() -> RelationRef {
    RelationRef {
        schema: "targets".to_owned(),
        relation: "prometheus/localhost:9090".to_owned(),
    }
}

#[test]
fn the_type_choice_puts_prometheus_after_cassandra() {
    let mut form = ConnectionForm::new();
    form.kind = SourceKind::Cassandra;
    form.focus_on(Field::Kind);
    form.on_key(key(KeyCode::Right), false);
    assert_eq!(form.kind, SourceKind::Prometheus);
}

#[test]
fn the_basic_choice_has_the_user_and_an_optional_header() {
    let mut form = prometheus_form();
    let fields = form.fields();
    assert_eq!(form.http_auth, HttpAuth::Basic);
    assert!(fields.contains(&Field::HttpAuth) && fields.contains(&Field::User));
    assert!(fields.contains(&Field::Password) && fields.contains(&Field::Header));
    assert!(!fields.contains(&Field::Database) && !fields.contains(&Field::Schemas));
    form.focus_on(Field::User);
    form.on_paste("prom");
    form.focus_on(Field::Password);
    form.on_paste("secret");
    let definition = form.definition().unwrap();
    let target = network(&definition);
    assert_eq!(target.engine, Engine::Prometheus);
    assert_eq!(
        target.http,
        HttpOptions {
            auth: HttpAuth::Basic,
            header: None,
        }
    );
    assert!(matches!(target.address, Address::Tcp { port: 9090, .. }));
}

#[test]
fn the_bearer_choice_hides_the_user() {
    let mut form = prometheus_form();
    form.focus_on(Field::HttpAuth);
    form.press();
    assert_eq!(form.http_auth, HttpAuth::Bearer);
    let fields = form.fields();
    assert!(!fields.contains(&Field::User) && fields.contains(&Field::Header));
    form.focus_on(Field::Password);
    form.on_paste("token");
    let definition = form.definition().unwrap();
    let target = network(&definition);
    assert!(target.user.is_empty());
    assert_eq!(target.http.auth, HttpAuth::Bearer);
    assert_eq!(
        target.password.as_ref().map(|secret| secret.expose()),
        Some("token")
    );
}

#[test]
fn a_free_header_and_an_authorization_value_can_be_set_together() {
    let mut form = prometheus_form();
    form.focus_on(Field::HttpAuth);
    form.press();
    form.press();
    assert_eq!(form.http_auth, HttpAuth::Header);
    let fields = form.fields();
    assert!(fields.contains(&Field::Header) && !fields.contains(&Field::User));
    form.focus_on(Field::Header);
    form.on_paste("X-Scope-OrgID: team");
    form.focus_on(Field::Password);
    form.on_paste("Bearer abc");
    let definition = form.definition().unwrap();
    let target = network(&definition);
    assert_eq!(target.http.auth, HttpAuth::Header);
    assert_eq!(target.http.header.as_deref(), Some("X-Scope-OrgID: team"));
    assert!(target.user.is_empty());

    let mut bad = prometheus_form();
    bad.focus_on(Field::Header);
    bad.on_paste("X-Scope-OrgID");
    assert_eq!(bad.definition().unwrap_err().field, Field::Header);
    assert!(parse_uri("prometheus://h?header=authorization%3Atest-secret").is_err());
}

#[test]
fn an_edit_keeps_the_auth_choice_and_the_header_of_the_connection_text() {
    let target = parse_uri(
        "prometheus://:token@metrics.example.test?auth=bearer&header=X-Scope-OrgID%3A%20team",
    )
    .unwrap();
    let mut form =
        ConnectionForm::editing(1, &Definition::new("m", Source::Network(target)), false);
    assert_eq!(form.kind, SourceKind::Prometheus);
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

    let target =
        parse_uri("prometheus://metrics.example.test?auth=header&header=X-Scope-OrgID%3A%20team")
            .unwrap();
    let form = ConnectionForm::editing(1, &Definition::new("m", Source::Network(target)), false);
    assert_eq!(form.http_auth, HttpAuth::Header);
    assert_eq!(form.text(Field::Header), "X-Scope-OrgID: team");
    let definition = form.definition().unwrap();
    let target = network(&definition);
    assert_eq!(target.http.header.as_deref(), Some("X-Scope-OrgID: team"));
}

#[test]
fn an_item_tab_has_no_rows_and_one_structure_request() {
    sqln_testkit::install_languages();
    let budget = Budget::new(1 << 20);
    let mut tab = TableTab::new(7, 1, target_item(), false, Dialect::Prometheus, 50);
    assert!(tab.count_request(Dialect::Prometheus).is_none());
    assert!(tab.apply(Dialect::Prometheus, &budget).is_none());
    assert_eq!(
        tab.message.as_ref().map(|message| message.text.as_str()),
        Some(text::PROMETHEUS_NO_TABLE_TAB)
    );
    tab.structure = Some(Structure::new(
        Scope::Relation,
        "prometheus/localhost:9090".to_owned(),
    ));
    let request = tab.reload(Dialect::Prometheus, &budget).unwrap();
    assert_eq!(
        request.sql,
        "GET /api/v1/targets?state=any&name=prometheus%2Flocalhost%3A9090"
    );
}

#[test]
fn a_range_bar_rejects_a_rest_source() {
    let mut tab = ResultTab::new(1, vec![]);
    tab.source.sql = "GET /api/v1/labels".to_owned();
    tab.range = Some(RangeBar {
        range: "1h".to_owned(),
        step: String::new(),
        limit: None,
        focus: RangeFocus::Range,
        dialect: Dialect::Prometheus,
    });
    assert_eq!(
        tab.range_statement(),
        Err(text::PROMETHEUS_RANGE_READ_ONLY.to_owned())
    );
}

#[test]
fn a_range_bar_composes_the_statement_from_its_texts() {
    let mut tab = ResultTab::new(1, vec![]);
    tab.source.sql = "rate(http_requests_total[5m]) OVER 6h STEP 1m".to_owned();
    tab.range = Some(RangeBar {
        range: "30m".to_owned(),
        step: "15s".to_owned(),
        limit: None,
        focus: RangeFocus::None,
        dialect: Dialect::Prometheus,
    });
    assert_eq!(
        tab.range_statement(),
        Ok("rate(http_requests_total[5m]) OVER 30m STEP 15s".to_owned())
    );
    // The step is optional, and the texts lose their spaces.
    let bar = tab.range.as_mut().unwrap();
    bar.step = String::new();
    bar.range = " 2026-11-10T00:00:00Z..2026-11-11T00:00:00Z ".to_owned();
    assert_eq!(
        tab.range_statement(),
        Ok(
            "rate(http_requests_total[5m]) OVER 2026-11-10T00:00:00Z..2026-11-11T00:00:00Z"
                .to_owned()
        )
    );
    // The expression keeps a clause AT removed by the bar.
    tab.source.sql = "up AT 2026-11-10T00:00:00Z".to_owned();
    let bar = tab.range.as_mut().unwrap();
    bar.range = "1h".to_owned();
    assert_eq!(tab.range_statement(), Ok("up OVER 1h".to_owned()));
    tab.source.sql = "up # keep this comment".to_owned();
    tab.range.as_mut().unwrap().step = "auto".to_owned();
    let text = tab.range_statement().unwrap();
    assert_eq!(text, "up # keep this comment\nOVER 1h STEP auto");
    assert!(
        sqln_lang::prometheus::parse_window(&text)
            .unwrap()
            .1
            .is_some()
    );

    // A bad text gives its reason.
    tab.range.as_mut().unwrap().range = "soon".to_owned();
    assert_eq!(
        tab.range_statement(),
        Err("OVER needs a duration or A..B.".to_owned())
    );
    // The keys edit the focused field, and only `Enter` gives an answer.
    let bar = tab.range.as_mut().unwrap();
    bar.focus = RangeFocus::Range;
    assert!(
        tab.on_range_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE))
            .is_none()
    );
    assert_eq!(tab.range.as_ref().unwrap().range, "soonx");
    assert!(
        tab.on_range_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE))
            .is_none()
    );
    assert_eq!(tab.range.as_ref().unwrap().range, "soon");
    assert!(
        tab.on_range_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE))
            .is_none()
    );
    assert_eq!(tab.range.as_ref().unwrap().focus, RangeFocus::Step);
    assert!(
        tab.on_range_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::SHIFT))
            .is_none()
    );
    assert_eq!(tab.range.as_ref().unwrap().focus, RangeFocus::Range);
    let statement = tab.on_range_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(
        statement,
        Some(Err("OVER needs a duration or A..B.".to_owned()))
    );
    // `Esc` leaves the bar, and the keys go to the grid again.
    assert!(
        tab.on_range_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
            .is_none()
    );
    assert!(!tab.range_focused());
    assert!(
        tab.on_range_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE))
            .is_none()
    );
    assert_eq!(tab.range.as_ref().unwrap().range, "soon");
}
