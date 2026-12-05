//! The MongoDB completion and the read rule of the agents.

use sqln_core::catalog::{Catalog, Columns, Relation, RelationKind, Schema};
use sqln_exec::agent::policy::validate;
use sqln_exec::complete::suggest;
use sqln_sql::sql::Dialect;

fn catalog() -> Catalog {
    let relation = |name: &str| Relation {
        name: name.to_owned(),
        kind: RelationKind::Table,
        columns: Columns::NotLoaded,
        ..Relation::default()
    };
    Catalog {
        schemas: vec![
            Schema {
                name: "shop".to_owned(),
                relations: vec![relation("orders"), relation("order-items")],
                ..Schema::default()
            },
            Schema {
                name: "logs".to_owned(),
                relations: vec![relation("events")],
                ..Schema::default()
            },
        ],
        current_schema: Some("shop".to_owned()),
    }
}

fn labels(sql: &str) -> Vec<String> {
    let catalog = catalog();
    suggest(sql, sql.len(), Dialect::Mongodb, Some(&catalog))
        .items
        .into_iter()
        .map(|item| item.insert)
        .collect()
}

#[test]
fn after_db_the_collections_and_the_methods_of_db_come() {
    let items = labels("db.");
    assert!(items.contains(&"orders".to_owned()), "{items:?}");
    // A name that is not a plain name takes the call form.
    assert!(
        items.contains(&"getCollection(\"order-items\")".to_owned()),
        "{items:?}"
    );
    assert!(items.contains(&"runCommand()".to_owned()), "{items:?}");
    assert_eq!(
        labels("db.ord"),
        ["orders", "getCollection(\"order-items\")"]
    );
    let items = labels("db.getSiblingDB('logs').");
    assert!(items.contains(&"events".to_owned()), "{items:?}");
}

#[test]
fn a_collection_gets_its_methods_and_find_gets_the_cursor_methods() {
    assert!(labels("db.orders.").contains(&"find()".to_owned()));
    assert_eq!(labels("db.orders.ins"), ["insertMany()", "insertOne()"]);
    assert!(labels("db.getCollection('order-items').").contains(&"aggregate()".to_owned()));
    let items = labels("db.orders.find({a: 1})\n  .");
    assert!(items.contains(&"sort()".to_owned()), "{items:?}");
    assert!(!items.contains(&"insertOne()".to_owned()), "{items:?}");
    assert_eq!(labels("db.orders.find({a: {$g"), ["$group", "$gt", "$gte"]);
    let catalog = catalog();
    let completion = suggest("db.orders.fi", 12, Dialect::Mongodb, Some(&catalog));
    let find = completion
        .items
        .iter()
        .find(|item| item.insert == "find()")
        .unwrap();
    // The cursor goes between the parentheses.
    assert_eq!(find.cursor_offset, Some(5));
    assert_eq!(completion.replace, 10..12);
}

#[test]
fn a_new_statement_offers_the_start_words() {
    assert_eq!(labels("d"), ["db"]);
    assert_eq!(labels("show c"), ["collections"]);
}

#[test]
fn agents_run_only_reads_and_get_the_reason_of_a_bad_text() {
    for read in [
        "db.orders.find({a: 1}).limit(5)",
        "show dbs",
        "db.orders.countDocuments()",
    ] {
        assert!(
            validate(&[read.to_owned()], Dialect::Mongodb).is_ok(),
            "{read}"
        );
    }
    for write in [
        "db.orders.insertOne({a: 1})",
        "db.orders.aggregate([{$merge: {into: 'x'}}])",
        "db.orders.watch()",
        "db.orders.aggregate([{$changeStream: {}}])",
    ] {
        let error = validate(&[write.to_owned()], Dialect::Mongodb).unwrap_err();
        assert_eq!(error.code, "read_only_refused", "{write}");
    }
    let error = validate(&["db.orders.find({a: })".to_owned()], Dialect::Mongodb).unwrap_err();
    assert_eq!(error.code, "invalid_sql");
    assert!(error.message.contains("byte 19"), "{}", error.message);
}

#[test]
fn a_collection_with_accents_gets_its_methods() {
    for sql in ["db.café.", "db.coleção.", "x = é; db.名前.", "é.db.orders."] {
        let found = labels(sql).contains(&"find()".to_owned());
        assert_eq!(found, !sql.starts_with('é'), "{sql}");
    }
}

#[test]
fn the_completion_reads_text_with_accents_at_each_cursor() {
    let catalog = catalog();
    for (dialect, sql) in [
        (
            Dialect::Mongodb,
            "db.café.find({'é': /ç/, 名: \"ã\"}).sort({é: 1})\ndb.getSiblingDB('é').ç.",
        ),
        (
            Dialect::Mongodb,
            "é.ç. db.getCollection('é').é( 中$é.é. show é",
        ),
        (
            Dialect::Elasticsearch,
            "GET /é,ç/_search?q=é\n{\"é\": \"ã\", \"query\": {\"mé\"}}\nSELECT é FROM \"ç\" WHERE 名 = 'é'",
        ),
        (Dialect::Elasticsearch, "é /ç é\nPOST é/_é\n# é\n{é"),
    ] {
        for at in (0..=sql.len()).filter(|at| sql.is_char_boundary(*at)) {
            for text in [sql, &sql[..at]] {
                let completion = suggest(text, at, dialect, Some(&catalog));
                let replace = completion.replace;
                assert!(text.get(replace.clone()).is_some(), "{text}: {replace:?}");
            }
        }
    }
}
