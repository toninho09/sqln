//! The Elasticsearch connection form, the index tab, and the import dialog of an index.

use crossterm::event::KeyCode;
use sqln_core::catalog::RelationRef;
use sqln_core::grid::Budget;
use sqln_core::text;
use sqln_exec::connection::{Definition, Source};
use sqln_exec::import::ImportMode;
use sqln_session::connector::target::{Address, Engine, NetworkTarget, Tls, parse_uri};
use sqln_sql::sql::Dialect;
use sqln_sql::structure::{Scope, Structure};
use sqln_store::store::choices::ImportChoices;
use sqln_testkit::key;
use sqln_ui::form::{ConnectionForm, Field, Kind};
use sqln_ui::import_form::{self, ImportForm, ImportTable, TableColumn};
use sqln_ui::table::TableTab;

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
    form.kind = Kind::Elasticsearch;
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
    form.kind = Kind::Mongodb;
    form.focus_on(Field::Kind);
    form.on_key(key(KeyCode::Right), false);
    assert_eq!(form.kind, Kind::Elasticsearch);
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
    assert_eq!(form.kind, Kind::Elasticsearch);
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
}

#[test]
fn the_structure_of_an_index_is_one_request_without_a_limit() {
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
