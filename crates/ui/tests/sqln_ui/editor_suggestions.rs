use crossterm::event::KeyCode::{Backspace, Down, Enter, Esc, Left, Tab, Up};
use edtui::Index2;
use sqln_core::catalog::Columns;
use sqln_core::catalog::RelationRef;
use sqln_sql::sql::Dialect;
use sqln_testkit::{Fixture, ctrl, key, shift};
use sqln_ui::editor::KeyboardMode;

#[test]
fn typing_a_word_opens_the_list_and_narrows_it() {
    let mut f = Fixture::conventional("SELECT * FROM ");
    f.editor.set_cursor(Index2::new(0, 14));
    f.write("u");
    assert!(f.labels().contains(&"users".to_owned()));
    f.write("se");
    assert_eq!(f.labels(), ["users", "active_users"]);
    f.write("rs");
    assert_eq!(f.labels(), ["users", "active_users"]);
    f.write("x");
    assert!(f.editor.suggestions().is_none());
}

#[test]
fn a_dot_opens_the_list_of_columns() {
    let mut f = Fixture::conventional("SELECT \nFROM users AS u;");
    f.editor.set_cursor(Index2::new(0, 7));
    f.write("u.");
    assert_eq!(f.labels(), ["created_at", "email", "id", "name"]);
}

#[test]
fn ctrl_space_opens_the_list_without_a_prefix() {
    let mut f = Fixture::conventional("SELECT * FROM ");
    f.editor.set_cursor(Index2::new(0, 14));
    assert!(f.editor.suggestions().is_none());
    f.press(ctrl(' '));
    assert!(f.labels().contains(&"orders".to_owned()));
}

#[test]
fn tab_accepts_and_does_not_insert_a_tab() {
    let mut f = Fixture::conventional("");
    f.write("sel");
    f.press(key(Tab));
    assert_eq!(f.text(), "select");
    assert_eq!(f.editor.cursor(), Index2::new(0, 6));
    assert!(f.editor.suggestions().is_none());
}

#[test]
fn a_command_that_changes_the_text_closes_the_list() {
    let mut f = Fixture::conventional("");
    f.write("sel");
    assert!(f.editor.suggestions().is_some());
    // The comment command moves the word. The old places of the list do not apply.
    f.editor.toggle_comment();
    assert!(f.editor.suggestions().is_none());
    f.press(key(Tab));
    assert!(f.text().starts_with("-- sel"), "{:?}", f.text());
    assert!(!f.text().contains("select"), "{:?}", f.text());
}

#[test]
fn an_agent_edit_that_shortens_the_text_keeps_the_list_anchor_in_bounds() {
    let mut f = Fixture::conventional("SELECT * FROM ");
    f.editor.set_cursor(Index2::new(0, 14));
    f.write("us");
    assert!(f.editor.suggestions().is_some());
    // The list starts at byte 14. The new text has 1 byte, so the old places of the
    // list are past its end. The next frame must not panic.
    let edit = sqln_exec::agent::Edit {
        start: sqln_exec::agent::Position { line: 0, column: 0 },
        end: sqln_exec::agent::Position {
            line: 0,
            column: 16,
        },
        text: "S".into(),
    };
    f.editor
        .apply_agent_edits(f.editor.revision(), &[edit])
        .unwrap();
    assert_eq!(f.text(), "S");
    assert_eq!(f.editor.list_anchor_chars(), 0);
    assert!(f.editor.suggestions().is_none());
}

#[test]
fn enter_breaks_the_line_and_closes_the_list() {
    let mut f = Fixture::conventional("");
    f.write("sel");
    f.press(key(Enter));
    assert_eq!(f.text(), "sel\n");
    assert!(f.editor.suggestions().is_none());
}

#[test]
fn escape_closes_the_list_and_keeps_the_text() {
    let mut f = Fixture::conventional("");
    f.write("sel");
    f.press(key(Esc));
    assert_eq!(f.text(), "sel");
    assert!(f.editor.suggestions().is_none());
}

#[test]
fn arrows_move_in_the_list_and_wrap() {
    let mut f = Fixture::conventional("SELECT * FROM ");
    f.editor.set_cursor(Index2::new(0, 14));
    f.write("us");
    let count = f.labels().len();
    f.press(key(Down));
    assert_eq!(f.editor.suggestions().unwrap().selected, 1);
    f.press(key(Up));
    f.press(key(Up));
    assert_eq!(f.editor.suggestions().unwrap().selected, count - 1);
    assert_eq!(
        f.editor.cursor(),
        Index2::new(0, 16),
        "the arrows stay in the list"
    );
}

#[test]
fn accepted_item_is_the_selected_one() {
    let mut f = Fixture::conventional("SELECT * FROM ");
    f.editor.set_cursor(Index2::new(0, 14));
    f.write("us");
    f.press(key(Down));
    f.press(key(Tab));
    assert_eq!(f.text(), "SELECT * FROM active_users");
}

#[test]
fn accepted_name_uses_the_quotes_of_the_dialect() {
    let mut f = Fixture::with_dialect("SELECT * FROM ", KeyboardMode::Conventional, Dialect::MySql);
    f.editor.set_cursor(Index2::new(0, 14));
    f.write("Order");
    f.press(key(Tab));
    assert_eq!(f.text(), "SELECT * FROM `Order Items`");
}

#[test]
fn acceptance_is_one_undo_step_after_the_typed_word() {
    let mut f = Fixture::conventional("");
    f.write("sel");
    f.press(key(Tab));
    f.press(ctrl('z'));
    assert_eq!(f.text(), "sel");
}

#[test]
fn backspace_updates_an_open_list_and_does_not_open_a_closed_one() {
    let mut f = Fixture::conventional("");
    f.write("sele");
    assert_eq!(f.labels(), ["select"]);
    f.press(key(Backspace));
    assert_eq!(f.labels(), ["select"]);
    f.press(key(Esc));
    f.press(key(Backspace));
    assert!(f.editor.suggestions().is_none());
}

#[test]
fn moving_the_cursor_closes_the_list() {
    let mut f = Fixture::conventional("");
    f.write("sel");
    f.press(key(Left));
    assert!(f.editor.suggestions().is_none());
}

#[test]
fn shift_arrow_closes_the_list() {
    let mut f = Fixture::conventional("");
    f.write("sel");
    f.press(shift(Left));
    assert!(f.editor.suggestions().is_none());
}

#[test]
fn a_space_and_a_comma_close_the_list() {
    let mut f = Fixture::conventional("");
    f.write("sel ");
    assert!(f.editor.suggestions().is_none());
    let mut f = Fixture::conventional("SELECT i FROM users");
    f.editor.set_cursor(Index2::new(0, 8));
    f.write("d");
    f.write(",");
    assert!(f.editor.suggestions().is_none());
}

#[test]
fn the_list_stays_closed_in_strings_and_comments() {
    let mut f = Fixture::conventional("");
    f.write("-- sel");
    assert!(f.editor.suggestions().is_none());
    let mut f = Fixture::conventional("");
    f.write("SELECT 'sel");
    assert!(f.editor.suggestions().is_none());
}

#[test]
fn a_paste_closes_the_list() {
    let mut f = Fixture::conventional("");
    f.write("sel");
    f.editor.on_paste("x");
    assert!(f.editor.suggestions().is_none());
    assert_eq!(f.text(), "selx");
}

#[test]
fn without_a_catalog_keywords_still_appear() {
    let mut f = Fixture::conventional("");
    f.catalog = sqln_core::catalog::Catalog::default();
    f.write("sel");
    assert_eq!(f.labels(), ["select"]);
}

#[test]
fn multibyte_text_before_the_cursor_keeps_the_acceptance_correct() {
    let mut f = Fixture::conventional("SELECT 'ação', ");
    f.editor.set_cursor(Index2::new(0, 15));
    f.write("disti");
    f.press(key(Tab));
    assert_eq!(f.text(), "SELECT 'ação', distinct");
}

#[test]
fn a_later_line_keeps_the_acceptance_correct() {
    let mut f = Fixture::conventional("SELECT 1;\n\nSELECT * FROM ");
    f.editor.set_cursor(Index2::new(2, 14));
    f.write("use");
    f.press(key(Tab));
    assert_eq!(f.text(), "SELECT 1;\n\nSELECT * FROM users");
}

#[test]
fn missing_columns_reach_the_application_and_a_refresh_shows_them() {
    let mut f = Fixture::conventional("SELECT  FROM users u");
    f.catalog.schemas[0].relations[0].columns = Columns::NotLoaded;
    f.editor.set_cursor(Index2::new(0, 7));
    f.write("u.");
    assert!(f.editor.suggestions().is_none());
    assert_eq!(
        f.editor.take_missing_columns(),
        [RelationRef {
            schema: "public".to_owned(),
            relation: "users".to_owned(),
        }]
    );

    f.press(ctrl(' '));
    f.catalog.schemas[0].relations[0].columns = Columns::Loaded(vec!["id".to_owned()]);
    f.press(ctrl(' '));
    assert_eq!(f.labels(), ["id"]);
}

/// A fixture whose `users` table has no columns yet, with the cursor in insert mode
/// after `SELECT `.
fn waiting_fixture(keyboard: KeyboardMode) -> Fixture {
    let mut f = Fixture::new("SELECT  FROM users u", keyboard);
    f.catalog.schemas[0].relations[0].columns = Columns::NotLoaded;
    f.editor.set_cursor(Index2::new(0, 7));
    if keyboard == KeyboardMode::Vim {
        f.write("i");
    }
    f.write("u.");
    f
}

#[test]
fn an_empty_list_waits_for_columns_until_they_arrive() {
    for keyboard in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut f = waiting_fixture(keyboard);
        assert!(f.editor.suggestions().is_none());
        assert_eq!(f.editor.waiting(), Some("users"));
        f.write("n");
        f.press(key(Backspace));
        assert_eq!(
            f.editor.waiting(),
            Some("users"),
            "Backspace keeps the wait"
        );
        f.catalog.schemas[0].relations[0].columns = Columns::Loaded(vec!["id".to_owned()]);
        f.editor.refresh_suggestions(Some(&f.catalog));
        assert_eq!(f.labels(), ["id"]);
        assert_eq!(f.editor.waiting(), None);
    }
}

#[test]
fn keys_pass_through_the_waiting_note_and_close_it() {
    for keyboard in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut f = waiting_fixture(keyboard);
        f.press(key(Enter));
        assert_eq!(f.text(), "SELECT u.\n FROM users u", "Enter writes a line");
        assert_eq!(f.editor.waiting(), None);

        let mut f = waiting_fixture(keyboard);
        f.press(key(Tab));
        assert_ne!(f.text(), "SELECT u. FROM users u", "Tab is not captured");
        assert_eq!(f.editor.waiting(), None);

        let mut f = waiting_fixture(keyboard);
        f.press(key(Left));
        assert_eq!(f.editor.waiting(), None);

        let mut f = waiting_fixture(keyboard);
        f.press(key(Esc));
        assert_eq!(f.editor.waiting(), None);
    }
}

#[test]
fn a_failed_read_stops_the_wait_without_a_later_list() {
    let mut f = waiting_fixture(KeyboardMode::Conventional);
    let other = RelationRef {
        schema: "public".to_owned(),
        relation: "orders".to_owned(),
    };
    f.editor.stop_waiting(&other);
    assert_eq!(f.editor.waiting(), Some("users"), "another relation failed");
    f.editor.stop_waiting(&RelationRef {
        schema: "public".to_owned(),
        relation: "users".to_owned(),
    });
    assert_eq!(f.editor.waiting(), None);
    f.catalog.schemas[0].relations[0].columns = Columns::Loaded(vec!["id".to_owned()]);
    f.editor.refresh_suggestions(Some(&f.catalog));
    assert!(f.editor.suggestions().is_none());
}
