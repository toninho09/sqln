//! The table form: keys change the model of a table, and the script of the changes runs on
//! a SQLite file and keeps its rows.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use sqln_core::grid::{Row, Value};
use sqln_core::text;
use sqln_exec::compare::schema::build;
use sqln_exec::compare::table_form::{Request, Section, TableForm};
use sqln_sql::sql::Dialect;

use super::compare_schema::{column, model, open, read, table};

fn press(form: &mut TableForm, code: KeyCode) -> Request {
    form.on_key(KeyEvent::new(code, KeyModifiers::NONE), false)
}

fn with(form: &mut TableForm, code: KeyCode, modifiers: KeyModifiers) -> Request {
    form.on_key(KeyEvent::new(code, modifiers), false)
}

/// Replaces the text in edit and keeps it.
fn type_text(form: &mut TableForm, value: &str) {
    let old = form.edit.as_ref().expect("an edit").text().chars().count();
    for _ in 0..old {
        press(form, KeyCode::Backspace);
    }
    for character in value.chars() {
        press(form, KeyCode::Char(character));
    }
    press(form, KeyCode::Enter);
}

/// Opens the text cell of the focus and writes the value.
fn edit_cell(form: &mut TableForm, value: &str) {
    press(form, KeyCode::Enter);
    type_text(form, value);
}

fn write(form: &mut TableForm) -> String {
    match with(form, KeyCode::Char('s'), KeyModifiers::CONTROL) {
        Request::Write(script) => script,
        other => panic!("no script: {other:?}, {:?}", form.message),
    }
}

#[test]
fn keys_rename_a_column_and_add_a_column_an_index_and_a_foreign_key() {
    let database = open(
        "CREATE TABLE parent (id INTEGER PRIMARY KEY);
         CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT, qty INTEGER);
         INSERT INTO parent VALUES (1);
         INSERT INTO t VALUES (1, 'a', 2);",
    );
    let mut form = TableForm::alter(read(&database), "t").expect("table t");
    assert_eq!(
        (form.section, form.row, form.cell),
        (Section::Columns, 0, 0)
    );

    press(&mut form, KeyCode::Down);
    edit_cell(&mut form, "title");
    press(&mut form, KeyCode::Char('a'));
    assert_eq!(form.row, 3, "a new column of a table comes at the end");
    type_text(&mut form, "parent_id");
    press(&mut form, KeyCode::Right);
    edit_cell(&mut form, "INTEGER");

    press(&mut form, KeyCode::Tab);
    assert_eq!(form.section, Section::Indexes);
    press(&mut form, KeyCode::Char('a'));
    assert_eq!(form.indexes[0].name, "ix_t_1");
    type_text(&mut form, "title, qty");

    press(&mut form, KeyCode::Tab);
    assert_eq!(form.section, Section::Foreign);
    press(&mut form, KeyCode::Char('a'));
    type_text(&mut form, "parent_id");
    press(&mut form, KeyCode::Right);
    edit_cell(&mut form, "parent");
    press(&mut form, KeyCode::Right);
    edit_cell(&mut form, "id");
    press(&mut form, KeyCode::Right);
    press(&mut form, KeyCode::Char(' '));
    press(&mut form, KeyCode::Char(' '));
    assert_eq!(form.cell_text(Section::Foreign, 0, 4), "CASCADE");

    let script = write(&mut form);
    assert!(
        script.contains("RENAME COLUMN \"name\" TO \"title\""),
        "{script}"
    );
    database.execute_batch(&script).unwrap_or_else(|error| {
        panic!("the script runs: {error}\n{script}");
    });
    let after = read(&database);
    let table = &after.tables["t"];
    let names: Vec<&str> = table.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["id", "title", "qty", "parent_id"]);
    assert_eq!(table.indexes[0].parts, ["title", "qty"]);
    let key = table
        .constraints
        .iter()
        .find(|constraint| constraint.target.is_some())
        .expect("a foreign key");
    assert!(key.definition.contains("CASCADE"), "{}", key.definition);
    let title: String = database
        .query_row("SELECT title FROM t", [], |row| row.get(0))
        .expect("row");
    assert_eq!(title, "a");
}

#[test]
fn a_rename_also_changes_the_lists_of_the_indexes() {
    let database = open(
        "CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT);
         CREATE INDEX t_name ON t (name);",
    );
    let mut form = TableForm::alter(read(&database), "t").expect("table t");
    press(&mut form, KeyCode::Down);
    edit_cell(&mut form, "title");
    assert_eq!(form.indexes[0].columns, "title");
}

#[test]
fn an_empty_name_keeps_the_column_in_the_lists_until_its_new_name() {
    let database = open(
        "CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT);
         CREATE INDEX t_name ON t (name);",
    );
    let mut form = TableForm::alter(read(&database), "t").expect("table t");
    press(&mut form, KeyCode::Down);
    edit_cell(&mut form, "");
    assert_eq!(form.columns[1].name, "");
    assert_eq!(form.indexes[0].columns, "name");

    edit_cell(&mut form, "title");
    assert_eq!(form.indexes[0].columns, "title");
}

#[test]
fn keys_write_a_new_table_with_its_key() {
    let mut form = TableForm::new_table(Dialect::Sqlite, "main");
    assert_eq!(form.section, Section::Name);
    edit_cell(&mut form, "items");
    press(&mut form, KeyCode::Down);
    assert_eq!(form.section, Section::Columns);
    press(&mut form, KeyCode::Char('a'));
    type_text(&mut form, "id");
    press(&mut form, KeyCode::Right);
    edit_cell(&mut form, "INTEGER");
    press(&mut form, KeyCode::Right);
    press(&mut form, KeyCode::Right);
    press(&mut form, KeyCode::Char(' '));
    assert_eq!(
        form.cell_text(Section::Columns, 0, 2),
        "[ ]",
        "a key column is NOT NULL"
    );
    press(&mut form, KeyCode::Char('a'));
    type_text(&mut form, "label");
    press(&mut form, KeyCode::Right);
    edit_cell(&mut form, "TEXT");
    with(&mut form, KeyCode::Up, KeyModifiers::ALT);
    assert_eq!(
        form.columns[0].name, "label",
        "a new table moves its columns"
    );
    with(&mut form, KeyCode::Down, KeyModifiers::ALT);

    let script = write(&mut form);
    let database = open("");
    database.execute_batch(&script).unwrap_or_else(|error| {
        panic!("the script runs: {error}\n{script}");
    });
    let table = &read(&database).tables["items"];
    assert_eq!(table.primary, ["id"]);
    assert_eq!(table.columns[1].name, "label");
}

#[test]
fn the_form_explains_each_refusal_and_asks_before_it_discards_changes() {
    let database = open("CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT);");
    let mut form = TableForm::alter(read(&database), "t").expect("table t");
    // SQLite reads its INTEGER PRIMARY KEY with NULL; the form shows the key without it.
    assert_eq!(form.cell_text(Section::Columns, 0, 2), "[ ]");

    with(&mut form, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(form.message.as_deref(), Some(text::TABLE_FORM_NO_CHANGE));
    with(&mut form, KeyCode::Down, KeyModifiers::ALT);
    assert_eq!(form.message.as_deref(), Some(text::TABLE_FORM_NO_REORDER));

    // A column cannot take the old name of another column in the same script.
    edit_cell(&mut form, "name");
    press(&mut form, KeyCode::Down);
    edit_cell(&mut form, "other");
    with(&mut form, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(
        form.message.as_deref(),
        Some(text::table_form_old_name("name").as_str())
    );

    assert!(matches!(press(&mut form, KeyCode::Esc), Request::Stay));
    assert_eq!(form.message.as_deref(), Some(text::TABLE_FORM_DISCARD));
    assert!(matches!(press(&mut form, KeyCode::Esc), Request::Close));
}

#[test]
fn a_column_cannot_take_the_name_of_a_removed_column() {
    let database = open("CREATE TABLE t (a INTEGER, b TEXT);");
    let mut form = TableForm::alter(read(&database), "t").expect("table t");
    press(&mut form, KeyCode::Down);
    press(&mut form, KeyCode::Char('d'));
    assert_eq!(form.columns.len(), 1);
    edit_cell(&mut form, "b");
    with(&mut form, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(
        form.message.as_deref(),
        Some(text::table_form_removed_name("b").as_str())
    );
}

#[test]
fn a_sqlite_foreign_key_shows_no_name_and_refusals_name_it_by_its_place() {
    let database = open(
        "CREATE TABLE parent (id INTEGER PRIMARY KEY);
         CREATE TABLE t (id INTEGER PRIMARY KEY, parent_id INTEGER REFERENCES parent (id));",
    );
    let mut form = TableForm::alter(read(&database), "t").expect("table t");
    assert_eq!(
        form.cell_text(Section::Foreign, 0, 0),
        text::TABLE_FORM_NO_KEY_NAME
    );
    // The hidden number of the key matches the key of the database: no change.
    with(&mut form, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(form.message.as_deref(), Some(text::TABLE_FORM_NO_CHANGE));

    press(&mut form, KeyCode::Tab);
    press(&mut form, KeyCode::Tab);
    assert_eq!(form.section, Section::Foreign);
    press(&mut form, KeyCode::Enter);
    assert!(form.edit.is_none(), "the name cell does not open");
    assert_eq!(
        form.message.as_deref(),
        Some(text::TABLE_FORM_KEY_NAME_REFUSED)
    );

    press(&mut form, KeyCode::Right);
    press(&mut form, KeyCode::Right);
    edit_cell(&mut form, "");
    with(&mut form, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(
        form.message.as_deref(),
        Some(text::table_form_no_target(&text::table_form_key_place(1)).as_str())
    );
}

#[test]
fn an_edit_that_keeps_the_text_is_not_a_change() {
    let database = open("CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT)");
    let mut form = TableForm::alter(read(&database), "t").expect("table t");
    press(&mut form, KeyCode::Down);
    assert_eq!(
        press(&mut form, KeyCode::Enter),
        Request::Stay,
        "the edit opens"
    );
    assert_eq!(
        press(&mut form, KeyCode::Enter),
        Request::Stay,
        "the edit closes"
    );
    assert_eq!(
        press(&mut form, KeyCode::Esc),
        Request::Close,
        "the same text is no change"
    );

    // A new text still asks before it closes.
    let mut form = TableForm::alter(read(&database), "t").expect("table t");
    press(&mut form, KeyCode::Down);
    edit_cell(&mut form, "title");
    assert_eq!(press(&mut form, KeyCode::Esc), Request::Stay);
    assert_eq!(
        form.message.as_deref(),
        Some(text::TABLE_FORM_DISCARD),
        "the discard message is kept"
    );
    assert_eq!(press(&mut form, KeyCode::Esc), Request::Close);
}

#[test]
fn the_vim_keys_move_only_in_vim_mode() {
    let database = open("CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT)");
    let mut form = TableForm::alter(read(&database), "t").expect("table t");
    press(&mut form, KeyCode::Char('j'));
    assert_eq!(form.row, 0, "`j` does not move without Vim mode");
    press(&mut form, KeyCode::Down);
    assert_eq!(form.row, 1, "the arrows move in each mode");

    form.on_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::NONE), true);
    assert_eq!(form.row, 0, "`k` moves in Vim mode");
    form.on_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE), true);
    assert_eq!(form.cell, 1, "`l` moves in Vim mode");
}

#[test]
fn a_target_in_quotes_keeps_its_name_without_the_quotes() {
    let parent = || table("parent", vec![column("id", "int", false)], &["id"]);
    let own = || {
        table(
            "t",
            vec![column("id", "int", false), column("parent_id", "int", true)],
            &["id"],
        )
    };
    let mut form = TableForm::alter(
        model(Dialect::Postgres, "public", vec![parent(), own()]),
        "t",
    )
    .expect("table t");
    press(&mut form, KeyCode::Tab);
    press(&mut form, KeyCode::Tab);
    assert_eq!(form.section, Section::Foreign);
    press(&mut form, KeyCode::Char('a'));
    type_text(&mut form, "parent_id");
    press(&mut form, KeyCode::Right);
    // The form writes the target with the quotes of the database.
    edit_cell(&mut form, "\"sales\".\"parent\"");
    press(&mut form, KeyCode::Right);
    edit_cell(&mut form, "id");
    let script = write(&mut form);
    assert!(
        script.contains("REFERENCES \"sales\".\"parent\""),
        "{script}"
    );
    assert!(!script.contains("\"\""), "{script}");

    // A name in quotes can contain a dot.
    let database = open(
        "CREATE TABLE \"a.b\" (id INTEGER PRIMARY KEY);
         CREATE TABLE t (id INTEGER PRIMARY KEY, parent_id INTEGER);",
    );
    let mut form = TableForm::alter(read(&database), "t").expect("table t");
    press(&mut form, KeyCode::Tab);
    press(&mut form, KeyCode::Tab);
    press(&mut form, KeyCode::Char('a'));
    type_text(&mut form, "parent_id");
    press(&mut form, KeyCode::Right);
    edit_cell(&mut form, "\"a.b\"");
    press(&mut form, KeyCode::Right);
    edit_cell(&mut form, "id");
    let script = write(&mut form);
    assert!(script.contains("REFERENCES \"a.b\""), "{script}");
    assert!(!script.contains("\"a\".\"b\""), "{script}");
}

#[test]
fn a_mysql_index_of_columns_changes_in_the_form() {
    // The rows of the catalog of MySQL: the columns, the constraints, and the indexes.
    let row = |cells: &[&str]| -> Row {
        cells
            .iter()
            .map(|cell| {
                if cell.is_empty() {
                    Value::Null
                } else {
                    Value::Text(cell)
                }
            })
            .collect()
    };
    let model = build(
        Dialect::MySql,
        "app",
        &[
            vec![
                row(&["t", "id", "int", "NO", "", "", "", "1", "", ""]),
                row(&["t", "name", "varchar(50)", "YES", "", "", "", "2", "", ""]),
            ],
            vec![],
            vec![row(&[
                "t",
                "ix_t_name",
                "no",
                "1",
                "name",
                "BTREE",
                "",
                "",
                "",
            ])],
        ],
    );
    let mut form = TableForm::alter(model, "t").expect("table t");
    press(&mut form, KeyCode::Tab);
    assert_eq!(form.section, Section::Indexes);
    press(&mut form, KeyCode::Right);
    press(&mut form, KeyCode::Right);
    edit_cell(&mut form, "id");
    // A simple index is not complex: the form writes its change.
    let script = write(&mut form);
    assert!(script.contains("ix_t_name"), "{script}");
}
