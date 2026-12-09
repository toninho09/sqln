//! The value window and other cases.

use super::*;

#[test]
fn a_json_value_opens_formatted_and_f_shows_the_original() {
    let mut f = Fixture::new("json-form");
    f.run_script(r#"SELECT '{"b":1,"a":[2]}' AS doc;"#);
    f.prefix('j');
    f.press(key(KeyCode::Enter));
    f.assert_sees("\"b\": 1,");
    f.assert_sees("15 characters · JSON ");
    assert!(f.app.hint().contains("f switch form"), "{}", f.app.hint());
    f.press(ctrl('c'));
    assert_eq!(f.clipboard.borrow().text, JSON_FORMATTED);

    f.press(key(KeyCode::Char('f')));
    f.assert_sees(r#"{"b":1,"a":[2]}"#);
    f.assert_sees("15 characters · JSON, original");
    f.press(ctrl('c'));
    assert_eq!(f.clipboard.borrow().text, r#"{"b":1,"a":[2]}"#);

    f.press(key(KeyCode::Char('f')));
    f.assert_sees("\"b\": 1,");
}

#[test]
fn a_text_value_has_no_other_form() {
    let mut f = Fixture::new("json-text");
    f.run_script("SELECT '{not json' AS doc;");
    f.prefix('j');
    f.press(key(KeyCode::Enter));
    f.assert_sees("9 characters · text");
    assert!(!f.app.hint().contains("switch form"), "{}", f.app.hint());
    f.press(key(KeyCode::Char('f')));
    f.assert_sees("{not json");
}

#[test]
fn the_row_window_moves_with_the_side_keys_and_takes_the_grid_cursor() {
    let mut f = Fixture::new("row-window");
    f.run_script("SELECT 1 AS id, 'a' AS name UNION ALL SELECT 2, 'b' UNION ALL SELECT 3, NULL;");
    f.prefix('j');
    f.press(key(KeyCode::Char('r')));
    f.assert_sees("row 1 of 3 loaded");
    f.assert_sees("id   : 1");
    f.assert_sees("name : a");
    f.assert_sees("2 columns");
    assert!(f.app.hint().contains("Left/Right row"), "{}", f.app.hint());

    f.press(key(KeyCode::Left));
    f.assert_sees("row 1 of 3 loaded");
    f.press(key(KeyCode::Right));
    f.assert_sees("name : b");
    f.press(key(KeyCode::Char('l')));
    f.assert_sees("row 3 of 3 loaded");
    f.assert_sees("name : NULL");
    f.press(key(KeyCode::Right));
    f.assert_sees("row 3 of 3 loaded");
    f.press(key(KeyCode::Char('h')));
    f.assert_sees("row 2 of 3 loaded");

    f.press(ctrl('c'));
    assert_eq!(f.clipboard.borrow().text, "id   : 2\nname : b");
    f.press(key(KeyCode::Esc));
    assert!(!f.sees("row 2 of 3 loaded"));
    let console = f.app.console_mut();
    assert_eq!(console.results[console.active].view.row, 1);
}

#[test]
fn the_row_key_does_nothing_without_rows() {
    let mut f = Fixture::new("row-empty");
    f.run_script("SELECT 1 AS a WHERE 1 = 0;");
    f.prefix('j');
    f.press(key(KeyCode::Char('r')));
    assert!(!f.sees("columns"));
}

#[test]
fn the_comment_keys_reach_the_editor_and_stay_out_of_a_table() {
    let mut f = Fixture::with(
        "comment-keys",
        KeyboardMode::Conventional,
        Settings::default(),
        "CREATE TABLE t (a INT);",
    );
    f.write("SELECT 1;");
    let text = |f: &mut Fixture| f.app.console_mut().editor.text();
    f.prefix('/');
    assert_eq!(text(&mut f), "-- SELECT 1;");
    f.press(ctrl('7'));
    assert_eq!(text(&mut f), "SELECT 1;");
    f.press(ctrl('/'));
    assert_eq!(text(&mut f), "-- SELECT 1;");

    f.run_script("SELECT 1;");
    crate::common::open_table(&mut f.app, 0, "t");
    f.wait_for_table();
    f.prefix('/');
    assert_eq!(text(&mut f), "SELECT 1;");
}

#[test]
fn a_real_table_counts_its_rows() {
    let mut f = Fixture::with(
        "count-sqlite",
        KeyboardMode::Conventional,
        Settings::default(),
        "CREATE TABLE t (a INT);
         WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM n WHERE x < 150)
         INSERT INTO t SELECT x FROM n;",
    );
    crate::common::open_table(&mut f.app, 0, "t");
    f.wait_for_table();
    f.press(key(KeyCode::Char('c')));
    f.wait_for_table();
    assert_eq!(f.app.table().unwrap().total, Some(150));
    f.assert_sees("100 of 150 rows loaded");
}

#[test]
fn a_server_mode_without_backslash_escapes_changes_how_the_console_splits() {
    use crate::common::mock::{MockConnector, RunHandler};
    use sqln::connector::StatementEnd;
    use sqln::sql::Dialect;
    use std::sync::Arc;

    let run: RunHandler = Arc::new(|_, sink| {
        Box::pin(async move {
            sink.finish().await;
            Ok(StatementEnd::default())
        })
    });
    let connector = MockConnector::new(Dialect::MySql, run);
    let options = Options {
        connector: Some(Arc::new(connector.clone())),
        label: Some("fake".to_owned()),
        ..Options::default()
    };
    let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
    let mut app = App::new(options, clipboard, Theme::plain());
    let script = |app: &mut App, sql: &str| {
        app.on_event(Event::Key(ctrl('a')));
        app.on_event(Event::Paste(sql.to_owned()));
        app.on_event(Event::Key(shift(KeyCode::F(5))));
        let deadline = Instant::now() + Duration::from_secs(10);
        app.drain_events();
        while app.console().is_busy() {
            app.drain_events();
            assert!(Instant::now() < deadline, "the run did not end");
            std::thread::sleep(Duration::from_millis(1));
        }
        app.drain_events();
    };
    let text = "DO 'a\\'; DO 2";
    // With backslash escapes, `\'` does not close the string, so the text is one statement.
    script(&mut app, text);
    assert_eq!(connector.statements(), [text]);

    // The session read the mode from the server. The end of the run gives it to the
    // console, so the next run reads the backslash as a plain character.
    connector.set_dialect(Dialect::MySqlNoBackslash);
    script(&mut app, "DO 1");
    assert_eq!(app.console().editor.dialect(), Dialect::MySqlNoBackslash);
    script(&mut app, text);
    assert_eq!(connector.statements()[2..], ["DO 'a\\'", "DO 2"]);
}
