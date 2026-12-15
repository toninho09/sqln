//! The catalog cache on disk: key, version, corrupted files, and the scope.

use std::fs;
use std::path::PathBuf;

use sqln_core::catalog::{Catalog, Relation, RelationKind, Schema};
use sqln_session::connector::sqlite::SqliteTarget;
use sqln_store::store::connection::Definition;
use sqln_store::store::{Root, Scope, catalog};
use sqln_testkit::temp_dir;

fn root(name: &str) -> Root {
    Root::global(temp_dir!(name))
}

fn catalog() -> Catalog {
    Catalog {
        schemas: vec![Schema {
            name: "main".into(),
            relations: vec![Relation {
                name: "items".into(),
                kind: RelationKind::Table,
                ..Relation::default()
            }],
            ..Schema::default()
        }],
        current_schema: Some("main".into()),
    }
}

#[test]
fn a_catalog_round_trips_for_the_same_definition() {
    let root = root("catalog-cache");
    let definition = Definition::sqlite(SqliteTarget::new(PathBuf::from("a.db")));
    catalog::save(&root, Scope::Global, "c1", &definition, &catalog()).unwrap();
    let loaded = catalog::load(&root, Scope::Global, "c1", &definition).unwrap();
    assert_eq!(loaded, catalog());

    let other = Definition::sqlite(SqliteTarget::new(PathBuf::from("b.db")));
    assert!(catalog::load(&root, Scope::Global, "c1", &other).is_none());
    assert!(catalog::load(&root, Scope::Project, "c1", &definition).is_none());
}

#[test]
fn a_corrupted_or_partial_cache_is_a_miss() {
    let root = root("catalog-cache-broken");
    let definition = Definition::sqlite(SqliteTarget::new(PathBuf::from("a.db")));
    catalog::save(&root, Scope::Global, "c1", &definition, &catalog()).unwrap();
    let path = catalog::catalog_dir(&root).join("global-c1.json");
    fs::write(&path, b"not json").unwrap();
    assert!(catalog::load(&root, Scope::Global, "c1", &definition).is_none());
    assert!(!path.exists(), "the broken file is removed");

    let mut partial = catalog();
    partial.schemas[0].partial = true;
    catalog::save(&root, Scope::Global, "c2", &definition, &partial).unwrap();
    assert!(catalog::load(&root, Scope::Global, "c2", &definition).is_none());
    assert!(
        !catalog::catalog_dir(&root).join("global-c2.json").exists(),
        "a partial catalog is not written"
    );
}

#[test]
fn remove_deletes_the_cache_of_one_connection() {
    let root = root("catalog-cache-remove");
    let definition = Definition::sqlite(SqliteTarget::new(PathBuf::from("a.db")));
    catalog::save(&root, Scope::Global, "c1", &definition, &catalog()).unwrap();
    catalog::remove(&root, Scope::Global, "c1");
    assert!(catalog::load(&root, Scope::Global, "c1", &definition).is_none());
}

#[test]
fn a_database_file_changed_by_another_program_is_a_miss() {
    let root = root("catalog-cache-stamp");
    let path = root.dir.join("a.db");
    fs::create_dir_all(&root.dir).unwrap();
    fs::write(&path, b"one").unwrap();
    let definition = Definition::sqlite(SqliteTarget::new(path.clone()));
    catalog::save(&root, Scope::Global, "c1", &definition, &catalog()).unwrap();
    assert!(catalog::load(&root, Scope::Global, "c1", &definition).is_some());

    fs::write(&path, b"another schema").unwrap();
    assert!(
        catalog::load(&root, Scope::Global, "c1", &definition).is_none(),
        "a new size or change time reads the file again"
    );
}
