//! The catalog, the keys screen, and the theme.

use super::*;

#[test]
fn suggestions_use_the_real_catalog_and_load_columns_on_demand() {
    let setup =
        "CREATE TABLE users(id, full_name); CREATE VIEW names AS SELECT full_name FROM users;";
    let mut f = Fixture::with(
        "catalog",
        KeyboardMode::Conventional,
        Settings::default(),
        setup,
    );
    f.type_text("SELECT * FROM us");
    f.pump_until(|f| f.sees("tbl users"));

    f.press(key(KeyCode::Tab));
    assert_eq!(f.app.console_mut().editor.text(), "SELECT * FROM users");

    f.type_text(" u WHERE u.");
    f.pump_until(|f| f.sees("col full_name"));
    f.assert_sees("col id");
}

#[test]
fn ddl_in_the_application_updates_the_catalog() {
    let mut f = Fixture::with(
        "catalog-ddl",
        KeyboardMode::Conventional,
        Settings::default(),
        "CREATE TABLE first_table(a);",
    );
    f.type_text("SELECT * FROM fir");
    f.pump_until(|f| f.sees("tbl first_table"));
    f.run_script("CREATE TABLE second_table(a);");
    f.select_all_and_write("SELECT * FROM ");
    f.type_text("sec");
    f.pump_until(|f| f.sees("tbl second_table"));
}

#[test]
fn the_keys_screen_opens_and_closes() {
    let mut f = Fixture::new("keys");
    f.press(key(KeyCode::F(1)));
    for _ in sqln::ui::text::GUIDE {
        f.press(key(KeyCode::Tab));
    }
    f.assert_sees("Run the selection");
    f.press(key(KeyCode::Esc));
    assert!(!f.sees("Run the selection"));
    f.prefix('?');
    for _ in sqln::ui::text::GUIDE {
        f.press(key(KeyCode::Tab));
    }
    f.assert_sees("Run the selection");
}

#[test]
fn the_plain_theme_has_no_color_on_the_full_screen() {
    use ratatui::style::Color;
    let mut f = Fixture::new("plain");
    f.run_script("SELECT 1, 'a', NULL; SELECT * FROM missing;");
    for cell in f.buffer().content() {
        assert_eq!((cell.fg, cell.bg), (Color::Reset, Color::Reset), "{cell:?}");
    }
}
