//! Themes and colors.

use super::*;

#[test]
fn the_plain_theme_has_no_color_on_any_screen() {
    let mut screen = Screen::new("plain", Theme::plain(), KeyboardMode::Conventional);
    screen.visit_all(|buffer| {
        for cell in buffer.content() {
            assert_eq!((cell.fg, cell.bg), (Color::Reset, Color::Reset), "{cell:?}");
        }
    });
}

#[test]
fn the_ansi_theme_has_no_rgb_color_on_any_screen() {
    let mut screen = Screen::new("ansi", Theme::ansi(), KeyboardMode::Conventional);
    screen.visit_all(|buffer| {
        for cell in buffer.content() {
            let ansi = |color| !matches!(color, Color::Rgb(..) | Color::Indexed(..));
            assert!(ansi(cell.fg) && ansi(cell.bg), "{cell:?}");
        }
    });
}

#[test]
fn the_astrodark_theme_paints_each_cell_of_each_screen() {
    let mut screen = Screen::new("astrodark", Theme::astrodark(), KeyboardMode::Conventional);
    screen.visit_all(|buffer| {
        for cell in buffer.content() {
            assert!(
                is_rgb(cell.bg),
                "this cell shows the terminal background: {cell:?}"
            );
            assert!(
                is_rgb(cell.fg),
                "this cell shows the terminal text color: {cell:?}"
            );
        }
    });
}

#[test]
fn the_environment_chooses_the_theme() {
    let env = |no_color, truecolor| ColorEnv {
        no_color,
        truecolor,
    };
    assert_eq!(Theme::automatic(env(false, true)), Theme::astrodark());
    assert_eq!(Theme::automatic(env(false, false)), Theme::ansi());
    assert_eq!(Theme::automatic(env(true, true)), Theme::plain());
    assert_eq!(Theme::automatic(env(true, false)), Theme::plain());
}

#[test]
fn the_configuration_chooses_the_theme_and_no_color_has_priority() {
    let color = ColorEnv {
        no_color: false,
        truecolor: true,
    };
    let no_color = ColorEnv {
        no_color: true,
        truecolor: true,
    };
    let start = Theme::ansi();
    assert_eq!(start.with_choices(None, |_| None, None, color), start);
    assert_eq!(
        start.with_choices(Some(ThemeName::Astrodark), |_| None, None, color),
        Theme::astrodark()
    );
    assert_eq!(
        Theme::astrodark().with_choices(Some(ThemeName::Ansi), |_| None, None, color),
        Theme::ansi()
    );
    assert_eq!(
        start.with_choices(Some(ThemeName::Auto), |_| None, None, color),
        Theme::astrodark()
    );
    assert_eq!(
        start.with_choices(Some(ThemeName::Astrodark), |_| None, None, no_color),
        Theme::plain()
    );
    assert_eq!(
        start
            .with_choices(None, |_| None, Some(IconName::Nerd), color)
            .icons,
        Icons::nerd()
    );
    assert_eq!(
        Theme::plain()
            .with_choices(None, |_| None, Some(IconName::Nerd), color)
            .icons,
        Icons::plain()
    );
}
