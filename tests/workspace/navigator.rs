//! The navigator and the catalog.

use super::*;

#[test]
fn the_navigator_opens_each_level_of_the_catalog() {
    let setup = "CREATE TABLE users(id, name); CREATE VIEW names AS SELECT name FROM users;";
    let mut f = Fixture::new("tree", setup);
    f.assert_sees("tree.db");
    f.assert_sees("Pool 0/5");
    f.navigator();
    f.code(KeyCode::Right);
    f.pump_tree("main");
    f.code(KeyCode::Down);
    f.code(KeyCode::Down);
    f.code(KeyCode::Right);
    f.assert_sees("▸ users");
    f.assert_sees("▸ names (view)");
    f.code(KeyCode::Down);
    f.code(KeyCode::Down);
    f.assert_sees("users");
    f.code(KeyCode::Right);
    f.pump_tree("id");
    f.assert_sees("name");

    // Left closes an open row, and then it moves to the parent.
    f.code(KeyCode::Left);
    f.assert_sees("▸ users");
    f.code(KeyCode::Left);
    f.code(KeyCode::Left);
    f.assert_not_tree("users");
}

#[test]
fn vim_keys_move_in_the_navigator_and_stay_text_in_the_editor() {
    let path = database("tree-vim", "CREATE TABLE t(a);");
    let mut f = Fixture::open(vec![path], KeyboardMode::Vim);
    f.navigator();
    f.code(KeyCode::Char('l'));
    f.pump_tree("main");
    f.code(KeyCode::Char('j'));
    f.code(KeyCode::Char('j'));
    f.code(KeyCode::Char('l'));
    f.pump_sees("▸ t");
    f.code(KeyCode::Char('k'));
    f.code(KeyCode::Char('h'));
    f.code(KeyCode::Char('h'));
    f.assert_not_tree("main");

    f.prefix('l');
    f.code(KeyCode::Char('i'));
    f.type_text("jk");
    assert_eq!(f.app.console().editor.text(), "jk");
}

#[test]
fn a_click_in_the_navigator_selects_and_its_mark_opens() {
    let mut f = Fixture::new("tree-click", "CREATE TABLE t(a);");
    let (column, row) = f.locate("▸ tree-click");
    f.click(column + 4, row);
    assert!(f.app.navigator_focused());
    f.assert_not_tree("main");
    f.click(column, row);
    f.pump_tree("main");
    f.click(column, row);
    f.assert_not_tree("main");
}

#[test]
fn the_wheel_moves_the_navigator() {
    let setup: String = (0..60)
        .map(|index| format!("CREATE TABLE t{index}(a);"))
        .collect();
    let mut f = Fixture::new("tree-wheel", &setup);
    f.navigator();
    f.code(KeyCode::Right);
    f.pump_tree("main");
    f.code(KeyCode::Down);
    f.code(KeyCode::Down);
    f.code(KeyCode::Right);
    f.pump_sees("▸ t0");
    for _ in 0..30 {
        f.buffer();
        f.app.on_event(mouse(MouseEventKind::ScrollDown, 2, 3));
    }
    f.assert_not_sees("▸ t0 ");
    let selected = sqln::navigator::Row::name;
    let row = f.app.navigator().current(f.app.connections()).unwrap();
    assert_ne!(selected(&row, f.app.connections()), "t0");
}

#[test]
fn a_catalog_read_keeps_the_cursor_and_the_open_columns() {
    let mut f = Fixture::new(
        "tree-reload",
        "CREATE TABLE a_first(x); CREATE TABLE b_second(y);",
    );
    f.navigator();
    f.code(KeyCode::Right);
    f.pump_tree("main");
    f.code(KeyCode::Down);
    f.code(KeyCode::Down);
    f.code(KeyCode::Right);
    f.code(KeyCode::Down);
    f.code(KeyCode::Down);
    f.code(KeyCode::Right);
    f.pump_sees("  y");

    f.prefix('l');
    f.run("DROP TABLE a_first;");
    f.pump_until(|f| !f.sees("▸ a_first"));
    f.pump_sees("  y");
    f.navigator();
    let row = f.app.navigator().current(f.app.connections()).unwrap();
    assert_eq!(row.name(f.app.connections()), "b_second");
}

#[test]
fn a_removed_item_moves_the_cursor_to_its_parent() {
    let mut f = Fixture::new("tree-removed", "CREATE TABLE a(x); CREATE TABLE gone(y);");
    f.navigator();
    f.code(KeyCode::Right);
    f.pump_tree("main");
    f.code(KeyCode::Down);
    f.code(KeyCode::Down);
    f.code(KeyCode::Right);
    f.code(KeyCode::Down);
    f.code(KeyCode::Down);
    f.prefix('l');
    f.run("DROP TABLE gone;");
    f.pump_until(|f| !f.sees("▸ gone"));
    let row = f.app.navigator().current(f.app.connections()).unwrap();
    assert_eq!(row.name(f.app.connections()), "main");
}

#[test]
fn r_reads_the_catalog_again() {
    let mut f = Fixture::new("tree-refresh", "CREATE TABLE before_change(a);");
    f.navigator();
    f.code(KeyCode::Right);
    f.pump_tree("main");
    f.code(KeyCode::Down);
    f.code(KeyCode::Down);
    f.code(KeyCode::Right);
    f.pump_sees("before_change");
    rusqlite::Connection::open(&f.paths[0])
        .unwrap()
        .execute_batch("CREATE TABLE outside_change(a);")
        .unwrap();
    f.code(KeyCode::Char('r'));
    f.pump_sees("outside_change");
}

#[test]
fn a_catalog_failure_shows_in_the_tree_and_a_refresh_can_repair_it() {
    let path = temp_db!("bad");
    let mut f = Fixture::open(
        vec![database("first-file", ""), path.clone()],
        KeyboardMode::Conventional,
    );
    f.navigator();
    f.code(KeyCode::Down);
    f.code(KeyCode::Right);
    f.pump_sees("(failed)");
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch("CREATE TABLE fixed(a);")
        .unwrap();
    f.code(KeyCode::Char('r'));
    f.pump_until(|f| !f.sees("(failed)"));
}
