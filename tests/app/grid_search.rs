//! Search in the grid.

use super::*;

#[test]
fn ctrl_f_finds_text_in_the_loaded_rows_and_moves_the_cursor() {
    let mut f = Fixture::new("grid-find");
    grid_of(&mut f, WORDS);
    f.press(ctrl('f'));
    f.assert_sees("Enter next");
    f.type_text("BETA");
    f.pump_until(|f| f.sees("1 of 2"));
    let result = &f.app.console_mut().results[0];
    assert_eq!((result.view.row, result.view.col), (1, 0));

    f.press(key(KeyCode::Enter));
    f.assert_sees("2 of 2");
    let result = &f.app.console_mut().results[0];
    assert_eq!((result.view.row, result.view.col), (2, 1));
    f.press(key(KeyCode::Up));
    f.assert_sees("1 of 2");
    f.press(key(KeyCode::Down));
    f.assert_sees("2 of 2");
}

#[test]
fn the_grid_search_reports_a_miss_and_escape_closes_the_bar() {
    let mut f = Fixture::new("grid-find-miss");
    grid_of(&mut f, WORDS);
    f.press(ctrl('f'));
    f.type_text("zz");
    f.pump_until(|f| f.sees("no matches"));
    f.press(key(KeyCode::Backspace));
    f.press(key(KeyCode::Backspace));
    assert!(!f.sees("no matches"));
    f.press(key(KeyCode::Esc));
    assert!(!f.app.console_mut().search_is_open());
    f.assert_sees("3 rows");
}

#[test]
fn slash_opens_the_grid_search_in_vim() {
    let mut f = Fixture::with("grid-find-vim", KeyboardMode::Vim, Settings::default(), "");
    f.select_all_and_write(WORDS);
    f.press(KeyEvent::new(KeyCode::F(5), KeyModifiers::SHIFT));
    f.idle();
    f.prefix('j');
    f.press(key(KeyCode::Char('/')));
    f.type_text("two");
    f.pump_until(|f| f.sees("1 of 1"));
}

#[test]
fn the_grid_search_bar_takes_each_character_as_text() {
    let mut f = Fixture::new("grid-find-text");
    grid_of(&mut f, "SELECT 'a]x[', 'b'; SELECT 2;");
    f.app.console_mut().active = 0;
    f.press(ctrl('f'));
    f.type_text("]x[");
    f.pump_until(|f| f.sees("1 of 1"));
    assert_eq!(f.app.console_mut().active, 0);
}

#[test]
fn a_paste_enters_the_grid_search_bar_and_keeps_the_editor() {
    let mut f = Fixture::new("grid-find-paste");
    grid_of(&mut f, WORDS);
    let before = f.app.console_mut().editor.text();
    f.press(ctrl('f'));
    f.app.on_event(Event::Paste("gam".to_owned()));
    f.pump_until(|f| f.sees("1 of 1"));
    assert_eq!(f.app.console_mut().editor.text(), before);
    assert_eq!(f.app.console_mut().focus, Focus::Results);
}
