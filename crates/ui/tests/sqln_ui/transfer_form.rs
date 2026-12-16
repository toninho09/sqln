//! The transfer dialog: the key field of an upsert.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use sqln_exec::transfer::Mode;
use sqln_ui::transfer_form::{Field, Source, Target, TransferForm};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn form() -> TransferForm {
    TransferForm::new(
        Source {
            name: "q".to_owned(),
            columns: 2,
            rows: 1,
        },
        vec![Target {
            id: 1,
            name: "db".to_owned(),
            schema: "public".to_owned(),
        }],
    )
}

#[test]
fn only_an_upsert_shows_the_key_and_an_empty_key_is_the_primary_key() {
    let mut form = form();
    assert!(!form.stops().contains(&Field::Key));
    form.focus = Field::Mode;
    form.on_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
    assert_eq!(form.mode, Mode::Upsert);
    assert!(form.stops().contains(&Field::Key));
    assert!(form.key_columns().is_empty());
    form.focus = Field::Key;
    form.paste(" code , region ");
    assert_eq!(form.key_columns(), ["code", "region"]);
    // An insert ignores the key that the field keeps.
    form.focus = Field::Mode;
    form.on_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
    assert_eq!(form.mode, Mode::Insert);
    assert!(form.key_columns().is_empty());
}

#[test]
fn the_key_list_marks_target_columns_and_writes_them_in_the_field() {
    let mut form = form();
    form.focus = Field::Mode;
    form.on_key(key(KeyCode::Right));
    let relation = sqln_core::catalog::RelationRef {
        schema: "main".to_owned(),
        relation: "dest".to_owned(),
    };
    let connection = form.current().unwrap().id;
    form.open_key_list(connection, relation.clone(), None);
    assert!(form.key_list.as_ref().unwrap().loading);
    // A reply for another table does not fill the list.
    let other = sqln_core::catalog::RelationRef {
        schema: "main".to_owned(),
        relation: "other".to_owned(),
    };
    form.fill_key_list(connection, &other, vec!["x".to_owned()]);
    assert!(form.key_list.as_ref().unwrap().loading);
    form.fill_key_list(
        connection,
        &relation,
        vec!["id".to_owned(), "code".to_owned()],
    );
    assert!(!form.key_list.as_ref().unwrap().loading);
    form.on_key(key(KeyCode::Down));
    form.on_key(key(KeyCode::Char(' ')));
    form.on_key(key(KeyCode::Enter));
    assert!(form.key_list.is_none());
    assert_eq!(form.key_columns(), vec!["code".to_owned()]);
}
