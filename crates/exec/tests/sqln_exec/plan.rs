//! The hint of an index in the plan: the columns that a full scan filters.

use sqln_core::grid::{ResultTable, Row, Value};
use sqln_core::text;
use sqln_exec::plan::plan_view;
use sqln_sql::sql::Dialect;

/// A plan of one column, as `EXPLAIN` gives it.
fn raw(cell: &str) -> ResultTable {
    let mut table = ResultTable::new(vec!["QUERY PLAN".to_owned()]);
    let row: Row = vec![Value::Text(cell)].into_iter().collect();
    table.append(vec![row], cell.len());
    table
}

/// Returns the hints of each node of a plan.
fn hints(dialect: Dialect, text: &str) -> Vec<String> {
    let view = plan_view(dialect, &raw(text)).expect("a plan");
    let column = view
        .columns
        .iter()
        .position(|item| item == text::PLAN_HINT)
        .expect("a Hint column");
    view.rows
        .iter()
        .map(|row| row.get(column).expect("a cell").full_text())
        .collect()
}

#[test]
fn a_cast_column_of_postgres_still_names_the_filter_column() {
    // PostgreSQL casts a text column in the filter: `((status)::text = 'new'::text)`.
    // The cast sits between the column and the operator.
    let postgres = r#"[{"Plan": {
        "Node Type": "Seq Scan", "Relation Name": "orders", "Total Cost": 4000.0,
        "Plan Rows": 50000,
        "Filter": "((status)::text = 'new'::text) AND ((o.created_at)::timestamp >= '2026-01-01'::timestamp) AND (sum(total) > 100) AND (kind)::text = 'a'::text"
    }}]"#;
    assert_eq!(
        hints(Dialect::Postgres, postgres),
        ["hot, seq scan, index? (status, created_at, kind)"]
    );
}

#[test]
fn a_cast_at_the_end_of_the_filter_does_not_stop_the_plan() {
    // Regression: `(active)::boolean` ends the filter, so no token follows the cast.
    let postgres = r#"[{"Plan": {
        "Node Type": "Seq Scan", "Relation Name": "users", "Total Cost": 4000.0,
        "Plan Rows": 50000,
        "Filter": "(active)::boolean"
    }}]"#;
    let hints = hints(Dialect::Postgres, postgres);
    assert_eq!(hints.len(), 1);
    assert!(!hints[0].contains("active"), "{hints:?}");
}
