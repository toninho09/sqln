// The order of the focus of the import dialog: each section of each dialect.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use sqln_sql::sql::Dialect;
use sqln_store::store::choices::ImportChoices;
use sqln_ui::import_form::{Field, ImportForm, ImportTable, Section, TableColumn};

fn form(dialect: Dialect) -> ImportForm {
    let table = ImportTable {
        name: "t".to_owned(),
        table: "t".to_owned(),
        dialect,
        columns: vec![TableColumn {
            name: "id".to_owned(),
            data_type: "integer".to_owned(),
        }],
        schema: "public".to_owned(),
    };
    ImportForm::new(table, &ImportChoices::default(), "stamp")
}

/// Presses `Tab` from the sidebar until the focus comes back to it, and returns the
/// fields that it visited, the sidebar first.
fn tab_order(form: &mut ImportForm) -> Vec<Field> {
    form.focus = Field::Sections;
    let mut order = vec![Field::Sections];
    for _ in 0..32 {
        form.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE), false);
        if form.focus == Field::Sections {
            return order;
        }
        order.push(form.focus);
    }
    panic!("the focus never returned to the sidebar: {order:?}");
}

#[test]
fn tab_visits_the_fields_of_each_section_in_the_order_of_the_window() {
    for dialect in [
        Dialect::Postgres,
        Dialect::MySql,
        Dialect::Sqlite,
        Dialect::DuckDb,
        Dialect::ClickHouse,
        Dialect::Elasticsearch,
    ] {
        for (index, section) in Section::ALL.into_iter().enumerate() {
            let mut f = form(dialect);
            f.open_section(index);
            let mut expected = vec![Field::Sections];
            expected.extend(f.fields());
            expected.extend([Field::Import, Field::Cancel]);
            assert_eq!(tab_order(&mut f), expected, "{dialect:?} {section:?}");
        }
    }
}

#[test]
fn the_first_tab_of_the_columns_section_reaches_the_list_of_columns() {
    for dialect in [Dialect::Postgres, Dialect::MySql, Dialect::Sqlite] {
        let mut f = form(dialect);
        f.open_section(
            Section::ALL
                .iter()
                .position(|s| *s == Section::Columns)
                .unwrap(),
        );
        f.focus = Field::Sections;
        f.on_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE), false);
        assert_eq!(f.focus, Field::Columns, "{dialect:?}");
    }
}

#[test]
fn shift_tab_walks_the_same_fields_backwards() {
    let mut f = form(Dialect::Postgres);
    f.open_section(2);
    let forward = tab_order(&mut f);
    f.focus = Field::Sections;
    let mut backward = vec![Field::Sections];
    for _ in 0..forward.len() - 1 {
        f.on_key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::NONE), false);
        backward.push(f.focus);
    }
    backward[1..].reverse();
    assert_eq!(backward, forward);
}
