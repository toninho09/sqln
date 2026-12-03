//! The keys `+` and `-`: a filter from the value of the cell at the cursor.

use super::*;
use sqln::table::{and_filter, value_condition};
use sqln::text;

#[test]
fn a_condition_quotes_the_name_and_the_value() {
    let condition = |value, exclude| value_condition("na\"me", value, Dialect::Sqlite, exclude);
    assert_eq!(
        condition(Value::Text("it's"), false),
        "\"na\"\"me\" = 'it''s'"
    );
    assert_eq!(condition(Value::Number("7"), true), "\"na\"\"me\" <> 7");
    assert_eq!(condition(Value::Null, false), "\"na\"\"me\" IS NULL");
    assert_eq!(condition(Value::Null, true), "\"na\"\"me\" IS NOT NULL");
}

#[test]
fn a_condition_joins_the_filter_of_the_field() {
    let join = |current| and_filter(current, "b = 2", Dialect::Postgres);
    assert_eq!(join("  "), Ok("b = 2".to_owned()));
    assert_eq!(join("a = 1 OR c"), Ok("(a = 1 OR c) AND b = 2".to_owned()));
    assert_eq!(
        join("a = '--' /* x */"),
        Ok("(a = '--' /* x */) AND b = 2".to_owned())
    );
    for current in ["a = 1 -- x", "a = 'x", "a = 1; DROP TABLE t", "a /* x"] {
        assert_eq!(join(current), Err(text::VALUE_FILTER_CURRENT), "{current}");
    }
    assert_eq!(
        and_filter("", "a = 'x\ny'", Dialect::Postgres),
        Err(text::VALUE_FILTER_LINES)
    );
}

#[test]
fn plus_and_minus_add_the_value_and_read_the_table_again() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.code(KeyCode::Char('+'));
    f.loaded();
    assert_eq!(
        recorder.statements()[1],
        "SELECT * FROM \"public\".\"users\"\nWHERE \"id\" = 0\nLIMIT 101 OFFSET 0"
    );
    if f.app.table().unwrap().result.view.col == 0 {
        f.code(KeyCode::Right);
    }
    f.code(KeyCode::Char('-'));
    f.loaded();
    assert_eq!(
        recorder.statements()[2],
        "SELECT * FROM \"public\".\"users\"\nWHERE (\"id\" = 0) AND \"name\" <> E'name0'\n\
         LIMIT 101 OFFSET 0"
    );
    let screen = f.screen_at(80, 24);
    assert!(screen.contains("WHERE    [(\"id\" = 0) AND"), "{screen}");
}

#[test]
fn a_filter_with_a_line_comment_stays_as_it_is() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.type_filter("id > 0 -- note");
    f.grid();
    f.code(KeyCode::Char('+'));
    assert_eq!(recorder.count(), 1, "no query");
    assert_eq!(f.app.table().unwrap().filter.text(), "id > 0 -- note");
    f.assert_sees("Fix the WHERE field first.");
}

#[test]
fn a_console_result_explains_that_it_has_no_where_field() {
    let mut f = Fixture::sqlite("value-filter-console", "", Settings::default());
    f.type_text("SELECT 1 AS a");
    f.code(KeyCode::F(5));
    f.pump_until(|f| {
        f.app
            .console()
            .results
            .first()
            .is_some_and(|result| !result.table.rows.is_empty())
    });
    f.prefix('j');
    f.code(KeyCode::Char('+'));
    f.assert_sees("A value filter acts on the rows of a table tab");
}
