//! "Copy as" from the grid of a table tab and of a console.

use super::*;
use sqln::text;

fn open_copy_as(f: &mut Fixture) {
    f.code(KeyCode::Char('C'));
    f.assert_sees("Copy as");
}

fn choose(f: &mut Fixture, down: usize) {
    for _ in 0..down {
        f.code(KeyCode::Down);
    }
    f.code(KeyCode::Enter);
}

fn clipboard(f: &Fixture) -> String {
    f.clipboard.borrow().text.clone()
}

#[test]
fn a_table_tab_copies_an_insert_and_an_in_list() {
    let (mut f, _recorder) = Fixture::recorded(Recorder {
        rows: 3,
        ..Recorder::default()
    });
    f.open_table("users");
    open_copy_as(&mut f);
    let screen = f.screen_at(80, 24);
    for format in [
        "CSV",
        "JSON",
        "Markdown table",
        "SQL INSERT",
        "IN (...) list",
    ] {
        assert!(screen.contains(format), "{format}\n{screen}");
    }
    choose(&mut f, 3);
    assert_eq!(
        clipboard(&f),
        "INSERT INTO \"public\".\"users\" (\"id\") VALUES (0);\n"
    );
    f.assert_sees(text::COPIED);
    f.press(shift(KeyCode::Down));
    f.press(shift(KeyCode::Down));
    open_copy_as(&mut f);
    choose(&mut f, 4);
    assert_eq!(clipboard(&f), "(0, 1, 2)");
}

#[test]
fn a_console_result_copies_an_insert_with_a_name_to_replace() {
    let mut f = Fixture::sqlite("copy-as-console", "", Settings::default());
    f.type_text("SELECT 1 AS a, NULL AS b");
    f.code(KeyCode::F(5));
    f.pump_until(|f| {
        f.app
            .console()
            .results
            .first()
            .is_some_and(|result| !result.table.rows.is_empty())
    });
    f.prefix('j');
    open_copy_as(&mut f);
    choose(&mut f, 3);
    assert_eq!(
        clipboard(&f),
        "INSERT INTO table_name (\"a\") VALUES (1);\n"
    );
    f.assert_sees(text::COPY_PLACEHOLDER_NOTICE);
}
