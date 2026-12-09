//! Run states, buttons, the status line, and the grid frame.

use super::*;

#[test]
fn each_state_of_a_run_has_its_own_color() {
    let theme = Theme::astrodark();
    let styles = [
        theme.run_active,
        theme.run_done,
        theme.run_failed,
        theme.run_stopped,
    ];
    for (index, style) in styles.iter().enumerate() {
        assert!(is_rgb(style.bg.unwrap()), "{style:?}");
        assert!(
            !styles[..index].iter().any(|other| other.bg == style.bg),
            "{style:?}"
        );
    }
    assert_ne!(Icons::plain().failed, Icons::plain().close);
}

#[test]
fn the_time_of_a_run_has_three_decimals_in_each_size() {
    let millis = Duration::from_millis;
    for (time, shown) in [
        (0, "0.000s"),
        (7, "0.007s"),
        (2_440, "2.440s"),
        (59_999, "59.999s"),
        (60_000, "1m 00.000s"),
        (65_123, "1m 05.123s"),
        (3_599_500, "59m 59.500s"),
        (3_600_000, "1h 00m 00.000s"),
        (3_661_007, "1h 01m 01.007s"),
    ] {
        assert_eq!(text::elapsed(millis(time)), shown);
    }
    assert_eq!(text::last_run(millis(2_440)), "(last 2.440s)");
}

#[test]
fn a_button_has_the_same_width_in_each_theme() {
    let plain = Theme::plain().button("Save");
    let dark = Theme::astrodark().button("Save");
    assert_eq!(plain, "[Save]");
    assert_eq!(dark, " Save ");
    assert_eq!(plain.width(), dark.width());
}

#[test]
fn external_names_send_no_sequence_through_the_new_rows() {
    let name = "bad\x1b[31mname\x07";
    let path = temp_db!("interface-control-name");
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch(SETUP)
        .unwrap();
    let connector = Arc::new(sqln::connector::sqlite::SqliteConnector::new(
        sqln::connector::sqlite::SqliteTarget::new(path),
    ));
    let options = Options {
        connector: Some(connector),
        label: Some(name.to_owned()),
        ..Options::default()
    };
    let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
    let mut screen = Screen {
        app: App::new(options, clipboard, Theme::astrodark()),
    };
    for buffer in [screen.buffer(100, 30), screen.buffer(80, 24)] {
        for cell in buffer.content() {
            assert!(!cell.symbol().chars().any(char::is_control), "{cell:?}");
        }
    }
}

#[test]
fn a_tall_screen_has_a_title_and_a_short_screen_keeps_the_rows_of_the_panels() {
    let mut screen = Screen::new("rows", Theme::plain(), KeyboardMode::Conventional);
    assert!(
        screen.screen(100, 30).contains("›"),
        "the tall screen has the title"
    );
    assert!(
        !screen.screen(100, 29).contains("›"),
        "the short screen has no title"
    );
    let short = screen.buffer(80, 24);
    assert_eq!(
        rows(&short)[3].chars().nth(5 + 24 + 1),
        Some(' '),
        "the editor follows the two toolbar rows"
    );
    assert!(rows(&short)[3].contains('1'), "{}", rows(&short).join("\n"));
    assert!(
        rows(&short)[1].contains("[Run statement]"),
        "{}",
        rows(&short).join("\n")
    );
}

#[test]
fn the_status_line_names_the_place_of_the_keys() {
    let mut screen = Screen::new("status", Theme::plain(), KeyboardMode::Vim);
    let status = |screen: &mut Screen| screen.screen(100, 30).lines().nth(28).unwrap().to_owned();
    assert!(
        status(&mut screen).contains("NORMAL"),
        "{}",
        status(&mut screen)
    );
    screen.code(KeyCode::Char('i'));
    assert!(
        status(&mut screen).contains("INSERT"),
        "{}",
        status(&mut screen)
    );
    screen.code(KeyCode::Esc);
    screen.code(KeyCode::Char('v'));
    assert!(
        status(&mut screen).contains("VISUAL"),
        "{}",
        status(&mut screen)
    );
    screen.code(KeyCode::Esc);
    screen.prefix('h');
    assert!(
        status(&mut screen).contains("EXPLORER"),
        "{}",
        status(&mut screen)
    );
    screen.prefix('l');
    screen.prefix('j');
    assert!(
        status(&mut screen).contains("RESULTS"),
        "{}",
        status(&mut screen)
    );

    let mut conventional = Screen::new("status-editor", Theme::plain(), KeyboardMode::Conventional);
    assert!(
        status(&mut conventional).contains("EDITOR"),
        "{}",
        status(&mut conventional)
    );
}

#[test]
fn the_state_stays_and_the_other_parts_go_on_a_narrow_row() {
    let long = "a-very-long-connection-name-that-cannot-fit-next-to-the-state-of-the-console.db";
    let mut screen = Screen::new(long, Theme::plain(), KeyboardMode::Conventional);
    let row = screen.screen(80, 24).lines().nth(22).unwrap().to_owned();
    assert!(row.contains("Auto · No transaction · Idle"), "{row}");
    assert!(row.contains('…'), "{row}");
    assert!(!row.contains("1:1"), "the position goes first: {row}");
}

#[test]
fn an_open_transaction_uses_the_warning_style() {
    let mut screen = Screen::new("warning", Theme::astrodark(), KeyboardMode::Conventional);
    screen.write("BEGIN;");
    screen.code(KeyCode::F(5));
    screen.pump_until("Transaction open");
    let theme = Theme::astrodark();
    let (x, y) = screen.locate("Transaction open");
    assert_eq!(
        screen.buffer(100, 30)[(x, y)].fg,
        theme.status_warning.fg.unwrap()
    );
}

#[test]
fn the_grid_has_row_numbers_and_rules() {
    let mut screen = Screen::new("numbers", Theme::plain(), KeyboardMode::Conventional);
    screen.run("SELECT id, name FROM users;");
    let shown = screen.screen(100, 30);
    assert!(shown.contains("1 │    1 │ Ana"), "{shown}");
}

#[test]
fn a_scrollbar_appears_only_when_the_rows_do_not_fit() {
    let mut short = Screen::new("bar-short", Theme::plain(), KeyboardMode::Conventional);
    short.run("SELECT id FROM users;");
    assert!(
        !short.screen(100, 30).contains('▐'),
        "{}",
        short.screen(100, 30)
    );

    let mut long = Screen::new("bar-long", Theme::plain(), KeyboardMode::Conventional);
    long.run("WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 90) SELECT x FROM c;");
    assert!(
        long.screen(100, 30).contains('▐'),
        "{}",
        long.screen(100, 30)
    );
}
