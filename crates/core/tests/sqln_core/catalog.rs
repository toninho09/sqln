// The catalog models: the name of each object kind and its parser.

use sqln_core::catalog::{Catalog, Columns, ObjectKind, Relation, Schema};
use sqln_core::mask::ColumnMask;

/// `name` and `parse` are the inverse of each other: the agent reads a kind that the
/// catalog gives, and the parser reads the same word.
#[test]
fn each_object_kind_reads_its_name() {
    for kind in [
        ObjectKind::Function,
        ObjectKind::Procedure,
        ObjectKind::Sequence,
        ObjectKind::Trigger,
        ObjectKind::Enum,
        ObjectKind::Domain,
    ] {
        assert_eq!(
            ObjectKind::parse(kind.name()),
            Some(kind),
            "{}",
            kind.name()
        );
    }
    assert_eq!(ObjectKind::parse("table"), None);
    assert_eq!(ObjectKind::parse("Function"), None);
}

fn relation(columns: Columns) -> Relation {
    Relation {
        name: "users".to_owned(),
        columns,
        ..Relation::default()
    }
}

fn catalog(columns: Columns) -> Catalog {
    Catalog {
        schemas: vec![Schema {
            name: "main".to_owned(),
            relations: vec![relation(columns)],
            ..Schema::default()
        }],
        current_schema: None,
    }
}

/// A hidden pattern that matches no loaded column is often a typo. Without loaded columns
/// the catalog says nothing, since a column can still load later.
#[test]
fn a_mask_pattern_without_a_loaded_column_is_reported_only_when_columns_are_loaded() {
    let mask = ColumnMask::new(["email", "cpf"]).unwrap();
    let loaded = catalog(Columns::Loaded(vec!["id".to_owned(), "Email".to_owned()]));
    assert_eq!(loaded.unmatched_mask(&mask), Some(vec!["cpf".to_owned()]));
    assert_eq!(catalog(Columns::NotLoaded).unmatched_mask(&mask), None);
    let all = catalog(Columns::Loaded(vec!["email".to_owned(), "cpf".to_owned()]));
    assert_eq!(all.unmatched_mask(&mask), None);
}
