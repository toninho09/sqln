//! The file browser of the form.

use super::*;

#[test]
fn the_file_browser_fills_the_file_of_a_sqlite_connection() {
    let dir = temp_dir!("form-browse");
    std::fs::write(dir.join("shop.db"), "").unwrap();
    let dir = dir.canonicalize().unwrap();
    let mut screen = sqlite_form_screen("form-browse");
    assert!(screen.app.hint().contains("Ctrl+O browse"));
    screen.write(&format!("{}/", dir.display()));

    screen.app.on_event(Event::Key(ctrl('o')));
    assert!(screen.screen(100, 40).contains("Use this folder"));
    screen.type_text("shop");
    screen.code(KeyCode::Enter);
    assert!(!screen.screen(100, 40).contains("Choose a file"));
    let form = screen.app.form().unwrap();
    let path = dir.join("shop.db");
    assert_eq!(form.text(Field::File), path.display().to_string());
    assert_eq!(form.cursor, form.text(Field::File).chars().count());
}

#[test]
fn use_this_folder_leaves_the_file_of_a_connection_ready_for_a_name() {
    let dir = temp_dir!("form-browse-folder").canonicalize().unwrap();
    let mut screen = sqlite_form_screen("form-browse-folder");
    screen.write(&format!("{}/", dir.display()));
    screen.app.on_event(Event::Key(ctrl('o')));
    screen.code(KeyCode::Enter);
    screen.type_text("new.db");
    assert_eq!(
        screen.app.form().unwrap().text(Field::File),
        dir.join("new.db").display().to_string()
    );
}

#[test]
fn the_button_of_a_field_opens_the_file_browser_for_that_field() {
    for (width, height) in [(100, 40), (130, 26), (100, 30), (80, 24)] {
        let mut screen = form_screen("form-browse-tls", Theme::plain());
        open_section(&mut screen, (width, height), "Security");
        let shown = screen.screen(width, height);
        assert_eq!(shown.matches("[...]").count(), 3, "{width} x {height}");
        let (y, row) = shown
            .lines()
            .enumerate()
            .find(|(_, row)| row.contains("Client key"))
            .unwrap();
        let label = row.find("Client key").unwrap();
        let button = label + row[label..].find("[...]").unwrap();
        screen.click(row[..button].chars().count() as u16, y as u16);
        assert_eq!(screen.app.form().unwrap().focus, Field::ClientKey);
        let shown = screen.screen(width, height);
        assert!(shown.contains("Choose a file"), "{shown}");
        assert!(!shown.contains("Use this folder"), "{shown}");

        screen.code(KeyCode::Esc);
        assert!(!screen.screen(width, height).contains("Choose a file"));
        assert_eq!(screen.app.form().unwrap().text(Field::ClientKey), "");
    }
}

#[test]
fn another_field_does_not_open_the_file_browser() {
    let mut screen = form_screen("form-browse-name", Theme::plain());
    focus_field(&mut screen, Field::Name);
    assert!(!screen.app.hint().contains("Ctrl+O"));
    screen.app.on_event(Event::Key(ctrl('o')));
    assert!(!screen.screen(100, 40).contains("Choose a file"));
}
