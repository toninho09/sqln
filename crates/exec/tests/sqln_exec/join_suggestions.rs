// The condition of a foreign key in the suggestions after `ON`.

use sqln_core::catalog::{
    Catalog, Columns, ForeignKey, KeyColumn, Relation, RelationKind, RelationRef, Schema,
    group_foreign_keys,
};
use sqln_exec::complete::{SuggestionKind, suggest};
use sqln_sql::sql::Dialect;

fn key(columns: &[&str], schema: &str, target: &str, target_columns: &[&str]) -> ForeignKey {
    let names = |list: &[&str]| list.iter().map(|name| (*name).to_owned()).collect();
    ForeignKey {
        columns: names(columns),
        target: RelationRef {
            schema: schema.to_owned(),
            relation: target.to_owned(),
        },
        target_columns: names(target_columns),
    }
}

fn table(name: &str, columns: &[&str], foreign_keys: Vec<ForeignKey>) -> Relation {
    Relation {
        name: name.to_owned(),
        kind: RelationKind::Table,
        columns: Columns::Loaded(columns.iter().map(|column| (*column).to_owned()).collect()),
        foreign_keys,
        referencing: Vec::new(),
        notes: Vec::new(),
        comment: None,
    }
}

fn catalog() -> Catalog {
    Catalog {
        schemas: vec![
            Schema {
                name: "public".to_owned(),
                relations: vec![
                    Relation {
                        referencing: vec![key(&["id"], "public", "orders", &["customer_id"])],
                        ..table("customers", &["id", "name"], Vec::new())
                    },
                    table(
                        "orders",
                        &["id", "customer_id", "region", "code"],
                        vec![key(&["customer_id"], "public", "customers", &["id"])],
                    ),
                    table(
                        "items",
                        &["order_region", "order_code"],
                        vec![key(
                            &["order_region", "order_code"],
                            "public",
                            "orders",
                            &["region", "code"],
                        )],
                    ),
                    table(
                        "Order Lines",
                        &["order"],
                        vec![key(&["order"], "public", "orders", &["id"])],
                    ),
                    table(
                        "employees",
                        &["id", "manager_id"],
                        vec![key(&["manager_id"], "public", "employees", &["id"])],
                    ),
                    Relation {
                        name: "notes".to_owned(),
                        kind: RelationKind::Table,
                        columns: Columns::NotLoaded,
                        foreign_keys: Vec::new(),
                        referencing: Vec::new(),
                        notes: Vec::new(),
                        comment: None,
                    },
                ],
                partial: false,
                objects: Vec::new(),
            },
            Schema {
                name: "audit".to_owned(),
                relations: vec![
                    table(
                        "logs",
                        &["customer_id"],
                        vec![key(&["customer_id"], "public", "customers", &["id"])],
                    ),
                    table("customers", &["id"], Vec::new()),
                ],
                partial: false,
                objects: Vec::new(),
            },
        ],
        current_schema: Some("public".to_owned()),
    }
}

fn conditions(text: &str) -> Vec<String> {
    let completion = suggest(text, text.len(), Dialect::Postgres, Some(&catalog()));
    completion
        .items
        .iter()
        .filter(|item| item.kind == SuggestionKind::Join)
        .map(|item| item.insert.clone())
        .collect()
}

#[test]
fn the_key_of_the_new_table_gives_a_condition_with_the_aliases() {
    assert_eq!(
        conditions("SELECT * FROM customers c JOIN orders o ON "),
        ["o.customer_id = c.id"]
    );
}

#[test]
fn the_key_of_an_earlier_table_also_gives_a_condition() {
    assert_eq!(
        conditions("SELECT * FROM orders o JOIN customers c ON "),
        ["o.customer_id = c.id"]
    );
}

#[test]
fn a_table_without_an_alias_uses_its_name() {
    assert_eq!(
        conditions("SELECT * FROM orders JOIN customers ON "),
        ["orders.customer_id = customers.id"]
    );
}

#[test]
fn a_composite_key_joins_its_pairs_in_one_suggestion() {
    assert_eq!(
        conditions("SELECT * FROM orders o JOIN items i ON "),
        ["i.order_region = o.region AND i.order_code = o.code"]
    );
}

#[test]
fn a_name_gets_the_quotes_that_it_needs() {
    assert_eq!(
        conditions("SELECT * FROM orders o JOIN \"Order Lines\" ON "),
        ["\"Order Lines\".\"order\" = o.id"]
    );
}

#[test]
fn a_self_join_gives_both_directions() {
    assert_eq!(
        conditions("SELECT * FROM employees e JOIN employees m ON "),
        ["e.manager_id = m.id", "m.manager_id = e.id"]
    );
}

#[test]
fn the_third_table_reads_each_earlier_table() {
    assert_eq!(
        conditions(
            "SELECT * FROM customers c JOIN orders o ON o.customer_id = c.id JOIN items i ON "
        ),
        ["i.order_region = o.region AND i.order_code = o.code"]
    );
}

#[test]
fn a_key_of_another_schema_needs_the_table_of_that_schema() {
    assert_eq!(
        conditions("SELECT * FROM audit.logs l JOIN customers c ON "),
        ["l.customer_id = c.id"]
    );
    assert_eq!(
        conditions("SELECT * FROM audit.logs l JOIN audit.customers c ON "),
        Vec::<String>::new()
    );
}

#[test]
fn a_partial_word_filters_the_conditions() {
    assert_eq!(
        conditions("SELECT * FROM customers c JOIN orders o ON o"),
        ["o.customer_id = c.id"]
    );
    assert_eq!(
        conditions("SELECT * FROM customers c JOIN orders o ON zz"),
        Vec::<String>::new()
    );
}

#[test]
fn a_condition_leads_the_list_and_the_columns_stay() {
    let text = "SELECT * FROM customers c JOIN orders o ON ";
    let completion = suggest(text, text.len(), Dialect::Postgres, Some(&catalog()));
    assert_eq!(completion.items[0].kind, SuggestionKind::Join);
    assert!(
        completion
            .items
            .iter()
            .any(|item| item.kind == SuggestionKind::Column)
    );
}

#[test]
fn only_the_word_on_opens_the_conditions() {
    for text in [
        "SELECT * FROM customers c JOIN orders o ON o.customer_id = c.id AND ",
        "SELECT * FROM customers c JOIN orders o WHERE ",
        "SELECT * FROM customers c JOIN orders o ON o.",
        "CREATE INDEX i ON ",
        "SELECT * FROM customers ON ",
        "MERGE INTO orders o USING customers c ON ",
    ] {
        assert_eq!(conditions(text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn a_name_of_with_is_not_a_table_of_the_catalog() {
    let text = "WITH orders AS (SELECT 1 AS id) SELECT * FROM customers c JOIN orders o ON ";
    assert_eq!(conditions(text), Vec::<String>::new());
}

#[test]
fn a_subquery_has_no_conditions() {
    let text = "SELECT * FROM customers c JOIN (SELECT 1 AS id) o ON ";
    assert_eq!(conditions(text), Vec::<String>::new());
}

#[test]
fn a_table_without_loaded_columns_asks_for_them() {
    let text = "SELECT * FROM customers c JOIN notes n ON ";
    let completion = suggest(text, text.len(), Dialect::Postgres, Some(&catalog()));
    let missing: Vec<&str> = completion
        .missing_columns
        .iter()
        .map(|item| item.relation.as_str())
        .collect();
    assert_eq!(missing, ["notes"]);
}

#[test]
fn the_pairs_of_a_query_become_keys_in_their_order() {
    let pair = |key: &str, column: &str, target: &str, target_column: &str| KeyColumn {
        key: key.to_owned(),
        target: RelationRef {
            schema: "s".to_owned(),
            relation: target.to_owned(),
        },
        column: column.to_owned(),
        target_column: target_column.to_owned(),
    };
    let keys = group_foreign_keys([
        pair("a", "x", "t", "1"),
        pair("a", "y", "t", "2"),
        pair("b", "z", "t", "3"),
        pair("c", "w", "u", "4"),
    ]);
    assert_eq!(
        keys,
        [
            key(&["x", "y"], "s", "t", &["1", "2"]),
            key(&["z"], "s", "t", &["3"]),
            key(&["w"], "s", "u", &["4"]),
        ]
    );
}

fn candidates_in(catalog: &Catalog, text: &str) -> Vec<(String, String)> {
    let cursor = text.find('|').expect("the text marks the cursor");
    let sql = text.replacen('|', "", 1);
    suggest(&sql, cursor, Dialect::Postgres, Some(catalog))
        .items
        .iter()
        .filter(|item| item.kind == SuggestionKind::Join)
        .map(|item| (item.label.clone(), item.insert.clone()))
        .collect()
}

fn candidates(text: &str) -> Vec<String> {
    let text = format!("{text}|");
    candidates_in(&catalog(), &text)
        .into_iter()
        .map(|(_, insert)| insert)
        .collect()
}

#[test]
fn a_key_that_leaves_the_table_offers_its_target_after_join() {
    assert_eq!(
        candidates("SELECT * FROM orders o JOIN "),
        ["customers c ON o.customer_id = c.id"]
    );
}

#[test]
fn a_key_that_reaches_the_table_offers_its_source_after_join() {
    assert_eq!(
        candidates("SELECT * FROM customers c JOIN "),
        ["orders o ON c.id = o.customer_id"]
    );
}

#[test]
fn the_alias_grows_until_no_name_in_scope_uses_it() {
    assert_eq!(
        candidates("SELECT * FROM orders c JOIN "),
        ["customers cu ON c.customer_id = cu.id"]
    );
}

#[test]
fn a_reserved_word_is_not_an_alias() {
    // `o` is the alias in scope, and `or` is a reserved word.
    assert_eq!(
        candidates("SELECT * FROM customers c JOIN orders o ON o.customer_id = c.id JOIN "),
        [
            "customers cu ON o.customer_id = cu.id",
            "orders ord ON c.id = ord.customer_id"
        ]
    );
}

#[test]
fn a_composite_key_stays_one_candidate() {
    assert_eq!(
        candidates("SELECT * FROM items i JOIN "),
        ["orders o ON i.order_region = o.region AND i.order_code = o.code"]
    );
}

#[test]
fn a_name_that_needs_quotes_is_quoted_in_the_candidate() {
    assert_eq!(
        candidates("SELECT * FROM \"Order Lines\" ol JOIN "),
        ["orders o ON ol.\"order\" = o.id"]
    );
    let mut quoted = catalog();
    quoted.schemas[0].relations[1].referencing =
        vec![key(&["id"], "public", "Order Lines", &["order"])];
    assert_eq!(
        candidates_in(&quoted, "SELECT * FROM orders o JOIN \"Ord|"),
        [(
            "Order Lines".to_owned(),
            "\"Order Lines\" ord ON o.id = ord.\"order\"".to_owned()
        )]
    );
}

#[test]
fn a_target_out_of_the_current_schema_is_written_with_its_schema() {
    let mut other = catalog();
    other.current_schema = Some("audit".to_owned());
    assert_eq!(
        candidates_in(&other, "SELECT * FROM logs l JOIN |"),
        [(
            "public.customers".to_owned(),
            "public.customers c ON l.customer_id = c.id".to_owned()
        )]
    );
}

#[test]
fn a_relation_without_columns_gives_no_candidate_and_asks_for_them() {
    let text = "SELECT * FROM notes n JOIN ";
    let completion = suggest(text, text.len(), Dialect::Postgres, Some(&catalog()));
    assert!(
        completion
            .items
            .iter()
            .all(|item| item.kind != SuggestionKind::Join)
    );
    assert_eq!(completion.missing_columns.len(), 1);
}

#[test]
fn the_typed_text_filters_the_candidates() {
    assert_eq!(
        candidates("SELECT * FROM customers c JOIN ord"),
        ["orders o on c.id = o.customer_id"]
    );
    assert!(candidates("SELECT * FROM customers c JOIN xyz").is_empty());
}

#[test]
fn the_candidates_come_before_the_plain_tables() {
    let text = "SELECT * FROM orders o JOIN ";
    let completion = suggest(text, text.len(), Dialect::Postgres, Some(&catalog()));
    assert_eq!(completion.items[0].kind, SuggestionKind::Join);
    assert!(
        completion
            .items
            .iter()
            .any(|item| item.kind == SuggestionKind::Table)
    );
}

#[test]
fn no_candidate_appears_after_from() {
    assert!(candidates("SELECT * FROM ").is_empty());
    assert!(candidates("SELECT * FROM orders o, ").is_empty());
}

#[test]
fn the_keyword_follows_the_case_of_the_typed_text() {
    assert_eq!(
        candidates("select * from orders o join c"),
        ["customers c on o.customer_id = c.id"]
    );
    assert_eq!(
        candidates("select * from items i join o"),
        ["orders o on i.order_region = o.region and i.order_code = o.code"]
    );
}

#[test]
fn cross_and_natural_joins_offer_no_on_candidates() {
    for text in [
        "SELECT * FROM orders o CROSS JOIN ",
        "SELECT * FROM orders o NATURAL JOIN ",
        "SELECT * FROM orders o NATURAL INNER JOIN ",
        "SELECT * FROM orders o NATURAL LEFT JOIN ",
        "SELECT * FROM orders o NATURAL LEFT OUTER JOIN ",
        "SELECT * FROM orders o NATURAL RIGHT OUTER JOIN ",
        "SELECT * FROM orders o NATURAL FULL OUTER JOIN ",
    ] {
        assert!(candidates(text).is_empty(), "{text}");
    }
    assert_eq!(
        candidates("SELECT * FROM orders o LEFT OUTER JOIN "),
        ["customers c ON o.customer_id = c.id"]
    );
}

#[test]
fn multiple_keys_to_the_same_table_show_their_condition_in_detail() {
    let mut catalog = catalog();
    // Add a second FK from `orders` to `customers` and the reverse self-ref on `employees`.
    catalog.schemas[0].relations[1].foreign_keys.push(key(
        &["owner_id"],
        "public",
        "customers",
        &["id"],
    ));
    catalog.schemas[0].relations[4].referencing =
        vec![key(&["id"], "public", "employees", &["manager_id"])];

    let text = "SELECT * FROM orders o JOIN ";
    let completion = suggest(text, text.len(), Dialect::Postgres, Some(&catalog));
    let details: Vec<_> = completion
        .items
        .iter()
        .filter(|item| item.kind == SuggestionKind::Join)
        .map(|item| (item.label.as_str(), item.detail.as_deref()))
        .collect();
    assert_eq!(
        details,
        [
            ("customers", Some("fk · o.customer_id = c.id")),
            ("customers", Some("fk · o.owner_id = c.id")),
        ]
    );

    let self_text = "SELECT * FROM employees e JOIN ";
    let self_completion = suggest(
        self_text,
        self_text.len(),
        Dialect::Postgres,
        Some(&catalog),
    );
    let self_details: Vec<_> = self_completion
        .items
        .iter()
        .filter(|item| item.kind == SuggestionKind::Join)
        .map(|item| (item.label.as_str(), item.detail.as_deref()))
        .collect();
    assert_eq!(
        self_details,
        [
            ("employees", Some("fk · e.id = em.manager_id")),
            ("employees", Some("fk · e.manager_id = em.id")),
        ]
    );
}

fn order_of(text: &str) -> Vec<(SuggestionKind, String)> {
    let completion = suggest(text, text.len(), Dialect::Postgres, Some(&catalog()));
    completion
        .items
        .into_iter()
        .map(|item| (item.kind, item.label))
        .collect()
}

#[test]
fn a_table_that_the_statement_reads_comes_after_the_other_tables() {
    // `customers` is read already: its candidate stays, behind the plain tables.
    let items = order_of("SELECT * FROM orders o JOIN customers c ON c.id = o.customer_id JOIN ");
    let join = items
        .iter()
        .position(|(kind, label)| *kind == SuggestionKind::Join && label == "customers")
        .expect("a second join to a table stays possible");
    let plain = items
        .iter()
        .position(|(kind, label)| *kind == SuggestionKind::Table && label == "orders")
        .expect("the plain table is offered");
    assert!(plain < join, "{items:?}");
}

#[test]
fn a_table_that_the_statement_does_not_read_leads_the_list() {
    let items = order_of("SELECT * FROM orders o JOIN ");
    assert_eq!(items[0], (SuggestionKind::Join, "customers".to_owned()));
}

#[test]
fn a_self_reference_stays_offered_with_its_alias() {
    assert_eq!(
        candidates("SELECT * FROM employees e JOIN "),
        ["employees em ON e.manager_id = em.id"]
    );
}
