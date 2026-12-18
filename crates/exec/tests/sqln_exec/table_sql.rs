//! The SQL of a table tab: the count, the pages, the filters, the order, and the rules of
//! each language.

use sqln_core::catalog::RelationRef;
use sqln_core::grid::Value;
use sqln_core::text;
use sqln_exec::table_sql::{
    and_filter, clicked_order, count_sql, page_sql, sort_click_refusal, sorted_sql,
    structure_page_rows, structure_page_sql, value_condition,
};
use sqln_sql::sql::Dialect;
use sqln_sql::structure::Scope;

fn orders() -> RelationRef {
    RelationRef {
        schema: "public".to_owned(),
        relation: "orders".to_owned(),
    }
}

#[test]
fn a_sql_page_reads_one_row_more_than_the_page() {
    let sql = page_sql(Dialect::Postgres, &orders(), "id > 1", "id DESC", 50, 100).unwrap();
    assert!(sql.starts_with("SELECT *"), "{sql}");
    assert!(sql.contains("orders"), "{sql}");
    assert!(sql.contains("\nWHERE id > 1"), "{sql}");
    assert!(sql.contains("ORDER BY id DESC"), "{sql}");
    assert!(sql.ends_with("\nLIMIT 51 OFFSET 100"), "{sql}");
}

#[test]
fn a_filter_that_makes_more_than_one_statement_is_refused() {
    for filter in [
        "id = 1; DROP TABLE orders",
        "name = 'open",
        "id = 1 /* open",
    ] {
        assert_eq!(
            page_sql(Dialect::Postgres, &orders(), filter, "", 50, 0),
            Err(text::TABLE_TEXT_REFUSED.to_owned()),
            "{filter}"
        );
        assert_eq!(count_sql(Dialect::Postgres, &orders(), filter), None);
    }
}

#[test]
fn a_count_reads_the_rows_of_the_filter() {
    let sql = count_sql(Dialect::Postgres, &orders(), "id > 1").unwrap();
    assert!(sql.starts_with("SELECT COUNT(*) FROM"), "{sql}");
    assert!(sql.ends_with("\nWHERE id > 1"), "{sql}");
}

#[test]
fn a_cql_page_has_no_offset_in_the_text() {
    let sql = page_sql(Dialect::Cassandra, &orders(), "", "", 50, 100).unwrap();
    assert!(!sql.contains("OFFSET"), "{sql}");
}

#[test]
fn each_language_without_sql_writes_its_own_page() {
    let mongodb = page_sql(Dialect::Mongodb, &orders(), "", "", 50, 0).unwrap();
    let elastic = page_sql(Dialect::Elasticsearch, &orders(), "", "", 50, 0).unwrap();
    let redis = page_sql(Dialect::Redis, &orders(), "", "", 50, 0).unwrap();
    for sql in [&mongodb, &elastic, &redis] {
        assert!(!sql.is_empty());
        assert!(!sql.starts_with("SELECT"), "{sql}");
    }
    // A Kafka tab has one page, so a later page reads nothing.
    let first = page_sql(Dialect::Kafka, &orders(), "", "", 50, 0).unwrap();
    let later = page_sql(Dialect::Kafka, &orders(), "", "", 50, 50).unwrap();
    assert_ne!(first, later);
}

#[test]
fn prometheus_and_loki_have_no_table_tab() {
    assert_eq!(
        page_sql(Dialect::Prometheus, &orders(), "", "", 50, 0),
        Err(text::PROMETHEUS_NO_TABLE_TAB.to_owned())
    );
    assert_eq!(
        page_sql(Dialect::Loki, &orders(), "", "", 50, 0),
        Err(text::LOKI_NO_TABLE_TAB.to_owned())
    );
    assert_eq!(count_sql(Dialect::Prometheus, &orders(), ""), None);
}

#[test]
fn a_structure_page_follows_the_language() {
    let read = Some("SELECT name FROM columns".to_owned());
    assert_eq!(
        structure_page_sql(Dialect::Postgres, Scope::Relation, read.clone(), 50, 50),
        Ok("SELECT name FROM columns\nLIMIT 51 OFFSET 50".to_owned())
    );
    let cql =
        structure_page_sql(Dialect::Cassandra, Scope::Relation, read.clone(), 50, 50).unwrap();
    assert!(!cql.contains("OFFSET"), "{cql}");
    assert_eq!(
        structure_page_sql(Dialect::Elasticsearch, Scope::Relation, read.clone(), 50, 0),
        Ok("SELECT name FROM columns".to_owned())
    );
    assert_eq!(
        structure_page_sql(Dialect::Elasticsearch, Scope::Relation, read, 50, 50),
        Err(text::ELASTIC_STRUCTURE_ONE_PAGE.to_owned())
    );
    assert_eq!(
        structure_page_sql(Dialect::Postgres, Scope::Relation, None, 50, 0),
        Err(text::STRUCTURE_REFUSED.to_owned())
    );
}

#[test]
fn the_statements_page_keeps_the_bound_of_the_query() {
    let read = Some("SELECT 1\nLIMIT 200".to_owned());
    assert_eq!(
        structure_page_sql(Dialect::Postgres, Scope::Statements, read.clone(), 50, 0),
        Ok("SELECT 1\nLIMIT 200".to_owned())
    );
    assert_eq!(
        structure_page_sql(Dialect::MySql, Scope::Statements, read, 50, 50),
        Ok("SELECT 1\nLIMIT 200".to_owned())
    );
    assert_eq!(structure_page_rows(Scope::Statements), Some(200));
    assert_eq!(structure_page_rows(Scope::Relation), None);
}

#[test]
fn a_click_on_a_header_orders_up_then_down_then_not() {
    let up = clicked_order("", "id", Dialect::Postgres);
    assert_eq!(up, "id ASC");
    let down = clicked_order(&up, "id", Dialect::Postgres);
    assert_eq!(down, "id DESC");
    assert_eq!(clicked_order(" ID   desc ", "id", Dialect::Postgres), "");
}

#[test]
fn only_mongodb_and_elasticsearch_refuse_a_click_on_a_header() {
    assert_eq!(
        sort_click_refusal(Dialect::Mongodb),
        Some(text::MONGODB_NO_SORT_CLICK)
    );
    assert_eq!(
        sort_click_refusal(Dialect::Elasticsearch),
        Some(text::ELASTIC_NO_SORT_CLICK)
    );
    for dialect in [
        Dialect::Postgres,
        Dialect::Cassandra,
        Dialect::Redis,
        Dialect::Kafka,
    ] {
        assert_eq!(sort_click_refusal(dialect), None);
    }
}

#[test]
fn a_value_condition_uses_is_null_for_null() {
    let dialect = Dialect::Postgres;
    assert_eq!(
        value_condition("id", Value::Null, dialect, false),
        "\"id\" IS NULL"
    );
    assert_eq!(
        value_condition("id", Value::Null, dialect, true),
        "\"id\" IS NOT NULL"
    );
}

#[test]
fn a_condition_joins_the_filter_and_a_line_comment_refuses_it() {
    let dialect = Dialect::Postgres;
    assert_eq!(
        and_filter("", "id IS NULL", dialect),
        Ok("id IS NULL".to_owned())
    );
    assert_eq!(
        and_filter("a = 1", "id IS NULL", dialect),
        Ok("(a = 1) AND id IS NULL".to_owned())
    );
    assert_eq!(
        and_filter("a = 1 -- note", "id IS NULL", dialect),
        Err(text::VALUE_FILTER_CURRENT)
    );
    assert_eq!(
        and_filter("a = 1", "id = 'x\ny'", dialect),
        Err(text::VALUE_FILTER_LINES)
    );
}

#[test]
fn a_database_order_wraps_one_query_that_reads() {
    let sql = sorted_sql("SELECT a FROM t -- note", "a", true, Dialect::Postgres).unwrap();
    assert_eq!(
        sql,
        "SELECT * FROM (\nSELECT a FROM t -- note\n) sqln_sort\nORDER BY a DESC"
    );
    assert_eq!(
        sorted_sql("DELETE FROM t", "a", false, Dialect::Postgres),
        None
    );
    assert_eq!(
        sorted_sql("SELECT 1; SELECT 2", "a", false, Dialect::Postgres),
        None
    );
    assert_eq!(
        sorted_sql("db.t.find()", "a", false, Dialect::Mongodb),
        None
    );
}
