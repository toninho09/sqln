//! The MongoDB connection form and the collection tab.

use sqln_core::catalog::RelationRef;
use sqln_core::grid::Budget;
use sqln_core::text;
use sqln_exec::connection::{Definition, Source};
use sqln_session::connector::target::SourceKind;
use sqln_session::connector::target::{Engine, parse_uri};
use sqln_sql::sql::Dialect;
use sqln_ui::form::{ConnectionForm, Field};
use sqln_ui::table::TableTab;

fn network(definition: &Definition) -> &sqln_session::connector::target::NetworkTarget {
    match &definition.source {
        Source::Network(target) => target,
        _ => panic!("the source is a network address"),
    }
}

fn mongodb_form() -> ConnectionForm {
    let mut form = ConnectionForm::new();
    form.kind = SourceKind::Mongodb;
    form.focus_on(Field::Name);
    form.on_paste("shop");
    form.focus_on(Field::Host);
    form.on_paste("cluster0.example.net");
    form
}

#[test]
fn the_type_choice_puts_mongodb_after_redis() {
    let mut form = ConnectionForm::new();
    form.kind = SourceKind::Redis;
    form.focus_on(Field::Kind);
    form.on_key(sqln_testkit::key(crossterm::event::KeyCode::Right), false);
    assert_eq!(form.kind, SourceKind::Mongodb);
}

#[test]
fn the_srv_flag_hides_the_port_and_builds_a_srv_target() {
    let mut form = mongodb_form();
    let fields = form.fields();
    assert!(fields.contains(&Field::Srv) && fields.contains(&Field::Port));
    assert!(!fields.contains(&Field::RegistryUrl));
    // A MongoDB server can run without accounts.
    assert!(form.definition().is_ok());
    form.focus_on(Field::Srv);
    form.press();
    assert!(!form.fields().contains(&Field::Port));
    let definition = form.definition().unwrap();
    let target = network(&definition);
    assert_eq!(target.engine, Engine::Mongodb);
    assert!(target.mongodb.srv);
}

#[test]
fn the_form_refuses_a_host_list_and_a_bad_database() {
    let mut form = mongodb_form();
    form.focus_on(Field::Host);
    form.on_paste(",h2");
    let error = form.definition().unwrap_err();
    assert_eq!(
        (error.field, error.message.as_str()),
        (Field::Host, text::MONGODB_ONE_HOST)
    );
    let mut form = mongodb_form();
    form.focus_on(Field::Database);
    form.on_paste("a.b");
    let error = form.definition().unwrap_err();
    assert_eq!(error.message, text::MONGODB_BAD_DATABASE);
}

#[test]
fn an_edit_keeps_the_parameters_of_the_connection_text() {
    let target = parse_uri("mongodb://u@h/shop?authSource=admin&replicaSet=rs0").unwrap();
    let definition = Definition::new("shop", Source::Network(target));
    let form = ConnectionForm::editing(1, &definition, false);
    assert_eq!(form.kind, SourceKind::Mongodb);
    let saved = form.definition().unwrap();
    assert_eq!(network(&saved).mongodb.param("authSource"), Some("admin"));
    assert_eq!(network(&saved).mongodb.param("replicaSet"), Some("rs0"));
}

#[test]
fn a_collection_tab_reads_pages_with_a_filter_and_a_sort_document() {
    let budget = Budget::new(1 << 20);
    let relation = RelationRef {
        schema: "shop".to_owned(),
        relation: "orders".to_owned(),
    };
    let mut tab = TableTab::new(7, 1, relation, false, Dialect::Mongodb, 50);
    tab.filters = true;
    tab.filter.set("{status: 'A'}");
    tab.order.set("{total: -1}");
    let request = tab.apply(Dialect::Mongodb, &budget).unwrap();
    assert_eq!(
        request.sql,
        "db.getSiblingDB(\"shop\").getCollection(\"orders\").find(\n{status: 'A'}\n)\n.sort(\n{total: -1}\n)\n.skip(0).limit(51)"
    );
    let count = tab.count_request(Dialect::Mongodb).unwrap();
    assert!(
        count.sql.contains(".countDocuments(\n{status: 'A'}\n)"),
        "{}",
        count.sql
    );
    // A filter that is not one document leaves the grid empty, with the reason.
    tab.filter.set("status = 'A'");
    assert!(tab.apply(Dialect::Mongodb, &budget).is_none());
    assert!(tab.message.is_some());
}

#[test]
fn a_click_on_the_header_explains_the_sort_document() {
    let budget = Budget::new(1 << 20);
    let relation = RelationRef {
        schema: "shop".to_owned(),
        relation: "orders".to_owned(),
    };
    let mut tab = TableTab::new(7, 1, relation, false, Dialect::Mongodb, 50);
    tab.filters = true;
    tab.result.table.columns = vec!["document".to_owned()];
    assert!(tab.sort_by(0, Dialect::Mongodb, &budget).is_none());
    assert_eq!(
        tab.message.as_ref().map(|message| message.text.as_str()),
        Some(text::MONGODB_NO_SORT_CLICK)
    );
    assert!(!tab.sorts_in_database(), "the click orders the loaded rows");
    let sql = TableTab::new(8, 1, RelationRef::default(), false, Dialect::Postgres, 50);
    assert!(sql.sorts_in_database());
    let mut topic = TableTab::new(9, 1, RelationRef::default(), false, Dialect::Kafka, 50);
    topic.filter_only = true;
    assert!(!topic.sorts_in_database());
    let mut structure = TableTab::new(10, 1, RelationRef::default(), false, Dialect::Postgres, 50);
    structure.filters = false;
    assert!(!structure.sorts_in_database());
}

#[test]
fn a_connection_text_does_not_take_the_password_of_the_host_entry() {
    let mut form = mongodb_form();
    form.focus_on(Field::Password);
    form.on_paste("s3cret");
    let definition = form.definition().unwrap();
    assert!(network(&definition).password.is_some());
    form.focus_on(Field::Entry);
    form.press();
    form.focus_on(Field::Uri);
    form.on_paste("mongodb://app@other.example.net/shop");
    let definition = form.definition().unwrap();
    assert!(network(&definition).password.is_none());
}
