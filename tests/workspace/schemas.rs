//! The schema choice.

use super::*;

#[test]
fn the_schema_choice_applies_to_each_new_session() {
    let (mut f, sessions) = kept_sessions(KeyboardMode::Conventional);
    f.assert_sees("Schema: [-]");
    f.prefix('d');
    f.pump_sees("sales");
    f.assert_sees("(default of the connection)");
    f.code(KeyCode::Down);
    f.code(KeyCode::Down);
    f.code(KeyCode::Enter);
    f.assert_sees("Schema: [sales]");
    assert_eq!(f.app.console().schema.as_deref(), Some("sales"));

    f.run("SELECT 1;");
    f.navigator();
    f.code(KeyCode::Char('D'));
    f.pump_sees("Disconnected.");
    f.prefix('l');
    f.run("SELECT 2;");
    let contexts = sessions.contexts.lock().unwrap().clone();
    assert!(contexts.len() >= 2, "each reservation applies the context");
    assert!(
        contexts
            .iter()
            .all(|context| context.schema.as_deref() == Some("sales"))
    );
    assert_eq!(
        f.app.console().editor.text(),
        "SELECT 2;",
        "the choice does not change the text"
    );

    f.prefix('d');
    f.code(KeyCode::Up);
    f.code(KeyCode::Up);
    f.code(KeyCode::Enter);
    assert_eq!(f.app.console().schema, None);
    f.assert_sees("Schema: [public]");
}

#[test]
fn the_bar_shows_the_default_schema_after_the_catalog_read() {
    let (mut f, _) = kept_sessions(KeyboardMode::Conventional);
    f.assert_sees("Schema: [-]");
    f.prefix('h');
    f.code(KeyCode::Right);
    f.pump_sees("Schema: [public]");
    assert_eq!(
        f.app.console().schema,
        None,
        "the default is not a choice of the console"
    );
}

#[test]
fn a_paste_in_the_navigator_changes_no_text() {
    let mut f = Fixture::new("paste-tree", "");
    f.navigator();
    f.write("SELECT 1;");
    assert_eq!(f.app.console().editor.text(), "");
    assert!(f.app.navigator_focused());
}

#[test]
fn only_the_prefix_shows_the_prefix_hint() {
    let path = database("hint", "");
    let mut f = Fixture::open(vec![path], KeyboardMode::Vim);
    f.run("SELECT 1 AS a;");
    f.prefix('j');
    f.code(KeyCode::Char('g'));
    f.assert_not_sees("Ctrl+W …");
    f.code(KeyCode::Esc);
    f.press(ctrl('w'));
    f.assert_sees("Ctrl+W …");
}

#[test]
fn each_console_has_its_own_schema_choice() {
    let (mut f, _) = kept_sessions(KeyboardMode::Conventional);
    f.prefix('d');
    f.pump_sees("sales");
    f.code(KeyCode::Down);
    f.code(KeyCode::Enter);
    f.navigator();
    f.code(KeyCode::Char('n'));
    assert_eq!(f.app.console().schema, None);
    f.prefix('p');
    assert_eq!(f.app.console().schema.as_deref(), Some("public"));
}

#[test]
fn the_schema_choice_gives_priority_to_its_relations_in_the_list() {
    let (mut f, _) = kept_sessions(KeyboardMode::Conventional);
    f.prefix('d');
    f.pump_sees("sales");
    f.code(KeyCode::Down);
    f.code(KeyCode::Down);
    f.code(KeyCode::Enter);
    f.type_text("SELECT * FROM inv");
    f.pump_sees("invoices");
    let screen = f.screen();
    assert!(
        !screen.contains("sales.invoices"),
        "the selected schema needs no qualifier:\n{screen}"
    );
}

#[test]
fn the_schema_choice_waits_for_the_end_of_a_transaction() {
    let (mut f, _) = kept_sessions(KeyboardMode::Conventional);
    f.run("BEGIN;");
    f.pump_sees("Transaction open");
    f.prefix('d');
    f.assert_sees("End the execution and the transaction");
    f.assert_not_sees("default of the connection");
}

#[test]
fn escape_keeps_the_schema_and_vim_keys_move_in_the_list() {
    let (mut f, _) = kept_sessions(KeyboardMode::Vim);
    f.prefix('d');
    f.pump_sees("sales");
    f.code(KeyCode::Char('j'));
    f.code(KeyCode::Esc);
    assert_eq!(f.app.console().schema, None);
    f.prefix('d');
    f.code(KeyCode::Char('j'));
    f.code(KeyCode::Char('j'));
    f.code(KeyCode::Char('k'));
    f.code(KeyCode::Enter);
    assert_eq!(f.app.console().schema.as_deref(), Some("public"));
}

#[test]
fn a_click_on_the_schema_control_opens_the_list() {
    let (mut f, _) = kept_sessions(KeyboardMode::Conventional);
    f.click_text("Schema:");
    f.pump_sees("sales");
}

#[test]
fn a_click_chooses_an_item_of_the_list() {
    let (mut f, _) = kept_sessions(KeyboardMode::Conventional);
    f.prefix('d');
    f.pump_sees("sales");
    f.click_text("sales");
    assert_eq!(f.app.console().schema.as_deref(), Some("sales"));
}

#[test]
fn a_click_answers_a_dialog_and_misses_do_nothing() {
    let mut f = Fixture::new("dialog-click", "");
    f.navigator();
    f.code(KeyCode::Delete);
    f.click(1, 1);
    f.assert_sees("Remove the definition");
    f.click_text("[Cancel]");
    assert_eq!(f.app.connections().len(), 1);
    f.code(KeyCode::Delete);
    f.click_text("[Remove]");
    assert!(f.app.connections().is_empty());
}
