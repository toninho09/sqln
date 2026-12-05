//! Query plans.

use super::*;

/// Creates the tables of one test. The tests run together on one server, so each test
/// uses its own names.
fn create_plan_tables(h: &mut Harness, name: &str) {
    h.run_ok(&[
        &format!("DROP TABLE IF EXISTS p_child_{name}"),
        &format!("DROP TABLE IF EXISTS p_parent_{name}"),
        &format!("CREATE TABLE p_parent_{name} (id int PRIMARY KEY, label varchar(20))"),
        &format!("CREATE TABLE p_child_{name} (id int PRIMARY KEY, parent_id int)"),
        &format!("INSERT INTO p_parent_{name} VALUES (1, 'a'), (2, 'b')"),
        &format!("INSERT INTO p_child_{name} VALUES (1, 1), (2, 1), (3, 2)"),
    ]);
}

fn plan_statement(name: &str) -> String {
    format!(
        "SELECT p.label, count(*) FROM p_parent_{name} p \
         JOIN p_child_{name} c ON c.parent_id = p.id GROUP BY p.label ORDER BY 2 LIMIT 1"
    )
}

fn plan_of(dialect: Dialect, run: Run) -> PlanView {
    let mut table = ResultTable::new(run.columns[0].clone());
    table.append(run.rows, run.bytes);
    plan_view(dialect, &table).unwrap_or_else(|| panic!("{table:?}"))
}

fn plan_cells(view: &PlanView, title: &str) -> Vec<String> {
    let column = view.columns.iter().position(|item| item == title).unwrap();
    view.rows
        .iter()
        .map(|row| row.get(column).unwrap().full_text())
        .collect()
}

#[test]
fn each_server_gives_a_plan_that_reads_as_a_tree() {
    for server in servers() {
        let dialect = server.dialect();
        let mut h = Harness::open(&server, Settings::default());
        create_plan_tables(&mut h, "tree");
        let statement = plan_statement("tree");
        let estimate = Explain::new(dialect, false).unwrap();
        let view = plan_of(dialect, h.run_ok(&[&estimate.wrap(&statement)]));
        let nodes = plan_cells(&view, text::PLAN_NODE);
        assert!(nodes.len() > 2, "{nodes:?}");
        assert!(nodes[0].starts_with("Limit"), "{nodes:?}");
        assert!(nodes[1].starts_with("└─ "), "{nodes:?}");
        assert!(view.columns.iter().any(|item| item == text::PLAN_COST));
        assert!(!view.columns.iter().any(|item| item == text::PLAN_TIME));
        assert!(view.summary.contains("most:"), "{}", view.summary);

        let real = Explain::new(dialect, true).unwrap();
        let view = plan_of(dialect, h.run_ok(&[&real.wrap(&statement)]));
        assert!(view.columns.iter().any(|item| item == text::PLAN_TIME));
        assert!(view.columns.iter().any(|item| item == text::PLAN_LOOPS));
        assert!(view.summary.contains(" ms "), "{}", view.summary);
        let actual = plan_cells(&view, text::PLAN_ACTUAL_ROWS);
        assert_eq!(actual[0], "1", "the limit reads one row");
    }
}

#[test]
fn an_error_in_a_plan_points_after_the_prefix() {
    for server in servers() {
        let connector = connector(&server);
        let runtime = runtime();
        runtime.block_on(async {
            let mut session = connector.connect().await.unwrap();
            let explain = Explain::new(server.dialect(), false).unwrap();
            let sql = explain.wrap("SELECT 1 FROM");
            let error = session.run(&sql, sink()).await.unwrap_err();
            assert_eq!(
                error.offset,
                Some(explain.prefix_len() + 13),
                "{:?}",
                server.kind
            );
        });
    }
}

#[test]
fn a_plan_without_a_real_run_changes_nothing() {
    for server in servers() {
        let dialect = server.dialect();
        let mut h = Harness::open(&server, Settings::default());
        create_plan_tables(&mut h, "estimate");
        let explain = Explain::new(dialect, false).unwrap();
        h.run_ok(&[&explain.wrap("UPDATE p_child_estimate SET parent_id = 9")]);
        assert_eq!(h.count("p_child_estimate WHERE parent_id = 9"), "0");
    }
}

#[test]
fn a_real_plan_of_postgres_keeps_its_change() {
    let Some(server) = only(Kind::Postgres) else {
        return;
    };
    let mut h = Harness::open(&server, Settings::default());
    create_plan_tables(&mut h, "real");
    let explain = Explain::new(Dialect::Postgres, true).unwrap();
    h.run_ok(&[&explain.wrap("UPDATE p_child_real SET parent_id = 9")]);
    assert_eq!(h.count("p_child_real WHERE parent_id = 9"), "3");
}

#[test]
fn the_answer_of_mysql_for_a_write_is_a_plan_with_one_node() {
    let Some(server) = only(Kind::MySql) else {
        return;
    };
    let mut h = Harness::open(&server, Settings::default());
    create_plan_tables(&mut h, "write");
    let explain = Explain::new(Dialect::MySql, false).unwrap();
    let run = h.run_ok(&[&explain.wrap("UPDATE p_child_write SET parent_id = 9")]);
    let view = plan_of(Dialect::MySql, run);
    assert_eq!(view.rows.len(), 1);
}

#[test]
fn the_keys_of_a_console_show_the_plan_of_each_server() {
    for server in servers() {
        let mut h = Harness::open(&server, Settings::default());
        create_plan_tables(&mut h, "keys");
        let mut s = Screen::with_definition(&server);
        s.prefix('h');
        s.code(KeyCode::Enter);
        s.wait_until(|s| !s.app.console().is_busy() && s.app.console().connection.is_some());
        s.app.on_event(Event::Paste(plan_statement("keys")));
        s.press(ctrl('w'));
        s.press(KeyEvent::new(KeyCode::Char('E'), KeyModifiers::SHIFT));
        s.wait_until(|s| {
            let console = s.app.console();
            !console.is_busy() && console.results.first().is_some_and(|result| result.plan)
        });
        let screen = s.screen();
        assert!(screen.contains("Plan"), "{screen}");
        assert!(screen.contains("Share"), "{screen}");

        s.press(ctrl('w'));
        s.press(KeyEvent::new(KeyCode::Char('A'), KeyModifiers::SHIFT));
        s.wait_until(|s| {
            let console = s.app.console();
            let columns = console.results.first().map(|item| &item.table.columns);
            columns.is_some_and(|columns| columns.iter().any(|name| name == text::PLAN_TIME))
        });
        s.app.shutdown();
    }
}
