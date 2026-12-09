//! Form sizes and notes.

use super::*;

#[test]
fn the_form_grows_with_the_screen_and_keeps_its_placement() {
    let mut screen = form_screen("form-grow", Theme::plain());
    for (width, height, expected) in [(80, 24, 76), (100, 40, 92), (160, 40, 140), (200, 26, 140)] {
        let shown = screen.screen(width, height);
        let title = "New connection";
        assert_eq!(window_width(&shown, title), expected, "{width} x {height}");
    }
}

#[test]
fn a_click_selects_a_field_of_a_wide_form() {
    let mut screen = form_screen("form-grow-click", Theme::plain());
    open_section(&mut screen, (200, 50), "Security");
    let lines = rows(&screen.buffer(200, 50));
    let row = lines
        .iter()
        .position(|line| line.contains("CA file"))
        .unwrap();
    let button = lines[row].find("[...]").unwrap();
    screen.click(lines[row][..button].chars().count() as u16, row as u16);
    assert_eq!(screen.app.form().unwrap().focus, Field::CaFile);
    assert!(screen.screen(200, 50).contains("Choose a file"));
}

#[test]
fn a_long_path_stays_away_from_the_button() {
    let mut screen = sqlite_form_screen("form-browse-long");
    screen.write(&"x".repeat(200));
    let shown = screen.screen(100, 40);
    // The cursor takes the column after the text, and a gap comes before the button.
    assert!(shown.contains("xx  [...]"), "{shown}");
}

#[test]
fn the_form_keeps_a_note_visible_in_each_placement() {
    for (width, height) in [(100, 40), (130, 26), (100, 30), (80, 24)] {
        let mut screen = form_screen("form-note", Theme::plain());
        for _ in 0..32 {
            if screen.app.form().unwrap().focus == Field::Save {
                break;
            }
            screen.code(KeyCode::Tab);
        }
        screen.code(KeyCode::Enter);
        let shown = screen.screen(width, height);
        assert!(
            shown.contains("name"),
            "the note of the missing name:\n{shown}"
        );
    }
}

#[test]
fn a_short_note_stands_on_the_row_above_the_buttons() {
    let note = FormNote::Success("The connection works.".to_owned());
    let (_, lines, buttons) = form_with_note(note, &Theme::plain());
    assert!(
        lines[buttons - 1].contains("The connection works."),
        "{}",
        lines.join("\n")
    );
    assert!(
        lines[buttons - 2].chars().all(|c| c == ' ' || c == '│'),
        "{}",
        lines.join("\n")
    );
}

#[test]
fn a_long_note_uses_both_rows_and_ends_above_the_buttons() {
    let message = "start ".repeat(20) + "last";
    let (_, lines, buttons) = form_with_note(FormNote::Error(message.into()), &Theme::plain());
    assert!(lines[buttons - 2].contains("start"), "{}", lines.join("\n"));
    assert!(lines[buttons - 1].contains("last"), "{}", lines.join("\n"));
}

#[test]
fn a_failure_shows_its_fix_below_the_error_at_the_minimum_size() {
    use sqln::connector::{Failure, Fix};
    let failure = Failure::new("Connection refused (os error 61)", Some(Fix::Port));
    let theme = Theme::astrodark();
    let (buffer, lines, buttons) = form_with_note_at(FormNote::Error(failure), &theme, 80, 24);
    let screen = lines.join("\n");
    let error = lines
        .iter()
        .position(|line| line.contains("Connection refused"))
        .unwrap_or_else(|| panic!("{screen}"));
    let hint = lines
        .iter()
        .position(|line| line.contains("Hint:"))
        .unwrap_or_else(|| panic!("{screen}"));
    assert!(error < hint && hint < buttons, "{screen}");
    // The whole hint shows: it ends on the row above the buttons.
    assert!(lines[buttons - 1].contains("server."), "{screen}");
    assert!(screen.contains(sqln::ui::text::FIELD_NAME), "{screen}");
    let column = lines[hint].find("Hint:").unwrap();
    let column = lines[hint][..column].chars().count() as u16;
    assert_eq!(buffer[(column, hint as u16)].fg, theme.hint.fg.unwrap());
    let column = lines[error].find("Connection").unwrap();
    let column = lines[error][..column].chars().count() as u16;
    assert_eq!(buffer[(column, error as u16)].fg, theme.error.fg.unwrap());
}

#[test]
fn a_failure_without_a_fix_keeps_the_note_above_the_buttons() {
    let (_, lines, buttons) =
        form_with_note_at(FormNote::Error("refused".into()), &Theme::plain(), 80, 24);
    assert!(
        lines[buttons - 1].contains("refused"),
        "{}",
        lines.join("\n")
    );
    assert!(!lines.join("\n").contains("Hint:"), "{}", lines.join("\n"));
}

#[test]
fn each_kind_of_note_has_its_own_color() {
    let theme = Theme::astrodark();
    let color_of = |note: FormNote| {
        let (buffer, lines, buttons) = form_with_note(note, &theme);
        let column = lines[buttons - 1].find("message").unwrap();
        let column = lines[buttons - 1][..column].chars().count() as u16;
        buffer[(column, buttons as u16 - 1)].fg
    };
    assert_eq!(
        color_of(FormNote::Success("message".to_owned())),
        theme.mark_good.fg.unwrap()
    );
    assert_eq!(
        color_of(FormNote::Info("message".to_owned())),
        theme.hint.fg.unwrap()
    );
    assert_eq!(
        color_of(FormNote::Error("message".into())),
        theme.error.fg.unwrap()
    );
    assert_ne!(theme.mark_good.fg, theme.hint.fg);
    assert_ne!(theme.mark_good.fg, theme.error.fg);
    assert_ne!(theme.hint.fg, theme.error.fg);
}

#[test]
fn a_working_connection_gives_a_success_note_and_a_test_in_progress_does_not() {
    let path = temp_db!("form-success");
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch(SETUP)
        .unwrap();
    let theme = Theme::astrodark();
    let mut screen = form_screen("form-success-start", theme);
    crate::common::select_form_kind(&mut screen.app, sqln::connector::target::SourceKind::Sqlite);
    focus_field(&mut screen, Field::Name);
    screen.type_text("checked");
    focus_field(&mut screen, Field::File);
    screen.write(path.to_str().unwrap());
    focus_field(&mut screen, Field::Test);
    screen.code(KeyCode::Enter);
    assert!(matches!(
        screen.app.form().unwrap().note,
        Some(FormNote::Info(_))
    ));
    screen.pump_until("The connection works.");
    assert!(matches!(
        screen.app.form().unwrap().note,
        Some(FormNote::Success(_))
    ));
    let (column, row) = screen.locate("The connection works.");
    assert_eq!(
        screen.buffer(100, 30)[(column, row)].fg,
        theme.mark_good.fg.unwrap()
    );
    let (_, buttons) = screen.locate("Test connection");
    assert_eq!(row + 1, buttons);
}
