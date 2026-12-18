//! The settings dialog and its values.

use super::*;
use sqln::settings::Field as Setting;

#[test]
fn the_settings_write_nothing_before_the_save() {
    let (store, _) = two_connections("p-settings-cancel");
    let project = store.project.clone().unwrap();
    let before = fs::read_to_string(project.config_file()).unwrap();
    let mut session = Session::start(&store);
    session.open_results_settings();
    session.assert_sees("Settings");
    session.write("77");
    session.assert_sees("77");
    session.code(KeyCode::Esc);
    assert_eq!(fs::read_to_string(project.config_file()).unwrap(), before);
}

#[test]
fn ctrl_s_saves_the_settings_from_a_field() {
    let (store, _) = two_connections("p-settings-ctrl-s");
    let project = store.project.clone().unwrap();
    let mut session = Session::start(&store);
    session.open_results_settings();
    session.write("77");
    session.press(ctrl('s'));
    session.assert_sees("settings are saved");
    let text = fs::read_to_string(project.config_file()).unwrap();
    assert!(text.contains("\"pageSize\": 77"), "{text}");
}

#[test]
fn the_settings_save_the_kafka_max_scan() {
    let (store, _) = two_connections("p-settings-max-scan");
    let project = store.project.clone().unwrap();
    let mut session = Session::start(&store);
    session.open_results_settings();
    session.tab_to_setting(Setting::MaxScan);
    session.assert_sees("Kafka max scan");
    session.write("250");
    session.save_settings();
    session.assert_sees("settings are saved");
    let text = fs::read_to_string(project.config_file()).unwrap();
    assert!(text.contains("\"maxScan\": 250"), "{text}");
}

#[test]
fn the_settings_save_the_kafka_batch() {
    let (store, _) = two_connections("p-settings-batch");
    let project = store.project.as_ref().unwrap();
    let mut session = Session::start(&store);
    session.open_results_settings();
    session.tab_to_setting(Setting::BatchMessages);
    session.assert_sees("Batch messages");
    session.write("64");
    session.code(KeyCode::Tab);
    session.assert_sees("Batch bytes");
    session.write("0");
    session.save_settings();
    session.assert_sees("needs a number of 1 or more");
    // The note names the field. Back to it, a valid number, and the save goes through.
    session.back_tab_to_setting(Setting::BatchBytes);
    session.assert_sees("Batch bytes");
    session.code(KeyCode::Backspace);
    session.write("4096");
    session.save_settings();
    session.assert_sees("settings are saved");
    let text = fs::read_to_string(project.config_file()).unwrap();
    assert!(text.contains("\"batchMessages\": 64"), "{text}");
    assert!(text.contains("\"batchBytes\": 4096"), "{text}");
}

#[test]
fn the_settings_write_only_the_scope_of_the_dialog() {
    let (store, _) = two_connections("p-settings-save");
    let global = fs::read_to_string(store.global.config_file()).unwrap();
    let project = store.project.clone().unwrap();
    let mut session = Session::start(&store);
    session.open_results_settings();
    session.write("77");
    session.save_settings();
    session.assert_sees("settings are saved");
    let text = fs::read_to_string(project.config_file()).unwrap();
    assert!(text.contains("\"pageSize\": 77"), "{text}");
    assert_eq!(
        fs::read_to_string(store.global.config_file()).unwrap(),
        global
    );
    // The connections and the other parts of the file stay.
    assert!(text.contains("third"), "{text}");
}

#[test]
fn a_settings_save_after_an_outside_change_keeps_the_change_and_says_why() {
    let (store, _) = two_connections("p-settings-outside");
    let project = store.project.clone().unwrap();
    let mut session = Session::start(&store);
    session.open_results_settings();
    session.write("77");
    // Another program changes the file while the window is open.
    let (mut preferences, known) = config::preferences_and_hash(&project, Scope::Project).unwrap();
    preferences.show_system_commands = Some(true);
    config::change_preferences(&project, Scope::Project, preferences, known).unwrap();
    let outside = fs::read_to_string(project.config_file()).unwrap();
    session.save_settings();
    session.assert_sees("Another program changed");
    assert_eq!(fs::read_to_string(project.config_file()).unwrap(), outside);
}

#[test]
fn an_empty_field_removes_the_project_value_and_shows_the_global_value() {
    let (store, base) = store("p-settings-remove");
    let db = database(&base, "s", "").display().to_string();
    write_config(
        &store.global,
        r#"{"pageSize":10}"#,
        &[sqlite_entry("g1", "s", &db)],
    );
    let project = store.project.clone().unwrap();
    write_config(
        &project,
        r#"{"pageSize":20,"keymap":{"conventional":{"quit":["ctrl+w q"]}}}"#,
        &[],
    );
    let mut session = Session::start(&store);
    session.open_results_settings();
    session.code(KeyCode::Backspace);
    session.code(KeyCode::Backspace);
    session.assert_sees("from global: 10");
    session.save_settings();
    let text = fs::read_to_string(project.config_file()).unwrap();
    assert!(!text.contains("pageSize"), "{text}");
    assert!(text.contains("keymap"), "{text}");
}

#[test]
fn a_settings_value_of_zero_stays_in_the_dialog_with_a_note() {
    let (store, _) = two_connections("p-settings-zero");
    let mut session = Session::start(&store);
    session.open_results_settings();
    session.write("0");
    session.save_settings();
    session.assert_sees("needs a number of 1 or more");
}

#[test]
fn a_change_of_keyboard_in_the_settings_keeps_the_text_the_cursor_and_the_history() {
    let (store, _) = two_connections("p-settings-keyboard");
    let mut session = Session::start(&store);
    session.write("SELECT 1;");
    let cursor = session.app.console().editor.cursor();
    session.prefix(',');
    session.code(KeyCode::Tab);
    session.code(KeyCode::Tab);
    session.code(KeyCode::Right);
    session.code(KeyCode::Right);
    session.save_settings();
    let editor = &session.app.console().editor;
    assert_eq!(editor.keyboard(), sqln::editor::KeyboardMode::Vim);
    assert_eq!(editor.text(), "SELECT 1;");
    assert_eq!(editor.cursor().row, cursor.row);
    session.code(KeyCode::Char('u'));
    assert_eq!(session.text(), "");
}

#[test]
fn the_settings_show_the_keys_of_the_focused_field() {
    let (store, _) = reopening_store("p-hint-settings", "{}");
    let mut session = Session::start(&store);
    let mut seen = Vec::new();
    // The first section has choices, and the third section has text fields.
    for section in [0, 2] {
        session.prefix(',');
        for _ in 0..section {
            session.code(KeyCode::Down);
        }
        // Each field of the section, until the focus goes back to the sidebar.
        session.code(KeyCode::Tab);
        while session
            .app
            .settings_form()
            .expect("the settings are open")
            .focus
            != Setting::Sections
        {
            let hint = session.app.hint();
            if hint.contains("An empty field removes the value") {
                assert!(!hint.contains("Left/Right"), "a text field: {hint}");
                seen.push("text");
            } else if hint.contains("Left/Right change") {
                seen.push("choice");
            } else if hint.contains("Enter press") {
                seen.push("button");
            }
            session.code(KeyCode::Tab);
        }
        session.code(KeyCode::Esc);
    }
    for kind in ["text", "choice", "button"] {
        assert!(seen.contains(&kind), "{kind} is not in {seen:?}");
    }
}

#[test]
fn the_settings_work_with_the_mouse() {
    let (store, _) = two_connections("p-settings-mouse");
    let mut session = Session::start(&store);
    session.prefix(',');
    session.assert_sees("Settings");
    // A click on a choice changes it.
    session.click_text("< Default: On >");
    session.assert_sees("< On >");
    session.click_text("< On >");
    session.assert_sees("< Off >");
    // A click on Cancel closes the dialog without a write.
    session.click_text("[Cancel]");
    session.assert_not_sees("Settings");
    let text = fs::read_to_string(store.global.config_file()).unwrap();
    assert!(!text.contains("reopenTabs"), "{text}");
}

#[test]
fn a_click_on_the_text_of_a_field_puts_the_cursor_under_the_pointer() {
    let (store, _) = two_connections("p-settings-text-click");
    let mut session = Session::start(&store);
    session.prefix(',');
    session.code(KeyCode::Down);
    session.click_text("Undo (MiB)");
    session.app.on_event(Event::Paste("123".to_owned()));
    session.click_text("Autocomplete     <");
    let (column, row) = session.locate("123");
    session.click(column + 1, row);
    session.app.on_event(Event::Paste("9".to_owned()));
    session.assert_sees("1923");
}

#[test]
fn the_sidebar_shows_the_fields_of_one_section() {
    let (store, _) = two_connections("p-settings-sections");
    let mut session = Session::start(&store);
    session.prefix(',');
    session.assert_sees("Reopen tabs");
    // The sidebar always shows every title, so a section check uses a field label.
    session.assert_not_sees("Undo (MiB)");
    session.assert_not_sees("Page size");
    session.code(KeyCode::Down);
    session.assert_sees("Undo (MiB)");
    session.assert_not_sees("Reopen tabs");
    session.code(KeyCode::Down);
    session.assert_sees("Page size");
    session.assert_not_sees("Undo (MiB)");
    session.code(KeyCode::Down);
    session.assert_sees("Default theme");
    session.assert_not_sees("Page size");
    session.code(KeyCode::Down);
    session.assert_sees("Remember clients");
    session.assert_not_sees("Default theme");
    session.code(KeyCode::Down);
    session.assert_sees("Context tokens");
    session.assert_not_sees("Remember clients");
    session.code(KeyCode::Down);
    session.assert_sees("Commands 1/");
    session.assert_not_sees("Context tokens");
    // The last section goes back to the first section.
    session.code(KeyCode::Down);
    session.assert_sees("Reopen tabs");
    session.code(KeyCode::Up);
    session.assert_sees("Commands 1/");
    session.code(KeyCode::Up);
    session.assert_sees("Context tokens");
    session.code(KeyCode::Up);
    session.assert_sees("Remember clients");
    // The scope stays in all sections.
    session.assert_sees("< Project >");
}

#[test]
fn the_tab_key_stays_in_the_open_section_and_goes_back_to_the_sidebar() {
    let (store, _) = two_connections("p-settings-tab");
    let mut session = Session::start(&store);
    session.prefix(',');
    session.tab_to_setting(Setting::Cancel);
    // The field after Cancel is the sidebar.
    session.code(KeyCode::Tab);
    session.code(KeyCode::Down);
    session.assert_sees("Autocomplete");
}

#[test]
fn the_vim_keys_change_the_section_in_the_sidebar() {
    let (store, _) = reopening_store("p-settings-vim", r#"{"keyboardMode":"vim"}"#);
    let mut session = Session::start(&store);
    session.prefix(',');
    session.code(KeyCode::Char('j'));
    session.assert_sees("Autocomplete");
    session.code(KeyCode::Char('k'));
    session.assert_sees("Reopen tabs");
}

#[test]
fn a_save_writes_the_changes_of_all_sections() {
    let (store, _) = two_connections("p-settings-all");
    let project = store.project.clone().unwrap();
    let mut session = Session::start(&store);
    session.open_results_settings();
    session.write("77");
    // Back to the sidebar, after Cancel.
    session.tab_to_setting(Setting::Cancel);
    session.code(KeyCode::Tab);
    session.code(KeyCode::Up);
    // Autocomplete, after the scope.
    session.code(KeyCode::Tab);
    session.code(KeyCode::Tab);
    session.code(KeyCode::Right);
    session.save_settings();
    session.assert_sees("settings are saved");
    let text = fs::read_to_string(project.config_file()).unwrap();
    assert!(text.contains("\"pageSize\": 77"), "{text}");
    assert!(text.contains("\"suggestionKeys\": \"tab\""), "{text}");
}

#[test]
fn a_bad_value_of_a_closed_section_shows_the_note() {
    let (store, _) = two_connections("p-settings-closed");
    let mut session = Session::start(&store);
    session.open_results_settings();
    session.write("0");
    session.tab_to_setting(Setting::Cancel);
    session.code(KeyCode::Tab);
    // The sidebar opens the first section. Then the focus goes to Save.
    session.code(KeyCode::Down);
    session.assert_not_sees("Page size");
    session.code(KeyCode::BackTab);
    session.code(KeyCode::BackTab);
    session.code(KeyCode::Enter);
    session.assert_sees("Page size needs a number of 1 or more");
}

#[test]
fn a_click_on_the_sidebar_opens_the_section() {
    let (store, _) = two_connections("p-settings-click");
    let mut session = Session::start(&store);
    session.prefix(',');
    session.click_text("Editor ");
    session.assert_sees("Autocomplete");
    session.assert_not_sees("Reopen tabs");
    // The focus is on the sidebar, so `Down` opens the next section.
    session.code(KeyCode::Down);
    session.assert_sees("Page size");
}

#[test]
fn the_project_value_of_the_reopening_comes_before_the_global_value() {
    let (store, base) = store("p-reopen-scopes");
    let db = database(&base, "s", "").display().to_string();
    let project = store.project.clone().unwrap();
    let reopen = |store: &Store| sqln::store::config::load(store).config.unwrap().reopen_tabs;
    write_config(&store.global, "{}", &[sqlite_entry("g1", "s", &db)]);
    assert!(reopen(&store), "the default reopens the tabs");
    write_config(
        &store.global,
        r#"{"reopenTabs":false}"#,
        &[sqlite_entry("g1", "s", &db)],
    );
    assert!(!reopen(&store));
    write_config(&project, r#"{"reopenTabs":true}"#, &[]);
    assert!(reopen(&store));
}

#[test]
fn system_commands_start_off_and_follow_the_preference_scope() {
    let (store, base) = store("p-system-command-scopes");
    let db = database(&base, "s", "").display().to_string();
    let project = store.project.clone().unwrap();
    let shown = |store: &Store| config::load(store).config.unwrap().show_system_commands;
    write_config(&store.global, "{}", &[sqlite_entry("g1", "s", &db)]);
    assert!(!shown(&store));
    write_config(
        &store.global,
        r#"{"showSystemCommands":true}"#,
        &[sqlite_entry("g1", "s", &db)],
    );
    assert!(shown(&store));
    write_config(&project, r#"{"showSystemCommands":false}"#, &[]);
    assert!(!shown(&store));
    let (_, known) = config::preferences_and_hash(&project, Scope::Project).unwrap();
    config::change_preferences(&project, Scope::Project, Preferences::default(), known).unwrap();
    assert!(shown(&store));
}

#[test]
fn header_sort_follows_the_preference_scope() {
    use sqln::store::config::HeaderSort;

    let (store, base) = store("p-header-sort-scopes");
    let db = database(&base, "s", "").display().to_string();
    let project = store.project.clone().unwrap();
    let shown = |store: &Store| config::load(store).config.unwrap().header_sort;
    write_config(&store.global, "{}", &[sqlite_entry("g1", "s", &db)]);
    assert_eq!(shown(&store), HeaderSort::Memory);
    write_config(
        &store.global,
        r#"{"headerSort":"database"}"#,
        &[sqlite_entry("g1", "s", &db)],
    );
    assert_eq!(shown(&store), HeaderSort::Database);
    write_config(&project, r#"{"headerSort":"memory"}"#, &[]);
    assert_eq!(shown(&store), HeaderSort::Memory, "the project wins");
    let (_, known) = config::preferences_and_hash(&project, Scope::Project).unwrap();
    config::change_preferences(&project, Scope::Project, Preferences::default(), known).unwrap();
    assert_eq!(
        shown(&store),
        HeaderSort::Database,
        "the global value stays"
    );
}

#[test]
fn system_command_settings_show_and_hide_existing_records_without_removing_them() {
    let (store, _) = two_connections("p-system-command-live");
    let mut session = Session::start(&store);
    session.write("SELECT 314 AS history_value;");
    run_and_wait(&mut session);
    let history_id = session.app.console().messages.id;
    session.app.console_mut().active = session.app.console().results.len();
    let visible = |session: &mut Session| {
        session.screen();
        session
            .app
            .console_mut()
            .messages
            .viewport(&mut 0, 100, 1000)
            .into_iter()
            .map(|message| message.text)
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(!visible(&mut session).contains("PRAGMA query_only"));
    assert!(
        session
            .app
            .console()
            .messages
            .iter()
            .any(|message| message.text.contains("PRAGMA query_only"))
    );
    session.prefix(',');
    session.click_text("Results");
    session.assert_sees("System commands");
    session.assert_sees("< Default: Off >");
    session.click_text("System commands");
    session.click_text("[Save]");
    session.assert_sees("settings are saved");
    assert!(config::load(&store).config.unwrap().show_system_commands);
    assert!(visible(&mut session).contains("PRAGMA query_only"));
    assert!(visible(&mut session).contains("Time: "));
    session.prefix(',');
    session.click_text("Results");
    session.click_text("System commands");
    session.click_text("[Save]");
    assert!(!config::load(&store).config.unwrap().show_system_commands);
    assert!(!visible(&mut session).contains("PRAGMA query_only"));
    assert_eq!(session.app.console().messages.id, history_id);
    assert!(
        session
            .app
            .console()
            .messages
            .iter()
            .any(|message| message.text.contains("PRAGMA query_only"))
    );
    let restarted = Session::start(&store);
    assert!(restarted.app.console().messages.is_empty());
}

#[test]
fn saved_system_command_visibility_applies_when_the_application_starts() {
    let (store, _) = two_connections("p-system-command-start");
    let project = store.project.as_ref().unwrap();
    let (mut preferences, known) = config::preferences_and_hash(project, Scope::Project).unwrap();
    preferences.show_system_commands = Some(true);
    config::change_preferences(project, Scope::Project, preferences, known).unwrap();
    let mut session = Session::start(&store);
    session
        .app
        .console_mut()
        .messages
        .on_event(sqln::command_log::LogEvent::Started {
            id: u64::MAX,
            key: None,
            user: false,
            system: true,
            header_len: 0,
            dialect: sqln::sql::Dialect::Postgres,
            text: "startup system command".to_owned(),
        });
    session
        .app
        .console_mut()
        .messages
        .on_event(sqln::command_log::LogEvent::Finished {
            id: u64::MAX,
            level: sqln::console::MessageLevel::Info,
            text: "Completed.".to_owned(),
            elapsed: Duration::from_millis(5),
        });
    session.assert_sees("startup system command");
    session.assert_sees("Completed · 5.000 ms");
}

#[test]
fn canceling_system_command_settings_keeps_the_saved_value() {
    let (store, _) = two_connections("p-system-command-cancel");
    let before = fs::read(store.project.as_ref().unwrap().config_file()).unwrap();
    let mut session = Session::start(&store);
    session.prefix(',');
    session.click_text("Results");
    session.click_text("System commands");
    session.assert_sees("< On >");
    session.click_text("[Cancel]");
    assert!(!config::load(&store).config.unwrap().show_system_commands);
    assert_eq!(
        fs::read(store.project.as_ref().unwrap().config_file()).unwrap(),
        before
    );
}

#[test]
fn system_command_settings_can_remove_a_project_override() {
    let global = Preferences {
        show_system_commands: Some(true),
        ..Preferences::default()
    };
    let project = Preferences {
        show_system_commands: Some(false),
        ..Preferences::default()
    };
    let mut form = SettingsForm::new(global, Some(project));
    form.focus_on(SettingsField::ShowSystemCommands);
    assert_eq!(form.show_system_commands(), Some(false));
    form.on_key(key(KeyCode::Right), false);
    assert_eq!(form.show_system_commands(), None);
    assert_eq!(form.preferences().unwrap().show_system_commands, None);
    assert!(
        form.inherited(SettingsField::ShowSystemCommands)
            .contains("from global: On")
    );
}

#[test]
fn the_project_value_of_the_limit_in_sql_comes_before_the_global_value() {
    let (store, base) = store("p-cap-in-sql-scopes");
    let db = database(&base, "s", "").display().to_string();
    let project = store.project.clone().unwrap();
    let limited = |store: &Store| sqln::store::config::load(store).config.unwrap().cap_in_sql;
    write_config(&store.global, "{}", &[sqlite_entry("g1", "s", &db)]);
    assert!(limited(&store), "the default adds the limit");
    write_config(
        &store.global,
        r#"{"capInSql":false}"#,
        &[sqlite_entry("g1", "s", &db)],
    );
    assert!(!limited(&store));
    write_config(&project, r#"{"capInSql":true}"#, &[]);
    assert!(limited(&store));
}

#[test]
fn the_limit_in_sql_of_the_file_reaches_the_console() {
    let (store, base) = global_only("p-cap-in-sql-run");
    let db = database(&base, "r", "CREATE TABLE t (v INTEGER);");
    write_config(
        &store.global,
        r#"{"capInSql":false}"#,
        &[sqlite_entry("g1", "r", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.write("SELECT v FROM t;");
    run_and_wait(&mut session);
    let console = session.app.console();
    assert!(!console.results.is_empty());
    assert!(
        !console
            .messages
            .iter()
            .any(|message| message.text.contains("LIMIT")),
        "{:?}",
        console.messages
    );
}

#[test]
fn a_saved_row_cap_and_limit_in_sql_reach_a_console_that_already_ran() {
    let (store, _) = two_connections("p-settings-live");
    let mut session = Session::start(&store);
    session.write("SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3;");
    run_and_wait(&mut session);
    let added = |session: &Session| {
        session
            .app
            .console()
            .messages
            .iter()
            .filter(|message| message.text.contains("SQLN added LIMIT"))
            .count()
    };
    assert_eq!(added(&session), 1, "{:?}", session.app.console().messages);
    assert_eq!(session.app.console().results[0].table.rows.len(), 3);

    session.open_results_settings();
    // Row cap 2, then Limit in SQL Off.
    session.code(KeyCode::Tab);
    session.write("2");
    session.code(KeyCode::Tab);
    session.code(KeyCode::Right);
    session.code(KeyCode::Right);
    session.save_settings();
    session.assert_sees("settings are saved");

    run_and_wait(&mut session);
    let result = &session.app.console().results[0];
    assert_eq!(
        result.table.rows.len(),
        2,
        "the new cap acts without a restart"
    );
    assert_eq!(result.limit, sqln::exec::ReadLimit::RowCap);
    assert_eq!(
        added(&session),
        1,
        "the old record stays, but the new run adds no limit"
    );
}

#[test]
fn a_save_of_the_limit_in_sql_writes_the_file() {
    let (store, _) = two_connections("p-cap-in-sql-save");
    let project = store.project.clone().unwrap();
    let mut session = Session::start(&store);
    session.open_results_settings();
    // Row cap, then Limit in SQL.
    session.code(KeyCode::Tab);
    session.code(KeyCode::Tab);
    session.assert_sees("Limit in SQL");
    session.assert_sees("< Default: On >");
    session.code(KeyCode::Right);
    session.code(KeyCode::Right);
    session.save_settings();
    session.assert_sees("settings are saved");
    let text = fs::read_to_string(project.config_file()).unwrap();
    assert!(text.contains("\"capInSql\": false"), "{text}");
}

#[test]
fn the_project_mcp_settings_replace_the_global_values_and_the_defaults_apply_without_them() {
    use sqln::store::config::{AgentAccess, AgentDefault, AgentSettings};
    let (store, _) = store("p-mcp-precedence");
    assert_eq!(
        config::load(&store).config.unwrap().agent,
        AgentSettings::default()
    );
    write_config(
        &store.global,
        r#"{"mcp":false,"mcpDefaultAccess":"direct","mcpMaxAccess":"direct","mcpRememberClients":false}"#,
        &[],
    );
    write_config(
        store.project.as_ref().unwrap(),
        r#"{"mcp":true,"mcpMaxAccess":"propose"}"#,
        &[],
    );
    let agent = config::load(&store).config.unwrap().agent;
    assert_eq!(
        agent,
        AgentSettings {
            enabled: true,
            default_access: AgentDefault::Direct,
            max_access: AgentAccess::Propose,
            remember_clients: false,
        }
    );
}

#[test]
fn the_mcp_settings_show_the_defaults_and_the_client_help_and_write_the_scope() {
    let (store, _) = store("p-mcp-settings");
    let mut session = Session::start(&store);
    session.prefix(',');
    session.click_text("MCP");
    session.assert_sees("MCP");
    session.assert_sees("< Default: On >");
    session.assert_sees("< Default: Ask >");
    session.assert_sees("< Default: Full access >");
    session.assert_sees("Remember clients");
    session.assert_sees("Claude Code: claude mcp add --transport stdio --scope user");
    session.assert_sees("sqln mcp");
    session.assert_sees("docs/MCP.md");
    // A click changes the choice. An explicit Ask can replace a global default.
    session.click_text("Default access");
    session.assert_sees("< Ask >");
    session.code(KeyCode::Right);
    session.assert_sees("< Allow >");
    session.code(KeyCode::Tab);
    session.code(KeyCode::Right);
    session.code(KeyCode::Right);
    session.assert_sees("< Allow all >");
    session.click_text("[Save]");
    session.assert_sees("settings are saved");
    let text = fs::read_to_string(store.project.as_ref().unwrap().config_file()).unwrap();
    assert!(text.contains("\"mcpDefaultAccess\": \"propose\""), "{text}");
    assert!(text.contains("\"mcpMaxAccess\": \"direct\""), "{text}");
    assert!(!text.contains("\"mcp\":"), "{text}");
    assert!(!store.global.config_file().exists());
}

#[test]
fn a_long_endpoint_uses_the_columns_of_a_wide_window() {
    let (store, _) = two_connections("p-settings-endpoint-width");
    let mut session = Session::start(&store);
    session.prefix(',');
    // Five rows down is the Autocomplete section.
    for _ in 0..5 {
        session.code(KeyCode::Down);
    }
    session.click_text("Endpoint");
    let url = "https://openrouter.ai/api/v1/chat/completions";
    session.write(url);
    // The window is 100 columns, so the field shows more than the 30 columns
    // of the smallest window.
    session.assert_sees(url);
}

#[test]
fn the_settings_save_the_chart_opening() {
    let (store, _) = two_connections("p-settings-chart");
    let project = store.project.clone().unwrap();
    let mut session = Session::start(&store);
    session.open_results_settings();
    session.tab_to_setting(Setting::ChartAutoOpen);
    session.assert_sees("Time charts");
    session.code(KeyCode::Right);
    session.save_settings();
    session.assert_sees("settings are saved");
    let text = fs::read_to_string(project.config_file()).unwrap();
    assert!(text.contains("\"chartAutoOpen\""), "{text}");
}
