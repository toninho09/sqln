//! The Elasticsearch connection form, the index tab, and the import dialog of an index.

use std::path::Path;

use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};
use sqln_core::catalog::RelationRef;
use sqln_core::grid::Budget;
use sqln_core::text;
use sqln_exec::connection::{Definition, Source};
use sqln_exec::import::ImportMode;
use sqln_session::connector::target::SourceKind;
use sqln_session::connector::target::{Address, Engine, NetworkTarget, Tls, parse_uri};
use sqln_sql::sql::Dialect;
use sqln_sql::structure::{Scope, Structure};
use sqln_store::store::choices::ImportChoices;
use sqln_testkit::key;
use sqln_ui::form::{ConnectionForm, Field};
use sqln_ui::import_form::{self, ImportForm, ImportTable, TableColumn};
use sqln_ui::table::TableTab;
use sqln_ui::ui::import::draw_import;
use sqln_ui::ui::theme::Theme;

/// `us-east-1.aws.found.io$abc123$kib456` in Base64.
const CLOUD_ID: &str = "dep:dXMtZWFzdC0xLmF3cy5mb3VuZC5pbyRhYmMxMjMka2liNDU2";

fn network(definition: &Definition) -> &NetworkTarget {
    match &definition.source {
        Source::Network(target) => target,
        _ => panic!("the source is a network address"),
    }
}

fn elastic_form() -> ConnectionForm {
    let mut form = ConnectionForm::new();
    form.kind = SourceKind::Elasticsearch;
    form.focus_on(Field::Name);
    form.on_paste("search");
    form
}

fn index() -> RelationRef {
    RelationRef {
        schema: "indices".to_owned(),
        relation: "orders".to_owned(),
    }
}

#[test]
fn the_type_choice_puts_elasticsearch_after_mongodb() {
    let mut form = ConnectionForm::new();
    form.kind = SourceKind::Mongodb;
    form.focus_on(Field::Kind);
    form.on_key(key(KeyCode::Right), false);
    assert_eq!(form.kind, SourceKind::Elasticsearch);
}

#[test]
fn the_form_has_no_database_and_an_api_key_hides_the_user() {
    let mut form = elastic_form();
    let fields = form.fields();
    assert!(fields.contains(&Field::CloudId) && fields.contains(&Field::Host));
    assert!(fields.contains(&Field::User) && fields.contains(&Field::ElasticAuth));
    assert!(!fields.contains(&Field::Database) && !fields.contains(&Field::Schemas));
    form.focus_on(Field::ElasticAuth);
    form.press();
    assert!(form.api_key);
    assert!(!form.fields().contains(&Field::User));
    form.focus_on(Field::Host);
    form.on_paste("127.0.0.1");
    form.focus_on(Field::Password);
    form.on_paste("a2V5");
    let definition = form.definition().unwrap();
    let target = network(&definition);
    assert_eq!(target.engine, Engine::Elasticsearch);
    assert!(target.elastic.api_key);
    assert!(target.user.is_empty());
    assert!(matches!(target.address, Address::Tcp { port: 9200, .. }));
}

#[test]
fn a_cloud_id_hides_the_host_and_the_port_and_uses_tls() {
    let mut form = elastic_form();
    form.focus_on(Field::CloudId);
    form.on_paste(CLOUD_ID);
    let fields = form.fields();
    assert!(!fields.contains(&Field::Host) && !fields.contains(&Field::Port));
    let definition = form.definition().unwrap();
    let target = network(&definition);
    assert_eq!(
        target.address,
        Address::Tcp {
            host: "abc123.us-east-1.aws.found.io".into(),
            port: 443
        }
    );
    assert!(matches!(target.tls, Tls::Verify(_)));
    // An edit shows the Cloud ID again, and the host stays empty.
    let edit = ConnectionForm::editing(1, &definition, false);
    assert_eq!(edit.text(Field::CloudId), CLOUD_ID);
    assert_eq!(edit.text(Field::Host), "");
    let mut bad = elastic_form();
    bad.focus_on(Field::CloudId);
    bad.on_paste("dep:???");
    assert_eq!(bad.definition().unwrap_err().field, Field::CloudId);
}

#[test]
fn an_edit_keeps_the_api_key_choice_of_the_connection_text() {
    let target = parse_uri("opensearch://:a2V5@search.example.test?auth=apikey").unwrap();
    let form = ConnectionForm::editing(1, &Definition::new("s", Source::Network(target)), false);
    assert_eq!(form.kind, SourceKind::Elasticsearch);
    assert!(form.api_key);
    assert!(network(&form.definition().unwrap()).elastic.api_key);
}

#[test]
fn an_index_tab_reads_pages_with_a_query_string_and_an_order() {
    let budget = Budget::new(1 << 20);
    let mut tab = TableTab::new(7, 1, index(), false, Dialect::Elasticsearch, 50);
    tab.filters = true;
    tab.filter.set("status:FAILED");
    tab.order.set("total:desc");
    let request = tab.apply(Dialect::Elasticsearch, &budget).unwrap();
    assert_eq!(
        request.sql,
        "GET /orders/_search?from=0&size=51&q=status%3AFAILED&sort=total%3Adesc"
    );
    let count = tab.count_request(Dialect::Elasticsearch).unwrap();
    assert_eq!(count.sql, "GET /orders/_count?q=status%3AFAILED");
}

#[test]
fn a_click_on_the_header_explains_the_order() {
    let budget = Budget::new(1 << 20);
    let mut tab = TableTab::new(7, 1, index(), false, Dialect::Elasticsearch, 50);
    tab.filters = true;
    tab.result.table.columns = vec!["_index".into(), "_id".into(), "_source".into()];
    assert!(tab.sort_by(1, Dialect::Elasticsearch, &budget).is_none());
    assert_eq!(
        tab.message.as_ref().map(|message| message.text.as_str()),
        Some(text::ELASTIC_NO_SORT_CLICK)
    );
    assert!(!tab.sorts_in_database(), "the click orders the loaded rows");
}

#[test]
fn the_structure_of_an_index_is_one_request_without_a_limit() {
    sqln_testkit::install_languages();
    let budget = Budget::new(1 << 20);
    let mut tab = TableTab::new(7, 1, index(), false, Dialect::Elasticsearch, 50);
    tab.structure = Some(Structure::new(Scope::Relation, "orders".to_owned()));
    let request = tab.reload(Dialect::Elasticsearch, &budget).unwrap();
    // A request has no `LIMIT`, so the text stays the request of the mapping.
    assert_eq!(request.sql, "GET /orders/_mapping");
}

#[test]
fn the_import_of_an_index_has_no_all_or_nothing_mode() {
    let table = ImportTable {
        name: "orders".to_owned(),
        table: "orders".to_owned(),
        schema: String::new(),
        dialect: Dialect::Elasticsearch,
        columns: vec![TableColumn {
            name: "_id".to_owned(),
            data_type: "_id".to_owned(),
        }],
    };
    let mut form = ImportForm::new(table, &ImportChoices::default(), "2026-11-28-1200");
    assert_eq!(form.mode, ImportMode::ByBatch);
    assert_eq!(form.note.as_deref(), Some(text::ELASTIC_ALL_OR_NOTHING));
    form.focus = import_form::Field::Mode;
    let mut seen = Vec::new();
    for _ in 0..4 {
        form.on_key(key(KeyCode::Right), false);
        seen.push(form.mode);
    }
    assert!(!seen.contains(&ImportMode::AllOrNothing), "{seen:?}");
    assert!(seen.contains(&ImportMode::LogErrors), "{seen:?}");
    assert_eq!(form.note.as_deref(), Some(text::ELASTIC_ALL_OR_NOTHING));
}

#[test]
fn the_record_limit_is_in_the_options_and_stays_in_the_choices() {
    let table = ImportTable {
        name: "orders".to_owned(),
        table: "orders".to_owned(),
        schema: String::new(),
        dialect: Dialect::Postgres,
        columns: Vec::new(),
    };
    let mut form = ImportForm::new(table, &ImportChoices::default(), "2026-11-28-1200");
    form.paste("/data/people.csv");
    form.focus = import_form::Field::Sections;
    assert_eq!(form.probe_request().unwrap().options.record_mib, 16);

    form.section = import_form::Section::Options;
    form.mode = ImportMode::LogErrors;
    form.focus = import_form::Field::Record;
    for _ in 0..2 {
        form.on_key(key(KeyCode::Backspace), false);
    }
    form.paste("6x4");
    // A read does not start at each key. It starts when the focus leaves the field.
    assert!(form.probe_request().is_none());
    form.focus = import_form::Field::Batch;
    assert_eq!(form.probe_request().unwrap().options.record_mib, 64);
    assert_eq!(form.choices(Path::new("/data/people.csv")).record_mib, 64);

    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal
        .draw(|frame| {
            draw_import(frame, &form, &Theme::plain());
        })
        .unwrap();
    let cells = terminal.backend().buffer().content();
    let screen: String = cells.iter().map(|cell| cell.symbol()).collect();
    for label in [
        text::FIELD_IMPORT_BATCH,
        text::FIELD_IMPORT_RECORD,
        text::FIELD_IMPORT_LOG,
        text::FIELD_IMPORT_LIMIT,
        "[Import]",
    ] {
        assert!(screen.contains(label), "{label}: {screen}");
    }
}
