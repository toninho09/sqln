//! Messages of the status line.

use super::*;

#[test]
fn the_scroll_of_messages_reaches_the_rows_past_the_first_screen() {
    let mut f = Fixture::new("messages-scroll");
    let script = (1..=100)
        .map(|index| format!("CREATE TEMP TABLE IF NOT EXISTS t{index}(a);\n"))
        .collect::<String>();
    f.run_script(&script);
    let console = f.app.console_mut();
    console.active = console.results.len();
    console.messages_scroll = 90;
    let screen = f.screen();
    let messages = screen.split("Messages").nth(1).unwrap();
    assert!(messages.contains("t16(a)"), "{screen}");
    assert!(!messages.contains("t100(a)"), "{screen}");
    f.app.console_mut().messages_scroll = usize::MAX;
    let screen = f.screen();
    let messages = screen.split("Messages").nth(1).unwrap();
    assert!(messages.contains("t100(a)"), "{screen}");
    assert!(!messages.contains("t16(a)"), "{screen}");
}

#[test]
fn messages_keep_the_commands_and_row_counts_of_previous_runs() {
    let mut f = Fixture::new("command-history");
    f.run_script("SELECT 123 AS first_value;");
    f.run_script("SELECT 456 AS next_value;");
    let messages = f
        .app
        .console()
        .messages
        .iter()
        .map(|message| message.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        messages.contains("SELECT 123 AS first_value\nLIMIT 1001"),
        "{messages}"
    );
    assert!(
        messages.contains("SELECT 456 AS next_value\nLIMIT 1001"),
        "{messages}"
    );
    assert!(messages.contains("Statement 1: 1 row"), "{messages}");
    assert_eq!(f.app.console().results.len(), 1);
}

#[test]
fn each_command_of_the_messages_names_its_connection() {
    let mut f = Fixture::new("command-history-name");
    f.run_script("SELECT 1;");
    f.run_script("SELECT 2;");
    let connection = &f.app.connections()[0];
    let header = format!("· {} [{}] ·", connection.name, connection.id);
    let headers = f
        .app
        .console()
        .messages
        .iter()
        .filter(|message| message.text.contains(&header))
        .count();
    assert!(headers >= 2, "{header}");
}

#[test]
fn messages_do_not_claim_that_a_skipped_command_reaches_the_database() {
    let mut f = Fixture::new("command-history-error");
    f.run_script("SELECT 123; SELECT * FROM no_such_history_table; SELECT 987;");
    let messages = f
        .app
        .console()
        .messages
        .iter()
        .map(|message| message.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(messages.contains("SELECT * FROM no_such_history_table"));
    assert!(messages.contains("no such table"));
    assert!(!messages.contains("SELECT 987"));
}

#[test]
fn a_new_execution_replaces_only_the_tabs_of_its_statements_and_frees_the_budget() {
    let settings = Settings::default();
    let mut f = Fixture::with("clear", KeyboardMode::Conventional, settings, "");
    f.run_script("SELECT 'a'; SELECT 'b'; SELECT 'c';");
    assert_eq!(f.app.console_mut().results.len(), 3);
    f.run_script("SELECT 'z';");
    let labels: Vec<_> = f
        .app
        .console_mut()
        .results
        .iter()
        .map(|r| r.label())
        .collect();
    assert_eq!(labels, ["#1", "#2", "#3"]);
    f.assert_sees("'z'");
    // A statement without a grid removes the old tab of its number.
    f.run_script("CREATE TABLE t(a);");
    let labels: Vec<_> = f
        .app
        .console_mut()
        .results
        .iter()
        .map(|r| r.label())
        .collect();
    assert_eq!(labels, ["#2", "#3"]);
    f.prefix('j');
    f.app.console_mut().active = 0;
    f.press(key(KeyCode::Char('x')));
    f.press(key(KeyCode::Char('x')));
    assert!(f.app.console_mut().results.is_empty());
    f.assert_sees("Data 0/256 MiB");
}
