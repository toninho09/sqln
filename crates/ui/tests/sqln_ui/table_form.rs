//! The drawing of the table form: its sections at 80×24, the places of the mouse, and the
//! scroll that keeps the focus on the screen.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};
use sqln_exec::compare::schema::{Column, Index, SchemaModel, Table};
use sqln_exec::compare::table_form::{Section, TableForm};
use sqln_sql::sql::Dialect;
use sqln_ui::ui::table_form::{TableFormLayout, draw_table_form};
use sqln_ui::ui::theme::Theme;

fn form(columns: usize) -> TableForm {
    let table = Table {
        name: "orders".to_owned(),
        columns: (0..columns)
            .map(|place| Column {
                name: format!("c{place}"),
                ty: "integer".to_owned(),
                nullable: place > 0,
                ..Column::default()
            })
            .collect(),
        primary: vec!["c0".to_owned()],
        indexes: vec![Index {
            name: "orders_c1".to_owned(),
            unique: true,
            parts: vec!["c1".to_owned()],
            definition: "btree (c1)".to_owned(),
        }],
        ..Table::default()
    };
    let model = SchemaModel {
        dialect: Dialect::Postgres,
        schema: "public".to_owned(),
        tables: [("orders".to_owned(), table)].into(),
    };
    TableForm::alter(model, "orders").expect("table orders")
}

fn screen(form: &TableForm) -> (String, TableFormLayout) {
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    let mut layout = None;
    terminal
        .draw(|frame| layout = Some(draw_table_form(frame, form, &Theme::plain())))
        .unwrap();
    let buffer = terminal.backend().buffer();
    let mut text = String::new();
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            text.push_str(buffer[(x, y)].symbol());
        }
        text.push('\n');
    }
    (text, layout.expect("drawn"))
}

#[test]
fn the_form_shows_each_section_and_the_buttons_at_80_by_24() {
    let form = form(2);
    let (text, layout) = screen(&form);
    for part in [
        "Alter table orders",
        "Columns",
        "Name",
        "Type",
        "NULL",
        "c0",
        "c1",
        "integer",
        "Indexes",
        "orders_c1",
        "Foreign keys",
        "(none: press a to add)",
        "Write DDL",
        "Close",
    ] {
        assert!(text.contains(part), "no {part:?} in\n{text}");
    }
    let (section, row, cell, area) = layout
        .cells
        .iter()
        .find(|(section, row, cell, _)| (*section, *row, *cell) == (Section::Columns, 1, 0))
        .copied()
        .expect("the name cell of c1");
    assert_eq!(
        layout.cell_at(area.x, area.y),
        Some((section, row, cell)),
        "a click on a cell finds it"
    );
    assert!(
        layout.cell_at(0, 0).is_none(),
        "the screen outside the form has no cell"
    );
}

#[test]
fn the_form_scrolls_to_keep_the_focus_on_the_screen() {
    let mut form = form(40);
    for _ in 0..39 {
        form.on_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE), false);
    }
    assert_eq!((form.section, form.row), (Section::Columns, 39));
    let (text, layout) = screen(&form);
    assert!(text.contains("c39"), "{text}");
    assert!(
        !text.contains(" c1 "),
        "the first columns leave the screen\n{text}"
    );
    assert!(
        layout
            .cells
            .iter()
            .any(|(section, row, _, _)| (*section, *row) == (Section::Columns, 39))
    );
    assert!(text.contains("Write DDL"), "the buttons stay\n{text}");
}
