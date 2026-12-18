//! Syntax colors, selection styles, matches, and safe names.

use super::*;

#[test]
fn syntax_highlight_uses_ansi_colors_only() {
    let text = "SELECT 'text', 12, \"name\" FROM t -- note";
    let mut f = Fixture::conventional(text);
    let theme = Theme::ansi();
    let buffer = draw(&mut f.editor, &theme, 60, 4);

    let color_of = |word: &str| buffer[find(&buffer, word)].fg;
    assert_eq!(color_of("ELECT"), Color::Blue);
    assert_eq!(color_of("'text'"), Color::Green);
    assert_eq!(color_of("12"), Color::Magenta);
    assert_eq!(color_of("\"name\""), Color::Cyan);
    assert_eq!(color_of("-- note"), Color::DarkGray);
    for cell in buffer.content() {
        assert!(is_ansi(cell.fg) && is_ansi(cell.bg), "{cell:?}");
    }
}

#[test]
fn highlight_spans_several_rows_and_ends_on_multibyte_text() {
    let mut f = Fixture::conventional("/* um\ndois */ SELECT\n'ação' açúcar");
    let buffer = draw(&mut f.editor, &Theme::ansi(), 40, 5);
    assert_eq!(buffer[find(&buffer, "dois")].fg, Color::DarkGray);
    assert_eq!(buffer[find(&buffer, "SELECT")].fg, Color::Blue);
    assert_eq!(buffer[find(&buffer, "ação")].fg, Color::Green);
    assert_eq!(buffer[find(&buffer, "açúcar")].fg, Color::Reset);
}

#[test]
fn every_theme_has_no_rgb_color_and_the_plain_theme_has_no_color() {
    let mut f = Fixture::conventional("SELECT 'a'");
    f.editor.set_cursor(Index2::new(0, 10));
    f.write(" fr");
    let buffer = draw(&mut f.editor, &Theme::plain(), 40, 6);
    for cell in buffer.content() {
        assert_eq!((cell.fg, cell.bg), (Color::Reset, Color::Reset), "{cell:?}");
    }
    let keyword = &buffer[find(&buffer, "SELECT")];
    assert!(keyword.modifier.contains(Modifier::BOLD));
}

#[test]
fn selection_style_covers_only_the_selected_characters() {
    let mut f = Fixture::conventional("abcdef");
    f.press_all(&[
        crate::common::shift(KeyCode::Right),
        crate::common::shift(KeyCode::Right),
    ]);
    let theme = Theme::ansi();
    let buffer = draw(&mut f.editor, &theme, 20, 3);
    let (x, y) = find(&buffer, "abcdef");
    assert_eq!(buffer[(x, y)].bg, Color::Blue);
    assert_eq!(buffer[(x + 1, y)].bg, Color::Blue);
    assert_ne!(buffer[(x + 3, y)].bg, Color::Blue);
}

#[test]
fn the_current_match_has_its_own_style() {
    let mut f = Fixture::conventional("users users");
    f.press(ctrl('f'));
    f.write("users");
    let buffer = draw(&mut f.editor, &Theme::ansi(), 40, 6);
    let (x, y) = find(&buffer, "users users");
    assert_eq!(buffer[(x + 1, y)].bg, Color::Green);
    assert_eq!(buffer[(x + 6, y)].bg, Color::Yellow);
    assert!(screen(&buffer).contains("1 of 2"));
}

#[test]
fn external_names_cannot_send_terminal_sequences() {
    let mut f = Fixture::conventional("SELECT * FROM ");
    f.catalog = Catalog {
        schemas: vec![Schema {
            name: "public".to_owned(),
            relations: vec![Relation {
                name: "bad\x1b[31mname\x07".to_owned(),
                kind: RelationKind::Table,
                columns: Columns::NotLoaded,
                foreign_keys: Vec::new(),
                referencing: Vec::new(),
                notes: Vec::new(),
                comment: None,
            }],
            partial: false,
            objects: Vec::new(),
        }],
        current_schema: None,
    };
    f.editor.set_cursor(Index2::new(0, 14));
    f.write("bad");
    assert_eq!(f.labels().len(), 1);
    let buffer = draw(&mut f.editor, &Theme::ansi(), 60, 6);
    for cell in buffer.content() {
        assert!(!cell.symbol().chars().any(char::is_control), "{cell:?}");
    }
}
