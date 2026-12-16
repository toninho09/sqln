//! Symbol sets, icons, and color schemes.

use super::*;

#[test]
fn each_symbol_of_each_set_fills_one_column_per_character() {
    for icons in [Icons::plain(), Icons::unicode(), Icons::nerd()] {
        for symbol in icons.all() {
            assert_eq!(symbol.width(), symbol.chars().count(), "{symbol:?}");
        }
    }
}

#[test]
fn the_kind_field_names_each_source() {
    let mut screen = form_screen("form-kind-names", Theme::plain());
    let names = [
        "PostgreSQL",
        "MySQL",
        "Databricks",
        "ClickHouse",
        "Trino",
        "SQLite",
        "libSQL/Turso",
        "Redis/Valkey",
        "MongoDB",
        "Elasticsearch/OpenSearch",
        "Cassandra/ScyllaDB",
        "Prometheus",
        "Loki",
        "DuckDB",
        "Kafka",
    ];
    for (index, name) in names.iter().enumerate() {
        if index > 0 {
            screen.code(KeyCode::Right);
        }
        let shown = screen.screen(100, 30);
        assert!(shown.contains(&format!("< {name} >")), "{name}:\n{shown}");
    }
}

#[test]
fn each_connection_icon_has_its_own_symbol_of_one_column() {
    let symbols: Vec<&str> = ConnectionIcon::ALL.map(connection_symbol).to_vec();
    for (index, symbol) in symbols.iter().enumerate() {
        assert_eq!(symbol.width(), 1, "{symbol:?}");
        assert_eq!(symbol.chars().count(), 1, "{symbol:?}");
        assert!(!symbols[index + 1..].contains(symbol), "{symbol:?}");
    }
}

#[test]
fn each_name_gives_its_own_theme_and_a_place_in_the_file() {
    let env = ColorEnv {
        no_color: false,
        truecolor: true,
    };
    let themes: Vec<Theme> = ThemeName::ALL
        .iter()
        .filter(|name| **name != ThemeName::Auto)
        .map(|name| Theme::named(name, |_| None, env))
        .collect();
    for (index, theme) in themes.iter().enumerate() {
        assert!(!themes[index + 1..].contains(theme), "{index}");
    }
    for name in ThemeName::ALL {
        let value = serde_json::to_string(&name).unwrap();
        let (store, _) = themed_store("theme-name", &format!(r#"{{"theme":{value}}}"#));
        let config = sqln::store::config::load(&store).config.unwrap();
        assert_eq!(config.theme, Some(name));
    }
}

#[test]
fn each_scheme_keeps_its_text_readable() {
    const BODY: f64 = 4.5;
    const SHORT: f64 = 3.0;
    let schemes = [
        schemes::ASTRODARK,
        schemes::TOKYO_NIGHT,
        schemes::CATPPUCCIN_MOCHA,
        schemes::CATPPUCCIN_LATTE,
        schemes::GRUVBOX,
        schemes::NORD,
        schemes::DRACULA,
        schemes::ONE_DARK,
        schemes::MONOKAI,
        schemes::SOLARIZED_DARK,
        schemes::SOLARIZED_LIGHT,
        schemes::GITHUB_DARK,
        schemes::ROSE_PINE,
        schemes::HIGH_CONTRAST,
        schemes::HIGH_CONTRAST_LIGHT,
        schemes::EVERFOREST,
        schemes::KANAGAWA,
        schemes::NIGHT_OWL,
        schemes::ROSE_PINE_DAWN,
        schemes::EVERFOREST_LIGHT,
        schemes::EMBER,
    ];
    for scheme in schemes {
        let theme = Theme::from_scheme(&scheme);
        let filled = |style: Style| contrast(style.fg.unwrap(), style.bg.unwrap());
        let on_base = |style: Style| contrast(style.fg.unwrap(), scheme.base);
        for style in [
            theme.base,
            theme.panel,
            theme.dialog,
            theme.list,
            theme.list_selected,
            theme.tree_selected,
            theme.field_focus,
            theme.statusline,
            theme.search_match,
        ] {
            assert!(filled(style) >= BODY, "{scheme:?} {style:?}");
        }
        for style in [
            theme.list_detail,
            theme.status_detail,
            theme.status_warning,
            theme.status_error,
            theme.tab,
            theme.tab_active,
            theme.run_active,
            theme.run_done,
            theme.run_failed,
            theme.run_stopped,
            theme.label_editor,
            theme.label_insert,
            theme.label_visual,
            theme.label_results,
            theme.label_explorer,
            theme.dialog_focus,
            theme.search_current,
            theme.gutter_target,
            theme.header,
        ] {
            assert!(filled(style) >= SHORT, "{scheme:?} {style:?}");
        }
        for style in [
            theme.keyword,
            theme.string,
            theme.number,
            theme.identifier,
            theme.comment,
            theme.hint,
            theme.status,
            theme.error,
            theme.mark_good,
            theme.mark_bad,
            theme.mark_neutral,
            theme.control,
            theme.key,
            theme.panel_title_focused,
        ] {
            assert!(on_base(style) >= SHORT, "{scheme:?} {style:?}");
        }
    }
}

#[test]
fn a_set_without_logos_keeps_the_engine_text_after_the_name() {
    let shown = screen_with_connection("unicode-row", Theme::astrodark());
    assert!(shown.contains("⛁ orders  sq"), "{shown}");

    let shown = screen_with_connection("plain-row", Theme::plain());
    assert!(shown.contains("orders  sq"), "{shown}");
    assert!(!shown.contains("⛁"), "{shown}");
}

#[test]
fn a_set_with_logos_shows_only_the_logo_before_the_name() {
    let icons = Icons::nerd();
    let theme = Theme {
        icons,
        ..Theme::astrodark()
    };
    let shown = screen_with_connection("nerd-row", theme);
    let logo = icons.sqlite;
    assert!(shown.contains(&format!("{logo} orders")), "{shown}");
    assert!(!shown.contains(&format!("orders  {logo}")), "{shown}");
}
