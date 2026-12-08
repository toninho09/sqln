//! The database of each console, disconnect, and removal.

use super::*;

#[test]
fn each_console_uses_the_database_of_its_connection() {
    let first = database(
        "connection-a",
        "CREATE TABLE only_a(x); INSERT INTO only_a VALUES (1);",
    );
    let second = database(
        "connection-b",
        "CREATE TABLE only_b(x); INSERT INTO only_b VALUES (2);",
    );
    let mut f = Fixture::open(vec![first, second], KeyboardMode::Conventional);
    f.assert_sees("connection-a");
    f.assert_sees("connection-b");
    f.run("SELECT x + 100 AS shown FROM only_b;");
    f.prefix('j');
    f.prefix('k');
    assert!(
        f.sees("no such table") || f.sees("Messages"),
        "{}",
        f.screen()
    );

    f.navigator();
    f.code(KeyCode::Down);
    f.code(KeyCode::Enter);
    assert_eq!(f.app.consoles().len(), 2);
    assert!(!f.app.navigator_focused());
    f.run("SELECT x + 100 AS shown FROM only_b;");
    f.assert_sees("102");
    f.assert_sees("connection-b");

    f.navigator();
    f.code(KeyCode::Enter);
    assert_eq!(f.app.consoles().len(), 2, "Enter selects the open console");
}

#[test]
fn the_tree_keeps_the_order_of_the_command_line() {
    let paths = ["order-a", "order-b", "order-c"].map(|name| database(name, ""));
    let f = Fixture::open(paths.to_vec(), KeyboardMode::Conventional);
    let names: Vec<&str> = f
        .app
        .connections()
        .iter()
        .map(|item| item.name.as_str())
        .collect();
    assert_eq!(names, ["order-a.db", "order-b.db", "order-c.db"]);
}

#[test]
fn the_catalog_of_a_console_comes_from_its_connection() {
    let first = database("complete-a", "CREATE TABLE alpha_table(x);");
    let second = database("complete-b", "CREATE TABLE beta_table(x);");
    let mut f = Fixture::open(vec![first, second], KeyboardMode::Conventional);
    f.navigator();
    f.code(KeyCode::Down);
    f.code(KeyCode::Char('n'));
    f.type_text("SELECT * FROM bet");
    f.pump_sees("beta_table");
    f.code(KeyCode::Esc);
    f.prefix('p');
    f.type_text("SELECT * FROM alp");
    f.pump_sees("alpha_table");
    f.assert_not_sees("beta_table");
}

#[test]
fn disconnect_refuses_a_console_with_a_transaction() {
    let mut f = Fixture::new("disconnect-tx", "CREATE TABLE t(a);");
    f.run("BEGIN; INSERT INTO t VALUES (1);");
    f.navigator();
    f.code(KeyCode::Char('D'));
    f.assert_sees("console-1 has an execution or a transaction");
    assert_eq!(f.app.console().transaction, TransactionState::Open);
}

#[test]
fn removal_asks_first_and_the_consoles_stay_without_a_connection() {
    let mut f = Fixture::new("remove", "");
    f.write("SELECT 1;");
    f.run("SELECT 1;");
    f.navigator();
    f.code(KeyCode::Delete);
    f.assert_sees("Remove the definition of remove.db?");
    f.code(KeyCode::Enter);
    assert_eq!(f.app.connections().len(), 1, "the first option cancels");

    f.code(KeyCode::Delete);
    f.code(KeyCode::Tab);
    f.code(KeyCode::Enter);
    assert!(f.app.connections().is_empty());
    assert_eq!(f.app.console().editor.text(), "SELECT 1;", "the text stays");
    assert!(f.paths[0].exists(), "the removal keeps the database file");
    f.assert_sees("No connections");

    f.prefix('l');
    f.code(KeyCode::F(5));
    f.assert_sees("No database.");
}

#[test]
fn removal_uses_x_in_vim_mode() {
    let path = database("remove-vim", "");
    let mut f = Fixture::open(vec![path], KeyboardMode::Vim);
    f.navigator();
    f.code(KeyCode::Delete);
    f.assert_not_sees("Remove the definition");
    f.code(KeyCode::Char('x'));
    f.assert_sees("Remove the definition");
}

#[test]
fn removal_refuses_a_connection_with_open_work() {
    let mut f = Fixture::new("remove-tx", "CREATE TABLE t(a);");
    f.run("BEGIN; INSERT INTO t VALUES (1);");
    f.navigator();
    f.code(KeyCode::Delete);
    f.assert_not_sees("Remove the definition");
    f.assert_sees("console-1 has an execution or a transaction");
}
