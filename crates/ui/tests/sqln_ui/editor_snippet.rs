use crossterm::event::KeyCode::{BackTab, Esc, Left, Tab};
use edtui::Index2;
use sqln_testkit::{Fixture, key};

#[test]
fn tab_selects_each_field_of_a_snippet_in_number_order() {
    let mut f = Fixture::conventional("");
    assert!(
        f.editor
            .insert_snippet("SELECT ${2:*} FROM ${1:orders} WHERE ${0}")
    );
    assert_eq!(f.text(), "SELECT * FROM orders WHERE ");
    assert_eq!(f.selected().as_deref(), Some("orders"));
    f.press(key(Tab));
    assert_eq!(f.selected().as_deref(), Some("*"));
    f.press(key(BackTab));
    assert_eq!(f.selected().as_deref(), Some("orders"));
    f.press(key(Tab));
    f.press(key(Tab));
    // Field 0 is the last stop: the cursor goes to its place.
    assert_eq!(f.editor.cursor(), Index2::new(0, 27));
    // Tab on the last stop ends the fields, so the next Tab indents.
    f.press(key(Tab));
    assert_eq!(f.text(), "SELECT * FROM orders WHERE ");
    f.press(key(Tab));
    assert_ne!(f.text(), "SELECT * FROM orders WHERE ", "the fields ended");
}

/// Returns true when `Tab` changes the text, so no field takes it.
fn tab_indents(f: &mut Fixture) -> bool {
    let before = f.text();
    f.press(key(Tab));
    f.text() != before
}

#[test]
fn typing_in_a_field_moves_the_later_fields() {
    let mut f = Fixture::conventional("");
    f.editor
        .insert_snippet("SELECT ${2:*} FROM ${1:t} LIMIT ${3:10}");
    f.write("9");
    assert_eq!(f.text(), "SELECT * FROM 9 LIMIT 10");
    f.press(key(Tab));
    assert_eq!(f.selected().as_deref(), Some("*"));
    f.write("8");
    f.press(key(Tab));
    assert_eq!(f.selected().as_deref(), Some("10"));
    assert_eq!(f.text(), "SELECT 8 FROM 9 LIMIT 10");
}

#[test]
fn esc_or_a_move_out_of_the_field_ends_the_fields() {
    let mut f = Fixture::conventional("");
    f.editor.insert_snippet("a ${1:b} c ${2:d}");
    f.press(key(Esc));
    f.press(key(Tab));
    assert_ne!(f.selected().as_deref(), Some("d"), "Tab goes to no field");
    f.editor.insert_snippet(" ${1:x}");
    f.press(key(Left));
    f.press(key(Left));
    f.press(key(Left));
    assert!(tab_indents(&mut f));
}

#[test]
fn a_snippet_without_fields_keeps_its_dollar_text() {
    let mut f = Fixture::conventional("");
    assert!(!f.editor.insert_snippet("SELECT $1, $$x$$"));
    assert_eq!(f.text(), "SELECT $1, $$x$$");
}

#[test]
fn in_vim_mode_a_character_replaces_the_selected_field() {
    let mut f = Fixture::vim("");
    f.editor.insert_snippet("SELECT ${1:col} FROM ${2:t}");
    assert_eq!(f.selected().as_deref(), Some("col"));
    f.write("id");
    assert_eq!(f.text(), "SELECT id FROM t");
    f.press(key(Tab));
    assert_eq!(f.selected().as_deref(), Some("t"));
}
