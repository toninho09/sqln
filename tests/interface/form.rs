//! The connection form: focus, sections, and placements.

use super::*;

#[test]
fn a_text_field_with_the_focus_shows_its_cursor_in_each_theme() {
    for (index, theme) in [Theme::astrodark(), Theme::ansi(), Theme::plain()]
        .into_iter()
        .enumerate()
    {
        let mut screen = form_screen(&format!("form-cursor-{index}"), theme);
        screen.code(KeyCode::Tab);
        screen.type_text("app");
        let (x, y) = {
            let buffer = screen.buffer(100, 30);
            let row = rows(&buffer)
                .iter()
                .position(|row| row.contains("Name"))
                .unwrap();
            let byte = rows(&buffer)[row].find("app").unwrap();
            let column = rows(&buffer)[row][..byte].chars().count();
            ((column + 3) as u16, row as u16)
        };
        let cell = screen.buffer(100, 30)[(x, y)].clone();
        let bg_matches = theme.cursor.bg.is_none_or(|bg| cell.bg == bg);
        let fg_matches = theme.cursor.fg.is_none_or(|fg| cell.fg == fg);
        assert!(bg_matches && fg_matches, "{cell:?}");
        assert!(
            cell.modifier.contains(theme.cursor.add_modifier),
            "{cell:?}"
        );
    }
}

#[test]
fn the_focus_mark_moves_with_the_focus() {
    let mut screen = form_screen("form-mark", Theme::plain());
    let row_of = |screen: &mut Screen, label: &str| {
        let shown = screen.screen(100, 30);
        shown
            .lines()
            .find(|line| line.contains(label))
            .unwrap()
            .to_owned()
    };
    assert!(row_of(&mut screen, "Type").contains("> Type"));
    screen.code(KeyCode::Tab);
    assert!(!row_of(&mut screen, "Type").contains("> Type"));
    assert!(row_of(&mut screen, "Name").contains("> Name"));
    focus_field(&mut screen, Field::Password);
    assert!(row_of(&mut screen, "Password").contains("> Password"));
}

#[test]
fn the_row_with_the_focus_has_its_own_colors() {
    let theme = Theme::astrodark();
    let mut screen = form_screen("form-colors", theme);
    screen.code(KeyCode::Tab);
    let (column, row) = screen.locate("Name");
    let buffer = screen.buffer(100, 30);
    assert_eq!(
        buffer[(column, row)].fg,
        theme.panel_title_focused.fg.unwrap()
    );
    let (other, other_row) = screen.locate("Entry");
    assert_ne!(
        buffer[(other, other_row)].fg,
        theme.panel_title_focused.fg.unwrap()
    );
    let value = column + 24 + 12;
    assert_eq!(buffer[(value, row)].bg, theme.field_focus.bg.unwrap());
    assert_eq!(buffer[(value, other_row)].bg, theme.field.bg.unwrap());
}

#[test]
fn each_section_shows_its_fields_and_the_buttons_in_each_screen() {
    let mut screen = form_screen("form-room", Theme::plain());
    for (width, height) in [(100, 40), (130, 26), (100, 30), (80, 24)] {
        let mut seen = Vec::new();
        for title in ["General", "Address", "Credentials", "Security", "Options"] {
            open_section(&mut screen, (width, height), title);
            let shown = screen.screen(width, height);
            assert!(shown.contains(&title.to_uppercase()), "{title}:\n{shown}");
            for button in ["[Test connection]", "[Save]", "[Cancel]"] {
                assert!(
                    shown.contains(button),
                    "{button} at {width} x {height}:\n{shown}"
                );
            }
            seen.push(shown);
        }
        for label in FORM_LABELS {
            assert!(
                seen.iter().any(|shown| shown.contains(label)),
                "{label} at {width} x {height}"
            );
        }
    }
}

#[test]
fn the_sidebar_shows_only_the_sections_with_fields() {
    let mut screen = form_screen("form-sections", Theme::plain());
    let shown = screen.screen(100, 30);
    assert!(
        shown.contains("Credentials") && shown.contains("Security"),
        "{shown}"
    );
    crate::common::select_form_kind(&mut screen.app, sqln::connector::target::SourceKind::Sqlite);
    let shown = screen.screen(100, 30);
    assert!(!shown.contains("Credentials"), "{shown}");
    assert!(!shown.contains("Security"), "{shown}");
}

#[test]
fn the_keys_of_the_sidebar_open_a_section_and_tab_stays_in_it() {
    let mut screen = form_screen("form-sidebar-keys", Theme::plain());
    screen.code(KeyCode::BackTab);
    assert_eq!(screen.app.form().unwrap().focus, Field::Sections);
    screen.code(KeyCode::Down);
    assert_eq!(screen.app.form().unwrap().shown_section(), Group::Address);
    screen.code(KeyCode::Tab);
    assert_eq!(screen.app.form().unwrap().focus, Field::Host);
    // Tab passes the fields of the section and the buttons, then returns to the sidebar.
    for _ in 0..6 {
        screen.code(KeyCode::Tab);
    }
    assert_eq!(screen.app.form().unwrap().focus, Field::Sections);
}

#[test]
fn the_form_of_a_connected_connection_has_its_own_sections() {
    let target = sqln::connector::sqlite::SqliteTarget::new("shop.db");
    let definition = sqln::connection::Definition::sqlite(target);
    let mut form = ConnectionForm::editing(1, &definition, true);
    assert_eq!(form.sections(), [Group::General, Group::Options]);
    assert_eq!(form.section_fields(), [Field::Name, Field::Folder]);
    form.select_section(Group::Options);
    assert_eq!(
        form.section_fields(),
        [Field::Theme, Field::Icon, Field::Production]
    );
    assert_eq!(
        form.buttons(),
        [Field::Disconnect, Field::Save, Field::Cancel]
    );
}

#[test]
fn an_error_opens_the_section_of_its_field() {
    let mut screen = form_screen("form-error-section", Theme::plain());
    focus_field(&mut screen, Field::Name);
    screen.type_text("remote");
    focus_field(&mut screen, Field::Save);
    screen.code(KeyCode::Enter);
    let form = screen.app.form().unwrap();
    assert_eq!(form.focus, Field::Host);
    assert_eq!(form.shown_section(), Group::Address);
    assert!(screen.screen(100, 30).contains("ADDRESS"));
}

/// The form with the most fields: a network connection with the choice of a scope.
#[test]
fn the_largest_form_keeps_its_fields_and_buttons_in_the_smallest_screen() {
    let mut form = ConnectionForm::new_in(true);
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    let mut seen = String::new();
    for section in form.sections() {
        form.select_section(section);
        terminal
            .draw(|frame| {
                sqln::ui::form::draw_form(frame, &form, &Theme::plain());
            })
            .unwrap();
        let shown = rows(terminal.backend().buffer()).join("\n");
        for button in ["Save", "Cancel"] {
            assert!(shown.contains(button), "{button}:\n{shown}");
        }
        seen.push_str(&shown);
    }
    for label in FORM_LABELS.iter().chain(&["Scope", "Idle limit"]) {
        assert!(seen.contains(label), "{label}:\n{seen}");
    }
}

#[test]
fn a_click_selects_a_field_in_each_placement() {
    for (width, height) in [(100, 40), (130, 26), (100, 30), (80, 24)] {
        let mut screen = form_screen("form-click", Theme::plain());
        open_section(&mut screen, (width, height), "Security");
        assert_eq!(screen.app.form().unwrap().shown_section(), Group::Security);
        let buffer = screen.buffer(width, height);
        let lines = rows(&buffer);
        let row = lines
            .iter()
            .position(|line| line.contains("CA file"))
            .unwrap();
        let byte = lines[row].find("CA file").unwrap();
        let column = lines[row][..byte].chars().count() as u16;
        screen.click(column, row as u16);
        assert_eq!(
            screen.app.form().unwrap().focus,
            Field::CaFile,
            "{width} x {height}"
        );
    }
}

#[test]
fn the_mongodb_form_shows_the_srv_flag_and_hides_the_port_with_it() {
    let mut screen = form_screen("form-mongodb", Theme::plain());
    crate::common::select_form_kind(
        &mut screen.app,
        sqln::connector::target::SourceKind::Mongodb,
    );
    focus_field(&mut screen, Field::Host);
    let shown = screen.screen(80, 24);
    assert!(shown.contains("SRV record"), "{shown}");
    assert!(shown.contains("Port"), "{shown}");
    focus_field(&mut screen, Field::Srv);
    screen.code(KeyCode::Char(' '));
    let shown = screen.screen(80, 24);
    assert!(screen.app.form().unwrap().srv);
    assert!(!shown.contains("Port"), "{shown}");
}

#[test]
fn the_elasticsearch_form_shows_the_cloud_id_and_the_api_key_choice() {
    let mut screen = form_screen("form-elasticsearch", Theme::plain());
    crate::common::select_form_kind(
        &mut screen.app,
        sqln::connector::target::SourceKind::Elasticsearch,
    );
    focus_field(&mut screen, Field::Host);
    let shown = screen.screen(80, 24);
    assert!(
        shown.contains("Cloud ID") && shown.contains("Port"),
        "{shown}"
    );
    assert!(!shown.contains("Database"), "{shown}");
    focus_field(&mut screen, Field::ElasticAuth);
    let shown = screen.screen(80, 24);
    assert!(
        shown.contains("User and password") && shown.contains("User"),
        "{shown}"
    );
    screen.code(KeyCode::Right);
    let shown = screen.screen(80, 24);
    assert!(screen.app.form().unwrap().api_key);
    assert!(shown.contains("< API key >"), "{shown}");
    assert!(!shown.contains("Password"), "{shown}");
}
