//! The keys of the suggestion list and the undo limit.

use super::*;

const TYPED: &str = "SELECT * FROM it";
const ACCEPTED: &str = "SELECT * FROM items";

impl Session {
    /// Replaces the text with the start of a name, and waits for the list.
    fn open_suggestions(&mut self) {
        self.press(ctrl('a'));
        self.code(KeyCode::Delete);
        self.write(TYPED);
        self.press(ctrl(' '));
        self.pump_until("the list did not open", |session| {
            session.app.console().editor.suggestions().is_some()
        });
    }
}

#[test]
fn by_default_tab_accepts_and_enter_breaks_the_line() {
    let (store, _) = reopening_store("p-keys-default", "{}");
    let mut session = Session::start(&store);
    session.open_suggestions();
    session.assert_sees("Tab accept");
    session.assert_sees("Enter new line");
    session.code(KeyCode::Tab);
    assert_eq!(session.text(), ACCEPTED);

    session.open_suggestions();
    session.code(KeyCode::Enter);
    assert_eq!(session.text(), format!("{TYPED}\n"));
}

#[test]
fn the_enter_choice_accepts_with_enter_and_tab_keeps_its_own_effect() {
    let (store, _) = reopening_store("p-keys-enter", r#"{"suggestionKeys":"enter"}"#);
    let mut session = Session::start(&store);
    session.open_suggestions();
    session.assert_sees("Enter accept");
    session.assert_not_sees("Enter new line");
    session.code(KeyCode::Enter);
    assert_eq!(session.text(), ACCEPTED);

    session.open_suggestions();
    session.code(KeyCode::Tab);
    assert!(session.text().starts_with(TYPED), "{}", session.text());
    assert_ne!(session.text(), ACCEPTED);
    assert!(session.app.console().editor.suggestions().is_none());
}

#[test]
fn the_choice_of_both_accepts_with_each_key() {
    let (store, _) = reopening_store("p-keys-both", r#"{"suggestionKeys":"both"}"#);
    let mut session = Session::start(&store);
    session.open_suggestions();
    session.assert_sees("Tab/Enter accept");
    session.code(KeyCode::Tab);
    assert_eq!(session.text(), ACCEPTED);
    session.open_suggestions();
    session.code(KeyCode::Enter);
    assert_eq!(session.text(), ACCEPTED);
}

#[test]
fn a_key_with_a_modifier_does_not_accept_a_suggestion() {
    let (store, _) = reopening_store("p-keys-modifier", r#"{"suggestionKeys":"both"}"#);
    let mut session = Session::start(&store);
    session.open_suggestions();
    session.press(crossterm::event::KeyEvent::new(
        KeyCode::Enter,
        crossterm::event::KeyModifiers::SHIFT,
    ));
    assert_ne!(session.text(), ACCEPTED);
}

#[test]
fn the_vim_keyboard_uses_the_same_choice_of_keys() {
    let preferences = r#"{"keyboardMode":"vim","suggestionKeys":"enter"}"#;
    let (store, _) = reopening_store("p-keys-vim", preferences);
    let mut session = Session::start(&store);
    session.code(KeyCode::Char('i'));
    session.open_suggestions();
    session.code(KeyCode::Enter);
    assert_eq!(session.text(), ACCEPTED);
}

#[test]
fn the_settings_choose_the_keys_of_the_list_and_the_change_works_at_once() {
    let (store, _) = reopening_store("p-keys-settings", "{}");
    let mut session = Session::start(&store);
    session.prefix(',');
    session.code(KeyCode::Down);
    session.assert_sees("Autocomplete");
    session.assert_sees("Default: Tab");
    session.code(KeyCode::Tab);
    session.code(KeyCode::Right);
    session.assert_sees("< Tab >");
    session.code(KeyCode::Right);
    session.assert_sees("< Enter >");
    session.code(KeyCode::Right);
    session.assert_sees("< Tab or Enter >");
    // Undo and Save.
    session.code(KeyCode::Tab);
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    session.assert_sees("settings are saved");
    let text = fs::read_to_string(store.global.config_file()).unwrap();
    assert!(text.contains("\"suggestionKeys\": \"both\""), "{text}");

    session.open_suggestions();
    session.code(KeyCode::Enter);
    assert_eq!(session.text(), ACCEPTED);
}

#[test]
fn the_settings_choose_the_side_of_the_explorer_and_the_change_works_at_once() {
    let (store, _) = reopening_store("p-explorer-side", "{}");
    let mut session = Session::start(&store);
    session.open_theme_settings();
    session.code(KeyCode::Tab);
    session.assert_sees("Explorer side");
    session.assert_sees("Default: Left");
    session.code(KeyCode::Right);
    session.assert_sees("< Left >");
    session.code(KeyCode::Right);
    session.assert_sees("< Right >");
    // Themes, New, Edit, and Delete come before the save.
    for _ in 0..5 {
        session.code(KeyCode::Tab);
    }
    session.code(KeyCode::Enter);
    session.assert_sees("settings are saved");
    let text = fs::read_to_string(store.global.config_file()).unwrap();
    assert!(text.contains("\"explorerSide\": \"right\""), "{text}");
    let title = session.screen().lines().nth(2).unwrap().to_owned();
    assert!(title.trim_end().ends_with("EXPLORER"), "{title}");
    drop(session);

    let mut session = Session::start(&store);
    let title = session.screen().lines().nth(2).unwrap().to_owned();
    assert!(title.trim_end().ends_with("EXPLORER"), "{title}");
}

const UNDO_ROW: usize = 600 * 1024;

impl Session {
    /// Writes rows and empties each one in its own step. It returns the steps that undo.
    fn undo_steps_after_removing_rows(&mut self, rows: usize) -> usize {
        self.write(&vec!["x".repeat(UNDO_ROW); rows].join("\n"));
        for row in 0..rows {
            let editor = &mut self.app.console_mut().editor;
            editor.set_cursor(Index2::new(row, 0));
            self.press(shift(KeyCode::End));
            self.code(KeyCode::Backspace);
        }
        let steps = std::iter::repeat_with(|| {
            let revision = self.app.console().editor.revision();
            self.press(ctrl('z'));
            self.app.console().editor.revision() != revision
        });
        steps.take_while(|changed| *changed).count()
    }
}

#[test]
fn the_settings_write_the_undo_limit_and_it_acts_at_once_and_on_new_consoles() {
    let (store, _) = reopening_store("p-undo-settings", "{}");
    let mut session = Session::start(&store);
    session.prefix(',');
    session.code(KeyCode::Down);
    session.assert_sees("Undo (MiB)");
    session.assert_sees("Default: 64");
    // Autocomplete and Undo.
    session.code(KeyCode::Tab);
    session.code(KeyCode::Tab);
    session.code(KeyCode::Char('1'));
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    session.assert_sees("settings are saved");
    let text = fs::read_to_string(store.global.config_file()).unwrap();
    assert!(text.contains("\"undoLimitBytes\": 1048576"), "{text}");

    assert_eq!(session.undo_steps_after_removing_rows(3), 1);
    session.new_console();
    assert_eq!(session.undo_steps_after_removing_rows(3), 1);
}

#[test]
fn a_reload_changes_the_undo_limit_of_the_open_consoles() {
    let (store, base) = global_only("p-undo-reload");
    let db = database(&base, "s", "").display().to_string();
    let entry = sqlite_entry("g1", "s", &db);
    write_config(&store.global, "{}", std::slice::from_ref(&entry));
    let mut session = Session::start(&store);
    assert_eq!(
        session.undo_steps_after_removing_rows(2),
        3,
        "the paste and two rows"
    );
    write_config(&store.global, r#"{"undoLimitBytes":1}"#, &[entry]);
    session.prefix('r');
    assert_eq!(session.undo_steps_after_removing_rows(2), 1);
}

#[test]
fn the_undo_limit_of_a_project_comes_before_the_global_limit_and_the_default() {
    let (store, base) = store("p-undo-scopes");
    let project = store.project.clone().unwrap();
    let db = database(&base, "s", "").display().to_string();
    let limit = |store: &Store| config::load(store).config.unwrap().undo_limit_bytes;
    write_config(&store.global, "{}", &[sqlite_entry("g1", "s", &db)]);
    assert_eq!(limit(&store), DEFAULT_UNDO_LIMIT);
    write_config(
        &store.global,
        r#"{"undoLimitBytes":2000}"#,
        &[sqlite_entry("g1", "s", &db)],
    );
    assert_eq!(limit(&store), 2000);
    write_config(&project, r#"{"undoLimitBytes":1000}"#, &[]);
    assert_eq!(limit(&store), 1000);
}

#[test]
fn a_file_refuses_an_undo_limit_of_zero() {
    let (store, _) = global_only("p-undo-zero");
    write_config(&store.global, r#"{"undoLimitBytes":0}"#, &[]);
    assert!(config::load(&store).config.is_err());
}

#[test]
fn the_undo_field_writes_bytes_and_keeps_an_empty_value_out_of_the_file() {
    assert!(SECTIONS[1].fields.contains(&SettingsField::UndoLimit));
    let mut form = SettingsForm::new(Preferences::default(), None);
    assert_eq!(form.preferences().unwrap().undo_limit_bytes, None);
    assert!(form.inherited(SettingsField::UndoLimit).contains("64"));
    form.focus_on(SettingsField::UndoLimit);
    form.paste("128");
    let preferences = form.preferences().unwrap();
    assert_eq!(preferences.undo_limit_bytes, Some(128 * 1024 * 1024));
}

#[test]
fn the_undo_field_refuses_zero_and_keeps_exact_bytes_without_a_change() {
    let mut form = SettingsForm::new(Preferences::default(), None);
    form.focus_on(SettingsField::UndoLimit);
    form.paste("0");
    assert!(form.preferences().is_err());

    let exact = Preferences {
        undo_limit_bytes: Some(1_000_000),
        grid_budget_bytes: Some(3_000_000),
        ..Preferences::default()
    };
    let form = SettingsForm::new(exact.clone(), None);
    assert_eq!(form.preferences().unwrap(), exact);
}

#[test]
fn the_project_choice_of_keys_comes_before_the_global_choice() {
    let (store, base) = store("p-keys-scopes");
    let db = database(&base, "s", "").display().to_string();
    let project = store.project.clone().unwrap();
    let keys = |store: &Store| {
        sqln::store::config::load(store)
            .config
            .unwrap()
            .suggestion_keys
    };
    write_config(&store.global, "{}", &[sqlite_entry("g1", "s", &db)]);
    assert_eq!(keys(&store), SuggestionKeys::Tab);
    write_config(
        &store.global,
        r#"{"suggestionKeys":"enter"}"#,
        &[sqlite_entry("g1", "s", &db)],
    );
    assert_eq!(keys(&store), SuggestionKeys::Enter);
    write_config(&project, r#"{"suggestionKeys":"both"}"#, &[]);
    assert_eq!(keys(&store), SuggestionKeys::Both);
}

#[test]
fn an_unknown_choice_of_keys_is_a_configuration_error() {
    let (store, _) = reopening_store("p-keys-unknown", r#"{"suggestionKeys":"space"}"#);
    assert!(sqln::store::config::load(&store).config.is_err());
}
