//! The Cassandra/ScyllaDB connection form, the page text of a table tab, and the comment
//! of the editor.

use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};
use sqln_core::catalog::RelationRef;
use sqln_core::text;
use sqln_exec::connection::Source;
use sqln_session::connector::target::SourceKind;
use sqln_session::connector::target::{Address, Engine};
use sqln_sql::sql::Dialect;
use sqln_sql::sql::cql::parse_page;
use sqln_testkit::Fixture;
use sqln_testkit::key;
use sqln_ui::editor::KeyboardMode;
use sqln_ui::form::{ConnectionForm, Field};
use sqln_ui::table::page_sql;
use sqln_ui::ui::theme::Theme;

fn cassandra_form() -> ConnectionForm {
    form_with("10.0.0.5", "shop")
}

fn form_with(host: &str, keyspace: &str) -> ConnectionForm {
    let mut form = ConnectionForm::new();
    form.kind = SourceKind::Cassandra;
    for (field, value) in [
        (Field::Name, "cluster"),
        (Field::Host, host),
        (Field::Database, keyspace),
    ] {
        form.focus_on(field);
        form.on_paste(value);
    }
    form
}

fn draw(form: &ConnectionForm) -> String {
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal
        .draw(|frame| {
            sqln_ui::ui::form::draw_form(frame, form, &Theme::plain());
        })
        .unwrap();
    let buffer = terminal.backend().buffer();
    buffer
        .content
        .chunks(usize::from(buffer.area.width))
        .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>() + "\n")
        .collect()
}

#[test]
fn the_type_choice_puts_cassandra_after_elasticsearch() {
    let mut form = ConnectionForm::new();
    form.kind = SourceKind::Elasticsearch;
    form.focus_on(Field::Kind);
    form.on_key(key(KeyCode::Right), false);
    assert_eq!(form.kind, SourceKind::Cassandra);
    assert!(draw(&form).contains(text::VALUE_CASSANDRA));
}

#[test]
fn the_form_has_a_keyspace_an_optional_user_and_no_command_before_the_connection() {
    let mut form = cassandra_form();
    let fields = form.fields();
    assert!(fields.contains(&Field::User) && fields.contains(&Field::Schemas));
    assert!(!fields.contains(&Field::PreConnect));
    form.select_section(Field::Database.group());
    let shown = draw(&form);
    assert!(shown.contains(text::FIELD_KEYSPACE), "{shown}");
    let definition = form.definition().unwrap();
    let Source::Network(target) = &definition.source else {
        panic!("not a network source");
    };
    assert_eq!(target.engine, Engine::Cassandra);
    assert_eq!(target.user, "");
    assert_eq!(target.database.as_deref(), Some("shop"));
    assert!(matches!(target.address, Address::Tcp { port: 9042, .. }));
    let edited = ConnectionForm::editing(1, &definition, false);
    assert_eq!(edited.definition().unwrap(), definition);
}

#[test]
fn the_form_refuses_a_socket_and_a_bad_keyspace() {
    let socket = form_with("/tmp/cassandra.sock", "shop")
        .definition()
        .unwrap_err();
    assert_eq!(socket.field, Field::Host);
    let keyspace = form_with("10.0.0.5", "bad-name").definition().unwrap_err();
    assert_eq!(keyspace.field, Field::Database);
}

#[test]
fn a_later_page_of_a_table_reads_the_same_select_and_skips_the_earlier_rows() {
    let relation = RelationRef {
        schema: "shop".to_owned(),
        relation: "orders".to_owned(),
    };
    let first = page_sql(Dialect::Cassandra, &relation, "", "", 100, 0).unwrap();
    let third = page_sql(Dialect::Cassandra, &relation, "total > 5", "", 100, 200).unwrap();
    let first = parse_page(&first).unwrap();
    let third = parse_page(&third).unwrap();
    assert_eq!((first.offset, first.count), (0, 101));
    assert_eq!((third.offset, third.count), (200, 101));
    assert!(
        first.select.contains("FROM \"shop\".\"orders\""),
        "{}",
        first.select
    );
    assert!(!first.select.contains("LIMIT"), "{}", first.select);
    assert!(third.select.contains("total > 5"), "{}", third.select);
    let refused = page_sql(Dialect::Cassandra, &relation, "1; DROP TABLE t", "", 100, 0);
    assert_eq!(refused, Err(text::TABLE_TEXT_REFUSED.to_owned()));
}

#[test]
fn a_comment_of_cql_uses_two_dashes() {
    let mut f = Fixture::with_dialect("SELECT 1;", KeyboardMode::Conventional, Dialect::Cassandra);
    f.editor.toggle_comment();
    assert_eq!(f.editor.text(), "-- SELECT 1;");
}
