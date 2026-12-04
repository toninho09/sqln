//! Changes by other programs.

use super::*;

#[test]
fn a_changed_script_asks_and_pauses_the_autosave_until_the_user_chooses() {
    let (mut session, store, id) = session_with_saved_console("p-conflict");
    fs::write(script_path(&store.global, &id), "SELECT 'theirs';").unwrap();
    session.wait(1_000);
    session.assert_sees("Scripts changed outside SQLN");
    session.assert_sees("changed");
    // The user types more. The file does not change while the question waits.
    session.code(KeyCode::Esc);
    session.write(" -- mine");
    session.wait(0);
    session.wait(2_000);
    assert_eq!(text_of(&store.global, &id), "SELECT 'theirs';");
    assert_eq!(session.text(), "SELECT 1; -- mine");
    // The question does not come back by itself for the same script.
    session.assert_not_sees("Scripts changed outside SQLN");
}

#[test]
fn reload_uses_the_file_and_runs_no_sql() {
    let (mut session, store, id) = session_with_saved_console("p-conflict-reload");
    fs::write(script_path(&store.global, &id), "SELECT 'theirs';").unwrap();
    session.wait(1_000);
    session.code(KeyCode::Right); // choose the first action: Reload
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter); // Apply
    assert_eq!(session.text(), "SELECT 'theirs';");
    assert!(session.app.console().results.is_empty());
    // The editor is clean. The autosave works again with the new file.
    session.code(KeyCode::End);
    session.write(" -- more");
    session.wait(0);
    session.wait(500);
    assert_eq!(text_of(&store.global, &id), "SELECT 'theirs'; -- more");
}

#[test]
fn overwrite_writes_the_text_of_the_editor_over_the_file() {
    let (mut session, store, id) = session_with_saved_console("p-conflict-overwrite");
    fs::write(script_path(&store.global, &id), "SELECT 'theirs';").unwrap();
    session.wait(1_000);
    session.code(KeyCode::Right);
    session.code(KeyCode::Right); // the second action: Overwrite
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    assert_eq!(text_of(&store.global, &id), "SELECT 1;");
    assert_eq!(session.text(), "SELECT 1;");
}

#[test]
fn apply_needs_a_choice_for_each_script() {
    let (mut session, store, id) = session_with_saved_console("p-conflict-choose");
    fs::write(script_path(&store.global, &id), "SELECT 'theirs';").unwrap();
    session.wait(1_000);
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter); // Apply without a choice
    session.assert_sees("Choose an action for each script.");
    assert_eq!(session.text(), "SELECT 1;");
    assert_eq!(text_of(&store.global, &id), "SELECT 'theirs';");
}

#[test]
fn a_removed_script_asks_and_keeps_the_text() {
    let (mut session, store, id) = session_with_saved_console("p-conflict-removed");
    fs::remove_file(script_path(&store.global, &id)).unwrap();
    session.wait(1_000);
    session.assert_sees("removed");
    session.assert_sees("Scripts changed outside SQLN");
    session.code(KeyCode::Esc);
    assert_eq!(session.text(), "SELECT 1;");
    // The file does not come back by itself.
    session.write(" ");
    session.wait(0);
    session.wait(2_000);
    assert!(!script_path(&store.global, &id).exists());
}

#[test]
fn recreate_writes_the_removed_script_again() {
    let (mut session, store, id) = session_with_saved_console("p-conflict-recreate");
    scripts::remove(&store.global, &id).unwrap();
    session.wait(1_000);
    session.code(KeyCode::Right); // Recreate
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    assert_eq!(text_of(&store.global, &id), "SELECT 1;");
    assert_eq!(consoles_in(&store.global, Scope::Global).len(), 1);
}

#[test]
fn close_after_a_removal_closes_the_console_without_writing() {
    let (mut session, store, id) = session_with_saved_console("p-conflict-close");
    // Another console keeps the application open.
    session.go_to_connection("s");
    session.code(KeyCode::Char('n'));
    session.code(KeyCode::Enter);
    assert_eq!(session.names().len(), 2);
    scripts::remove(&store.global, &id).unwrap();
    session.wait(1_000);
    session.code(KeyCode::Right);
    session.code(KeyCode::Right); // Close
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    assert_eq!(session.names().len(), 1);
    assert!(consoles_in(&store.global, Scope::Global).is_empty());
}

#[test]
fn several_changed_scripts_share_one_question_with_a_choice_for_each() {
    let (store, base) = global_only("p-conflict-batch");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    let mut session = Session::start(&store);
    session.type_and_save("ONE;");
    session.go_to_connection("s");
    session.code(KeyCode::Char('n'));
    session.code(KeyCode::Enter);
    session.type_and_save("TWO;");
    let mut entries = consoles_in(&store.global, Scope::Global);
    entries.sort_by(|a, b| a.meta.name.cmp(&b.meta.name));
    for entry in &entries {
        fs::write(script_path(&store.global, &entry.meta.id), "EXTERNAL;").unwrap();
    }
    session.wait(1_000);
    session.assert_sees("console-1");
    session.assert_sees("console-2");
    // Two rows, two choices, one Apply.
    session.code(KeyCode::Right); // row 1: Reload
    session.code(KeyCode::Down);
    session.code(KeyCode::Right);
    session.code(KeyCode::Right); // row 2: Overwrite
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    assert_eq!(text_of(&store.global, &entries[0].meta.id), "EXTERNAL;");
    assert_eq!(text_of(&store.global, &entries[1].meta.id), "TWO;");
}

#[test]
fn closing_a_console_with_a_conflict_asks_before_it_drops_the_text() {
    let (mut session, store, id) = session_with_saved_console("p-conflict-close-ask");
    fs::write(script_path(&store.global, &id), "SELECT 'theirs';").unwrap();
    session.wait(1_000);
    session.code(KeyCode::Esc);
    session.write(" -- mine");
    session.prefix('c');
    session.assert_sees("Text not saved");
    session.assert_sees("changed the script");
    session.code(KeyCode::Enter); // Cancel
    assert!(!session.app.should_quit());
    assert_eq!(text_of(&store.global, &id), "SELECT 'theirs';");
}

#[test]
fn ctrl_s_opens_the_question_again_for_a_script_in_conflict() {
    let (mut session, store, id) = session_with_saved_console("p-conflict-ctrl-s");
    fs::write(script_path(&store.global, &id), "SELECT 'theirs';").unwrap();
    session.wait(1_000);
    session.code(KeyCode::Esc);
    session.assert_not_sees("Scripts changed outside SQLN");
    session.press(ctrl('s'));
    session.assert_sees("Scripts changed outside SQLN");
}

#[test]
fn the_conflicts_question_opens_on_top_of_the_settings() {
    let (mut session, store, id) = session_with_saved_console("p-conflict-over-settings");
    session.prefix(',');
    session.assert_sees("Shortcuts");
    fs::write(script_path(&store.global, &id), "SELECT 'theirs';").unwrap();
    session.wait(1_000);
    // The question is drawn on top, and it gets the keys.
    session.assert_sees("Scripts changed outside SQLN");
    session.code(KeyCode::Esc);
    session.assert_not_sees("Scripts changed outside SQLN");
    session.assert_sees("Shortcuts");
}

#[test]
fn a_row_shows_the_action_that_the_user_chose() {
    let (mut session, _, _) = question_about_a_changed_script("p-conflict-labels", "{}");
    session.assert_sees("< choose >");
    session.code(KeyCode::Right);
    session.assert_sees("< Reload >");
    session.code(KeyCode::Char(' '));
    session.assert_sees("< Overwrite >");
    session.code(KeyCode::Left);
    session.assert_sees("< Reload >");
}

#[test]
fn a_row_of_a_removed_script_offers_recreate_and_close() {
    let (mut session, store, id) = session_with_saved_console("p-conflict-labels-removed");
    scripts::remove(&store.global, &id).unwrap();
    session.wait(1_000);
    session.code(KeyCode::Right);
    session.assert_sees("< Recreate >");
    session.code(KeyCode::Right);
    session.assert_sees("< Close >");
}

#[test]
fn enter_chooses_on_a_row_and_goes_to_apply() {
    let (mut session, _, _) = question_about_a_changed_script("p-conflict-enter", "{}");
    session.code(KeyCode::Enter); // Reload
    session.assert_sees("< Reload >");
    session.code(KeyCode::Enter); // Apply
    session.assert_not_sees("Scripts changed outside SQLN");
    assert_eq!(session.text(), "SELECT 'theirs';");
}

#[test]
fn the_cursor_of_the_question_goes_around_the_rows_and_the_buttons() {
    let (mut session, _, _) = question_about_a_changed_script("p-conflict-around", "{}");
    session.code(KeyCode::Up); // from the first row to Decide later
    session.code(KeyCode::BackTab); // Apply
    session.code(KeyCode::Enter);
    session.assert_sees("Choose an action for each script.");
}

#[test]
fn left_and_right_change_the_button_of_the_question() {
    let (mut session, store, id) = question_about_a_changed_script("p-conflict-buttons", "{}");
    session.code(KeyCode::Tab); // Apply
    session.code(KeyCode::Right); // Decide later
    session.code(KeyCode::Left); // Apply
    session.code(KeyCode::Enter);
    session.assert_sees("Choose an action for each script.");
    session.code(KeyCode::Left); // Decide later
    session.code(KeyCode::Enter);
    session.assert_not_sees("Scripts changed outside SQLN");
    assert_eq!(session.text(), "SELECT 1;");
    assert_eq!(text_of(&store.global, &id), "SELECT 'theirs';");
}

#[test]
fn the_vim_keys_work_in_the_question() {
    let preferences = r#"{"keyboardMode":"vim"}"#;
    let (mut session, store, id) = question_about_a_changed_script("p-conflict-vim", preferences);
    session.code(KeyCode::Char('l')); // Reload
    session.code(KeyCode::Char('h')); // Overwrite
    session.assert_sees("< Overwrite >");
    session.code(KeyCode::Char('j')); // Apply
    session.code(KeyCode::Char('j')); // Decide later
    session.code(KeyCode::Char('k')); // Apply
    session.code(KeyCode::Enter);
    session.assert_not_sees("Scripts changed outside SQLN");
    assert_eq!(text_of(&store.global, &id), "SELECT 1;");
}

#[test]
fn the_mouse_chooses_and_applies_in_the_question() {
    let (mut session, _, _) = question_about_a_changed_script("p-conflict-mouse", "{}");
    session.click_text("< choose >");
    session.assert_sees("< Reload >");
    session.click_text("Apply");
    session.assert_not_sees("Scripts changed outside SQLN");
    assert_eq!(session.text(), "SELECT 'theirs';");
}

#[test]
fn only_a_left_click_on_a_button_ends_the_question() {
    let (mut session, _, _) = question_about_a_changed_script("p-conflict-mouse-later", "{}");
    let (column, row) = session.locate("Decide later");
    session.mouse(MouseEventKind::Down(MouseButton::Right), column, row);
    session.mouse(MouseEventKind::Up(MouseButton::Left), column, row);
    session.click(0, 0);
    session.assert_sees("Scripts changed outside SQLN");
    session.click(column, row);
    session.assert_not_sees("Scripts changed outside SQLN");
    assert_eq!(session.text(), "SELECT 1;");
}

#[test]
fn the_wheel_moves_the_cursor_of_the_list_of_consoles() {
    let (store, _) = reopening_store("p-picker-wheel", "{}");
    let mut session = Session::start(&store);
    session.type_and_save("SELECT 1;");
    session.go_to_connection("s");
    session.code(KeyCode::Char('n'));
    session.assert_sees("New console");
    assert!(!session.app.hint().contains("r rename"));

    session.mouse(MouseEventKind::ScrollDown, 0, 0);
    assert!(session.app.hint().contains("r rename"));
    // The last row stops the cursor.
    session.mouse(MouseEventKind::ScrollDown, 0, 0);
    assert!(session.app.hint().contains("r rename"));
    session.mouse(MouseEventKind::ScrollUp, 0, 0);
    assert!(!session.app.hint().contains("r rename"));
}

#[test]
fn the_list_shows_how_long_ago_each_console_changed() {
    let (store, base) = global_only("p-ages");
    let db = database(&base, "s", "");
    write_config(
        &store.global,
        "{}",
        &[sqlite_entry("g1", "s", &db.display().to_string())],
    );
    let now = std::time::SystemTime::now();
    for (id, seconds) in [
        ("fresh", 5),
        ("minutes", 5 * 60),
        ("hours", 3 * 3_600),
        ("days", 4 * 86_400),
    ] {
        scripts::create(
            &store.global,
            &ScriptMeta::new(id.into(), id.into(), "g1".into(), Scope::Global),
            "SELECT 1;",
        )
        .unwrap();
        let time = now - Duration::from_secs(seconds);
        fs::File::options()
            .write(true)
            .open(script_path(&store.global, id))
            .unwrap()
            .set_modified(time)
            .unwrap();
    }
    let mut session = Session::start(&store);
    session.go_to_connection("s");
    session.code(KeyCode::Char('n'));
    session.assert_sees("just now");
    session.assert_sees("5 min ago");
    session.assert_sees("3 h ago");
    session.assert_sees("4 d ago");
    // The newest console comes first.
    let screen = session.screen();
    let order: Vec<usize> = ["fresh", "minutes", "hours", "days"]
        .iter()
        .map(|name| {
            screen
                .find(&format!("{name} "))
                .unwrap_or_else(|| panic!("{name} is missing:\n{screen}"))
        })
        .collect();
    assert!(
        order.windows(2).all(|pair| pair[0] < pair[1]),
        "{order:?}\n{screen}"
    );
}

#[test]
fn a_reload_with_another_keyboard_mode_keeps_the_text_and_the_saved_state() {
    let (store, base) = global_only("p-reload-keyboard");
    let db = database(&base, "s", "");
    let entry = sqlite_entry("g1", "s", &db.display().to_string());
    write_config(
        &store.global,
        r#"{"keyboardMode":"conventional"}"#,
        std::slice::from_ref(&entry),
    );
    let mut session = Session::start(&store);
    session.type_and_save("SELECT 1;\nSELECT 2;");
    session.write("\nSELECT 3;");
    // The last text is not saved yet.
    write_config(&store.global, r#"{"keyboardMode":"vim"}"#, &[entry]);
    session.prefix('r');
    assert_eq!(
        session.app.console().editor.keyboard(),
        sqln::editor::KeyboardMode::Vim
    );
    assert_eq!(session.text(), "SELECT 1;\nSELECT 2;\nSELECT 3;");
    // The new editor is still newer than the file, so the autosave writes it.
    session.wait(0);
    session.wait(500);
    let id = consoles_in(&store.global, Scope::Global)[0].meta.id.clone();
    assert_eq!(
        text_of(&store.global, &id),
        "SELECT 1;\nSELECT 2;\nSELECT 3;"
    );
}

#[test]
fn a_question_that_opens_after_ctrl_w_drops_the_unfinished_shortcut() {
    let (mut session, store, id) = session_with_saved_console("p-conflict-prefix");
    session.press(ctrl('w'));
    fs::write(script_path(&store.global, &id), "SELECT 'theirs';").unwrap();
    session.wait(1_000);
    session.assert_sees("Scripts changed outside SQLN");
    session.code(KeyCode::Esc);
    // The `e` after the question is text. It does not complete Ctrl+W E, which runs the SQL.
    session.code(KeyCode::Char('e'));
    assert!(!session.app.console().is_busy());
    assert!(session.app.console().results.is_empty());
    assert!(session.text().contains('e'), "{}", session.text());
}
