//! The theme in the configuration and reloads.

use super::*;

#[test]
fn the_configuration_rejects_an_unknown_theme_and_an_unknown_icon_set() {
    for preferences in [r#"{"theme":"neon"}"#, r#"{"icons":"emoji"}"#] {
        let (store, _) = themed_store("theme-invalid", preferences);
        assert!(
            sqln::store::config::load(&store).config.is_err(),
            "{preferences}"
        );
    }
    let (store, _) = themed_store("theme-valid", r#"{"theme":"ansi","icons":"nerd"}"#);
    let config = sqln::store::config::load(&store).config.unwrap();
    assert_eq!(
        (config.theme, config.icons),
        (Some(ThemeName::Ansi), Some(IconName::Nerd))
    );
}

#[test]
fn a_reload_changes_the_theme_at_once() {
    if ColorEnv::read().no_color {
        return;
    }
    let (store, global) = themed_store("theme-reload", "{}");
    let options = Options {
        store: Some(store),
        ..Options::default()
    };
    let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
    let mut screen = Screen {
        app: App::new(options, clipboard, Theme::plain()),
    };
    assert!(
        screen
            .buffer(100, 30)
            .content()
            .iter()
            .all(|cell| cell.bg == Color::Reset)
    );

    let text = r#"{"version":1,"preferences":{"theme":"astrodark"},"connections":[]}"#;
    fs::write(global.config_file(), text).unwrap();
    screen.prefix('r');
    assert!(
        screen
            .buffer(100, 30)
            .content()
            .iter()
            .all(|cell| is_rgb(cell.bg))
    );

    let text = r#"{"version":1,"preferences":{},"connections":[]}"#;
    fs::write(global.config_file(), text).unwrap();
    screen.prefix('r');
    assert!(
        screen
            .buffer(100, 30)
            .content()
            .iter()
            .all(|cell| cell.bg == Color::Reset)
    );
}

#[test]
fn the_focus_stays_in_the_console_after_a_command() {
    let mut screen = Screen::new("palette-focus", Theme::plain(), KeyboardMode::Conventional);
    screen.run("SELECT 1;");
    screen.palette();
    screen.write("results");
    screen.code(KeyCode::Enter);
    assert_eq!(screen.app.console().focus, Focus::Results);
}
