use std::cell::RefCell;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::rc::Rc;

use crate::common::sample_catalog;
use crate::common::{Fixture, ctrl, key, shift};
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use edtui::Index2;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier};
use sqln::app::{App, Options};
use sqln::catalog::{Catalog, Columns, Relation, RelationKind, Schema};
use sqln::clipboard::MemoryClipboard;
use sqln::editor::{KeyboardMode, SqlEditor};
use sqln::input::Keymap;
use sqln::ui::theme::Theme;
use sqln::ui::{draw_editor, list_area};

fn draw(editor: &mut SqlEditor, theme: &Theme, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| draw_editor(frame, frame.area(), editor, true, theme))
        .unwrap();
    terminal.backend().buffer().clone()
}

fn line(buffer: &Buffer, y: u16) -> String {
    (0..buffer.area.width)
        .map(|x| buffer[(x, y)].symbol())
        .collect()
}

fn screen(buffer: &Buffer) -> String {
    (0..buffer.area.height)
        .map(|y| line(buffer, y) + "\n")
        .collect()
}

fn find(buffer: &Buffer, text: &str) -> (u16, u16) {
    for y in 0..buffer.area.height {
        let row = line(buffer, y);
        if let Some(byte) = row.find(text) {
            return (row[..byte].chars().count() as u16, y);
        }
    }
    panic!("{text:?} is not on the screen:\n{}", screen(buffer));
}

fn is_ansi(color: Color) -> bool {
    !matches!(color, Color::Rgb(..) | Color::Indexed(..))
}

#[test]
fn the_list_opens_below_the_cursor_at_the_start_of_the_word() {
    let mut f = Fixture::conventional("SELECT * FROM ");
    f.editor.set_cursor(Index2::new(0, 14));
    f.write("us");
    let buffer = draw(&mut f.editor, &Theme::ansi(), 60, 12);

    let (word_x, word_y) = find(&buffer, "us");
    let (label_x, label_y) = find(&buffer, "users");
    assert_eq!(label_y, word_y + 1, "{}", screen(&buffer));
    assert_eq!(
        label_x,
        word_x + 5,
        "the kind tag fills five columns\n{}",
        screen(&buffer)
    );
    assert!(line(&buffer, label_y).contains("tbl"));
    assert!(line(&buffer, label_y).contains("public"));
}

#[test]
fn a_list_that_waits_for_columns_shows_a_note_below_the_cursor() {
    for theme in [Theme::plain(), Theme::ansi()] {
        let mut f = Fixture::conventional("SELECT  FROM users u");
        f.catalog.schemas[0].relations[0].columns = Columns::NotLoaded;
        f.editor.set_cursor(Index2::new(0, 7));
        f.write("u.");
        let buffer = draw(&mut f.editor, &theme, 80, 24);
        let (_, word_y) = find(&buffer, "SELECT u.");
        let (_, note_y) = find(&buffer, "Reading the columns of users.");
        assert_eq!(note_y, word_y + 1, "{}", screen(&buffer));

        f.catalog.schemas[0].relations[0].columns = Columns::Loaded(vec!["id".to_owned()]);
        f.editor.refresh_suggestions(Some(&f.catalog));
        let buffer = draw(&mut f.editor, &theme, 80, 24);
        assert!(!screen(&buffer).contains("Reading the columns"));
        find(&buffer, "id");
    }
}

#[test]
fn a_kafka_list_that_waits_names_the_fields_of_the_topic() {
    let mut f = Fixture::with_dialect("", KeyboardMode::Conventional, sqln::sql::Dialect::Kafka);
    f.catalog = Catalog {
        schemas: vec![Schema {
            name: sqln::connector::kafka::TOPICS.to_owned(),
            relations: vec![Relation {
                name: "orders".to_owned(),
                ..Relation::default()
            }],
            ..Schema::default()
        }],
        current_schema: None,
    };
    f.write("CONSUME orders WHERE value.");
    let buffer = draw(&mut f.editor, &Theme::plain(), 80, 24);
    let (_, word_y) = find(&buffer, "CONSUME orders");
    let (_, note_y) = find(&buffer, "Reading the fields of orders.");
    assert_eq!(note_y, word_y + 1, "{}", screen(&buffer));
    assert!(!screen(&buffer).contains("Reading the columns"));
}

#[test]
fn the_list_opens_above_the_cursor_on_the_last_rows() {
    let text = "\n".repeat(11) + "SELECT * FROM ";
    let mut f = Fixture::conventional(&text);
    f.editor.set_cursor(Index2::new(11, 14));
    f.write("us");
    let buffer = draw(&mut f.editor, &Theme::ansi(), 60, 12);
    let (_, label_y) = find(&buffer, "users");
    assert!(label_y < 11, "{}", screen(&buffer));
}

#[test]
fn list_area_stays_in_the_bounds() {
    let bounds = Rect::new(10, 5, 40, 10);
    assert_eq!(
        list_area(Position::new(12, 7), bounds, 20, 4),
        Rect::new(12, 8, 20, 4)
    );
    assert_eq!(
        list_area(Position::new(45, 7), bounds, 20, 4),
        Rect::new(30, 8, 20, 4)
    );
    assert_eq!(
        list_area(Position::new(12, 13), bounds, 20, 4),
        Rect::new(12, 9, 20, 4)
    );
    let wide = list_area(Position::new(12, 7), bounds, 100, 4);
    assert_eq!((wide.x, wide.width), (10, 40));
    let tall = list_area(Position::new(12, 9), bounds, 20, 20);
    assert!(tall.y >= bounds.y && tall.bottom() <= bounds.bottom());
}

#[test]
fn the_selected_row_stays_visible_in_a_long_list() {
    let columns: Vec<String> = (0..30).map(|index| format!("column_{index:02}")).collect();
    let mut f = Fixture::conventional("SELECT  FROM wide");
    f.catalog = Catalog {
        schemas: vec![Schema {
            name: "public".to_owned(),
            relations: vec![Relation {
                name: "wide".to_owned(),
                kind: RelationKind::Table,
                columns: Columns::Loaded(columns),
                foreign_keys: Vec::new(),
                referencing: Vec::new(),
                notes: Vec::new(),
            }],
            partial: false,
            objects: Vec::new(),
        }],
        current_schema: None,
    };
    f.editor.set_cursor(Index2::new(0, 7));
    f.write("column");
    for _ in 0..20 {
        f.press(key(KeyCode::Down));
    }
    let buffer = draw(&mut f.editor, &Theme::ansi(), 60, 14);
    find(&buffer, "column_20");
}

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

#[test]
fn horizontal_scroll_keeps_the_cursor_visible() {
    let text = "x".repeat(200);
    let mut f = Fixture::conventional(&text);
    f.editor.set_cursor(Index2::new(0, 200));
    draw(&mut f.editor, &Theme::ansi(), 40, 4);
    let cursor = f.editor.state.cursor_screen_position().unwrap();
    assert!(cursor.x < 40);
}

#[test]
fn the_horizontal_wheel_moves_the_view_of_the_editor() {
    let wheel = |editor: &mut SqlEditor, kind: MouseEventKind| {
        editor.on_mouse(MouseEvent {
            kind,
            column: 10,
            row: 1,
            modifiers: KeyModifiers::NONE,
        });
    };
    let mut f = Fixture::conventional(&"0123456789".repeat(12));
    let before = draw(&mut f.editor, &Theme::ansi(), 40, 4);
    for _ in 0..7 {
        wheel(&mut f.editor, MouseEventKind::ScrollRight);
    }
    assert_eq!(f.editor.scroll().0, 7);
    // The cursor starts at the first column, so the view carries it along.
    assert_eq!(f.editor.cursor().col, 7);
    let after = draw(&mut f.editor, &Theme::ansi(), 40, 4);
    let first = line(&before, 0);
    let moved = line(&after, 0);
    let gutter = first.chars().take_while(|c| *c != '0').count();
    assert!(
        moved[gutter..].starts_with(first[gutter + 7..].trim_end()),
        "before: {first}\nafter: {moved}"
    );
    for _ in 0..15 {
        wheel(&mut f.editor, MouseEventKind::ScrollLeft);
    }
    assert_eq!(f.editor.scroll().0, 0);
    // The view stops at the last column of the row of the cursor.
    for _ in 0..200 {
        wheel(&mut f.editor, MouseEventKind::ScrollRight);
    }
    assert_eq!(f.editor.scroll().0, 120);
    draw(&mut f.editor, &Theme::ansi(), 40, 4);
    assert!(f.editor.state.cursor_screen_position().unwrap().x < 40);
    // In the Vim mode, the cursor stays on the last character.
    let mut f = Fixture::vim(&"x".repeat(120));
    draw(&mut f.editor, &Theme::ansi(), 40, 4);
    for _ in 0..200 {
        wheel(&mut f.editor, MouseEventKind::ScrollRight);
    }
    assert_eq!(f.editor.scroll().0, 119);
    draw(&mut f.editor, &Theme::ansi(), 40, 4);
    assert!(f.editor.state.cursor_screen_position().unwrap().x < 40);
}

#[test]
fn a_horizontal_scrollbar_appears_only_when_editor_columns_do_not_fit() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut short = Fixture::new("short\nlast", mode);
        let buffer = draw(&mut short.editor, &Theme::ansi(), 40, 4);
        assert!(!screen(&buffer).contains('▄'));
        let mut long = Fixture::new(&format!("short\n{}", "x".repeat(200)), mode);
        let buffer = draw(&mut long.editor, &Theme::ansi(), 40, 4);
        assert!(line(&buffer, 3).contains('▄'), "{}", screen(&buffer));
        assert!(line(&buffer, 3).contains('─'));
        assert!(!line(&buffer, 0).contains('▄'));
        assert_eq!(long.text(), format!("short\n{}", "x".repeat(200)));
    }
}

#[test]
fn horizontal_scrollbar_follows_the_wheel_in_both_keyboard_modes() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let text = "0123456789".repeat(20);
        let mut f = Fixture::new(&text, mode);
        let before = draw(&mut f.editor, &Theme::ansi(), 40, 4);
        let first = line(&before, 3).chars().position(|c| c == '▄').unwrap();
        for _ in 0..80 {
            f.editor.on_mouse(MouseEvent {
                kind: MouseEventKind::ScrollRight,
                column: 10,
                row: 1,
                modifiers: KeyModifiers::NONE,
            });
        }
        let after = draw(&mut f.editor, &Theme::ansi(), 40, 4);
        let moved = line(&after, 3).chars().position(|c| c == '▄').unwrap();
        assert!(moved > first, "{}", screen(&after));
        assert_eq!(f.editor.scroll().0, 80);
        assert_eq!(f.text(), text);
        assert!(f.editor.state.cursor_screen_position().unwrap().y < 3);
    }
}

#[test]
fn horizontal_scrollbar_measures_unicode_and_tabs_by_display_width() {
    for (text, shown, width) in [
        ("é".repeat(20), false, 21),
        ("日".repeat(15), false, 31),
        ("日".repeat(18), true, 37),
        ("👩‍💻".repeat(9), false, 19),
        ("\t".repeat(9), true, 37),
    ] {
        let mut f = Fixture::conventional(&text);
        let buffer = draw(&mut f.editor, &Theme::ansi(), 40, 4);
        assert_eq!(screen(&buffer).contains('▄'), shown, "{text:?}");
        assert_eq!(f.editor.horizontal_content_width(), width, "{text:?}");
    }
    let mut f = Fixture::conventional("日\téabcdef");
    f.editor.set_cursor(Index2::new(0, 3));
    f.editor.set_scroll(3, 0);
    draw(&mut f.editor, &Theme::ansi(), 10, 4);
    assert_eq!(f.editor.horizontal_scroll_position(), 7);
}

#[test]
fn horizontal_scrollbar_updates_after_edits_undo_and_resize() {
    let mut f = Fixture::conventional("short");
    f.editor.disable_suggestions();
    assert!(!screen(&draw(&mut f.editor, &Theme::plain(), 80, 24)).contains('▄'));
    f.editor.on_paste(&"x".repeat(200));
    let original = f.text();
    for (width, shown) in [(80, true), (300, false), (80, true)] {
        let buffer = draw(&mut f.editor, &Theme::plain(), width, 24);
        assert_eq!(line(&buffer, 23).contains('▄'), shown);
        assert_eq!(f.text(), original);
        let cursor = f.editor.state.cursor_screen_position().unwrap();
        assert!(cursor.x < width - 1 && cursor.y < 23);
    }
    f.press(ctrl('z'));
    assert!(!screen(&draw(&mut f.editor, &Theme::plain(), 80, 24)).contains('▄'));
    assert_eq!(f.text(), "short");
}

#[test]
fn both_scrollbars_leave_the_cursor_and_selection_visible() {
    let text = (0..30)
        .map(|_| "x".repeat(200))
        .collect::<Vec<_>>()
        .join("\n");
    let mut f = Fixture::conventional(&text);
    f.editor.set_cursor(Index2::new(29, 199));
    f.press(shift(KeyCode::Left));
    let selected = f.selected();
    let cursor = f.editor.cursor();
    let buffer = draw(&mut f.editor, &Theme::ansi(), 80, 24);
    assert!(line(&buffer, 23).contains('▄'));
    assert!((0..23).any(|row| buffer[(79, row)].symbol() == "▐"));
    let position = f.editor.state.cursor_screen_position().unwrap();
    assert!(position.x < 79 && position.y < 23);
    assert_eq!(f.editor.cursor(), cursor);
    assert_eq!(f.selected(), selected);
    assert_eq!(f.text(), text);
}

#[test]
fn horizontal_scrollbar_keeps_a_one_row_editor_usable() {
    let mut f = Fixture::conventional(&"x".repeat(200));
    let buffer = draw(&mut f.editor, &Theme::plain(), 40, 1);
    assert!(!screen(&buffer).contains('▄'));
    assert!(line(&buffer, 0).contains("xxxxx"));
}

#[test]
fn a_jump_to_a_far_row_highlights_on_the_first_frame() {
    let text = "SELECT 1;\n".repeat(500);
    let mut f = Fixture::conventional(&text);
    draw(&mut f.editor, &Theme::ansi(), 40, 10);
    f.press(KeyEvent::new(KeyCode::End, KeyModifiers::CONTROL));
    let buffer = draw(&mut f.editor, &Theme::ansi(), 40, 10);
    assert_eq!(
        buffer[find(&buffer, "SELECT")].fg,
        Color::Blue,
        "{}",
        screen(&buffer)
    );
}

/// Each capital letter on the screen belongs to a keyword, so each one has its color.
fn assert_keywords_have_their_color(buffer: &Buffer, place: &str) {
    let area = buffer.area;
    let cells = (area.top()..area.bottom())
        .flat_map(|y| (area.left()..area.right()).map(move |x| (x, y)))
        .filter(|cell| {
            buffer[*cell]
                .symbol()
                .starts_with(|c: char| c.is_ascii_uppercase())
        });
    let mut seen = 0;
    for cell in cells {
        assert_eq!(buffer[cell].fg, Color::Blue, "{place}\n{}", screen(buffer));
        seen += 1;
    }
    assert!(seen > 0, "{place}\n{}", screen(buffer));
}

#[test]
fn each_column_of_a_long_row_keeps_its_colors() {
    let rows = [
        "SELECT a, ".repeat(100),
        "\tSELECT b ".repeat(100),
        "SELECT 日本語, ".repeat(100),
        "SELECT '👩‍💻👩‍💻👩‍💻', ".repeat(100),
        "SELECT \u{1}a, ".repeat(100),
        "SELECT e\u{301}a, ".repeat(100),
    ];
    for row in &rows {
        let length = row.chars().count();
        let text = format!("{row}\n{row}");
        for mut f in [Fixture::conventional(&text), Fixture::vim(&text)] {
            let places = (0..=length).step_by(37).chain([length, 3]);
            for col in places {
                f.editor.set_cursor(Index2::new(1, col));
                let buffer = draw(&mut f.editor, &Theme::ansi(), 50, 6);
                assert_keywords_have_their_color(&buffer, &format!("column {col}"));
            }
        }
    }
}

#[test]
fn a_frame_leaves_the_text_of_the_user() {
    let long = "SELECT 1, ".repeat(100);
    let text = format!("{long}\nSELECT 'a\u{1}b'\n{long}");
    let mut f = Fixture::conventional(&text);
    draw(&mut f.editor, &Theme::ansi(), 40, 6);
    assert_eq!(f.editor.text(), text);
}

/// The last save of a panic reads the text, so the short rows of a draw must not stay.
#[test]
fn a_panic_in_a_draw_leaves_the_text_of_the_user() {
    let text = "SELECT \u{1}a, ".repeat(100);
    let mut f = Fixture::conventional(&text);
    let unwound = catch_unwind(AssertUnwindSafe(|| {
        let _frame = f.editor.prepare_frame(40, 5, &Theme::ansi());
        resume_unwind(Box::new(()));
    }));
    assert!(unwound.is_err());
    assert_eq!(f.editor.text(), text);
}

/// A terminal does not show a control character, so it takes no cell.
#[test]
fn the_cursor_stays_on_its_character_after_a_hidden_character() {
    let row = "SELECT 'a\u{1}b\u{7}c', d";
    let mut f = Fixture::conventional(row);
    let shown = row.chars().enumerate().filter(|(_, c)| !c.is_control());
    for (col, c) in shown {
        f.editor.set_cursor(Index2::new(0, col));
        let buffer = draw(&mut f.editor, &Theme::ansi(), 40, 6);
        let cursor = buffer
            .content
            .iter()
            .find(|cell| cell.modifier.contains(Modifier::REVERSED))
            .unwrap();
        assert_eq!(cursor.symbol(), c.to_string(), "{col}\n{}", screen(&buffer));
    }
}

#[test]
fn a_selection_stays_over_a_keyword_and_the_cursor_stays_over_all() {
    let theme = Theme::astrodark();
    let mut f = Fixture::conventional("SELECT 1");
    f.press(shift(KeyCode::Right));
    f.press(shift(KeyCode::Right));
    let buffer = draw(&mut f.editor, &theme, 40, 6);
    let row = find(&buffer, "SELECT");
    let cell = |offset: u16| &buffer[(row.0 + offset, row.1)];
    assert_eq!(cell(0).bg, theme.selection.bg.unwrap(), "{:?}", cell(0));
    assert_ne!(cell(0).fg, theme.keyword.fg.unwrap(), "{:?}", cell(0));
    assert_eq!(cell(2).style().bg, theme.cursor.bg, "{:?}", cell(2));
    assert_eq!(cell(2).style().fg, theme.cursor.fg, "{:?}", cell(2));
    assert_eq!(cell(3).fg, theme.keyword.fg.unwrap(), "{:?}", cell(3));
}

#[test]
fn a_mark_stays_on_its_letter_when_a_match_ends_before_it() {
    let theme = Theme::ansi();
    let mut f = Fixture::conventional("a\u{308}, b");
    f.press(ctrl('f'));
    f.write("a");
    let buffer = draw(&mut f.editor, &theme, 40, 6);
    let cell = buffer
        .content
        .iter()
        .find(|cell| cell.symbol() == "a\u{308}")
        .unwrap_or_else(|| panic!("{}", screen(&buffer)));
    assert_eq!(cell.bg, theme.search_current.bg.unwrap());
}

#[test]
fn a_match_inside_a_group_of_characters_has_its_style() {
    let theme = Theme::ansi();
    for (text, part) in [("x 👩‍💻 y", "💻"), ("x e\u{301} y", "\u{301}")] {
        let mut f = Fixture::conventional(text);
        f.press(ctrl('f'));
        f.write(part);
        let buffer = draw(&mut f.editor, &theme, 40, 6);
        let cell = buffer
            .content
            .iter()
            .skip(80)
            .find(|cell| cell.symbol().contains(part))
            .unwrap_or_else(|| panic!("{}", screen(&buffer)));
        assert_eq!(cell.bg, theme.search_current.bg.unwrap(), "{text}");
    }
}

#[test]
fn a_wide_character_keeps_the_next_columns_in_their_cells() {
    let mut f = Fixture::conventional("日本語 SELECT 1");
    let buffer = draw(&mut f.editor, &Theme::ansi(), 40, 6);
    assert_keywords_have_their_color(&buffer, "after wide characters");
}

#[test]
fn a_comment_keeps_its_color_on_each_row_past_the_window() {
    let long = "c".repeat(300);
    let mut f = Fixture::conventional(&format!("/* {long}\n{long}\n{long} */"));
    f.editor.set_cursor(Index2::new(1, 250));
    let theme = Theme::ansi();
    let buffer = draw(&mut f.editor, &theme, 40, 6);
    for y in 0..3 {
        let x = (0..40).find(|x| buffer[(*x, y)].symbol() == "c").unwrap();
        assert_eq!(buffer[(x, y)].fg, theme.comment.fg.unwrap(), "{y}");
    }
}

#[test]
fn a_match_far_along_a_long_row_has_its_style() {
    let mut f = Fixture::conventional(&"a users ".repeat(500));
    f.press(ctrl('f'));
    f.write("users");
    for _ in 0..300 {
        f.press(key(KeyCode::Enter));
    }
    let buffer = draw(&mut f.editor, &Theme::ansi(), 60, 6);
    let (_, y) = find(&buffer, "a users a users");
    assert_ne!(f.editor.state.viewport_offset().0, 0);
    let row = (0..60).map(|x| buffer[(x, y)].bg).collect::<Vec<_>>();
    assert!(row.contains(&Color::Yellow), "{}", screen(&buffer));
    assert!(row.contains(&Color::Green), "{}", screen(&buffer));
}

/// The first editor row of the application screen.
const TOP: u16 = 3;
/// The first text column of the application screen, with one digit in the line numbers.
const LEFT: u16 = 5;

fn app(keyboard: KeyboardMode) -> App {
    let options = Options {
        keyboard,
        catalog: Some(sample_catalog()),
        ..Options::default()
    };
    let mut app = App::new(
        options,
        Rc::new(RefCell::new(MemoryClipboard::default())),
        Theme::ansi(),
    );
    // These tests count screen columns from the first column of the editor.
    send(&mut app, ctrl('w'));
    send(&mut app, key(KeyCode::Char('b')));
    app
}

fn draw_app(app: &mut App, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| app.draw(frame)).unwrap();
    terminal.backend().buffer().clone()
}

fn send(app: &mut App, event: KeyEvent) {
    app.on_event(Event::Key(event));
}

fn mouse(kind: MouseEventKind, column: u16, row: u16) -> Event {
    Event::Mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

#[test]
fn console_horizontal_scrollbar_follows_mouse_events_without_running_sql() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut app = app(mode);
        let text = "0123456789".repeat(30);
        app.on_event(Event::Paste(text.clone()));
        app.console_mut().editor.set_cursor(Index2::new(0, 0));
        let before = draw_app(&mut app, 80, 24);
        let (before_x, track_y) = find(&before, "▄");
        for _ in 0..80 {
            app.on_event(mouse(MouseEventKind::ScrollRight, LEFT + 5, TOP));
        }
        let after = draw_app(&mut app, 80, 24);
        let (after_x, after_y) = find(&after, "▄");
        assert!(after_x > before_x);
        assert_eq!(after_y, track_y);
        assert_eq!(app.console_mut().editor.scroll().0, 80);
        assert_eq!(app.console_mut().editor.text(), text);
        assert!(!app.console().is_busy());
    }
}

#[test]
fn scrollbar_thumb_drag_and_track_click_work_in_both_editor_modes() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let text = (0..80)
            .map(|_| "x".repeat(200))
            .collect::<Vec<_>>()
            .join("\n");
        let mut f = Fixture::new(&text, mode);
        let mut buffer = draw(&mut f.editor, &Theme::ansi(), 80, 24);
        let horizontal = find(&buffer, "▄");
        f.editor.on_mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: horizontal.0,
            row: horizontal.1,
            modifiers: KeyModifiers::NONE,
        });
        assert!(f.editor.dragging_scrollbar());
        f.editor.on_mouse(MouseEvent {
            kind: MouseEventKind::Drag(MouseButton::Left),
            column: horizontal.0,
            row: horizontal.1,
            modifiers: KeyModifiers::NONE,
        });
        assert_eq!(f.editor.scroll().0, 0, "grabbing the thumb does not jump");
        f.editor.on_mouse(MouseEvent {
            kind: MouseEventKind::Drag(MouseButton::Left),
            column: 200,
            row: horizontal.1,
            modifiers: KeyModifiers::NONE,
        });
        f.editor.on_mouse(MouseEvent {
            kind: MouseEventKind::Up(MouseButton::Left),
            column: 200,
            row: horizontal.1,
            modifiers: KeyModifiers::NONE,
        });
        buffer = draw(&mut f.editor, &Theme::ansi(), 80, 24);
        assert!(f.editor.scroll().0 > 100);
        assert!(!f.editor.dragging_scrollbar());
        let vertical = find(&buffer, "▐");
        f.editor.on_mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: vertical.0,
            row: 22,
            modifiers: KeyModifiers::NONE,
        });
        f.editor.on_mouse(MouseEvent {
            kind: MouseEventKind::Up(MouseButton::Left),
            column: vertical.0,
            row: 22,
            modifiers: KeyModifiers::NONE,
        });
        draw(&mut f.editor, &Theme::ansi(), 80, 24);
        assert!(f.editor.scroll().1 > 20);
        assert_eq!(f.text(), text);
    }
}

#[test]
fn console_scrollbar_drag_ends_outside_the_editor_and_resize_cancels_it() {
    let mut app = app(KeyboardMode::Conventional);
    app.on_event(Event::Paste("x".repeat(300)));
    app.console_mut().editor.set_cursor(Index2::new(0, 0));
    let buffer = draw_app(&mut app, 80, 24);
    let (x, y) = find(&buffer, "▄");
    app.on_event(mouse(MouseEventKind::Down(MouseButton::Left), x, y));
    app.on_event(mouse(MouseEventKind::Drag(MouseButton::Left), 79, 23));
    app.on_event(mouse(MouseEventKind::Up(MouseButton::Left), 79, 23));
    assert!(!app.console_mut().editor.dragging_scrollbar());
    assert!(app.console_mut().editor.scroll().0 > 100);
    assert!(!app.console().is_busy());
    let buffer = draw_app(&mut app, 80, 24);
    let (x, y) = find(&buffer, "▄");
    app.on_event(mouse(MouseEventKind::Down(MouseButton::Left), x, y));
    draw_app(&mut app, 100, 30);
    assert!(!app.console_mut().editor.dragging_scrollbar());
}

#[test]
fn dragging_a_scrollbar_keeps_the_copy_selection_and_its_edit_range() {
    let text = "0123456789".repeat(20);
    let mut f = Fixture::conventional(&text);
    f.press(shift(KeyCode::Right));
    f.press(shift(KeyCode::Right));
    let buffer = draw(&mut f.editor, &Theme::ansi(), 80, 24);
    let (x, y) = find(&buffer, "▄");
    f.editor.on_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    });
    f.editor.on_mouse(MouseEvent {
        kind: MouseEventKind::Drag(MouseButton::Left),
        column: 79,
        row: y,
        modifiers: KeyModifiers::NONE,
    });
    f.editor.on_mouse(MouseEvent {
        kind: MouseEventKind::Up(MouseButton::Left),
        column: 79,
        row: y,
        modifiers: KeyModifiers::NONE,
    });
    draw(&mut f.editor, &Theme::ansi(), 80, 24);
    assert_eq!(f.selected().as_deref(), Some("01"));
    assert_eq!(f.editor.selected_character_count(), 2);
    f.press(ctrl('c'));
    assert_eq!(f.clipboard_text(), "01");
    f.write("z");
    assert_eq!(f.text(), format!("z{}", &text[2..]));
}

#[test]
fn console_status_shows_the_unicode_character_count_of_the_selection() {
    let mut app = app(KeyboardMode::Conventional);
    app.on_event(Event::Paste("ação 日本\nnext".into()));
    send(&mut app, ctrl('a'));
    let buffer = draw_app(&mut app, 80, 24);
    assert!(
        screen(&buffer).contains("12 characters selected"),
        "{}",
        screen(&buffer)
    );
}

#[test]
fn each_hint_fits_the_minimum_terminal_width() {
    use sqln::input::SuggestionKeys;
    use sqln::ui::kit::feedback::{HintItem, hint_text};
    use sqln::ui::text;
    for parts in [
        text::HINT_FILTER,
        text::HINT_GRID_SEARCH,
        text::HINT_SEARCH,
        text::HINT_PICKER,
        text::HINT_CHOOSE,
        text::HINT_NAME,
        text::HINT_SETTINGS_TEXT,
        text::HINT_CONFLICTS,
        text::HINT_CONFIG_ERROR,
        text::HINT_FORM,
        text::HINT_FORM_TEXT,
        text::HINT_FORM_BUTTON,
        text::HINT_DIALOG,
        text::HINT_OVERLAY,
        text::HINT_PREFIX,
        text::HINT_PALETTE,
        text::AUTH_PASSWORD_HINT,
        text::AUTH_REFUSED_HINT,
    ] {
        let hint = hint_text(&HintItem::of(parts));
        assert!(hint.chars().count() < 80, "{hint}");
    }
    for keys in [
        SuggestionKeys::Tab,
        SuggestionKeys::Enter,
        SuggestionKeys::Both,
    ] {
        for others in [text::LIST_EDITOR_KEYS, text::LIST_FILTER_KEYS] {
            let hint = hint_text(&HintItem::of(&text::hint_list(keys, others)));
            assert!(hint.chars().count() < 80, "{hint}");
        }
    }
    for message in [
        text::RESULT_READING,
        text::CLIPBOARD_UNAVAILABLE,
        text::COPY_SENT_TO_TERMINAL,
    ] {
        assert!(message.chars().count() < 80, "{message}");
    }
}

#[test]
fn the_prefix_closes_the_last_tab_and_shows_the_home_screen() {
    let mut app = app(KeyboardMode::Conventional);
    send(&mut app, ctrl('w'));
    assert!(screen(&draw_app(&mut app, 80, 24)).contains("Close the tab"));
    send(&mut app, key(KeyCode::Char('c')));
    assert!(app.home());
    assert!(!app.should_quit());
}

#[test]
fn escape_cancels_the_prefix_and_the_next_letter_is_text() {
    let mut app = app(KeyboardMode::Conventional);
    send(&mut app, ctrl('w'));
    send(&mut app, key(KeyCode::Esc));
    send(&mut app, key(KeyCode::Char('c')));
    assert!(!app.should_quit());
    assert_eq!(app.console_mut().editor.text(), "c");
}

#[test]
fn the_prefix_works_in_vim_normal_mode() {
    let mut app = app(KeyboardMode::Vim);
    send(&mut app, ctrl('w'));
    send(&mut app, key(KeyCode::Char('c')));
    assert!(app.home());
}

#[test]
fn the_list_has_priority_over_the_prefix_keys() {
    let mut app = app(KeyboardMode::Conventional);
    for c in "sel".chars() {
        send(&mut app, key(KeyCode::Char(c)));
    }
    assert!(screen(&draw_app(&mut app, 80, 24)).contains("Tab accept"));
    send(&mut app, key(KeyCode::Esc));
    assert!(!screen(&draw_app(&mut app, 80, 24)).contains("Tab accept"));
}

#[test]
fn a_small_terminal_shows_the_size_and_keeps_the_text() {
    let mut app = app(KeyboardMode::Conventional);
    send(&mut app, key(KeyCode::Char('x')));
    let small = screen(&draw_app(&mut app, 52, 14));
    assert!(
        small.contains("52 x 14") && small.contains("80 x 24"),
        "{small}"
    );
    assert!(screen(&draw_app(&mut app, 80, 24)).contains('x'));
    assert_eq!(app.console_mut().editor.text(), "x");
}

#[test]
fn a_key_release_has_no_effect() {
    let mut app = app(KeyboardMode::Conventional);
    let mut event = key(KeyCode::Char('x'));
    event.kind = crossterm::event::KeyEventKind::Release;
    send(&mut app, event);
    assert_eq!(app.console_mut().editor.text(), "");
}

#[test]
fn a_click_moves_the_cursor_and_past_the_end_uses_the_line_end() {
    let mut app = app(KeyboardMode::Conventional);
    app.on_event(Event::Paste("abc\nde".to_owned()));
    draw_app(&mut app, 80, 24);
    let gutter = LEFT;

    app.on_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        gutter + 1,
        TOP,
    ));
    assert_eq!(app.console_mut().editor.cursor(), Index2::new(0, 1));
    app.on_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        gutter + 30,
        TOP + 1,
    ));
    assert_eq!(app.console_mut().editor.cursor(), Index2::new(1, 2));
    app.on_event(mouse(MouseEventKind::Down(MouseButton::Left), gutter, 10));
    assert_eq!(
        app.console_mut().editor.cursor(),
        Index2::new(1, 2),
        "a click below the text uses its end"
    );
}

#[test]
fn a_click_on_wide_characters_keeps_the_column() {
    let mut app = app(KeyboardMode::Conventional);
    app.on_event(Event::Paste("日本語".to_owned()));
    draw_app(&mut app, 80, 24);
    app.on_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        LEFT + 2,
        TOP,
    ));
    assert_eq!(app.console_mut().editor.cursor(), Index2::new(0, 1));
}

#[test]
fn a_tab_character_counts_as_its_display_width() {
    let mut app = app(KeyboardMode::Conventional);
    app.on_event(Event::Paste("\tab".to_owned()));
    draw_app(&mut app, 80, 24);
    app.on_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        LEFT + 5,
        TOP,
    ));
    assert_eq!(app.console_mut().editor.cursor(), Index2::new(0, 2));
}

#[test]
fn a_click_on_the_hint_row_leaves_the_cursor_in_place() {
    let mut app = app(KeyboardMode::Conventional);
    app.on_event(Event::Paste("ab\ncd".to_owned()));
    draw_app(&mut app, 80, 24);
    app.on_event(mouse(MouseEventKind::Down(MouseButton::Left), 2, 23));
    assert_eq!(app.console_mut().editor.cursor(), Index2::new(1, 2));
}

#[test]
fn vim_click_stops_on_the_last_character_and_a_drag_selects() {
    let mut app = app(KeyboardMode::Vim);
    app.on_event(Event::Paste("abcdef".to_owned()));
    draw_app(&mut app, 80, 24);
    app.on_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        LEFT + 40,
        TOP,
    ));
    assert_eq!(app.console_mut().editor.cursor(), Index2::new(0, 5));
    app.on_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        LEFT + 1,
        TOP,
    ));
    app.on_event(mouse(
        MouseEventKind::Drag(MouseButton::Left),
        LEFT + 3,
        TOP,
    ));
    assert_eq!(
        app.console_mut().editor.selected_text().as_deref(),
        Some("bcd")
    );
}

#[test]
fn vim_insert_click_past_the_end_stops_after_the_last_character() {
    let mut app = app(KeyboardMode::Vim);
    app.on_event(Event::Paste("abcdef".to_owned()));
    app.on_event(Event::Key(key(KeyCode::Char('i'))));
    draw_app(&mut app, 80, 24);
    app.on_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        LEFT + 40,
        TOP,
    ));
    assert_eq!(app.console_mut().editor.cursor(), Index2::new(0, 6));
    app.on_event(Event::Key(key(KeyCode::Char('g'))));
    assert_eq!(app.console_mut().editor.text(), "abcdefg");
}

#[test]
fn a_drag_selects_with_the_exclusive_end() {
    let mut app = app(KeyboardMode::Conventional);
    app.on_event(Event::Paste("abcdef".to_owned()));
    draw_app(&mut app, 80, 24);
    app.on_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        LEFT + 1,
        TOP,
    ));
    app.on_event(mouse(
        MouseEventKind::Drag(MouseButton::Left),
        LEFT + 4,
        TOP,
    ));
    assert_eq!(
        app.console_mut().editor.selected_text().as_deref(),
        Some("bcd")
    );
    send(&mut app, key(KeyCode::Char('x')));
    assert_eq!(app.console_mut().editor.text(), "axef");
}

#[test]
fn the_wheel_scrolls_the_text() {
    let mut app = app(KeyboardMode::Conventional);
    app.on_event(Event::Paste("row\n".repeat(200)));
    draw_app(&mut app, 80, 24);
    let (_, before) = app.console_mut().editor.state.viewport_offset();
    app.on_event(mouse(MouseEventKind::ScrollUp, 10, 5));
    let (_, after) = app.console_mut().editor.state.viewport_offset();
    assert_eq!(after, before - 1);
}

fn hint_app(keyboard: KeyboardMode, keymap: Option<Keymap>) -> App {
    hint_app_on(keyboard, keymap, None)
}

fn hint_app_on(
    keyboard: KeyboardMode,
    keymap: Option<Keymap>,
    database: Option<std::path::PathBuf>,
) -> App {
    let options = Options {
        keyboard,
        keymap,
        database,
        ..Options::default()
    };
    App::new(
        options,
        Rc::new(RefCell::new(MemoryClipboard::default())),
        Theme::plain(),
    )
}

fn press_prefix(app: &mut App, c: char) {
    app.on_event(Event::Key(ctrl('w')));
    app.on_event(Event::Key(key(KeyCode::Char(c))));
}

#[test]
fn the_keys_of_the_hint_bar_fit_the_minimum_width() {
    for keyboard in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let mut app = hint_app(keyboard, None);
        let hint = |app: &mut App| {
            let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
            terminal.draw(|frame| app.draw(frame)).unwrap();
            line(terminal.backend().buffer(), 23).trim().to_owned()
        };
        let mut hints = vec![hint(&mut app)];
        app.on_event(Event::Key(ctrl('w')));
        hints.push(hint(&mut app));
        app.on_event(Event::Key(key(KeyCode::Esc)));
        press_prefix(&mut app, 'j');
        hints.push(hint(&mut app));
        press_prefix(&mut app, 'h');
        hints.push(hint(&mut app));
        for hint in hints {
            assert!(!hint.is_empty());
            assert!(hint.chars().count() <= 80, "{hint}");
        }
    }
}

#[test]
fn the_explorer_page_shows_the_keys_of_the_key_map() {
    let overrides = HashMap::from([("navigatorStructure".to_owned(), vec!["u".to_owned()])]);
    let keymap = Keymap::with_overrides(KeyboardMode::Conventional, &overrides).unwrap();
    let database = crate::common::temp_db!("explorer-key-map");
    rusqlite::Connection::open(&database)
        .unwrap()
        .execute_batch("CREATE TABLE t(a);")
        .unwrap();
    let app = hint_app_on(KeyboardMode::Conventional, Some(keymap), Some(database));
    let page = crate::common::explorer_page(&app);
    assert!(
        page.contains(&"u Show the structure".to_owned()),
        "{page:?}"
    );
}

#[test]
fn the_hint_bar_shows_the_keys_of_the_key_map() {
    let overrides = HashMap::from([
        ("run".to_owned(), vec!["f6".to_owned()]),
        ("help".to_owned(), Vec::new()),
        ("nextTab".to_owned(), vec!["ctrl+w u".to_owned()]),
    ]);
    let keymap = Keymap::with_overrides(KeyboardMode::Conventional, &overrides).unwrap();
    let database = crate::common::temp_db!("hint-key-map");
    rusqlite::Connection::open(&database)
        .unwrap()
        .execute_batch("CREATE TABLE t(a);")
        .unwrap();
    let mut app = hint_app_on(KeyboardMode::Conventional, Some(keymap), Some(database));
    let hint = app.hint();
    assert!(hint.contains("F6 run"), "{hint}");
    assert!(!hint.starts_with("F5"), "{hint}");
    assert!(!hint.contains("help"), "{hint}");
    // The menu names the next tab only with a second tab.
    press_prefix(&mut app, 'h');
    app.on_event(Event::Key(key(KeyCode::Char('n'))));
    let keys: Vec<String> = app
        .prefix_menu()
        .into_iter()
        .flat_map(|group| group.keys)
        .map(|(key, _)| key)
        .collect();
    assert!(keys.contains(&"u".to_owned()), "{keys:?}");
    assert!(keys.contains(&"N".to_owned()), "{keys:?}");
    assert!(!keys.contains(&"?".to_owned()), "{keys:?}");
}

/// A frame cuts each row at the end of its window, so the length of a row during the
/// frame is the work of that frame. A long line of text that is not ASCII stops near
/// the width, and the text comes back whole after the frame.
#[test]
fn a_frame_of_a_long_line_reads_only_the_window() {
    let rows = [
        "ção ".repeat(50_000),
        "日本語 ".repeat(50_000),
        "\tx".repeat(50_000),
        "👩‍💻".repeat(50_000),
    ];
    for row in &rows {
        let mut f = Fixture::conventional(row);
        f.editor.set_cursor(Index2::new(0, 0));
        let mut frame = f.editor.prepare_frame(80, 10, &Theme::ansi());
        let shown = frame.state().lines.len_col(0).unwrap_or_default();
        // A joiner of an emoji takes no cell, so the bound is not the exact width.
        assert!(
            shown <= 2 * 80,
            "{shown} columns of {:?}",
            row.chars().take(4).collect::<String>()
        );
        drop(frame);
        assert_eq!(f.editor.text(), *row);
    }
}
