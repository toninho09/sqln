//! The state of a connection that only its methods change.

use std::sync::Arc;

use sqln_core::catalog::Catalog;
use sqln_exec::connection::{CatalogState, Connection, ConnectionKey};
use sqln_sql::sql::Dialect;
use sqln_store::store::Scope;
use sqln_store::store::config::CredentialName;
use sqln_testkit::mock::MockConnector;

fn connection() -> Connection {
    let connector = MockConnector::new(
        Dialect::Sqlite,
        Arc::new(|_, _| Box::pin(async { unreachable!("no statement runs") })),
    );
    Connection::new(1, "local".to_owned(), None, &connector)
}

#[test]
fn a_catalog_read_starts_loading_and_its_catalog_ends_it() {
    let mut item = connection();
    assert_eq!(item.catalog_state(), CatalogState::NotLoaded);
    item.begin_catalog_read(3);
    assert_eq!(item.catalog_read(), 3);
    assert!(item.is_current_read(3));
    assert!(!item.is_current_read(2));
    assert_eq!(item.catalog_state(), CatalogState::Loading);
    item.set_catalog(Catalog {
        current_schema: Some("main".to_owned()),
        ..Catalog::default()
    });
    assert_eq!(item.catalog_state(), CatalogState::Loaded);
    assert_eq!(item.default_schema.as_deref(), Some("main"));
    assert!(item.catalog().is_some());
}

#[test]
fn an_agent_read_keeps_the_state_of_the_tree() {
    let mut item = connection();
    item.note_catalog_read(5);
    assert_eq!(item.catalog_read(), 5);
    assert_eq!(item.catalog_state(), CatalogState::NotLoaded);
    item.catalog_failed();
    assert_eq!(item.catalog_state(), CatalogState::Failed);
}

#[test]
fn a_saved_place_changes_the_generation() {
    let mut item = connection();
    assert_eq!(item.generation(), 0);
    assert!(item.key().is_none());
    let key = ConnectionKey {
        scope: Scope::Global,
        id: "local".to_owned(),
    };
    item.set_saved(Some(key.clone()), CredentialName::Vault, 2);
    assert_eq!(item.key(), Some(&key));
    assert_eq!(item.credential(), CredentialName::Vault);
    assert_eq!(item.generation(), 2);
}
