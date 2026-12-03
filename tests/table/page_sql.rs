//! The query of a page.

use super::*;

#[test]
fn a_page_asks_one_row_more_without_a_count() {
    let sql = page_sql(Dialect::Postgres, &relation(), "", "", 100, 0).unwrap();
    assert_eq!(
        sql,
        "SELECT * FROM \"public\".\"users\"\nLIMIT 101 OFFSET 0"
    );
    let sql = page_sql(Dialect::Postgres, &relation(), "", "", 100, 200).unwrap();
    assert!(sql.ends_with("\nLIMIT 101 OFFSET 200"));
    assert!(!sql.to_uppercase().contains("COUNT"));
}

#[test]
fn the_clauses_start_their_own_lines() {
    let sql = page_sql(
        Dialect::Postgres,
        &relation(),
        "active = true",
        "created_at DESC, id ASC",
        10,
        0,
    )
    .unwrap();
    assert_eq!(
        sql,
        "SELECT * FROM \"public\".\"users\"\nWHERE active = true\nORDER BY created_at DESC, id ASC\nLIMIT 11 OFFSET 0"
    );
}

#[test]
fn a_line_comment_in_the_filter_cannot_remove_the_limit() {
    let sql = page_sql(Dialect::Postgres, &relation(), "a = 1 -- note", "", 10, 0).unwrap();
    assert!(sql.ends_with("\nLIMIT 11 OFFSET 0"), "{sql}");
    let sql = page_sql(
        Dialect::MySql,
        &relation(),
        "a = 1 # note",
        "a -- note",
        10,
        0,
    )
    .unwrap();
    assert!(sql.ends_with("\nLIMIT 11 OFFSET 0"), "{sql}");
}

#[test]
fn each_dialect_quotes_the_names_of_the_table() {
    let odd = RelationRef {
        schema: "my\"schema".to_owned(),
        relation: "Order Items".to_owned(),
    };
    let postgres = page_sql(Dialect::Postgres, &odd, "", "", 1, 0).unwrap();
    assert!(
        postgres.starts_with("SELECT * FROM \"my\"\"schema\".\"Order Items\"\n"),
        "{postgres}"
    );
    let sqlite = page_sql(Dialect::Sqlite, &odd, "", "", 1, 0).unwrap();
    assert!(
        sqlite.starts_with("SELECT * FROM \"my\"\"schema\".\"Order Items\"\n"),
        "{sqlite}"
    );
    let mysql_name = RelationRef {
        schema: "shop".to_owned(),
        relation: "or`ders".to_owned(),
    };
    let mysql = page_sql(Dialect::MySql, &mysql_name, "", "", 1, 0).unwrap();
    assert!(
        mysql.starts_with("SELECT * FROM `shop`.`or``ders`\n"),
        "{mysql}"
    );
}

#[test]
fn a_text_that_is_not_one_statement_is_refused() {
    for filter in [
        "1 = 1; DROP TABLE users",
        "1 = 1;",
        "name = 'open",
        "name = \"open",
        "a = 1 /* open",
    ] {
        let result = page_sql(Dialect::Postgres, &relation(), filter, "", 10, 0);
        assert!(result.is_err(), "{filter:?} must be refused");
        let result = page_sql(Dialect::MySql, &relation(), "", filter, 10, 0);
        assert!(result.is_err(), "{filter:?} must be refused in the order");
    }
    // A backtick opens a name in MySQL and in SQLite, and it is a plain mark in PostgreSQL.
    for dialect in [Dialect::MySql, Dialect::Sqlite] {
        assert!(page_sql(dialect, &relation(), "a = `open", "", 10, 0).is_err());
    }
    assert!(page_sql(Dialect::Postgres, &relation(), "a = `open", "", 10, 0).is_ok());
}

#[test]
fn a_semicolon_inside_a_string_or_a_comment_is_not_a_second_statement() {
    assert!(page_sql(Dialect::Postgres, &relation(), "name = 'a;b'", "", 10, 0).is_ok());
    assert!(page_sql(Dialect::Postgres, &relation(), "a = 1 -- x; y", "", 10, 0).is_ok());
    assert!(
        page_sql(
            Dialect::Postgres,
            &relation(),
            "a = 1 /* x; y */",
            "",
            10,
            0
        )
        .is_ok()
    );
    assert!(page_sql(Dialect::Postgres, &relation(), "a = $$x;y$$", "", 10, 0).is_ok());
}

#[test]
fn a_click_on_a_header_goes_up_then_down_then_off() {
    let dialect = Dialect::Postgres;
    assert_eq!(clicked_order("", "name", dialect), "name ASC");
    assert_eq!(clicked_order("name ASC", "name", dialect), "name DESC");
    assert_eq!(clicked_order("NAME  desc", "name", dialect), "");
    // Another order, such as two columns, starts again from ascending.
    assert_eq!(
        clicked_order("created_at DESC, id ASC", "name", dialect),
        "name ASC"
    );
    assert_eq!(clicked_order("id ASC", "name", dialect), "name ASC");
    // A name that needs quotes keeps them in the field.
    assert_eq!(
        clicked_order("", "Order Items", dialect),
        "\"Order Items\" ASC"
    );
    assert_eq!(
        clicked_order("", "Order Items", Dialect::MySql),
        "`Order Items` ASC"
    );
}
