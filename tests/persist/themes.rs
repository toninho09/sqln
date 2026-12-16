//! Themes, icons, and custom themes.

use super::*;

impl Session {
    /// Opens the settings on the section of the themes, with the focus on the theme.
    /// The store has no project, so the scope is not a place of the focus.
    pub(super) fn open_theme_settings(&mut self) {
        self.prefix(',');
        let section = SECTIONS
            .iter()
            .position(|section| section.fields.contains(&SettingsField::Theme))
            .unwrap();
        for _ in 0..section {
            self.code(KeyCode::Down);
        }
        self.code(KeyCode::Tab);
    }

    /// Returns the background of the explorer. The dialog does not cover this cell.
    fn panel_color(&mut self) -> Color {
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        terminal.draw(|frame| self.app.draw(frame)).unwrap();
        terminal.backend().buffer()[(1, 20)].bg
    }
}

fn theme_panel(name: ThemeName) -> Color {
    Theme::named(&name, |_| None, ColorEnv::default())
        .panel
        .bg
        .unwrap()
}

#[test]
fn the_settings_show_a_theme_at_once_and_a_cancel_brings_back_the_saved_theme() {
    if ColorEnv::read().no_color {
        return;
    }
    let (store, _) = reopening_store("p-theme-preview", r#"{"theme":"gruvbox"}"#);
    let mut session = Session::start(&store);
    assert_eq!(session.panel_color(), theme_panel(ThemeName::Gruvbox));
    session.open_theme_settings();
    session.assert_sees("< Gruvbox >");
    session.code(KeyCode::Right);
    session.assert_sees("< Nord >");
    assert_eq!(session.panel_color(), theme_panel(ThemeName::Nord));
    session.code(KeyCode::Esc);
    session.assert_not_sees("Default theme");
    assert_eq!(session.panel_color(), theme_panel(ThemeName::Gruvbox));
    let text = fs::read_to_string(store.global.config_file()).unwrap();
    assert!(text.contains("gruvbox"), "{text}");
}

#[test]
fn a_click_shows_a_theme_at_once_and_the_cancel_button_brings_back_the_saved_theme() {
    if ColorEnv::read().no_color {
        return;
    }
    let (store, _) = reopening_store("p-theme-mouse", r#"{"theme":"gruvbox"}"#);
    let mut session = Session::start(&store);
    session.open_theme_settings();
    session.click_text("< Gruvbox >");
    session.assert_sees("< Nord >");
    assert_eq!(session.panel_color(), theme_panel(ThemeName::Nord));
    session.click_text(" Cancel ");
    assert_eq!(session.panel_color(), theme_panel(ThemeName::Gruvbox));
}

#[test]
fn a_saved_theme_goes_to_the_file_and_comes_back_at_the_next_start() {
    if ColorEnv::read().no_color {
        return;
    }
    let (store, _) = reopening_store("p-theme-save", "{}");
    let mut session = Session::start(&store);
    session.open_theme_settings();
    session.assert_sees("Default: Auto");
    // `Left` goes from the first choice to the end of the list.
    let steps = ThemeName::ALL.len()
        - ThemeName::ALL
            .iter()
            .position(|name| *name == ThemeName::CatppuccinLatte)
            .unwrap();
    for _ in 0..steps {
        session.code(KeyCode::Left);
    }
    session.assert_sees("< Catppuccin Latte >");
    // Theme, Explorer side, Themes, New, Edit, and Delete come before the save.
    for _ in 0..6 {
        session.code(KeyCode::Tab);
    }
    session.code(KeyCode::Enter);
    session.assert_sees("settings are saved");
    assert_eq!(
        session.panel_color(),
        theme_panel(ThemeName::CatppuccinLatte)
    );
    let text = fs::read_to_string(store.global.config_file()).unwrap();
    assert!(text.contains("\"theme\": \"catppuccin-latte\""), "{text}");
    drop(session);

    let mut session = Session::start(&store);
    assert_eq!(
        session.panel_color(),
        theme_panel(ThemeName::CatppuccinLatte)
    );
}

/// A character without a color takes the color of the terminal, and that color can be
/// invisible on the background of a theme.
#[test]
fn a_theme_gives_a_color_to_each_character_of_the_screen() {
    if ColorEnv::read().no_color {
        return;
    }
    let (store, _) = reopening_store("p-theme-cells", r#"{"theme":"catppuccin-latte"}"#);
    let mut session = Session::start(&store);
    session.open_theme_settings();
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal.draw(|frame| session.app.draw(frame)).unwrap();
    for cell in terminal.backend().buffer().content() {
        if !cell.symbol().trim().is_empty() {
            assert!(matches!(cell.fg, Color::Rgb(..)), "{cell:?}");
            assert!(matches!(cell.bg, Color::Rgb(..)), "{cell:?}");
        }
    }
}

#[test]
fn the_theme_of_a_project_has_priority_over_a_change_of_the_global_theme() {
    use sqln::settings::{Field, SettingsForm};
    let left = KeyEvent::new(KeyCode::Left, KeyModifiers::NONE);
    let right = KeyEvent::new(KeyCode::Right, KeyModifiers::NONE);
    let global = Preferences::default();
    let project = Preferences {
        theme: Some(ThemeName::Gruvbox),
        ..Preferences::default()
    };
    let mut form = SettingsForm::new(global, Some(project));
    assert_eq!(form.saved_theme(), Some(ThemeName::Gruvbox));

    form.focus_on(Field::Theme);
    form.on_key(left, false);
    assert_eq!(form.saved_theme(), Some(ThemeName::CatppuccinLatte));

    // A change of the global scope does not change what a project shows.
    form.focus_on(Field::Scope);
    form.on_key(right, false);
    form.focus_on(Field::Theme);
    form.on_key(left, false);
    assert_eq!(form.saved_theme(), Some(ThemeName::Gruvbox));
}

fn themed_entry(id: &str, name: &str, file: &str, theme: &str) -> String {
    format!(r#"{{"id":"{id}","name":"{name}","kind":"sqlite","file":"{file}","theme":"{theme}"}}"#)
}

fn icon_entry(id: &str, name: &str, file: &str, icon: &str) -> String {
    format!(r#"{{"id":"{id}","name":"{name}","kind":"sqlite","file":"{file}","icon":"{icon}"}}"#)
}

/// Starts with one connection `prod` that has the skull icon, and returns the screen.
fn screen_with_icon(name: &str, preferences: &str) -> String {
    let (store, base) = global_only(name);
    let db = database(&base, "i", "").display().to_string();
    write_config(
        &store.global,
        preferences,
        &[icon_entry("g1", "prod", &db, "skull")],
    );
    Session::start(&store).screen()
}

#[test]
fn the_icon_of_a_connection_stands_before_its_name_and_the_engine_stays_after_it() {
    if ColorEnv::read().no_color {
        return;
    }
    let unicode = screen_with_icon("p-icon-unicode", r#"{"theme":"astrodark"}"#);
    assert!(unicode.contains("☠ prod  sq"), "{unicode}");
    assert!(!unicode.contains(Icons::unicode().database), "{unicode}");

    let logos = Icons::nerd().sqlite;
    let nerd = screen_with_icon("p-icon-nerd", r#"{"theme":"astrodark","icons":"nerd"}"#);
    assert!(nerd.contains(&format!("☠ prod  {logos}")), "{nerd}");

    let plain = screen_with_icon("p-icon-plain", "{}");
    assert!(plain.contains("☠ prod  sq"), "{plain}");
}

#[test]
fn a_connected_connection_changes_its_icon_and_keeps_its_transaction() {
    let store = themed_connections("p-icon-connected");
    let mut session = Session::start(&store);
    session.console_of("prod");
    session.open_transaction("INSERT INTO items VALUES (1);");

    session.go_to_connection("prod");
    session.code(KeyCode::Char('e'));
    session.focus_form(Field::Icon);
    session.assert_sees("< Default >");
    session.code(KeyCode::Right);
    session.assert_sees("< ⚠ Warning >");
    session.press_form_button(Field::Save);

    assert!(session.app.form().is_none(), "{}", session.screen());
    assert!(session.app.console().in_transaction());
    session.assert_sees("⚠ prod");
    let saved = config::load(&store).config.unwrap();
    assert_eq!(
        saved.connections[1].definition.icon,
        Some(ConnectionIcon::Warning)
    );
    assert_eq!(saved.connections[0].definition.icon, None);

    // A change of the file also keeps the transaction.
    let file = store.global.config_file();
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, text.replace("\"warning\"", "\"flag\"")).unwrap();
    session.prefix('r');
    session.assert_sees("⚑ prod");
    assert!(session.app.console().in_transaction());
}

/// A store with a default theme and two connections: `dev`, and `prod` with its own theme.
fn themed_connections(name: &str) -> Store {
    let (store, base) = global_only(name);
    let db = database(&base, "t", "CREATE TABLE items (v INTEGER);")
        .display()
        .to_string();
    write_config(
        &store.global,
        r#"{"theme":"gruvbox"}"#,
        &[
            sqlite_entry("g1", "dev", &db),
            themed_entry("g2", "prod", &db, "nord"),
        ],
    );
    store
}

impl Session {
    fn console_of(&mut self, connection: &str) {
        self.go_to_connection(connection);
        self.code(KeyCode::Char('n'));
        self.code(KeyCode::Enter);
    }
}

#[test]
fn the_theme_follows_the_connection_of_the_open_tab() {
    if ColorEnv::read().no_color {
        return;
    }
    let store = themed_connections("p-theme-tabs");
    let mut session = Session::start(&store);
    session.console_of("dev");
    assert_eq!(session.panel_color(), theme_panel(ThemeName::Gruvbox));
    session.console_of("prod");
    assert_eq!(session.panel_color(), theme_panel(ThemeName::Nord));
    session.prefix('p');
    assert_eq!(session.panel_color(), theme_panel(ThemeName::Gruvbox));
    session.prefix('n');
    assert_eq!(session.panel_color(), theme_panel(ThemeName::Nord));
}

#[test]
fn a_table_tab_shows_the_theme_of_its_connection() {
    if ColorEnv::read().no_color {
        return;
    }
    let store = themed_connections("p-theme-table");
    let mut session = Session::start(&store);
    session.console_of("dev");
    session.go_to_connection("prod");
    session.code(KeyCode::Enter);
    crate::common::open_table(&mut session.app, 1, "items");
    assert_eq!(session.panel_color(), theme_panel(ThemeName::Nord));
}

#[test]
fn the_form_shows_a_theme_at_once_and_the_file_keeps_the_saved_theme() {
    if ColorEnv::read().no_color {
        return;
    }
    let store = themed_connections("p-theme-form");
    let mut session = Session::start(&store);
    let before = fs::read_to_string(store.global.config_file()).unwrap();
    session.go_to_connection("dev");
    session.code(KeyCode::Char('e'));
    session.focus_form(Field::Theme);
    session.assert_sees("< Default >");
    let last = ThemeName::ALL.last().unwrap().clone();
    session.code(KeyCode::Left);
    session.assert_sees(&format!("< {} >", sqln::ui::text::theme_name(&last)));
    assert_eq!(session.panel_color(), theme_panel(last));
    session.code(KeyCode::Esc);
    assert_eq!(session.panel_color(), theme_panel(ThemeName::Gruvbox));
    let after = fs::read_to_string(store.global.config_file()).unwrap();
    assert_eq!(before, after);

    session.code(KeyCode::Char('e'));
    session.focus_form(Field::Theme);
    let gruvbox = ThemeName::ALL
        .iter()
        .position(|name| *name == ThemeName::Gruvbox)
        .unwrap();
    for _ in 0..=gruvbox {
        session.code(KeyCode::Right);
    }
    session.assert_sees("< Gruvbox >");
    session.press_form_button(Field::Save);
    assert!(session.app.form().is_none(), "{}", session.screen());
    let saved = config::load(&store).config.unwrap();
    assert_eq!(
        saved.connections[0].definition.theme,
        Some(ThemeName::Gruvbox)
    );
    assert_eq!(saved.connections[1].definition.theme, Some(ThemeName::Nord));
}

#[test]
fn a_connected_connection_changes_its_theme_and_keeps_its_transaction() {
    if ColorEnv::read().no_color {
        return;
    }
    let store = themed_connections("p-theme-connected");
    let mut session = Session::start(&store);
    session.console_of("prod");
    session.open_transaction("INSERT INTO items VALUES (1);");

    session.go_to_connection("prod");
    session.code(KeyCode::Char('e'));
    assert!(session.app.form().unwrap().display_only);
    session.focus_form(Field::Theme);
    session.assert_sees("< Nord >");
    session.code(KeyCode::Left);
    session.assert_sees("< Gruvbox >");
    session.press_form_button(Field::Save);

    assert!(session.app.form().is_none(), "{}", session.screen());
    assert!(session.app.console().in_transaction());
    let saved = config::load(&store).config.unwrap();
    assert_eq!(
        saved.connections[1].definition.theme,
        Some(ThemeName::Gruvbox)
    );
}

#[test]
fn a_reload_changes_the_theme_of_a_connection_in_use_and_keeps_its_transaction() {
    if ColorEnv::read().no_color {
        return;
    }
    let store = themed_connections("p-theme-reload");
    let mut session = Session::start(&store);
    session.console_of("prod");
    session.open_transaction("INSERT INTO items VALUES (1);");
    assert_eq!(session.panel_color(), theme_panel(ThemeName::Nord));

    let file = store.global.config_file();
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, text.replace("nord", "catppuccin-latte")).unwrap();
    session.prefix('r');

    assert_eq!(
        session.panel_color(),
        theme_panel(ThemeName::CatppuccinLatte)
    );
    assert!(session.app.console().in_transaction());
}

#[test]
fn the_settings_show_the_default_theme_and_the_connection_keeps_its_own_theme() {
    if ColorEnv::read().no_color {
        return;
    }
    let store = themed_connections("p-theme-default");
    let mut session = Session::start(&store);
    session.console_of("prod");
    session.open_theme_settings();
    session.code(KeyCode::Left);
    session.assert_sees("< Catppuccin Latte >");
    assert_eq!(
        session.panel_color(),
        theme_panel(ThemeName::CatppuccinLatte)
    );
    // The connection keeps its own theme after the dialog.
    session.code(KeyCode::Esc);
    assert_eq!(session.panel_color(), theme_panel(ThemeName::Nord));
}

#[test]
fn a_theme_name_accepts_vim_navigation_letters() {
    let mut form = SettingsForm::new(Preferences::default(), None);
    form.section = SECTIONS
        .iter()
        .position(|section| section.fields.contains(&SettingsField::Theme))
        .unwrap();
    form.focus_on(SettingsField::ThemeNew);
    form.on_key(key(KeyCode::Enter), true);
    for c in "jklh".chars() {
        form.on_key(key(KeyCode::Char(c)), true);
    }
    assert_eq!(form.input(SettingsField::ThemeName).unwrap().text(), "jklh");
    assert_eq!(form.focus, SettingsField::ThemeName);
}

#[test]
fn a_new_theme_becomes_a_file_and_the_choice_comes_back_at_the_next_start() {
    if ColorEnv::read().no_color {
        return;
    }
    let (store, _) = reopening_store("p-theme-new", r#"{"theme":"gruvbox"}"#);
    let mut session = Session::start(&store);
    session.open_theme_settings();
    session.assert_sees("No custom themes.");
    // The editor opens on a copy of the theme of the scope.
    session.code(KeyCode::Tab);
    session.code(KeyCode::Tab);
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    session.write("Mine");
    session.assert_sees("APPEARANCE · mine");
    for _ in 0..3 {
        session.code(KeyCode::Tab);
    }
    session.code(KeyCode::Enter);
    session.assert_sees("Mine · mine (Global)");
    // The default theme cycles to the new theme, and the screen shows its palette.
    // The default theme starts at the value of the file, so the steps reach the new
    // theme at the end of the list.
    for _ in 0..7 {
        session.code(KeyCode::Tab);
    }
    let gruvbox = ThemeName::ALL
        .iter()
        .position(|name| *name == ThemeName::Gruvbox)
        .unwrap();
    for _ in 0..(ThemeName::ALL.len() - gruvbox) {
        session.code(KeyCode::Right);
    }
    session.assert_sees("< Mine >");
    assert_eq!(session.panel_color(), theme_panel(ThemeName::Gruvbox));
    for _ in 0..6 {
        session.code(KeyCode::Tab);
    }
    session.code(KeyCode::Enter);
    session.assert_sees("settings are saved");
    let theme = fs::read_to_string(store.global.themes_dir().join("mine.json")).unwrap();
    assert!(theme.contains(r#""name": "Mine""#), "{theme}");
    assert!(theme.contains(r##""red": "#fb4934""##), "{theme}");
    let config = fs::read_to_string(store.global.config_file()).unwrap();
    assert!(config.contains(r#""custom": "mine""#), "{config}");
    // The check of the files sees the writes of the application, so it does not ask.
    session.wait(1_000);
    session.wait(1_000);
    session.assert_not_sees("Configuration changed");
    drop(session);

    let mut session = Session::start(&store);
    assert_eq!(session.panel_color(), theme_panel(ThemeName::Gruvbox));
}

#[test]
fn the_editor_previews_each_color_and_a_cancel_brings_the_saved_theme_back() {
    if ColorEnv::read().no_color {
        return;
    }
    let (store, _) = reopening_store("p-theme-editor", r#"{"theme":"gruvbox"}"#);
    let mut session = Session::start(&store);
    session.open_theme_settings();
    session.code(KeyCode::Tab);
    session.code(KeyCode::Tab);
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    // The colors follow the editor: Name, Base, then the list.
    session.code(KeyCode::Tab);
    session.code(KeyCode::Tab);
    // `panel` is the background of the explorer, and the screen shows it at once.
    for _ in 0..16 {
        session.code(KeyCode::Down);
    }
    for _ in 0..7 {
        session.code(KeyCode::Backspace);
    }
    session.write("#123456");
    assert_eq!(session.panel_color(), Color::Rgb(0x12, 0x34, 0x56));
    // The editor ends without the draft, and the dialog ends without a write.
    session.code(KeyCode::Esc);
    assert_eq!(session.panel_color(), theme_panel(ThemeName::Gruvbox));
    session.assert_sees("No custom themes.");
    session.code(KeyCode::Esc);
    assert!(!store.global.themes_dir().join("draft.json").exists());
    assert!(!store.global.themes_dir().exists());
}

#[test]
fn the_editor_warns_about_colors_of_low_contrast() {
    if ColorEnv::read().no_color {
        return;
    }
    let (store, _) = reopening_store("p-theme-contrast", r#"{"theme":"gruvbox"}"#);
    let mut session = Session::start(&store);
    session.open_theme_settings();
    session.code(KeyCode::Tab);
    session.code(KeyCode::Tab);
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    session.code(KeyCode::Tab);
    session.code(KeyCode::Tab);
    // The text of the base gives no contrast at all.
    for _ in 0..6 {
        session.code(KeyCode::Down);
    }
    for _ in 0..7 {
        session.code(KeyCode::Backspace);
    }
    session.write("#282828");
    session.assert_sees("Low contrast in ");
}

#[test]
fn a_theme_in_use_stays_and_an_unused_theme_goes_away_at_the_save() {
    if ColorEnv::read().no_color {
        return;
    }
    let (store, _) = reopening_store("p-theme-delete", r#"{"theme":{"custom":"mine"}}"#);
    save_theme_file(&store, "mine", "Mine");
    let mut session = Session::start(&store);
    assert_eq!(session.panel_color(), theme_panel(ThemeName::Gruvbox));
    session.open_theme_settings();
    session.assert_sees("Mine · mine (Global)");
    // The default theme uses it, so the removal refuses.
    for _ in 0..5 {
        session.code(KeyCode::Tab);
    }
    session.code(KeyCode::Enter);
    session.assert_sees("The theme is in use.");
    // The default theme gives the theme away.
    for _ in 0..4 {
        session.code(KeyCode::Tab);
    }
    session.code(KeyCode::Right);
    session.assert_sees("Default: Auto");
    for _ in 0..5 {
        session.code(KeyCode::Tab);
    }
    session.code(KeyCode::Enter);
    session.assert_not_sees("Mine · mine");
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    session.assert_sees("settings are saved");
    assert!(!store.global.themes_dir().join("mine.json").exists());
    let config = fs::read_to_string(store.global.config_file()).unwrap();
    assert!(!config.contains("custom"), "{config}");
}

#[test]
fn a_missing_theme_file_falls_back_with_a_note() {
    if ColorEnv::read().no_color {
        return;
    }
    let (store, _) = reopening_store("p-theme-missing", r#"{"theme":{"custom":"gone"}}"#);
    let mut session = Session::start(&store);
    let fallback = Theme::automatic(ColorEnv::read())
        .panel
        .bg
        .unwrap_or(Color::Reset);
    assert_eq!(session.panel_color(), fallback);
    session.assert_sees("The theme gone is missing.");
}

#[test]
fn a_connection_can_use_a_custom_theme() {
    if ColorEnv::read().no_color {
        return;
    }
    let (store, base) = global_only("p-theme-connection");
    let db = database(&base, "s", ITEMS).display().to_string();
    let entry = format!(
        r#"{{"id":"g1","name":"s","kind":"sqlite","file":"{db}","theme":{{"custom":"mine"}}}}"#
    );
    write_config(&store.global, "{}", &[entry]);
    save_theme_file(&store, "mine", "Mine");
    let mut session = Session::start(&store);
    assert_eq!(session.panel_color(), theme_panel(ThemeName::Gruvbox));
}

#[test]
fn the_themes_work_with_the_mouse() {
    if ColorEnv::read().no_color {
        return;
    }
    let (store, _) = reopening_store("p-theme-mouse-editor", r#"{"theme":"gruvbox"}"#);
    let mut session = Session::start(&store);
    session.prefix(',');
    let section = SECTIONS
        .iter()
        .position(|section| section.fields.contains(&SettingsField::Themes))
        .unwrap();
    for _ in 0..section {
        session.code(KeyCode::Down);
    }
    // A click opens the editor, a click edits the name, and a click on a color row
    // moves the cursor.
    session.click_text("New theme");
    session.assert_sees("APPEARANCE · draft");
    session.click_text("Name");
    session.write("Zed");
    session.assert_sees("APPEARANCE · zed");
    session.click_text("blue");
    for _ in 0..7 {
        session.code(KeyCode::Backspace);
    }
    session.write("#0055ff");
    session.assert_sees("#0055ff");
    // The scroll wheel moves the colors.
    let (column, row) = session.locate("#0055ff");
    for _ in 0..12 {
        session.mouse(MouseEventKind::ScrollDown, column, row);
    }
    session.assert_sees("#504945");
    // The Done button keeps the draft, and Save writes the file.
    session.click_text("Done");
    session.assert_sees("Zed · zed (Global)");
    session.click_text("Save");
    assert!(store.global.themes_dir().join("zed.json").exists());
}

#[test]
fn the_wheel_moves_the_selected_theme_of_the_list() {
    let (store, _) = reopening_store("p-theme-wheel", "{}");
    save_theme_file(&store, "first", "First");
    save_theme_file(&store, "second", "Second");
    let mut session = Session::start(&store);
    session.open_theme_settings();
    let selected = |session: &Session| {
        session
            .app
            .settings_form()
            .expect("the settings are open")
            .theme_selected()
    };
    let before = selected(&session);
    let (column, row) = session.locate("First");
    session.mouse(MouseEventKind::ScrollDown, column, row);
    assert_eq!(selected(&session), before + 1);
    session.mouse(MouseEventKind::ScrollUp, column, row);
    assert_eq!(selected(&session), before);
}

#[test]
fn an_edit_of_a_custom_theme_keeps_its_id_and_writes_at_the_save() {
    if ColorEnv::read().no_color {
        return;
    }
    let (store, _) = reopening_store("p-theme-edit", "{}");
    save_theme_file(&store, "mine", "Mine");
    let mut session = Session::start(&store);
    session.open_theme_settings();
    // The list opens the editor on the selected theme, with its name.
    session.code(KeyCode::Tab);
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    session.assert_sees("APPEARANCE · mine");
    // A new display name keeps the id, so the references stay.
    for _ in 0..4 {
        session.code(KeyCode::Backspace);
    }
    session.write("Renamed");
    session.assert_sees("APPEARANCE · mine");
    // The editing editor has no Base row: Name, colors, Done.
    session.code(KeyCode::Tab);
    session.code(KeyCode::Down);
    for _ in 0..7 {
        session.code(KeyCode::Backspace);
    }
    session.write("#005f87");
    session.code(KeyCode::Tab);
    session.code(KeyCode::Enter);
    session.assert_sees("Renamed · mine (Global)");
    for _ in 0..4 {
        session.code(KeyCode::Tab);
    }
    session.code(KeyCode::Enter);
    let theme = fs::read_to_string(store.global.themes_dir().join("mine.json")).unwrap();
    assert!(theme.contains(r#""name": "Renamed""#), "{theme}");
    assert!(theme.contains(r##""orange": "#005f87""##), "{theme}");
}
